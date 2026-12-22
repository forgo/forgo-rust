//! Where a document's links lead: to a page of a site, a heading, a file
//! on GitHub, or elsewhere.

use crate::page;
use crate::site::{Page, Site, Workspace};
use std::cell::RefCell;
use std::collections::HashMap;

/// The repository's address.
pub const REPOSITORY: &str = "https://github.com/forgo/forgo-rust";

/// Follows links, remembering each document's headings.
pub struct Links<'w> {
    workspace: &'w Workspace,
    headings: RefCell<HashMap<String, Vec<String>>>,
}

impl<'w> Links<'w> {
    /// Links between the workspace's documents.
    pub fn new(workspace: &'w Workspace) -> Links<'w> {
        Links {
            workspace,
            headings: RefCell::default(),
        }
    }

    /// Where `url` in `page` leads, for its HTML; `None` to leave it as it
    /// is; or what is wrong with it.
    pub fn resolve(&self, page: &Page, url: &str) -> Result<Option<String>, String> {
        if is_absolute(url) {
            return Ok(None);
        }
        let (path, fragment) = match url.split_once('#') {
            Some((path, fragment)) => (path, Some(fragment)),
            None => (url, None),
        };
        if path.is_empty() {
            self.check_heading(&page.source, fragment)?;
            return Ok(None);
        }
        let dir = page.source.rsplit_once('/').map_or("", |(dir, _)| dir);
        let mut target =
            join(dir, path).ok_or_else(|| format!("link to {url}: outside the repository"))?;
        let file = self.workspace.root.join(&target);
        if !file.exists() {
            return Err(format!("link to {url}: no {target}"));
        }
        // A directory's page is its README's, as on GitHub.
        let readme = format!("{target}/README.md");
        let has_page = self.workspace.page(&readme).is_some();
        if has_page || (fragment.is_some() && self.workspace.root.join(&readme).is_file()) {
            target = readme;
        }
        if target.ends_with(".md") {
            self.check_heading(&target, fragment)?;
        }
        let mut href = match self.workspace.page(&target) {
            Some((site, to)) => {
                let (from, _) = self.workspace.page(&page.source).expect("a page of a site");
                between(from, site, to)
            }
            None => {
                let is_dir = self.workspace.root.join(&target).is_dir();
                let kind = if is_dir { "tree" } else { "blob" };
                format!("{REPOSITORY}/{kind}/main/{target}")
            }
        };
        if let Some(fragment) = fragment {
            href.push('#');
            href.push_str(fragment);
        }
        Ok(Some(href))
    }

    fn check_heading(&self, source: &str, fragment: Option<&str>) -> Result<(), String> {
        let Some(fragment) = fragment.filter(|f| !f.is_empty()) else {
            return Ok(());
        };
        let mut headings = self.headings.borrow_mut();
        let ids = match headings.get(source) {
            Some(ids) => ids,
            None => {
                let ids = page::headings(&page::parse(&self.workspace.read(source)?))
                    .into_iter()
                    .map(|h| h.id)
                    .collect();
                headings.entry(source.to_string()).or_insert(ids)
            }
        };
        if ids.iter().any(|id| id == fragment) {
            Ok(())
        } else {
            Err(format!("link to #{fragment}: no such heading in {source}"))
        }
    }
}

/// The way from a page of site `from` to page `to` of site `site`.
pub fn between(from: &Site, site: &Site, to: &Page) -> String {
    if from.slug == site.slug {
        return to.url.clone();
    }
    let up = if from.slug.is_empty() { "" } else { "../" };
    let down = if site.slug.is_empty() { "" } else { "/" };
    format!("{up}{}{down}{}", site.slug, to.url)
}

/// Whether `url` has a scheme, or a host.
fn is_absolute(url: &str) -> bool {
    let scheme = url
        .find(|c: char| !(c.is_ascii_alphanumeric() || "+-.".contains(c)))
        .is_some_and(|i| i > 0 && url[i..].starts_with(':'));
    scheme || url.starts_with('/')
}

/// `path` from `dir`, with its `.` and `..` followed; `None` if they lead
/// outside.
fn join(dir: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_join() {
        assert_eq!(join("a/b", "../c.md").as_deref(), Some("a/c.md"));
        assert_eq!(join("", "./x/").as_deref(), Some("x"));
        assert_eq!(join("a", "../..").as_deref(), None);
    }

    #[test]
    fn absolute_urls() {
        for url in ["https://a.b", "mailto:a@b", "//a.b/c", "/x"] {
            assert!(is_absolute(url), "{url}");
        }
        for url in ["a.md", "../a", "#a:b", "a/b:c", ""] {
            assert!(!is_absolute(url), "{url}");
        }
    }
}

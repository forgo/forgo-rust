//! `cargo x docs`: the libraries' documentation sites, made from the
//! Markdown each crate already keeps, with [`forgo_lib_markdown`] and
//! [`forgo_lib_syntax_highlight`].
//!
//! A [`Workspace`] is every site and page there is to make ([`site`]);
//! [`page`] turns one Markdown file into HTML; [`layout`] puts it in a
//! page, [`search`] makes what its site's search looks through, and [`api`]
//! adds rustdoc's reference. [`sites`] makes what is deployed. Every link is followed on the way: one to a file that isn't there,
//! or to a heading that isn't in it, is a [`Problem`].

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod api;
pub mod layout;
pub mod links;
pub mod page;
pub mod search;
pub mod site;
pub mod sites;

pub use site::Workspace;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Something wrong in a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The file, from the workspace's root.
    pub file: String,
    /// The line, from 1.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.message)
    }
}

/// Files made: each one's path in the output directory, and its contents.
pub type Files = Vec<(PathBuf, String)>;

/// Makes the sites of `crates` (all of them, and the workspace's own, when
/// it's empty): the files, and what is wrong in the documents they're from.
pub fn build(workspace: &Workspace, crates: &[String]) -> Result<(Files, Vec<Problem>), String> {
    let mut files = Files::new();
    let mut problems = Vec::new();
    for site in workspace.sites_of(crates)? {
        let dir = Path::new(&site.slug);
        for (name, text) in layout::assets() {
            files.push((dir.join(name), text));
        }
        let mut bodies = Vec::new();
        for page in &site.pages {
            let body = page::render(workspace, page, &mut problems);
            files.push((
                dir.join(&page.url),
                layout::page(workspace, site, page, &body),
            ));
            bodies.push(body);
        }
        let pages = site.pages.iter().zip(&bodies);
        let index = search::index(pages.map(|(p, b)| (p.url.as_str(), p.label.as_str(), b)));
        files.push((dir.join("search.js"), index));
    }
    Ok((files, problems))
}

/// Writes `files` in `out`, making its directories.
pub fn write(files: &Files, out: &Path) -> Result<(), String> {
    for (path, text) in files {
        let path = out.join(path);
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&path, text))
            .map_err(|e| format!("write {}: {e}", path.display()))?;
    }
    Ok(())
}

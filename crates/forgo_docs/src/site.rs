//! Which sites there are, and the pages of each: found from the files the
//! crates have, so a new crate or guide needs no list edited.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Every site there is to make.
#[derive(Debug)]
pub struct Workspace {
    /// Its root directory.
    pub root: PathBuf,
    /// The workspace's own site first, then one for each library, by name.
    pub sites: Vec<Site>,
    /// Whether the sites have the API reference ([`crate::api`]).
    pub api: bool,
    /// Each page's site and place in it, by its source.
    by_source: HashMap<String, (usize, usize)>,
}

/// One library's site, or the workspace's own.
#[derive(Debug)]
pub struct Site {
    /// Its directory in the output, and its subdomain later: `yaml`,
    /// `highlight-wasm`; empty for the workspace's own.
    pub slug: String,
    /// The crate it's for (none for the workspace's own).
    pub crate_name: Option<String>,
    /// One line on what it is.
    pub description: String,
    /// Its pages in the order to read them, the overview first.
    pub pages: Vec<Page>,
}

/// A page, made from one Markdown file.
#[derive(Debug)]
pub struct Page {
    /// The file, from the workspace's root, with `/`.
    pub source: String,
    /// Its name in the site: `compliance.html`.
    pub url: String,
    /// What the navigation calls it.
    pub label: String,
    /// Which part of the navigation it's in.
    pub group: Group,
}

/// The navigation's parts, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// The README, with no heading over it.
    Overview,
    /// Guides by task: the crate's `docs/`.
    Guides,
    /// How it works, what it's checked against, how fast it is.
    Reference,
    /// Its history and licences.
    Project,
}

impl Group {
    /// Every part, in order.
    pub const ALL: [Group; 4] = [
        Group::Overview,
        Group::Guides,
        Group::Reference,
        Group::Project,
    ];

    /// Its heading (none for the overview).
    pub fn title(self) -> &'static str {
        match self {
            Group::Overview => "",
            Group::Guides => "Guides",
            Group::Reference => "Reference",
            Group::Project => "Project",
        }
    }
}

impl Workspace {
    /// Finds the sites and pages of the workspace at `root`.
    pub fn open(root: &Path) -> Result<Workspace, String> {
        let mut sites = vec![own_site(root)];
        let crates = root.join("crates");
        let mut names: Vec<String> = fs::read_dir(&crates)
            .map_err(|e| format!("read {}: {e}", crates.display()))?
            .flatten()
            .filter(|e| e.path().join("README.md").is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with("forgo_lib_") && !n.ends_with("_bench"))
            .collect();
        names.sort();
        for name in names {
            sites.push(library(root, &name)?);
        }
        let mut by_source = HashMap::new();
        for (s, site) in sites.iter().enumerate() {
            for (p, page) in site.pages.iter().enumerate() {
                by_source.insert(page.source.clone(), (s, p));
            }
        }
        Ok(Workspace {
            root: root.to_path_buf(),
            sites,
            api: false,
            by_source,
        })
    }

    /// The sites of `crates`, or every site when it's empty.
    pub fn sites_of(&self, crates: &[String]) -> Result<Vec<&Site>, String> {
        let of = |name| move |s: &&Site| s.crate_name.as_ref() == Some(name);
        if let Some(name) = crates
            .iter()
            .find(|n| !self.sites.iter().any(|s| of(n)(&s)))
        {
            return Err(format!("no library {name} in crates/"));
        }
        let wanted = |s: &&Site| crates.is_empty() || crates.iter().any(|n| of(n)(s));
        Ok(self.sites.iter().filter(wanted).collect())
    }

    /// The page made from `source`, and its site.
    pub fn page(&self, source: &str) -> Option<(&Site, &Page)> {
        let &(s, p) = self.by_source.get(source)?;
        Some((&self.sites[s], &self.sites[s].pages[p]))
    }

    /// The text of the file at `source`.
    pub fn read(&self, source: &str) -> Result<String, String> {
        fs::read_to_string(self.root.join(source)).map_err(|e| format!("read {source}: {e}"))
    }
}

/// A library's name on its site: `yaml` for `forgo_lib_yaml`.
fn slug(crate_name: &str) -> String {
    let name = crate_name.trim_start_matches("forgo_lib_");
    name.replace("syntax_highlight", "highlight")
        .replace('_', "-")
}

fn own_site(root: &Path) -> Site {
    let mut pages = Pages::new(root);
    pages.add("README.md", "index.html", "Overview", Group::Overview);
    pages.add(
        "ARCHITECTURE.md",
        "architecture.html",
        "Architecture",
        Group::Reference,
    );
    pages.add(
        "FOUNDATION.md",
        "foundation.html",
        "The foundation plan",
        Group::Project,
    );
    pages.add(
        "PUBLISHING.md",
        "publishing.html",
        "Publishing",
        Group::Project,
    );
    Site {
        slug: String::new(),
        crate_name: None,
        description: "Small, exact, fast Rust libraries to build software on.".into(),
        pages: pages.list,
    }
}

fn library(root: &Path, name: &str) -> Result<Site, String> {
    let at = |file: &str| format!("crates/{name}/{file}");
    let mut pages = Pages::new(root);
    pages.add(&at("README.md"), "index.html", "Overview", Group::Overview);
    for file in markdown_in(&root.join(at("docs"))) {
        let stem = file.trim_end_matches(".md");
        if stem == "design" {
            continue;
        }
        let source = at(&format!("docs/{file}"));
        let text = fs::read_to_string(root.join(&source)).unwrap_or_default();
        let label = crate::page::title(&text).unwrap_or_else(|| stem.to_string());
        // `10-editing.md`: the number only puts it in order.
        let url = stem.trim_start_matches(|c: char| c.is_ascii_digit());
        let url = if url.len() < stem.len() {
            url.trim_start_matches('-')
        } else {
            stem
        };
        pages.add(&source, &format!("{url}.html"), &label, Group::Guides);
    }
    let bench = format!("crates/{name}_bench");
    for (source, url, label, group) in [
        (
            at("docs/design.md"),
            "design.html",
            "How it works",
            Group::Reference,
        ),
        (
            at("DESIGN.md"),
            "design.html",
            "How it works",
            Group::Reference,
        ),
        (
            at("COMPLIANCE.md"),
            "compliance.html",
            "Compliance",
            Group::Reference,
        ),
        (
            format!("{bench}/RESULTS.md"),
            "benchmarks.html",
            "Benchmarks",
            Group::Reference,
        ),
        (
            format!("{bench}/README.md"),
            "measuring.html",
            "How it's measured",
            Group::Reference,
        ),
        (
            at("tests/README.md"),
            "tests.html",
            "Tests",
            Group::Reference,
        ),
        (
            at("CHANGELOG.md"),
            "changelog.html",
            "Changelog",
            Group::Project,
        ),
        (
            at("THIRD-PARTY.md"),
            "third-party.html",
            "Third-party notices",
            Group::Project,
        ),
    ] {
        pages.add(&source, url, label, group);
    }
    let manifest = root.join(at("Cargo.toml"));
    let description = fs::read_to_string(&manifest)
        .map_err(|e| e.to_string())
        .and_then(|t| forgo_lib_toml::Document::parse(&t).map_err(|e| e.to_string()))
        .map_err(|e| format!("{}: {e}", manifest.display()))?
        .get("package.description")
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    Ok(Site {
        slug: slug(name),
        crate_name: Some(name.to_string()),
        description,
        pages: pages.list,
    })
}

/// The `.md` files in `dir`, by name.
fn markdown_in(dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".md"))
        .collect();
    files.sort();
    files
}

/// A site's pages, of the files there are.
struct Pages<'a> {
    root: &'a Path,
    list: Vec<Page>,
}

impl Pages<'_> {
    fn new(root: &Path) -> Pages<'_> {
        Pages {
            root,
            list: Vec::new(),
        }
    }

    fn add(&mut self, source: &str, url: &str, label: &str, group: Group) {
        let taken = self.list.iter().any(|p| p.url == url);
        if !taken && self.root.join(source).is_file() {
            self.list.push(Page {
                source: source.into(),
                url: url.into(),
                label: label.into(),
                group,
            });
        }
    }
}

//! `cargo x docs --sites`: what is deployed to the libraries' subdomains.
//!
//! Only what `sites/sites.toml` names is made, so a site is public because
//! someone wrote so. Each is a directory: `public/`, served as it is, and
//! `wrangler.json`, Cloudflare's configuration of it. [`unsafe_to_publish`]
//! then looks through every file for what must not be public.

use crate::{Files, Problem, Workspace};
use forgo_lib_toml::Document;
use std::path::Path;

/// The list of public sites, from the workspace's root.
pub const LIST: &str = "sites/sites.toml";

/// The version of Cloudflare's behaviour the sites run with.
const COMPATIBILITY_DATE: &str = "2026-12-01";

/// Makes every site [`LIST`] names.
pub fn build(workspace: &Workspace) -> Result<Files, String> {
    let list = workspace.read(LIST)?;
    let list = Document::parse(&list).map_err(|e| format!("{LIST}: {e}"))?;
    let wrong = |e| format!("{LIST}: {e}");
    let domain: String = list.get_as("domain").map_err(wrong)?;
    let names: Vec<String> = list.get_as("names").map_err(wrong)?;
    let mut files = Files::new();
    for (i, name) in names.iter().enumerate() {
        if names[..i].contains(name) {
            return Err(format!("{LIST}: {name} is there twice"));
        }
        let site = workspace
            .sites
            .iter()
            .find(|s| s.slug == *name && s.crate_name.is_some())
            .ok_or_else(|| format!("{LIST}: no library's site is called {name:?}"))?;
        let host = format!("{name}.{domain}");
        let crate_name = site.crate_name.as_deref().unwrap_or_default();
        let dir = Path::new(name);
        let public = dir.join("public");
        files.push((dir.join("wrangler.json"), configuration(name, &host)));
        files.push((public.join("index.html"), page(&host, crate_name)));
        files.push((public.join("404.html"), page(&host, "Not found")));
        files.push((
            public.join("site.css"),
            include_str!("../assets/site/site.css").into(),
        ));
        files.push((
            public.join("_headers"),
            include_str!("../assets/site/_headers").into(),
        ));
    }
    Ok(files)
}

/// Names are slugs of crates, so nothing here needs escaping.
fn page(title: &str, heading: &str) -> String {
    include_str!("../assets/site/page.html")
        .replace("{title}", title)
        .replace("{heading}", heading)
}

/// Cloudflare's configuration: static files on one domain, no code. The
/// `workers.dev` and preview addresses are off, as they contain the name of
/// the Cloudflare account.
fn configuration(name: &str, host: &str) -> String {
    format!(
        r#"{{
  "name": "forgo-rust-{name}",
  "compatibility_date": "{COMPATIBILITY_DATE}",
  "workers_dev": false,
  "preview_urls": false,
  "send_metrics": false,
  "assets": {{ "directory": "./public", "not_found_handling": "404-page" }},
  "routes": [{{ "pattern": "{host}", "custom_domain": true }}]
}}
"#
    )
}

/// The kinds of file a site may have.
const KINDS: [&str; 5] = ["html", "css", "js", "svg", "json"];

/// What secrets start with.
const SECRETS: [&str; 8] = [
    "-----BEGIN ",
    "ghp_",
    "gho_",
    "ghs_",
    "github_pat_",
    "AKIA",
    "npm_",
    "sk-ant-",
];

/// Where home directories are; the user's name follows.
const HOMES: [&str; 3] = ["/Users/", "/home/", "C:\\Users\\"];

/// What in `files` must not be public: secrets, email addresses, home
/// directories, Cloudflare's address with the account's name, files of an
/// unexpected kind, and anything in `personal` (whatever its case). The
/// messages say what kind of thing it is, never the thing itself: CI's logs
/// are public too.
pub fn unsafe_to_publish(files: &Files, personal: &[String]) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (path, text) in files {
        let file = path.to_string_lossy().replace('\\', "/");
        let kind = path.extension().and_then(|e| e.to_str());
        if !kind.is_some_and(|k| KINDS.contains(&k)) && !file.ends_with("/public/_headers") {
            problems.push(Problem {
                file: file.clone(),
                line: 1,
                message: "a kind of file sites don't have".into(),
            });
        }
        for (i, line) in text.lines().enumerate() {
            let lower = line.to_lowercase();
            let found = [
                (SECRETS.iter().any(|s| line.contains(s)), "a secret"),
                (has_email(line), "an email address"),
                (
                    HOMES.iter().any(|h| has_home(line, h)),
                    "a home directory's path",
                ),
                (
                    lower.contains(".workers.dev"),
                    "a workers.dev address, which has the account's name",
                ),
                (
                    personal
                        .iter()
                        .any(|p| !p.is_empty() && lower.contains(&p.to_lowercase())),
                    "your name, email address or home directory",
                ),
            ];
            problems.extend(found.iter().filter(|f| f.0).map(|f| Problem {
                file: file.clone(),
                line: i + 1,
                message: format!("looks like {}", f.1),
            }));
        }
    }
    problems
}

/// Whether `home` is in the line with a name after it.
fn has_home(line: &str, home: &str) -> bool {
    line.match_indices(home).any(|(at, _)| {
        let name = line[at + home.len()..].chars().next();
        name.is_some_and(|c| c.is_alphanumeric())
    })
}

/// Whether the line has `x@y.zz`.
fn has_email(line: &str) -> bool {
    line.match_indices('@').any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let domain: String = line[at + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
            .collect();
        let last = domain.trim_end_matches('.').rsplit_once('.');
        before.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
            && last.is_some_and(|(name, end)| {
                !name.is_empty() && end.len() >= 2 && end.bytes().all(|b| b.is_ascii_alphabetic())
            })
    })
}

/// Who is at this computer, for [`unsafe_to_publish`]: git's name and email
/// address, and the home directory. Empty where there's no such thing, as
/// in CI.
pub fn personal(root: &Path) -> Vec<String> {
    let git = |key: &str| {
        let out = std::process::Command::new("git")
            .args(["config", "--get", key])
            .current_dir(root)
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    [
        git("user.name"),
        git("user.email"),
        std::env::var("HOME").ok(),
    ]
    .into_iter()
    .flatten()
    .filter(|s| s.len() > 3)
    .collect()
}

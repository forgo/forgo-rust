//! `cargo x deps`: the workspace's third-party dependencies, checked
//! against the list of those allowed.

use crate::error::{Error, Result};
use crate::fsx;
use crate::workspace;
use std::path::Path;

/// The list of third-party crates allowed in `Cargo.lock`.
pub const ALLOWED: &str = ".github/allowed-dependencies.txt";

/// Help for `cargo x deps`.
pub const HELP: &str = "\
cargo x deps: third-party dependencies

  check     Every crate in Cargo.lock that comes from a registry or git
            (it has a `source`) must be listed in
            .github/allowed-dependencies.txt (one name per line, # for
            comments). A line `name only: a b` also limits which
            workspace crates may depend on it directly to a and b.
            Exit code 1 if a crate isn't listed or a limit is broken.";

/// Run `cargo x deps <args>` on the workspace at `root`.
pub fn run(root: &Path, args: &[String]) -> Result<String> {
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["help"] => Ok(format!("{HELP}\n")),
        ["check"] => check(root),
        _ => Err(Error::Usage("deps: expected `check`".into())),
    }
}

/// One line of the allowlist: a crate, and the workspace crates that alone
/// may depend on it directly (any, if none are named).
struct Allowed {
    name: String,
    only: Vec<String>,
}

fn allowlist(text: &str) -> Vec<Allowed> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(|l| match l.split_once(" only:") {
            Some((name, only)) => Allowed {
                name: name.trim().to_string(),
                only: only.split_whitespace().map(str::to_string).collect(),
            },
            None => Allowed {
                name: l.to_string(),
                only: Vec::new(),
            },
        })
        .collect()
}

fn check(root: &Path) -> Result<String> {
    let allowed = allowlist(&fsx::read(&root.join(ALLOWED))?);
    let lock = workspace::parse(&fsx::read(&root.join("Cargo.lock"))?, "Cargo.lock")?;
    let mut third_party = Vec::new();
    let mut not_allowed = Vec::new();
    let mut limits_broken = Vec::new();
    if let Some(packages) = lock.get(["package"]).and_then(|p| p.as_array()) {
        for p in packages.iter().filter_map(|p| p.as_table()) {
            let Some(name) = p.get("name").and_then(|n| n.as_str()) else {
                continue;
            };
            if p.get("source").is_none() {
                // A workspace crate: each of its direct dependencies that
                // is limited must name it.
                let deps = p.get("dependencies").and_then(|d| d.as_array());
                for dep in deps
                    .iter()
                    .flat_map(|d| d.iter())
                    .filter_map(|d| d.as_str())
                {
                    let dep = dep.split(' ').next().unwrap_or(dep);
                    if let Some(a) = allowed.iter().find(|a| a.name == dep)
                        && !a.only.is_empty()
                        && !a.only.iter().any(|o| o == name)
                    {
                        limits_broken.push(format!(
                            "{name} depends on {dep}, which only {} may",
                            a.only.join(", ")
                        ));
                    }
                }
                continue;
            }
            let version = p.get("version").and_then(|v| v.as_str()).unwrap_or("?");
            third_party.push(format!("{name} {version}"));
            if !allowed.iter().any(|a| a.name == name) {
                not_allowed.push(format!("{name} {version}"));
            }
        }
    }
    if not_allowed.is_empty() && limits_broken.is_empty() {
        return Ok(format!(
            "Cargo.lock: {} third-party crates, all in {ALLOWED}\n",
            third_party.len()
        ));
    }
    let mut report = String::new();
    if !not_allowed.is_empty() {
        report.push_str(&format!("Cargo.lock: not in {ALLOWED}:\n"));
        for n in &not_allowed {
            report.push_str(&format!("  {n}\n"));
        }
        report.push_str("Add a crate to the list only on purpose: the workspace is meant to have no third-party dependencies.\n");
    }
    if !limits_broken.is_empty() {
        report.push_str(&format!("Cargo.lock: limits in {ALLOWED} broken:\n"));
        for n in &limits_broken {
            report.push_str(&format!("  {n}\n"));
        }
    }
    Err(Error::Unmet(report))
}

//! The API reference: rustdoc's own pages, in each library's site.

use crate::site::{Site, Workspace};
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

/// Where a site's API reference starts, if its library has one. (The
/// `_wasm` crates' API is JavaScript's: their READMEs and `.d.ts` files.)
pub fn url(site: &Site) -> Option<String> {
    let name = site.crate_name.as_ref()?;
    (!name.ends_with("_wasm")).then(|| format!("api/{name}/index.html"))
}

/// Runs rustdoc, with every feature on, and puts what it makes in the
/// site's directory in `out`.
pub fn write(workspace: &Workspace, site: &Site, out: &Path) -> Result<(), String> {
    let (Some(name), Some(_)) = (&site.crate_name, url(site)) else {
        return Ok(());
    };
    // A target directory of its own, emptied of the crate before: rustdoc
    // adds to what is there, and each site has only its own library.
    let target = workspace.root.join("target/docs-api");
    let made = target.join("doc");
    let failed = |what: &str, e: io::Error| format!("{what} {name}'s API reference: {e}");
    if made.exists() {
        fs::remove_dir_all(&made).map_err(|e| failed("clear", e))?;
    }
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .args(["doc", "--quiet", "--no-deps", "--all-features", "--lib"])
        .args(["--package", name])
        .arg("--manifest-path")
        .arg(workspace.root.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .status()
        .map_err(|e| failed("run cargo doc for", e))?;
    if !status.success() {
        return Err(format!("cargo doc failed for {name}"));
    }
    copy(&made, &out.join(&site.slug).join("api")).map_err(|e| failed("copy", e))
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &to)?;
        } else if entry.file_name() != ".lock" {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

//! `cargo x docs`: runs `forgo_docs`. That is a crate of its own because it
//! builds the highlighter and its grammars, which `cargo x`'s other commands
//! shouldn't wait for.

use crate::error::{Error, Result};
use crate::metadata;
use std::path::Path;
use std::process::Command;

/// Run `cargo x docs <args>` on the workspace at `root`. What it reports
/// goes straight to the terminal.
pub fn run(root: &Path, args: &[String]) -> Result<String> {
    let status = Command::new(metadata::cargo())
        .args(["run", "--quiet", "--release", "--package", "forgo_docs"])
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .arg("--")
        .args(args)
        .status()
        .map_err(|e| Error::Failed(format!("run forgo_docs: {e}")))?;
    if status.success() {
        Ok(String::new())
    } else {
        // It has said what is wrong; only the exit code is left to give.
        Err(Error::Unmet(String::new()))
    }
}

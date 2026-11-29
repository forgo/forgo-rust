//! Workspace packages, from `cargo metadata` (its JSON is valid YAML 1.2,
//! so forgo_lib_yaml reads it).

use crate::error::{Error, Result, failed};
use forgo_lib_yaml::{Document, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A workspace member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The package name.
    pub name: String,
    /// The absolute path of its `Cargo.toml`.
    pub manifest: PathBuf,
    /// Its dependencies, of every kind (normal, dev and build).
    pub deps: Vec<Dependency>,
}

/// A dependency of a [`Package`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The name of the package depended on.
    pub name: String,
    /// The directory of a path dependency.
    pub path: Option<PathBuf>,
}

/// The cargo binary: the one running us when there is one.
pub(crate) fn cargo() -> std::ffi::OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

/// The members of the workspace at `root`.
pub fn workspace_packages(root: &Path) -> Result<Vec<Package>> {
    let out = Command::new(cargo())
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--offline",
        ])
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .current_dir(root)
        .output()
        .map_err(|e| Error::Failed(format!("run cargo metadata: {e}")))?;
    if !out.status.success() {
        return failed(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let json = String::from_utf8(out.stdout)
        .map_err(|_| Error::Failed("cargo metadata printed invalid UTF-8".into()))?;
    parse_packages(&json)
}

/// The packages listed in `cargo metadata` JSON.
pub fn parse_packages(json: &str) -> Result<Vec<Package>> {
    let bad = || Error::Failed("unexpected `cargo metadata` output".into());
    let doc = Document::parse(json).map_err(|e| Error::Failed(format!("cargo metadata: {e}")))?;
    let text = |v: Value<'_>, key: &str| v.get([key]).and_then(|f| f.as_str()).map(str::to_string);
    let packages = doc
        .get("packages")
        .and_then(|v| v.as_seq())
        .ok_or_else(bad)?;
    packages
        .iter()
        .map(|p| {
            let name = text(p, "name").ok_or_else(bad)?;
            let manifest = text(p, "manifest_path").ok_or_else(bad)?;
            let deps = p
                .get("dependencies")
                .and_then(|d| d.as_seq())
                .map(|deps| {
                    deps.iter()
                        .filter_map(|d| {
                            Some(Dependency {
                                name: text(d, "name")?,
                                path: text(d, "path").map(PathBuf::from),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(Package {
                name,
                manifest: PathBuf::from(manifest),
                deps,
            })
        })
        .collect()
}

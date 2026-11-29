//! Typed loads: the real inputs read into Rust types, through serde (and
//! toml-spanner's own `FromToml`, on the same types). Every crate must
//! produce the same values before it's timed.

use serde::Deserialize;
use std::collections::BTreeMap;

/// zed's Cargo.lock.
#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[toml(ignore_unknown_fields)]
pub struct CargoLock {
    pub version: u32,
    pub package: Vec<LockPackage>,
}

#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[toml(ignore_unknown_fields)]
pub struct LockPackage {
    pub name: String,
    pub version: String,
    pub source: Option<String>,
    pub checksum: Option<String>,
    #[serde(default)]
    #[toml(default)]
    pub dependencies: Vec<String>,
}

/// zed's Cargo.lock, borrowing every string from the parsed document.
#[derive(Debug, Deserialize)]
pub struct CargoLockRef<'a> {
    pub version: u32,
    #[serde(borrow)]
    pub package: Vec<LockPackageRef<'a>>,
}

#[derive(Debug, Deserialize)]
pub struct LockPackageRef<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub source: Option<&'a str>,
    pub checksum: Option<&'a str>,
    #[serde(default, borrow)]
    pub dependencies: Vec<&'a str>,
}

impl CargoLockRef<'_> {
    /// Equal to the owned reading.
    pub fn same(&self, owned: &CargoLock) -> bool {
        self.version == owned.version
            && self.package.len() == owned.package.len()
            && self.package.iter().zip(&owned.package).all(|(a, b)| {
                a.name == b.name
                    && a.version == b.version
                    && a.source == b.source.as_deref()
                    && a.checksum == b.checksum.as_deref()
                    && a.dependencies.iter().eq(b.dependencies.iter())
            })
    }
}

/// zed's workspace manifest: its members and dependencies.
#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[toml(ignore_unknown_fields)]
pub struct Manifest {
    pub workspace: Workspace,
}

#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[serde(rename_all = "kebab-case")]
#[toml(ignore_unknown_fields, rename_all = "kebab-case")]
pub struct Workspace {
    pub members: Vec<String>,
    #[serde(default)]
    #[toml(default)]
    pub default_members: Vec<String>,
    pub dependencies: BTreeMap<String, Dependency>,
}

#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[serde(untagged)]
#[toml(untagged)]
pub enum Dependency {
    Version(String),
    Detailed(DetailedDependency),
}

#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[serde(rename_all = "kebab-case")]
#[toml(ignore_unknown_fields, rename_all = "kebab-case")]
pub struct DetailedDependency {
    pub version: Option<String>,
    pub path: Option<String>,
    pub git: Option<String>,
    pub rev: Option<String>,
    pub branch: Option<String>,
    #[serde(default)]
    #[toml(default)]
    pub features: Vec<String>,
    pub default_features: Option<bool>,
    pub optional: Option<bool>,
    pub package: Option<String>,
}

/// ruff's pyproject.toml: its build system and project.
#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[serde(rename_all = "kebab-case")]
#[toml(ignore_unknown_fields, rename_all = "kebab-case")]
pub struct PyProject {
    pub build_system: BuildSystem,
    pub project: Project,
}

#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[serde(rename_all = "kebab-case")]
#[toml(ignore_unknown_fields, rename_all = "kebab-case")]
pub struct BuildSystem {
    pub requires: Vec<String>,
    pub build_backend: String,
}

#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[serde(rename_all = "kebab-case")]
#[toml(ignore_unknown_fields, rename_all = "kebab-case")]
pub struct Project {
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<Author>,
    pub requires_python: String,
    #[serde(default)]
    #[toml(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    #[toml(default)]
    pub classifiers: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize, toml_spanner::Toml)]
#[toml(ignore_unknown_fields)]
pub struct Author {
    pub name: String,
    pub email: String,
}

/// The typed loaders: crate name, and a load of the named input that
/// returns a fingerprint of what it read (its `Debug` length, computed
/// only when checking), or why it failed.
pub const LOADERS: &[&str] = &[
    "forgo_lib_toml",
    "forgo_lib_toml (borrowed)",
    "toml",
    "basic-toml",
    "toml-spanner (FromToml)",
];

/// The inputs read into types.
pub const INPUTS: &[&str] = &["zed Cargo.lock", "zed Cargo.toml", "ruff pyproject.toml"];

/// One typed load of `text` (input `input`) with `krate`, dropped before
/// returning; with `check`, its `Debug` text, to compare crates.
pub fn load(krate: &str, input: &str, text: &str, check: bool) -> Result<String, String> {
    macro_rules! all {
        ($t:ty) => {{
            let v: $t = match krate {
                "forgo_lib_toml" => forgo_lib_toml::from_str(text).map_err(|e| e.to_string())?,
                "toml" => toml::from_str(text).map_err(|e| e.to_string())?,
                "basic-toml" => basic_toml::from_str(text).map_err(|e| e.to_string())?,
                "toml-spanner (FromToml)" => {
                    toml_spanner::from_str(text).map_err(|e| format!("{e:?}"))?
                }
                other => return Err(format!("no typed loader {other} for {input}")),
            };
            forgo_bench_harness::alloc::checkpoint();
            Ok(if check {
                format!("{v:?}")
            } else {
                String::new()
            })
        }};
    }
    match (input, krate) {
        ("zed Cargo.lock", "forgo_lib_toml (borrowed)") => {
            let doc = forgo_lib_toml::Document::parse(text).map_err(|e| e.to_string())?;
            let v: CargoLockRef = forgo_lib_toml::from_document(&doc).map_err(|e| e.to_string())?;
            forgo_bench_harness::alloc::checkpoint();
            if !check {
                return Ok(String::new());
            }
            let owned: CargoLock = forgo_lib_toml::from_str(text).map_err(|e| e.to_string())?;
            if !v.same(&owned) {
                return Err("wrong: the borrowed reading differs".into());
            }
            Ok(format!("{owned:?}"))
        }
        (_, "forgo_lib_toml (borrowed)") => Err("only zed Cargo.lock has borrowed types".into()),
        ("zed Cargo.lock", _) => all!(CargoLock),
        ("zed Cargo.toml", _) => all!(Manifest),
        ("ruff pyproject.toml", _) => all!(PyProject),
        _ => Err(format!("no typed input {input}")),
    }
}

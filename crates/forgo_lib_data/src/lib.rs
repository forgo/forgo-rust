//! What forgo's data formats share: [`Path`]s to values, [`Error`]s that
//! say where, and files written whole or not at all. forgo_lib_json,
//! forgo_lib_toml and forgo_lib_yaml are built on it, so a path, an error
//! or an edit means the same in each.
//!
//! ```
//! use forgo_lib_data::{Path, Seg};
//!
//! let path = Path::parse(r#"dependencies."@types/node".version"#)?;
//! assert_eq!(path.segments()[1], Seg::key("@types/node"));
//! assert_eq!(path.to_string(), r#"dependencies."@types/node".version"#);
//! assert_eq!(
//!     Path::parse("a..b").unwrap_err().to_string(),
//!     "`a..b` isn't a path: expected a key at column 3"
//! );
//! # Ok::<(), forgo_lib_data::PathError>(())
//! ```
//!
//! - [`Path`], [`Seg`] and [`IntoPath`]: the path syntax every format
//!   takes, `package.version`, `bin[0].name`, `jobs.*.runs-on`.
//! - [`Error`]: an error generic over each format's kinds ([`Kind`]), with
//!   the line and column (never panicking on an offset inside a
//!   character), the path, and the file; `serde`'s error traits with the
//!   `serde` feature.
//! - [`fs`]: replacing a file atomically, keeping its permissions.
//!
//! No dependencies (serde's traits with the `serde` feature), no `unsafe`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod error;
pub mod fs;
mod path;

pub use error::{Error, Kind, line_column};
pub use path::{IntoPath, Path, PathError, Seg};

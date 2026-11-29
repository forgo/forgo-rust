//! TOML 1.1 and 1.0 for Rust.
//!
//! - [`Document`]: parse TOML into a document you can read through
//!   [`Table`], [`Array`] and [`Value`] views, and edit in place: each
//!   edit changes only the text it must, and is checked.
//! - [`Item`]: build TOML in code and encode it.
//!
//! ```
//! use forgo_lib_toml::Document;
//!
//! let doc = Document::parse("[package]\nname = \"demo\"\nversion = \"0.1.0\"\n")?;
//! assert_eq!(doc.get(["package", "version"]).unwrap().as_str(), Some("0.1.0"));
//! # Ok::<(), forgo_lib_toml::Error>(())
//! ```
//!
//! No dependencies, no `unsafe`. Passes all of toml-test, TOML's official
//! suite, for both versions. Compliance details and comparisons with other
//! crates are in the
//! [README](https://github.com/forgo/forgo-rust/tree/HEAD/crates/forgo_lib_toml#readme).

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod datetime;
mod doc;
mod edit;
mod error;
mod item;
mod parse;
mod path;
mod read;
#[cfg(feature = "serde")]
mod serde_impl;
mod typed;

pub use datetime::{Date, Datetime, Offset, Time};
pub use doc::{Array, Document, ParseOptions, Table, TomlVersion, Value};
pub use edit::edit_file_in_place;
pub use error::{Error, ErrorKind, Result};
pub use item::Item;
pub use path::{IntoPath, Path, Seg};
pub use read::Select;
#[cfg(feature = "serde")]
pub use serde_impl::{from_document, from_slice, from_str, from_value, to_item, to_string};
pub use typed::FromValue;

// Every type can be sent to and shared between threads: a document is
// read from many threads at once without locks.
const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Document>();
    send_sync::<Value<'static>>();
    send_sync::<Table<'static>>();
    send_sync::<Array<'static>>();
    send_sync::<Item>();
    send_sync::<Error>();
    send_sync::<Path<'static>>();
    send_sync::<Select<'static>>();
    send_sync::<ParseOptions>();
};

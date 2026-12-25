//! TOML 1.1 and 1.0 for Rust: read documents by path, edit them in place
//! keeping their layout, build TOML in code, and, with the `serde` feature,
//! read it into your own types.
//!
//! ```
//! use forgo_lib_toml::Document;
//!
//! let mut doc = Document::parse("[package]\nname = \"demo\"\nversion = \"0.1.0\" # bumped by CI\n")?;
//! let name: &str = doc.get_as("package.name")?;
//! assert_eq!(name, "demo");
//! doc.set("package.version", "0.2.0")?;
//! assert_eq!(doc.to_string(), "[package]\nname = \"demo\"\nversion = \"0.2.0\" # bumped by CI\n");
//! # Ok::<(), forgo_lib_toml::Error>(())
//! ```
//!
//! # Where to start
//!
//! | To | Use |
//! |---|---|
//! | parse text, or a file | [`Document::parse`], [`Document::read`] |
//! | read a value by path, as a Rust type | [`Document::get`], [`Document::get_as`] |
//! | find every match of a path | [`Document::select`] |
//! | look at what you read | [`Value`], [`Table`], [`Array`] |
//! | edit | [`Document::set`], [`Document::insert`], [`Document::remove`], [`Document::edit_array`] |
//! | edit a file on disk | [`edit_file_in_place`] |
//! | build TOML in code | [`Item`] |
#![cfg_attr(
    feature = "serde",
    doc = "| read into your own types, and back | [`from_str`], [`from_document`], [`to_string`] |"
)]
#![cfg_attr(
    not(feature = "serde"),
    doc = "| read into your own types, and back | `from_str`, `from_document`, `to_string` (feature `serde`) |"
)]
//! | handle errors | [`Error`], [`ErrorKind`] |
//!
//! A path is a string in TOML's key syntax (`package.version`,
//! `bin[0].name`, `target.*.dependencies`), keys as they are
//! (`["package", "version"]`), or a [`Path`].
//!
//! # Features
//!
//! | Feature | Default | Adds |
//! |---|---|---|
//! | `serde` | off | `from_str`, `from_slice`, `from_document`, `from_value`, `to_string` and `to_item`; `Serialize` and `Deserialize` for documents, values, items and date-times |
//!
//! No other dependencies, no `unsafe`. Passes all of toml-test, TOML's
//! official suite, for both versions. Guides by task, compliance details and
//! comparisons with other crates start from the
//! [README](https://github.com/forgo/forgo-rust/tree/HEAD/crates/forgo_lib_toml#readme).

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's and guides' examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
#[doc = include_str!("../docs/10-reading.md")]
#[doc = include_str!("../docs/20-editing.md")]
#[doc = include_str!("../docs/30-writing.md")]
#[doc = include_str!("../docs/40-serde.md")]
#[doc = include_str!("../docs/50-errors.md")]
#[doc = include_str!("../docs/60-limits.md")]
#[doc = include_str!("../docs/70-comparison.md")]
#[doc = include_str!("../docs/80-migrating.md")]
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
mod stack;
mod typed;

pub use datetime::{Date, Datetime, Offset, Time};
pub use doc::{Array, ArrayIter, Document, ParseOptions, Table, TableIter, TomlVersion, Value};
pub use edit::edit_file_in_place;
pub use error::{Error, ErrorKind, Result};
pub use item::Item;
pub use path::{IntoPath, Path, PathError, Seg};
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
    send_sync::<TableIter<'static>>();
    send_sync::<ArrayIter<'static>>();
    send_sync::<Item>();
    send_sync::<Error>();
    send_sync::<Path<'static>>();
    send_sync::<Select<'static>>();
    send_sync::<ParseOptions>();
};

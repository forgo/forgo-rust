//! JSON, JSONC and JSON Lines for Rust: read documents by path or as Rust types, edit
//! them in place keeping their layout and comments, build JSON in code,
//! with errors that say where.
//!
//! ```
//! use forgo_lib_json::Document;
//!
//! let mut doc = Document::parse_jsonc(r#"{
//!   "name": "demo",
//!   "version": "0.1.0", // bumped by CI
//! }"#)?;
//! let name: &str = doc.get_as("name")?;
//! assert_eq!(name, "demo");
//! doc.set("version", "0.2.0")?;
//! assert_eq!(doc.to_string(), r#"{
//!   "name": "demo",
//!   "version": "0.2.0", // bumped by CI
//! }"#);
//! # Ok::<(), forgo_lib_json::Error>(())
//! ```
//!
//! # Where to start
//!
//! | To | Use |
//! |---|---|
//! | parse JSON text, bytes or a file | [`Document::parse`], [`Document::from_slice`], [`Document::read`] |
//! | parse JSONC (comments, trailing commas) | [`Document::parse_jsonc`], [`ParseOptions::jsonc`] |
//! | parse JSON Lines (JSONL, NDJSON), on many threads or line by line | [`Lines::parse`], [`ParseOptions::with_threads`], [`Lines::reader`] |
//! | read a value by path, as a Rust type | [`Document::get`], [`Document::get_as`] |
//! | find every match of a path | [`Document::select`] |
//! | look at what you read | [`Value`], [`Object`], [`Array`], [`Number`] |
//! | edit, keeping the layout and comments | [`Document::set`], [`Document::insert`], [`Document::remove`], [`Document::edit_array`] |
//! | edit a file on disk | [`edit_file_in_place`] |
//! | build JSON in code | [`Item`] |
#![cfg_attr(
    feature = "serde",
    doc = "| read into your own types, and back | [`from_str`], [`from_document`], [`to_string`] |"
)]
#![cfg_attr(
    not(feature = "serde"),
    doc = "| read into your own types, and back | `from_str`, `from_document`, `to_string` (feature `serde`) |"
)]
//! | write | `doc.to_string()` (the text, with edits); `value.to_string()` (compact); `{:#}` (pretty) |
//! | handle errors | [`Error`], [`ErrorKind`] |
//!
//! A path is a string (`scripts.build`, `items[0].name`, `items[*].id`),
//! keys as they are (`["compilerOptions", "strict"]`), or a [`Path`].
//!
//! # Features
//!
//! | Feature | Default | Adds |
//! |---|---|---|
//! | `serde` | off | `from_str` (straight from the text), `from_str_with`, `from_slice`, `from_document`, `from_value`, `to_string`, `to_string_pretty` and `to_item`; `Serialize` for documents, values and items, `Deserialize` for items and numbers |
//!
//! Numbers are kept as written, and read as the type you ask for:
//! integers past `i64`, and floats past `f64`'s precision, are not lost.
//! Strings borrow from the document.
//!
//! No dependencies, no `unsafe`. Passes all of JSONTestSuite. Examples,
//! compliance details and comparisons with other crates are in the
//! [README](https://github.com/forgo/forgo-rust/tree/HEAD/crates/forgo_lib_json#readme).

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's and guides' examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
#[doc = include_str!("../docs/10-reading.md")]
#[doc = include_str!("../docs/20-editing.md")]
#[doc = include_str!("../docs/30-writing.md")]
#[doc = include_str!("../docs/35-lines.md")]
#[doc = include_str!("../docs/40-serde.md")]
#[doc = include_str!("../docs/50-errors.md")]
#[doc = include_str!("../docs/60-limits.md")]
#[doc = include_str!("../docs/70-comparison.md")]
#[doc = include_str!("../docs/80-migrating.md")]
pub struct ReadmeDoctests;

mod doc;
mod edit;
mod error;
mod item;
mod lines;
mod num;
mod parse;
mod path;
mod pow10;
mod pow5;
mod read;
#[cfg(feature = "serde")]
mod serde_impl;
mod shortest;
use forgo_lib_bits::swar;
mod typed;
mod write;

pub use doc::{Array, ArrayIter, Document, Number, Object, ObjectIter, Value};
pub use edit::{edit_file_in_place, edit_file_in_place_with};
pub use error::{Error, ErrorKind, Result};
pub use item::{Item, NumberBuf};
pub use lines::{LineReader, Lines, LinesIter};
pub use parse::ParseOptions;
pub use path::{IntoPath, Path, PathError, Seg};
pub use read::Select;
#[cfg(feature = "serde")]
pub use serde_impl::{
    from_document, from_slice, from_str, from_str_with, from_value, to_item, to_string,
    to_string_pretty,
};
pub use typed::FromValue;

// Every type can be sent to and shared between threads: a document is
// read from many threads at once without locks.
const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Document>();
    send_sync::<Value<'static>>();
    send_sync::<Number<'static>>();
    send_sync::<Object<'static>>();
    send_sync::<Array<'static>>();
    send_sync::<ObjectIter<'static>>();
    send_sync::<ArrayIter<'static>>();
    send_sync::<Error>();
    send_sync::<Path<'static>>();
    send_sync::<Select<'static>>();
    send_sync::<ParseOptions>();
    send_sync::<Item>();
    send_sync::<Lines>();
    send_sync::<LinesIter<'static>>();
    send_sync::<NumberBuf>();
};

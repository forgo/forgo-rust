//! JSON for Rust: parse documents, then read them by path or as Rust
//! types, with errors that say where.
//!
//! ```
//! use forgo_lib_json::Document;
//!
//! let doc = Document::parse(r#"{
//!   "name": "demo",
//!   "version": "0.1.0",
//!   "scripts": {"build": "tsc", "test": "vitest"}
//! }"#)?;
//! let name: &str = doc.get_as("name")?;
//! assert_eq!(name, "demo");
//! assert_eq!(doc.get("scripts.test").and_then(|v| v.as_str()), Some("vitest"));
//! # Ok::<(), forgo_lib_json::Error>(())
//! ```
//!
//! # Where to start
//!
//! | To | Use |
//! |---|---|
//! | parse text, bytes or a file | [`Document::parse`], [`Document::from_slice`], [`Document::read`] |
//! | read a value by path, as a Rust type | [`Document::get`], [`Document::get_as`] |
//! | find every match of a path | [`Document::select`] |
//! | look at what you read | [`Value`], [`Object`], [`Array`], [`Number`] |
//! | write it back out | `to_string()` ([`Display`](std::fmt::Display)) |
//! | handle errors | [`Error`], [`ErrorKind`] |
//!
//! A path is a string (`scripts.build`, `items[0].name`, `items[*].id`),
//! keys as they are (`["compilerOptions", "strict"]`), or a [`Path`].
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

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod doc;
mod error;
mod parse;
mod path;
mod read;
mod swar;
mod typed;
mod write;

pub use doc::{Array, ArrayIter, Document, Number, Object, ObjectIter, Value};
pub use error::{Error, ErrorKind, Result};
pub use parse::ParseOptions;
pub use path::{IntoPath, Path, Seg};
pub use read::Select;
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
};

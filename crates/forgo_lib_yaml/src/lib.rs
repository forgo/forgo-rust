//! YAML 1.2.2 for Rust, that keeps your files as they are.
//!
//! - [`Document`]: parse one YAML document, read it by path
//!   ([`Document::get`], [`Document::get_as`]), edit it
//!   ([`Document::set`], [`Document::remove`]...) and write it back. The
//!   text you didn't change stays byte for byte: comments, blank lines,
//!   quoting and indentation.
//! - [`Value`]: a value read from a document, as YAML means it: aliases
//!   resolved, `<<` merge keys applied ([`Map`], [`Seq`]).
//! - [`Stream`]: every document of a multi-document file (`---`).
//! - [`Elem`] and [`Node`]: the tree, to build YAML in code.
//! - [`syntax`]: a streaming parser that yields events with their source
//!   spans.
//!
//! ```
//! use forgo_lib_yaml::Document;
//!
//! let mut doc = Document::parse("version: 1.4.2   # bump on release\nname: app\n")?;
//! assert_eq!(doc.get_as::<&str>("name")?, "app");
//! doc.set("version", "1.5.0")?;
//! assert_eq!(doc.to_string(), "version: 1.5.0   # bump on release\nname: app\n");
//! # Ok::<(), forgo_lib_yaml::Error>(())
//! ```
//!
//! With the `serde` feature: `from_str` and `to_string` (and
//! `from_str_all`, `from_slice`, `from_document`, `from_value`,
//! `to_elem`) read YAML into Rust types and write them back.
//!
//! No required dependencies (serde is optional), no `unsafe`. Passes all
//! 402 cases of the official yaml-test-suite. Compliance details,
//! benchmarks and comparisons with other crates are in the
//! [README](https://github.com/forgo/forgo-rust/tree/HEAD/crates/forgo_lib_yaml#readme).

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod ast;
mod compose;
mod edit;
mod emitter;
mod emitter_helpers;
mod error;
mod path;
mod preserve;
mod read;
mod schema;
#[cfg(feature = "serde")]
mod serde_impl;
mod stream;
mod stream_parallel;
pub mod syntax;
mod typed;
mod view;

pub use ast::{Document, Elem, MapKey, Mapping, Meta, Node, Scalar, Style};
pub use edit::{edit_file_in_place, edit_stream_in_place};
pub use error::{Error, ErrorKind, Result};
pub use path::{IntoPath, Path, Seg};
pub use read::Select;
#[cfg(feature = "serde")]
pub use serde_impl::{
    from_document, from_slice, from_str, from_str_all, from_value, to_elem, to_string,
};
pub use stream::Stream;
pub use syntax::{BlockHeader, Chomping};
pub use typed::FromValue;
pub use view::{Map, MapIter, Seq, Value};

// Every type can be sent to and shared between threads: a document is
// read from many threads at once without locks.
const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Document>();
    send_sync::<Stream>();
    send_sync::<Elem>();
    send_sync::<Value<'static>>();
    send_sync::<Map<'static>>();
    send_sync::<Seq<'static>>();
    send_sync::<Error>();
    send_sync::<Path<'static>>();
    send_sync::<Select<'static>>();
    send_sync::<ParseOptions>();
    send_sync::<syntax::Events<'static>>();
};

/// How documents are parsed: the nesting limit, and how many threads a
/// [`Stream`] may use.
///
/// ```
/// use forgo_lib_yaml::{Document, ParseOptions};
///
/// let options = ParseOptions::default().with_max_depth(1);
/// assert!(Document::parse_with("a: [1]\n", &options).is_err());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParseOptions {
    /// Deepest allowed nesting of collections. Deeper input is an error
    /// instead of risking a stack overflow in code that walks the tree
    /// recursively (dropping, cloning, comparing and emitting it). The
    /// event parser itself has no limit.
    pub max_depth: usize,
    /// How many threads [`Stream::parse_with`] may use: 1 (the default)
    /// parses on the calling thread, 0 uses every core.
    pub threads: usize,
    /// Streams shorter than this are parsed on one thread.
    pub(crate) parallel_from: usize,
}

impl Default for ParseOptions {
    fn default() -> Self {
        ParseOptions {
            max_depth: 512,
            threads: 1,
            parallel_from: stream_parallel::PARALLEL_FROM,
        }
    }
}

impl ParseOptions {
    /// These options with `max_depth` set.
    pub fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = max_depth;
        self
    }

    /// These options with `threads` set: [`Stream::parse_with`] parses a
    /// large stream's documents on up to that many threads (0: every core).
    /// The result is the same as on one thread, errors included.
    ///
    /// ```
    /// use forgo_lib_yaml::{ParseOptions, Stream};
    ///
    /// let text = "kind: Deployment\n---\n".repeat(50_000);
    /// let stream = Stream::parse_with(&text, &ParseOptions::default().with_threads(0))?;
    /// assert_eq!(stream.len(), 50_001);
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn with_threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    /// These options parsing streams of any length on several threads, for
    /// tests.
    #[doc(hidden)]
    pub fn parallel_from(mut self, bytes: usize) -> Self {
        self.parallel_from = bytes;
        self
    }
}

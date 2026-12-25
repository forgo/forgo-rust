//! YAML 1.2.2 for Rust that keeps your files as they are: read documents
//! by path, edit them in place keeping every comment, build YAML in code,
//! and, with the `serde` feature, read it into your own types.
//!
//! ```
//! use forgo_lib_yaml::Document;
//!
//! let mut doc = Document::parse("version: 1.4.2   # bump on release\nname: app\n")?;
//! let name: &str = doc.get_as("name")?;
//! assert_eq!(name, "app");
//! doc.set("version", "1.5.0")?;
//! assert_eq!(doc.to_string(), "version: 1.5.0   # bump on release\nname: app\n");
//! # Ok::<(), forgo_lib_yaml::Error>(())
//! ```
//!
//! # Where to start
//!
//! | To | Use |
//! |---|---|
//! | parse one document, or a file | [`Document::parse`], [`Document::read`] |
//! | parse several (`---`) | [`Stream`] |
//! | read a value by path, as a Rust type | [`Document::get`], [`Document::get_as`] |
//! | find every match of a path | [`Document::select`] |
//! | look at what you read (aliases resolved, merge keys applied) | [`Value`], [`Map`], [`Seq`] |
//! | edit | [`Document::set`], [`Document::insert`], [`Document::remove`], [`Document::edit_array`], [`Document::get_mut`] |
//! | edit a file on disk | [`edit_file_in_place`], [`edit_stream_in_place`] |
//! | build YAML in code, with comments and styles | [`Elem`], [`Node`], [`Mapping`] |
#![cfg_attr(
    feature = "serde",
    doc = "| read into your own types, and back | [`from_str`], [`from_str_all`], [`from_document`], [`to_string`] |"
)]
#![cfg_attr(
    not(feature = "serde"),
    doc = "| read into your own types, and back | `from_str`, `from_str_all`, `from_document`, `to_string` (feature `serde`) |"
)]
//! | parse without building a tree | [`syntax::events`] |
//! | handle errors | [`Error`], [`ErrorKind`] |
//!
//! A path is a string (`spec.replicas`, `steps[0].uses`,
//! `jobs.*.runs-on`), keys as they are (`["metadata", "labels"]`), or a
//! [`Path`].
//!
//! # Features
//!
//! | Feature | Default | Adds |
//! |---|---|---|
//! | `serde` | off | `from_str`, `from_str_all`, `from_slice`, `from_document`, `from_value`, `to_string` and `to_elem`; `Serialize` for documents, streams, values and the tree, and `Deserialize` for the tree |
//!
//! No other dependencies, no `unsafe`. Passes all 402 cases of the
//! official yaml-test-suite. Guides by task, compliance details and
//! comparisons with other crates start from the
//! [README](https://github.com/forgo/forgo-rust/tree/HEAD/crates/forgo_lib_yaml#readme).

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's and guides' examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
#[doc = include_str!("../docs/10-reading.md")]
#[doc = include_str!("../docs/20-editing.md")]
#[doc = include_str!("../docs/30-writing.md")]
#[doc = include_str!("../docs/35-streams.md")]
#[doc = include_str!("../docs/40-serde.md")]
#[doc = include_str!("../docs/50-errors.md")]
#[doc = include_str!("../docs/60-limits.md")]
#[doc = include_str!("../docs/70-comparison.md")]
#[doc = include_str!("../docs/80-migrating.md")]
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
use forgo_lib_bits::swar;
pub mod syntax;
mod text;
mod typed;
mod view;

pub use ast::{Document, Elem, MapKey, Mapping, Meta, Node, Scalar, Style};
pub use edit::{edit_file_in_place, edit_stream_in_place};
pub use error::{Error, ErrorKind, Result};
pub use path::{IntoPath, Path, PathError, Seg};
pub use read::Select;
#[cfg(feature = "serde")]
pub use serde_impl::{
    from_document, from_slice, from_str, from_str_all, from_value, to_elem, to_string,
};
pub use stream::Stream;
pub use syntax::{BlockHeader, Chomping};
pub use text::Text;
pub use typed::FromValue;
pub use view::{Map, MapIter, Seq, SeqIter, Value};

// Every type can be sent to and shared between threads: a document is
// read from many threads at once without locks.
const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Document>();
    send_sync::<Stream>();
    send_sync::<Elem>();
    send_sync::<Text>();
    send_sync::<Value<'static>>();
    send_sync::<Map<'static>>();
    send_sync::<Seq<'static>>();
    send_sync::<MapIter<'static>>();
    send_sync::<SeqIter<'static>>();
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

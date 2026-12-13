//! Markdown ([CommonMark](https://spec.commonmark.org/0.31.2/)), parsed
//! into a tree of blocks with where each is written, and written as HTML.
//!
//! ```
//! use forgo_lib_markdown::Document;
//!
//! let doc = Document::parse("> A quote\n\n```rust\nfn main() {}\n```\n");
//! assert_eq!(
//!     doc.to_html(),
//!     "<blockquote>\n<p>A quote</p>\n</blockquote>\n\
//!      <pre><code class=\"language-rust\">fn main() {}\n</code></pre>\n"
//! );
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod block;
mod doc;
mod entities;
mod escape;
mod html;
mod inline;
mod options;
mod refs;
mod scan;
mod unicode;

pub use doc::{
    Align, Block, BlockKind, Children, Definition, Document, Inline, InlineKind, Inlines, Link,
    LinkKind, List,
};
pub use options::ParseOptions;

impl Document {
    /// Parse Markdown. Every text is Markdown, so this doesn't fail.
    ///
    /// ```
    /// use forgo_lib_markdown::{BlockKind, Document};
    ///
    /// let doc = Document::parse("Setext\n======\n");
    /// let heading = doc.root().children().next().unwrap();
    /// assert_eq!(heading.kind(), BlockKind::Heading { level: 1, setext: true });
    /// assert_eq!(heading.span(), 0..13);
    /// assert_eq!(heading.content(), "Setext");
    /// ```
    pub fn parse(text: &str) -> Document {
        block::parse(text, &ParseOptions::default())
    }

    /// Parse Markdown with extensions: GitHub's tables, strikethrough,
    /// task lists, autolinks, footnotes and tag filter
    /// ([`ParseOptions::gfm`]), each on its own.
    pub fn parse_with(text: &str, options: &ParseOptions) -> Document {
        block::parse(text, options)
    }

    /// The document as HTML, as the CommonMark spec writes it.
    pub fn to_html(&self) -> String {
        html::render(self)
    }
}

/// Every type is `Send` and `Sync`, so documents can be shared between
/// threads.
const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Document>();
    shared::<Block<'static>>();
};

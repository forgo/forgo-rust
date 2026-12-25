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

/// The README's and guides' examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
#[doc = include_str!("../docs/10-reading.md")]
#[doc = include_str!("../docs/20-html.md")]
#[doc = include_str!("../docs/30-gfm.md")]
#[doc = include_str!("../docs/40-front-matter.md")]
#[doc = include_str!("../docs/60-limits.md")]
#[doc = include_str!("../docs/70-comparison.md")]
#[doc = include_str!("../docs/80-migrating.md")]
pub struct ReadmeDoctests;

mod block;
mod doc;
mod entities;
mod escape;
mod front_matter;
mod html;
mod inline;
mod options;
mod refs;
mod room;
mod scan;
mod slug;
use forgo_lib_bits::swar;
mod unicode;

pub use doc::{
    Align, Block, BlockKind, Children, Definition, Document, Inline, InlineKind, Inlines, Link,
    LinkKind, List,
};
pub use front_matter::{FrontMatter, FrontMatterFormat};
pub use html::{CodeBlock, Highlighter};
pub use options::{HtmlOptions, ParseOptions, RawHtml, Urls};
pub use slug::Slugger;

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

    /// The document as HTML, as the CommonMark spec writes it. Raw HTML
    /// and every link are written as they are: for Markdown from people
    /// you don't trust, use [`to_html_with`](Document::to_html_with) and
    /// [`HtmlOptions::safe`].
    pub fn to_html(&self) -> String {
        html::render(self, &HtmlOptions::default())
    }

    /// The document as HTML, written as `options` say: raw HTML kept,
    /// escaped or left out, unsafe links dropped, ids for headings, and
    /// code blocks highlighted.
    ///
    /// ```
    /// use forgo_lib_markdown::{Document, HtmlOptions};
    ///
    /// let doc = Document::parse("## Getting started\n");
    /// let options = HtmlOptions::default().with_heading_ids(true);
    /// assert_eq!(doc.to_html_with(&options), "<h2 id=\"getting-started\">Getting started</h2>\n");
    /// ```
    pub fn to_html_with(&self, options: &HtmlOptions<'_>) -> String {
        html::render(self, options)
    }
}

/// `text` with HTML's special characters (`&`, `<`, `>` and `"`) escaped,
/// and NUL replaced, onto `out`: for a [`Highlighter`] writing text.
///
/// ```
/// let mut out = String::new();
/// forgo_lib_markdown::escape_html("if a < b && c > \"d\"", &mut out);
/// assert_eq!(out, "if a &lt; b &amp;&amp; c &gt; &quot;d&quot;");
/// ```
pub fn escape_html(text: &str, out: &mut String) {
    escape::html(text, out);
}

/// Every type is `Send` and `Sync`, so documents can be shared between
/// threads.
const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Document>();
    shared::<Block<'static>>();
};

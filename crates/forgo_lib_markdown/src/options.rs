//! What to read (CommonMark, GitHub's extensions to it, front matter),
//! and how to write HTML.

use crate::Inline;
use crate::html::Highlighter;

/// Which extensions to CommonMark to read. The default is CommonMark
/// alone; [`ParseOptions::gfm`] turns on GitHub Flavored Markdown's.
///
/// ```
/// use forgo_lib_markdown::{Document, ParseOptions};
///
/// let text = "| a | b |\n| - | - |\n| 1 | ~~2~~ |\n";
/// let doc = Document::parse_with(text, &ParseOptions::gfm());
/// assert!(doc.to_html().starts_with("<table>"));
/// assert!(doc.to_html().contains("<del>2</del>"));
/// // Without them, it's a paragraph.
/// assert!(Document::parse(text).to_html().starts_with("<p>| a | b |"));
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParseOptions {
    /// Tables: a header row, a delimiter row (`| --- | :-: |`), and rows,
    /// cells separated by `|`.
    pub tables: bool,
    /// `~~struck~~` (or `~struck~`).
    pub strikethrough: bool,
    /// `- [ ]` and `- [x]` items, as checkboxes.
    pub task_lists: bool,
    /// `www.`, `http://`, `https://` and `ftp://` addresses, and email
    /// addresses, as links without `<>`.
    pub autolinks: bool,
    /// `[^label]` references to `[^label]: ...` definitions, written as
    /// numbered notes at the end.
    pub footnotes: bool,
    /// In HTML, `<` escaped before the tags GitHub doesn't allow in raw
    /// HTML: `title`, `textarea`, `style`, `xmp`, `iframe`, `noembed`,
    /// `noframes`, `script` and `plaintext`.
    pub tag_filter: bool,
    /// Front matter: YAML between `---` lines or TOML between `+++`
    /// lines, at the very start ([`Document::front_matter`]). Not part of
    /// GFM, so [`ParseOptions::gfm`] leaves it off.
    ///
    /// [`Document::front_matter`]: crate::Document::front_matter
    pub front_matter: bool,
}

impl ParseOptions {
    /// CommonMark alone (the default).
    pub fn commonmark() -> ParseOptions {
        ParseOptions::default()
    }

    /// GitHub Flavored Markdown: every extension on, as github.com reads
    /// Markdown.
    pub fn gfm() -> ParseOptions {
        ParseOptions {
            tables: true,
            strikethrough: true,
            task_lists: true,
            autolinks: true,
            footnotes: true,
            tag_filter: true,
            front_matter: false,
        }
    }

    /// These options, with tables on or off.
    pub fn with_tables(mut self, on: bool) -> ParseOptions {
        self.tables = on;
        self
    }

    /// These options, with strikethrough on or off.
    pub fn with_strikethrough(mut self, on: bool) -> ParseOptions {
        self.strikethrough = on;
        self
    }

    /// These options, with task lists on or off.
    pub fn with_task_lists(mut self, on: bool) -> ParseOptions {
        self.task_lists = on;
        self
    }

    /// These options, with extended autolinks on or off.
    pub fn with_autolinks(mut self, on: bool) -> ParseOptions {
        self.autolinks = on;
        self
    }

    /// These options, with footnotes on or off.
    pub fn with_footnotes(mut self, on: bool) -> ParseOptions {
        self.footnotes = on;
        self
    }

    /// These options, with the tag filter on or off.
    pub fn with_tag_filter(mut self, on: bool) -> ParseOptions {
        self.tag_filter = on;
        self
    }

    /// These options, with front matter on or off.
    pub fn with_front_matter(mut self, on: bool) -> ParseOptions {
        self.front_matter = on;
        self
    }
}

/// How to write a document as HTML
/// ([`Document::to_html_with`](crate::Document::to_html_with)). The
/// default writes what the CommonMark spec does: raw HTML as it is, and
/// every link destination.
///
/// Markdown from people you don't trust needs
/// [`HtmlOptions::safe`]: raw HTML left out, and links that would run
/// script dropped.
///
/// ```
/// use forgo_lib_markdown::{Document, HtmlOptions};
///
/// let doc = Document::parse("# Hi <script>alert(1)</script>\n\n[x](javascript:alert(1))\n");
/// assert_eq!(
///     doc.to_html_with(&HtmlOptions::safe().with_heading_ids(true)),
///     "<h1 id=\"hi-alert1\">Hi <!-- raw HTML omitted -->alert(1)<!-- raw HTML omitted --></h1>\n\
///      <p><a href=\"\">x</a></p>\n"
/// );
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Default)]
pub struct HtmlOptions<'a> {
    /// What to do with raw HTML (blocks and inline tags).
    pub raw_html: RawHtml,
    /// Drop link and image destinations that browsers would run or that
    /// reach outside the web: `javascript:`, `vbscript:`, `file:` and
    /// `data:` (but for PNG, GIF, JPEG and WebP images), written as `""`.
    pub safe_urls: bool,
    /// Give headings `id`s for links to them, as GitHub makes them (and
    /// github-slugger): the heading's text lowercased, with spaces as
    /// `-`, and only letters, marks, digits, `-` and `_` kept; `-1`, `-2`
    /// and so on after ids already taken. See [`Slugger`](crate::Slugger).
    pub heading_ids: bool,
    /// Written before each heading id (`user-content-`, say).
    pub heading_id_prefix: &'a str,
    /// Line endings in paragraphs written as line breaks (`<br />`), as
    /// GitHub writes comments.
    pub hard_breaks: bool,
    /// Writes code blocks (to highlight them, say); see [`Highlighter`].
    pub highlighter: Option<&'a dyn Highlighter>,
    /// Gives links and images other destinations; see [`Urls`].
    pub urls: Option<&'a dyn Urls>,
}

/// Gives links and images other destinations: a site's pages for the
/// files a repository's Markdown links to, say. Set with
/// [`HtmlOptions::with_urls`]; a closure
/// `Fn(Inline<'_>, &str) -> Option<String>` is one.
///
/// ```
/// use forgo_lib_markdown::{Document, HtmlOptions, Inline};
///
/// let pages = |_: Inline<'_>, url: &str| {
///     url.strip_suffix(".md").map(|page| format!("/docs/{page}.html"))
/// };
/// let doc = Document::parse("[Guide](guide.md), [site](https://example.com)\n");
/// assert_eq!(
///     doc.to_html_with(&HtmlOptions::default().with_urls(&pages)),
///     "<p><a href=\"/docs/guide.html\">Guide</a>, <a href=\"https://example.com\">site</a></p>\n"
/// );
/// ```
pub trait Urls {
    /// The destination to write for `link` (a link or an image, by its
    /// [`kind`](Inline::kind)) in place of `url`, or `None` to write `url`.
    /// It is escaped, and dropped if unsafe
    /// ([`HtmlOptions::safe_urls`]), as `url` would be.
    fn url(&self, link: Inline<'_>, url: &str) -> Option<String>;
}

impl<F: Fn(Inline<'_>, &str) -> Option<String>> Urls for F {
    fn url(&self, link: Inline<'_>, url: &str) -> Option<String> {
        self(link, url)
    }
}

impl<'a> HtmlOptions<'a> {
    /// For Markdown from people you don't trust: raw HTML left out
    /// ([`RawHtml::Omit`]) and [`safe_urls`](HtmlOptions::safe_urls).
    pub fn safe() -> HtmlOptions<'a> {
        HtmlOptions {
            raw_html: RawHtml::Omit,
            safe_urls: true,
            ..HtmlOptions::default()
        }
    }

    /// These options, with raw HTML written as `raw_html` says.
    pub fn with_raw_html(mut self, raw_html: RawHtml) -> HtmlOptions<'a> {
        self.raw_html = raw_html;
        self
    }

    /// These options, with unsafe link destinations dropped or not.
    pub fn with_safe_urls(mut self, on: bool) -> HtmlOptions<'a> {
        self.safe_urls = on;
        self
    }

    /// These options, with heading ids on or off.
    pub fn with_heading_ids(mut self, on: bool) -> HtmlOptions<'a> {
        self.heading_ids = on;
        self
    }

    /// These options, with heading ids on, each after `prefix`.
    pub fn with_heading_id_prefix(mut self, prefix: &'a str) -> HtmlOptions<'a> {
        self.heading_ids = true;
        self.heading_id_prefix = prefix;
        self
    }

    /// These options, with line endings as line breaks or not.
    pub fn with_hard_breaks(mut self, on: bool) -> HtmlOptions<'a> {
        self.hard_breaks = on;
        self
    }

    /// These options, with code blocks written by `highlighter`.
    pub fn with_highlighter(mut self, highlighter: &'a dyn Highlighter) -> HtmlOptions<'a> {
        self.highlighter = Some(highlighter);
        self
    }

    /// These options, with link and image destinations given by `urls`.
    pub fn with_urls(mut self, urls: &'a dyn Urls) -> HtmlOptions<'a> {
        self.urls = Some(urls);
        self
    }
}

impl std::fmt::Debug for HtmlOptions<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HtmlOptions")
            .field("raw_html", &self.raw_html)
            .field("safe_urls", &self.safe_urls)
            .field("heading_ids", &self.heading_ids)
            .field("heading_id_prefix", &self.heading_id_prefix)
            .field("hard_breaks", &self.hard_breaks)
            .field("highlighter", &self.highlighter.map(|_| ..))
            .field("urls", &self.urls.map(|_| ..))
            .finish()
    }
}

/// What to do with raw HTML in Markdown: HTML blocks, and tags, comments
/// and the like among text.
///
/// ```
/// use forgo_lib_markdown::{Document, HtmlOptions, RawHtml};
///
/// let doc = Document::parse("Hello <b>world</b>\n");
/// let html = |raw| doc.to_html_with(&HtmlOptions::default().with_raw_html(raw));
/// assert_eq!(html(RawHtml::Keep), "<p>Hello <b>world</b></p>\n");
/// assert_eq!(html(RawHtml::Escape), "<p>Hello &lt;b&gt;world&lt;/b&gt;</p>\n");
/// assert_eq!(
///     html(RawHtml::Omit),
///     "<p>Hello <!-- raw HTML omitted -->world<!-- raw HTML omitted --></p>\n"
/// );
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RawHtml {
    /// Written as it is (the default, as CommonMark says). GFM's tag
    /// filter ([`ParseOptions::tag_filter`]) still applies.
    #[default]
    Keep,
    /// Written as text: shown as it reads in the Markdown.
    Escape,
    /// Left out: `<!-- raw HTML omitted -->` in its place.
    Omit,
}

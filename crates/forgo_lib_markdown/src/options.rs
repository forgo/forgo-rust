//! What to read: CommonMark, and GitHub's extensions to it.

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
}

//! Front matter: YAML between `---` lines, or TOML between `+++` lines,
//! at the very start of a document, as Jekyll, Hugo and most static site
//! generators read it.

use std::ops::Range;

use crate::doc::{Block, Document, Kind};

/// The front matter of a [`Document`] parsed with
/// [`ParseOptions::front_matter`](crate::ParseOptions::front_matter):
/// metadata above the Markdown, between `---` lines (YAML; it may also
/// end with `...`) or `+++` lines (TOML). It isn't Markdown, and isn't
/// written as HTML.
///
/// ```
/// use forgo_lib_markdown::{Document, FrontMatterFormat, ParseOptions};
///
/// let text = "---\ntitle: Hello\ntags: [a, b]\n---\n# Hello\n";
/// let doc = Document::parse_with(text, &ParseOptions::default().with_front_matter(true));
/// let front = doc.front_matter().unwrap();
/// assert_eq!(front.format(), FrontMatterFormat::Yaml);
/// assert_eq!(front.text(), "title: Hello\ntags: [a, b]\n");
/// assert_eq!(&text[front.text_span()], front.text());
/// assert_eq!(doc.to_html(), "<h1>Hello</h1>\n");
/// ```
#[derive(Clone, Copy)]
pub struct FrontMatter<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) id: u32,
    pub(crate) format: FrontMatterFormat,
    pub(crate) text: (u32, u32),
}

impl<'a> FrontMatter<'a> {
    /// YAML (`---`) or TOML (`+++`).
    pub fn format(&self) -> FrontMatterFormat {
        self.format
    }

    /// What is between the fences: whole lines, each with its line
    /// ending.
    pub fn text(&self) -> &'a str {
        &self.doc.src[self.text_span()]
    }

    /// Where [`text`](FrontMatter::text) is in the document's text (a
    /// byte range): to write changed front matter back, replace it.
    pub fn text_span(&self) -> Range<usize> {
        self.text.0 as usize..self.text.1 as usize
    }

    /// The block it is in the document's tree (the first), whose span
    /// takes in the fences.
    pub fn block(&self) -> Block<'a> {
        Block {
            doc: self.doc,
            id: self.id,
        }
    }

    /// The line its text starts on (from 1): the line after the opening
    /// fence.
    #[cfg(any(feature = "yaml", feature = "toml"))]
    fn text_line(&self) -> usize {
        self.block().line() + 1
    }

    /// The text, parsed as YAML (whichever its fences). Errors give their
    /// line and column in the Markdown document.
    ///
    /// ```
    /// use forgo_lib_markdown::{Document, ParseOptions};
    ///
    /// let options = ParseOptions::default().with_front_matter(true);
    /// let doc = Document::parse_with("---\ntitle: Hello\n---\nText\n", &options);
    /// let yaml = doc.front_matter().unwrap().yaml()?;
    /// assert_eq!(yaml.get_as::<String>("title")?, "Hello");
    ///
    /// let doc = Document::parse_with("---\ntitle: \"Hello\n---\n", &options);
    /// let err = doc.front_matter().unwrap().yaml().unwrap_err();
    /// assert_eq!((err.line(), err.column()), (Some(2), Some(8)));
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    #[cfg(feature = "yaml")]
    #[cfg_attr(docsrs, doc(cfg(feature = "yaml")))]
    pub fn yaml(&self) -> Result<forgo_lib_yaml::Document, forgo_lib_yaml::Error> {
        forgo_lib_yaml::Document::parse(self.text())
            .map_err(|e| e.embedded_at(self.text_line(), 1, self.text.0 as usize))
    }

    /// The text, parsed as TOML (whichever its fences). Errors give their
    /// line and column in the Markdown document.
    ///
    /// ```
    /// use forgo_lib_markdown::{Document, ParseOptions};
    ///
    /// let options = ParseOptions::default().with_front_matter(true);
    /// let doc = Document::parse_with("+++\ntitle = \"Hello\"\n+++\nText\n", &options);
    /// let toml = doc.front_matter().unwrap().toml()?;
    /// assert_eq!(toml.get_as::<String>("title")?, "Hello");
    ///
    /// let doc = Document::parse_with("+++\ntitle = \"Hello\n+++\n", &options);
    /// let err = doc.front_matter().unwrap().toml().unwrap_err();
    /// assert_eq!((err.line(), err.column()), (Some(2), Some(9)));
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    #[cfg(feature = "toml")]
    #[cfg_attr(docsrs, doc(cfg(feature = "toml")))]
    pub fn toml(&self) -> Result<forgo_lib_toml::Document, forgo_lib_toml::Error> {
        forgo_lib_toml::Document::parse(self.text())
            .map_err(|e| e.embedded_at(self.text_line(), 1, self.text.0 as usize))
    }
}

impl std::fmt::Debug for FrontMatter<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FrontMatter")
            .field("format", &self.format)
            .field("text", &self.text())
            .finish()
    }
}

/// What a [`FrontMatter`] is written in.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrontMatterFormat {
    /// YAML, between `---` lines (or `---` and `...`).
    Yaml,
    /// TOML, between `+++` lines.
    Toml,
}

impl Document {
    /// Its front matter, when it was parsed with
    /// [`ParseOptions::front_matter`](crate::ParseOptions::front_matter)
    /// and starts with some; see [`FrontMatter`].
    pub fn front_matter(&self) -> Option<FrontMatter<'_>> {
        let id = self.block(0).first;
        match self.blocks.get(id as usize)?.kind {
            Kind::FrontMatter { format, text } => Some(FrontMatter {
                doc: self,
                id,
                format,
                text,
            }),
            _ => None,
        }
    }
}

/// Front matter found at the start of a document.
pub(crate) struct Found {
    pub(crate) format: FrontMatterFormat,
    /// Its text: from the line after the opening fence to the closing
    /// fence's line.
    pub(crate) text: (usize, usize),
    /// Where the closing fence's line ends, and where the line after it
    /// starts.
    pub(crate) end: usize,
    pub(crate) next: usize,
    /// How many lines it takes, the fences included.
    pub(crate) lines: u32,
}

/// Front matter at `start` (the start of the document, after a byte order
/// mark): an opening fence line (`---` or `+++`, then only spaces or
/// tabs), and a closing one (the same, or `...` after `---`). Without a
/// closing fence, there is none.
pub(crate) fn scan(src: &str, start: usize) -> Option<Found> {
    let b = src.as_bytes();
    let (end, mut i) = line_at(b, start);
    let fence = match b.get(start) {
        Some(&c @ (b'-' | b'+')) if is_fence(&b[start..end], c) => c,
        _ => return None,
    };
    let format = if fence == b'-' {
        FrontMatterFormat::Yaml
    } else {
        FrontMatterFormat::Toml
    };
    let text_start = i;
    let mut lines = 1;
    while i < b.len() {
        let (end, next) = line_at(b, i);
        lines += 1;
        let line = &b[i..end];
        if is_fence(line, fence) || (fence == b'-' && is_fence(line, b'.')) {
            return Some(Found {
                format,
                text: (text_start, i),
                end,
                next,
                lines,
            });
        }
        i = next;
    }
    None
}

/// The line at `i`: where it ends, and where the next one starts.
fn line_at(b: &[u8], i: usize) -> (usize, usize) {
    let end = b[i..]
        .iter()
        .position(|&c| c == b'\n' || c == b'\r')
        .map_or(b.len(), |n| i + n);
    let next = match b.get(end) {
        Some(b'\r') if b.get(end + 1) == Some(&b'\n') => end + 2,
        Some(_) => end + 1,
        None => end,
    };
    (end, next)
}

/// Whether `line` is three `c`s, then only spaces and tabs.
fn is_fence(line: &[u8], c: u8) -> bool {
    line.len() >= 3 && line[..3] == [c; 3] && line[3..].iter().all(|&x| x == b' ' || x == b'\t')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(src: &str) -> Option<(FrontMatterFormat, &str, usize, u32)> {
        scan(src, 0).map(|f| (f.format, &src[f.text.0..f.text.1], f.next, f.lines))
    }

    #[test]
    fn fences() {
        use FrontMatterFormat::{Toml, Yaml};
        assert_eq!(found("---\na: 1\n---\nx"), Some((Yaml, "a: 1\n", 13, 3)));
        assert_eq!(found("---\na: 1\n...\n"), Some((Yaml, "a: 1\n", 13, 3)));
        assert_eq!(found("+++\na = 1\n+++"), Some((Toml, "a = 1\n", 13, 3)));
        assert_eq!(
            found("--- \t\r\na: 1\r\n---  \r\nx"),
            Some((Yaml, "a: 1\r\n", 20, 3))
        );
        assert_eq!(found("---\n---\n"), Some((Yaml, "", 8, 2)));
        assert_eq!(found("---\n\n\n---"), Some((Yaml, "\n\n", 9, 4)));
        // No closing fence, or not a fence.
        assert_eq!(found("---\na: 1\n"), None);
        assert_eq!(found("---"), None);
        assert_eq!(found("+++\na = 1\n...\n"), None);
        assert_eq!(found("----\na: 1\n----\n"), None);
        assert_eq!(found(" ---\na: 1\n---\n"), None);
        assert_eq!(found("---x\na: 1\n---\n"), None);
        assert_eq!(
            found("---\na: 1\n ---\n---\n"),
            Some((Yaml, "a: 1\n ---\n", 18, 4))
        );
        assert_eq!(found("***\na: 1\n***\n"), None);
    }
}

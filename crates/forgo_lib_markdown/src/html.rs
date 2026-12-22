//! Writing a document as HTML, as the CommonMark spec's examples (and, with
//! GFM's extensions, cmark-gfm) write it. The tree is walked without
//! recursion.

use std::borrow::Cow;

use crate::doc::{Block, Document, FootnoteData, IKind, Inline, Kind, NONE, Text};
use crate::escape;
use crate::{HtmlOptions, RawHtml, Slugger};

/// Writes code blocks as HTML its own way: highlighted, or as something
/// else altogether (a diagram's `<div>`, say). Set with
/// [`HtmlOptions::with_highlighter`]; a closure
/// `Fn(&CodeBlock, &mut String) -> bool` is one.
///
/// ```
/// use forgo_lib_markdown::{escape_html, CodeBlock, Document, HtmlOptions};
///
/// let diagrams = |code: &CodeBlock, out: &mut String| {
///     if code.language() != "mermaid" {
///         return false;
///     }
///     out.push_str("<pre class=\"mermaid\">");
///     escape_html(code.text(), out);
///     out.push_str("</pre>\n");
///     true
/// };
/// let doc = Document::parse("```mermaid\nA --> B\n```\n\n```rust\nfn main() {}\n```\n");
/// assert_eq!(
///     doc.to_html_with(&HtmlOptions::default().with_highlighter(&diagrams)),
///     "<pre class=\"mermaid\">A --&gt; B\n</pre>\n\
///      <pre><code class=\"language-rust\">fn main() {}\n</code></pre>\n"
/// );
/// ```
pub trait Highlighter {
    /// Write code block `code` as HTML, the whole of it (`<pre>` and
    /// all), and return true; or return false for it to be written as
    /// usual: `<pre><code class="language-…">`, its text escaped. (What
    /// it writes before returning false is taken back.)
    fn highlight(&self, code: &CodeBlock<'_>, out: &mut String) -> bool;
}

impl<F: Fn(&CodeBlock<'_>, &mut String) -> bool> Highlighter for F {
    fn highlight(&self, code: &CodeBlock<'_>, out: &mut String) -> bool {
        self(code, out)
    }
}

/// A code block for a [`Highlighter`] to write.
#[derive(Debug)]
pub struct CodeBlock<'a> {
    block: Block<'a>,
    info: &'a str,
    text: Cow<'a, str>,
}

impl<'a> CodeBlock<'a> {
    /// The language: the first word of the info string (empty when there
    /// is none).
    pub fn language(&self) -> &'a str {
        language(self.info)
    }

    /// The info string after the opening fence, escapes decoded (empty
    /// for an indented code block).
    pub fn info(&self) -> &'a str {
        self.info
    }

    /// The code: its lines, each ending in `\n`.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The code block in the document (where it is, what it's in).
    pub fn block(&self) -> Block<'a> {
        self.block
    }
}

/// The first word of an info string.
fn language(info: &str) -> &str {
    info.split([' ', '\t', '\n', '\r']).next().unwrap_or("")
}

/// `doc` as HTML.
pub(crate) fn render(doc: &Document, options: &HtmlOptions<'_>) -> String {
    let mut r = Renderer {
        doc,
        options,
        // The text, and the tags around blocks and inlines (escapes beyond
        // that grow it).
        out: String::with_capacity(
            doc.src.len() + doc.src.len() / 32 + 10 * doc.blocks.len() + 3 * doc.inlines.len(),
        ),
        in_footnotes: false,
        backref_written: false,
        slugger: Slugger::new(),
        scratch: String::new(),
    };
    r.walk(0);
    // Footnotes at the end, in the order they are first referred to.
    let mut notes: Vec<(u32, u32)> = doc
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(id, b)| match b.kind {
            Kind::FootnoteDefinition(f) if f.number > 0 => Some((f.number, id as u32)),
            _ => None,
        })
        .collect();
    if !notes.is_empty() {
        notes.sort_unstable();
        r.out
            .push_str("<section class=\"footnotes\" data-footnotes>\n<ol>\n");
        r.in_footnotes = true;
        for (_, id) in notes {
            r.walk(id);
        }
        r.out.push_str("</ol>\n</section>\n");
    }
    r.out
}

struct Renderer<'d> {
    doc: &'d Document,
    options: &'d HtmlOptions<'d>,
    out: String,
    /// Writing the footnotes section (definitions are written there).
    in_footnotes: bool,
    /// The current footnote definition's back links are written.
    backref_written: bool,
    /// Heading ids given.
    slugger: Slugger,
    /// A heading's text, for its id.
    scratch: String,
}

impl Renderer<'_> {
    /// Write block `top` and what it holds.
    fn walk(&mut self, top: u32) {
        let doc = self.doc;
        let mut id = top;
        loop {
            let entered = self.enter(id, id == top);
            let first = doc.block(id).first;
            if entered && first != NONE && !leaf(doc.block(id).kind) {
                id = first;
                continue;
            }
            let mut left = entered;
            loop {
                if left {
                    self.leave(id);
                }
                left = true;
                if id == top {
                    return;
                }
                let next = doc.block(id).next;
                if next != NONE {
                    id = next;
                    break;
                }
                id = doc.block(id).parent;
            }
        }
    }

    /// A line break, unless at the start of a line.
    fn cr(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    /// Start block `id`; false to leave it out (a footnote definition,
    /// written at the end).
    fn enter(&mut self, id: u32, top: bool) -> bool {
        let doc = self.doc;
        let block = doc.block(id);
        match block.kind {
            Kind::Document => {}
            Kind::FrontMatter { .. } => return false,
            Kind::FootnoteDefinition(f) => {
                if !(top && self.in_footnotes) {
                    return false;
                }
                self.backref_written = false;
                self.out.push_str("<li id=\"fn-");
                escape::href(doc.side_text(f.label), &mut self.out);
                self.out.push_str("\">\n");
            }
            Kind::BlockQuote => {
                self.cr();
                self.out.push_str("<blockquote>\n");
            }
            Kind::List(data) => {
                self.cr();
                if !data.ordered {
                    self.out.push_str("<ul>\n");
                } else if data.start == 1 {
                    self.out.push_str("<ol>\n");
                } else {
                    self.out.push_str("<ol start=\"");
                    self.out.push_str(&data.start.to_string());
                    self.out.push_str("\">\n");
                }
            }
            Kind::Item(data) => {
                self.cr();
                self.out.push_str("<li>");
                match data.task {
                    1 => self
                        .out
                        .push_str("<input type=\"checkbox\" disabled=\"\" /> "),
                    2 => self
                        .out
                        .push_str("<input type=\"checkbox\" checked=\"\" disabled=\"\" /> "),
                    _ => {}
                }
            }
            Kind::Paragraph => {
                let parent = doc.block(block.parent);
                let tight = matches!(parent.kind, Kind::Item(data) if data.tight);
                if !tight {
                    self.cr();
                    self.out.push_str("<p>");
                }
                self.inline(id);
                if !tight {
                    // The last paragraph of a footnote holds its back links.
                    if let Kind::FootnoteDefinition(f) = parent.kind
                        && block.next == NONE
                    {
                        self.out.push(' ');
                        self.backrefs(f);
                    }
                    self.out.push_str("</p>\n");
                }
            }
            Kind::Heading { level, .. } => {
                self.cr();
                self.out.push_str("<h");
                self.out.push(char::from(b'0' + level));
                if self.options.heading_ids {
                    self.heading_id(id);
                }
                self.out.push('>');
                self.inline(id);
                self.out.push_str("</h");
                self.out.push(char::from(b'0' + level));
                self.out.push_str(">\n");
            }
            Kind::ThematicBreak => {
                self.cr();
                self.out.push_str("<hr />\n");
            }
            Kind::CodeBlock(code) => {
                self.cr();
                let info = doc.side_text(code.info);
                if let Some(highlighter) = self.options.highlighter {
                    let code = CodeBlock {
                        block: Block { doc, id },
                        info,
                        text: Block { doc, id }.content(),
                    };
                    let len = self.out.len();
                    if highlighter.highlight(&code, &mut self.out) {
                        self.cr();
                        return true;
                    }
                    self.out.truncate(len);
                }
                self.out.push_str("<pre><code");
                let language = language(info);
                if !language.is_empty() {
                    self.out.push_str(" class=\"language-");
                    escape::html(language, &mut self.out);
                    self.out.push('"');
                }
                self.out.push('>');
                let lines = doc.lines_of(id);
                if let Some(text) = doc.contiguous(lines, true) {
                    escape::html(text, &mut self.out);
                } else {
                    for &line in lines {
                        let (spaces, text) = doc.line_text(line);
                        self.out.extend(std::iter::repeat_n(' ', spaces));
                        escape::html(text, &mut self.out);
                        self.out.push('\n');
                    }
                }
                self.out.push_str("</code></pre>\n");
            }
            Kind::HtmlBlock(_) => {
                self.cr();
                if self.options.raw_html == RawHtml::Omit {
                    self.out.push_str("<!-- raw HTML omitted -->\n");
                    return true;
                }
                for &line in doc.lines_of(id) {
                    let (spaces, text) = doc.line_text(line);
                    self.out.extend(std::iter::repeat_n(' ', spaces));
                    self.raw(text);
                    self.out.push('\n');
                }
            }
            Kind::Table { .. } => {
                self.cr();
                self.out.push_str("<table>\n");
            }
            Kind::TableRow { header } => {
                if header {
                    self.out.push_str("<thead>\n");
                } else if matches!(doc.block(block.prev).kind, Kind::TableRow { header: true }) {
                    self.out.push_str("<tbody>\n");
                }
                self.out.push_str("<tr>\n");
            }
            Kind::TableCell { column } => {
                let row = doc.block(block.parent);
                let header = matches!(row.kind, Kind::TableRow { header: true });
                self.out.push_str(if header { "<th" } else { "<td" });
                let table = doc.block(row.parent);
                if let Kind::Table { aligns } = table.kind {
                    let align = match doc.aligns[(aligns.0 + column) as usize] {
                        1 => " align=\"left\"",
                        2 => " align=\"center\"",
                        3 => " align=\"right\"",
                        _ => "",
                    };
                    self.out.push_str(align);
                }
                self.out.push('>');
                self.inline(id);
                self.out
                    .push_str(if header { "</th>\n" } else { "</td>\n" });
            }
        }
        true
    }

    fn leave(&mut self, id: u32) {
        let block = self.doc.block(id);
        match block.kind {
            Kind::BlockQuote => {
                self.cr();
                self.out.push_str("</blockquote>\n");
            }
            Kind::List(data) => self
                .out
                .push_str(if data.ordered { "</ol>\n" } else { "</ul>\n" }),
            Kind::Item(_) => self.out.push_str("</li>\n"),
            Kind::TableRow { header } => {
                self.out.push_str("</tr>\n");
                if header {
                    self.out.push_str("</thead>\n");
                }
            }
            Kind::Table { .. } => {
                let rows = self.doc.block(block.last);
                if matches!(rows.kind, Kind::TableRow { header: false }) {
                    self.out.push_str("</tbody>\n");
                }
                self.out.push_str("</table>\n");
            }
            Kind::FootnoteDefinition(f) => {
                if !self.backref_written {
                    self.backrefs(f);
                    self.out.push('\n');
                }
                self.out.push_str("</li>\n");
            }
            _ => {}
        }
    }

    /// ` id="..."` for heading `id`, when its text makes one.
    fn heading_id(&mut self, id: u32) {
        self.scratch.clear();
        self.doc.plain_text(id, &mut self.scratch);
        let slug = self.slugger.slug(&self.scratch);
        if !slug.is_empty() {
            self.out.push_str(" id=\"");
            escape::html(self.options.heading_id_prefix, &mut self.out);
            escape::html(&slug, &mut self.out);
            self.out.push('"');
        }
    }

    /// The destination of link or image `id`, `url` or what the options
    /// give in its place, unless it's unsafe and unsafe ones are dropped.
    fn url(&mut self, id: u32, url: &str) {
        let doc = self.doc;
        let given = self
            .options
            .urls
            .and_then(|u| u.url(Inline { doc, id }, url));
        let url = given.as_deref().unwrap_or(url);
        if !(self.options.safe_urls && escape::is_unsafe_url(url)) {
            escape::href(url, &mut self.out);
        }
    }

    /// A footnote's links back to each of its references.
    fn backrefs(&mut self, f: FootnoteData) {
        if self.backref_written {
            return;
        }
        self.backref_written = true;
        let label = self.doc.side_text(f.label);
        let n = f.number.to_string();
        self.out.push_str("<a href=\"#fnref-");
        escape::href(label, &mut self.out);
        self.out.push_str(
            "\" class=\"footnote-backref\" data-footnote-backref data-footnote-backref-idx=\"",
        );
        self.out.push_str(&n);
        self.out.push_str("\" aria-label=\"Back to reference ");
        self.out.push_str(&n);
        self.out.push_str("\">↩</a>");
        for i in 2..=f.refs {
            let i = i.to_string();
            self.out.push_str(" <a href=\"#fnref-");
            escape::href(label, &mut self.out);
            self.out.push('-');
            self.out.push_str(&i);
            self.out.push_str(
                "\" class=\"footnote-backref\" data-footnote-backref data-footnote-backref-idx=\"",
            );
            self.out.push_str(&n);
            self.out.push('-');
            self.out.push_str(&i);
            self.out.push_str("\" aria-label=\"Back to reference ");
            self.out.push_str(&n);
            self.out.push('-');
            self.out.push_str(&i);
            self.out.push_str("\">↩<sup class=\"footnote-ref\">");
            self.out.push_str(&i);
            self.out.push_str("</sup></a>");
        }
    }

    /// A leaf's inlines, walked without recursion.
    fn inline(&mut self, block: u32) {
        let doc = self.doc;
        let root = doc.block(block).inline_root;
        if root == NONE {
            return;
        }
        let mut id = doc.inline(root).first;
        if id == NONE {
            return;
        }
        // The image whose description is being written, as its alt text:
        // inside it, only text.
        let mut plain = NONE;
        loop {
            self.enter_inline(id, &mut plain);
            let first = doc.inline(id).first;
            if first != NONE {
                id = first;
                continue;
            }
            loop {
                self.leave_inline(id, &mut plain);
                let next = doc.inline(id).next;
                if next != NONE {
                    id = next;
                    break;
                }
                id = doc.inline(id).parent;
                if id == root {
                    return;
                }
            }
        }
    }

    fn enter_inline(&mut self, id: u32, plain: &mut u32) {
        let doc = self.doc;
        let kind = doc.inline(id).kind;
        if *plain != NONE {
            match kind {
                IKind::Text(t) | IKind::Code(t) | IKind::Html(t) => {
                    escape::html(doc.text_of(t), &mut self.out)
                }
                IKind::SoftBreak | IKind::HardBreak => self.out.push(' '),
                _ => {}
            }
            return;
        }
        match kind {
            IKind::Root => {}
            IKind::Text(t) => escape::html(doc.text_of(t), &mut self.out),
            IKind::SoftBreak if !self.options.hard_breaks => self.out.push('\n'),
            IKind::SoftBreak | IKind::HardBreak => self.out.push_str("<br />\n"),
            IKind::Code(t) => {
                self.out.push_str("<code>");
                escape::html(doc.text_of(t), &mut self.out);
                self.out.push_str("</code>");
            }
            IKind::Html(t) => {
                if self.options.raw_html == RawHtml::Omit {
                    self.out.push_str("<!-- raw HTML omitted -->");
                } else {
                    self.raw(doc.text_of(t));
                }
            }
            IKind::Emphasis => self.out.push_str("<em>"),
            IKind::Strong => self.out.push_str("<strong>"),
            IKind::Strikethrough => self.out.push_str("<del>"),
            IKind::Link(l) => {
                let link = doc.links[l as usize];
                self.out.push_str("<a href=\"");
                self.url(id, doc.text_of(link.destination));
                self.out.push('"');
                title(doc, link.title, &mut self.out);
                self.out.push('>');
            }
            IKind::Image(l) => {
                let link = doc.links[l as usize];
                self.out.push_str("<img src=\"");
                self.url(id, doc.text_of(link.destination));
                self.out.push_str("\" alt=\"");
                *plain = id;
            }
            IKind::FootnoteRef { definition, index } => {
                let out = &mut self.out;
                if let Kind::FootnoteDefinition(f) = doc.block(definition).kind {
                    let label = doc.side_text(f.label);
                    out.push_str("<sup class=\"footnote-ref\"><a href=\"#fn-");
                    escape::href(label, out);
                    out.push_str("\" id=\"fnref-");
                    escape::href(label, out);
                    if index > 1 {
                        out.push('-');
                        out.push_str(&index.to_string());
                    }
                    out.push_str("\" data-footnote-ref>");
                    out.push_str(&f.number.to_string());
                    out.push_str("</a></sup>");
                }
            }
        }
    }

    fn leave_inline(&mut self, id: u32, plain: &mut u32) {
        if *plain != NONE && *plain != id {
            return;
        }
        let doc = self.doc;
        match doc.inline(id).kind {
            IKind::Emphasis => self.out.push_str("</em>"),
            IKind::Strong => self.out.push_str("</strong>"),
            IKind::Strikethrough => self.out.push_str("</del>"),
            IKind::Link(_) => self.out.push_str("</a>"),
            IKind::Image(l) => {
                self.out.push('"');
                title(doc, doc.links[l as usize].title, &mut self.out);
                self.out.push_str(" />");
                *plain = NONE;
            }
            _ => {}
        }
    }

    /// Raw HTML as it is (NUL replaced); with the tag filter, `<` escaped
    /// before the tags GitHub doesn't allow. Or all of it escaped, as
    /// text.
    fn raw(&mut self, s: &str) {
        if self.options.raw_html == RawHtml::Escape {
            escape::html(s, &mut self.out);
            return;
        }
        let s: std::borrow::Cow<'_, str> = if s.contains('\0') {
            s.replace('\0', "\u{fffd}").into()
        } else {
            s.into()
        };
        if !self.doc.options.tag_filter {
            self.out.push_str(&s);
            return;
        }
        let b = s.as_bytes();
        let mut from = 0;
        for (i, &c) in b.iter().enumerate() {
            if c == b'<' && filtered_tag(&b[i..]) {
                self.out.push_str(&s[from..i]);
                self.out.push_str("&lt;");
                from = i + 1;
            }
        }
        self.out.push_str(&s[from..]);
    }
}

/// Blocks whose content is inlines or text, not blocks.
fn leaf(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Paragraph
            | Kind::Heading { .. }
            | Kind::CodeBlock(_)
            | Kind::HtmlBlock(_)
            | Kind::ThematicBreak
            | Kind::TableCell { .. }
            | Kind::FrontMatter { .. }
    )
}

/// Whether `tag` (from a `<`) opens or closes one of the tags GFM's tag
/// filter escapes: the name, then whitespace, `>` or `/>`.
fn filtered_tag(tag: &[u8]) -> bool {
    const TAGS: [&str; 9] = [
        "title",
        "textarea",
        "style",
        "xmp",
        "iframe",
        "noembed",
        "noframes",
        "script",
        "plaintext",
    ];
    let name = if tag.get(1) == Some(&b'/') { 2 } else { 1 };
    TAGS.iter().any(|t| {
        let end = name + t.len();
        tag.len() > end
            && tag[name..end].eq_ignore_ascii_case(t.as_bytes())
            && (matches!(tag[end], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c | b'>')
                || (tag[end] == b'/' && tag.get(end + 1) == Some(&b'>')))
    })
}

/// ` title="..."`, when there is a title.
fn title(doc: &Document, t: Text, out: &mut String) {
    let title = doc.text_of(t);
    if !title.is_empty() {
        out.push_str(" title=\"");
        escape::html(title, out);
        out.push('"');
    }
}

//! Writing a document as HTML, as the CommonMark spec's examples (and, with
//! GFM's extensions, cmark-gfm) write it. The tree is walked without
//! recursion.

use crate::doc::{Document, FootnoteData, IKind, Kind, NONE, Text};
use crate::escape;

/// `doc` as HTML.
pub(crate) fn render(doc: &Document) -> String {
    let mut r = Renderer {
        doc,
        out: String::with_capacity(doc.src.len() + doc.src.len() / 4),
        in_footnotes: false,
        backref_written: false,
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
    out: String,
    /// Writing the footnotes section (definitions are written there).
    in_footnotes: bool,
    /// The current footnote definition's back links are written.
    backref_written: bool,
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
                self.out.push_str("<pre><code");
                let info = doc.side_text(code.info);
                let language = info.split([' ', '\t', '\n', '\r']).next().unwrap_or("");
                if !language.is_empty() {
                    self.out.push_str(" class=\"language-");
                    escape::html(language, &mut self.out);
                    self.out.push('"');
                }
                self.out.push('>');
                for &line in doc.lines_of(id) {
                    let (spaces, text) = doc.line_text(line);
                    self.out.extend(std::iter::repeat_n(' ', spaces));
                    escape::html(text, &mut self.out);
                    self.out.push('\n');
                }
                self.out.push_str("</code></pre>\n");
            }
            Kind::HtmlBlock(_) => {
                self.cr();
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
        let out = &mut self.out;
        match kind {
            IKind::Root => {}
            IKind::Text(t) => escape::html(doc.text_of(t), out),
            IKind::SoftBreak => out.push('\n'),
            IKind::HardBreak => out.push_str("<br />\n"),
            IKind::Code(t) => {
                out.push_str("<code>");
                escape::html(doc.text_of(t), out);
                out.push_str("</code>");
            }
            IKind::Html(t) => self.raw(doc.text_of(t)),
            IKind::Emphasis => out.push_str("<em>"),
            IKind::Strong => out.push_str("<strong>"),
            IKind::Strikethrough => out.push_str("<del>"),
            IKind::Link(l) => {
                let link = doc.links[l as usize];
                out.push_str("<a href=\"");
                escape::href(doc.text_of(link.destination), out);
                out.push('"');
                title(doc, link.title, out);
                out.push('>');
            }
            IKind::Image(l) => {
                let link = doc.links[l as usize];
                out.push_str("<img src=\"");
                escape::href(doc.text_of(link.destination), out);
                out.push_str("\" alt=\"");
                *plain = id;
            }
            IKind::FootnoteRef { definition, index } => {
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
    /// before the tags GitHub doesn't allow.
    fn raw(&mut self, s: &str) {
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

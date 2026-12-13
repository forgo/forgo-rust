//! Writing a document as HTML, as the CommonMark spec's examples write it.
//! The tree is walked without recursion.

use crate::doc::{Document, IKind, Kind, NONE, Text};
use crate::escape;

/// `doc` as HTML.
pub(crate) fn render(doc: &Document) -> String {
    let mut out = String::with_capacity(doc.src.len() + doc.src.len() / 4);
    let mut id = doc.block(0).first;
    if id == NONE {
        return out;
    }
    loop {
        enter(doc, id, &mut out);
        let first = doc.block(id).first;
        if first != NONE {
            id = first;
            continue;
        }
        // Leave it, and every block it ends.
        loop {
            leave(doc, id, &mut out);
            let next = doc.block(id).next;
            if next != NONE {
                id = next;
                break;
            }
            id = doc.block(id).parent;
            if id == 0 {
                return out;
            }
        }
    }
}

/// A line break, unless at the start of a line.
fn cr(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

/// Whether paragraph `id` is in an item of a tight list (written without
/// `<p>`).
fn tight(doc: &Document, id: u32) -> bool {
    let parent = doc.block(id).parent;
    matches!(doc.block(parent).kind, Kind::Item(data) if data.tight)
}

fn enter(doc: &Document, id: u32, out: &mut String) {
    match doc.block(id).kind {
        Kind::Document => {}
        Kind::BlockQuote => {
            cr(out);
            out.push_str("<blockquote>\n");
        }
        Kind::List(data) => {
            cr(out);
            if !data.ordered {
                out.push_str("<ul>\n");
            } else if data.start == 1 {
                out.push_str("<ol>\n");
            } else {
                out.push_str("<ol start=\"");
                out.push_str(&data.start.to_string());
                out.push_str("\">\n");
            }
        }
        Kind::Item(_) => {
            cr(out);
            out.push_str("<li>");
        }
        Kind::Paragraph => {
            if !tight(doc, id) {
                cr(out);
                out.push_str("<p>");
            }
            inline(doc, id, out);
            if !tight(doc, id) {
                out.push_str("</p>\n");
            }
        }
        Kind::Heading { level, .. } => {
            cr(out);
            out.push_str("<h");
            out.push(char::from(b'0' + level));
            out.push('>');
            inline(doc, id, out);
            out.push_str("</h");
            out.push(char::from(b'0' + level));
            out.push_str(">\n");
        }
        Kind::ThematicBreak => {
            cr(out);
            out.push_str("<hr />\n");
        }
        Kind::CodeBlock(code) => {
            cr(out);
            out.push_str("<pre><code");
            let info = doc.side_text(code.info);
            let language = info.split([' ', '\t', '\n', '\r']).next().unwrap_or("");
            if !language.is_empty() {
                out.push_str(" class=\"language-");
                escape::html(language, out);
                out.push('"');
            }
            out.push('>');
            for &line in doc.lines_of(id) {
                let (spaces, text) = doc.line_text(line);
                out.extend(std::iter::repeat_n(' ', spaces));
                escape::html(text, out);
                out.push('\n');
            }
            out.push_str("</code></pre>\n");
        }
        Kind::HtmlBlock(_) => {
            cr(out);
            for &line in doc.lines_of(id) {
                let (spaces, text) = doc.line_text(line);
                out.extend(std::iter::repeat_n(' ', spaces));
                raw(text, out);
                out.push('\n');
            }
        }
    }
}

fn leave(doc: &Document, id: u32, out: &mut String) {
    match doc.block(id).kind {
        Kind::BlockQuote => {
            cr(out);
            out.push_str("</blockquote>\n");
        }
        Kind::List(data) => out.push_str(if data.ordered { "</ol>\n" } else { "</ul>\n" }),
        Kind::Item(_) => out.push_str("</li>\n"),
        _ => {}
    }
}

/// A paragraph's or heading's inlines, walked without recursion.
fn inline(doc: &Document, block: u32, out: &mut String) {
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
        enter_inline(doc, id, &mut plain, out);
        let first = doc.inline(id).first;
        if first != NONE {
            id = first;
            continue;
        }
        loop {
            leave_inline(doc, id, &mut plain, out);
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

fn enter_inline(doc: &Document, id: u32, plain: &mut u32, out: &mut String) {
    let kind = doc.inline(id).kind;
    if *plain != NONE {
        match kind {
            IKind::Text(t) | IKind::Code(t) | IKind::Html(t) => escape::html(doc.text_of(t), out),
            IKind::SoftBreak | IKind::HardBreak => out.push(' '),
            _ => {}
        }
        return;
    }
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
        IKind::Html(t) => raw(doc.text_of(t), out),
        IKind::Emphasis => out.push_str("<em>"),
        IKind::Strong => out.push_str("<strong>"),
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
    }
}

fn leave_inline(doc: &Document, id: u32, plain: &mut u32, out: &mut String) {
    if *plain != NONE && *plain != id {
        return;
    }
    match doc.inline(id).kind {
        IKind::Emphasis => out.push_str("</em>"),
        IKind::Strong => out.push_str("</strong>"),
        IKind::Link(_) => out.push_str("</a>"),
        IKind::Image(l) => {
            out.push('"');
            title(doc, doc.links[l as usize].title, out);
            out.push_str(" />");
            *plain = NONE;
        }
        _ => {}
    }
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

/// `s` as it is (NUL replaced).
fn raw(s: &str, out: &mut String) {
    if s.contains('\0') {
        out.push_str(&s.replace('\0', "\u{fffd}"));
    } else {
        out.push_str(s);
    }
}

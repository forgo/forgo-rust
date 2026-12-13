//! Writing a document as HTML, as the CommonMark spec's examples write it.
//! The tree is walked without recursion.

use crate::doc::{Document, Kind, NONE};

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
                escape(language, out);
                out.push('"');
            }
            out.push('>');
            for &line in doc.lines_of(id) {
                let (spaces, text) = doc.line_text(line);
                out.extend(std::iter::repeat_n(' ', spaces));
                escape(text, out);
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

/// A paragraph's or heading's text. (Its inline content: until inlines are
/// parsed, the text as it reads, escaped.)
fn inline(doc: &Document, id: u32, out: &mut String) {
    let lines = doc.lines_of(id);
    let mut text = String::new();
    for (i, &line) in lines.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(doc.line_text(line).1);
    }
    escape(text.trim_matches([' ', '\t', '\n']), out);
}

/// `s` with HTML's special characters escaped (and NUL replaced).
pub(crate) fn escape(s: &str, out: &mut String) {
    let mut from = 0;
    for (i, c) in s.bytes().enumerate() {
        let escaped = match c {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            0 => "\u{fffd}",
            _ => continue,
        };
        out.push_str(&s[from..i]);
        out.push_str(escaped);
        from = i + 1;
    }
    out.push_str(&s[from..]);
}

/// `s` as it is (NUL replaced).
fn raw(s: &str, out: &mut String) {
    if s.contains('\0') {
        out.push_str(&s.replace('\0', "\u{fffd}"));
    } else {
        out.push_str(s);
    }
}

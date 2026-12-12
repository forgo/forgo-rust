//! Writing values as JSON text: compact, pretty, or in a document's own
//! style (for edits).

use crate::doc::{ArrayIter, ObjectIter, Value};
use crate::item::Item;

/// How to lay out arrays and objects.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout<'s> {
    /// Each item and member on its own line (else all on one line).
    pub(crate) multiline: bool,
    /// One level of indentation.
    pub(crate) indent: &'s str,
    /// The indentation of the line the value starts on.
    pub(crate) base: &'s str,
    /// A line break.
    pub(crate) newline: &'s str,
    /// A space after each colon.
    pub(crate) colon_space: bool,
    /// A space after each comma, on one line.
    pub(crate) comma_space: bool,
}

impl Layout<'static> {
    /// No whitespace: `{"a":[1,2]}`.
    pub(crate) const COMPACT: Layout<'static> = Layout {
        multiline: false,
        indent: "",
        base: "",
        newline: "\n",
        colon_space: false,
        comma_space: false,
    };

    /// One item or member per line, indented by two spaces.
    pub(crate) const PRETTY: Layout<'static> = Layout {
        multiline: true,
        indent: "  ",
        base: "",
        newline: "\n",
        colon_space: true,
        comma_space: true,
    };
}

/// A value to write: in a document, or built in code.
#[derive(Clone, Copy)]
pub(crate) enum Tree<'a> {
    Value(Value<'a>),
    Item(&'a Item),
}

/// The items or members of an array or object being written.
enum Kids<'a> {
    Array(ArrayIter<'a>),
    Object(ObjectIter<'a>),
    Items(std::slice::Iter<'a, Item>),
    Members(std::slice::Iter<'a, (String, Item)>),
}

impl<'a> Kids<'a> {
    fn next(&mut self) -> Option<(Option<&'a str>, Tree<'a>)> {
        match self {
            Kids::Array(it) => it.next().map(|v| (None, Tree::Value(v))),
            Kids::Object(it) => it.next().map(|(k, v)| (Some(k), Tree::Value(v))),
            Kids::Items(it) => it.next().map(|v| (None, Tree::Item(v))),
            Kids::Members(it) => it.next().map(|(k, v)| (Some(k.as_str()), Tree::Item(v))),
        }
    }
}

/// `tree` as JSON, laid out as `layout` says, onto `out`. Iterative:
/// deep values don't use stack.
pub(crate) fn write(tree: Tree<'_>, out: &mut String, layout: &Layout<'_>) {
    // The open arrays and objects: their remaining items, their closing
    // bracket, and whether one has been written.
    let mut open: Vec<(Kids<'_>, char, bool)> = Vec::new();
    let mut next = Some(tree);
    loop {
        if let Some(tree) = next.take()
            && let Some((kids, close)) = open_or_write(tree, out)
        {
            open.push((kids, close, false));
        }
        let depth = open.len();
        let Some((kids, close, any)) = open.last_mut() else {
            return;
        };
        match kids.next() {
            Some((key, child)) => {
                if *any {
                    out.push(',');
                    if !layout.multiline && layout.comma_space {
                        out.push(' ');
                    }
                }
                *any = true;
                if layout.multiline {
                    line(out, layout, depth);
                }
                if let Some(key) = key {
                    string(key, out);
                    out.push(':');
                    if layout.colon_space {
                        out.push(' ');
                    }
                }
                next = Some(child);
            }
            None => {
                let (close, any) = (*close, *any);
                open.pop();
                if layout.multiline && any {
                    line(out, layout, depth - 1);
                }
                out.push(close);
            }
        }
    }
}

/// A line break and the indentation of `depth` levels.
fn line(out: &mut String, layout: &Layout<'_>, depth: usize) {
    out.push_str(layout.newline);
    out.push_str(layout.base);
    for _ in 0..depth {
        out.push_str(layout.indent);
    }
}

/// Write a scalar, or open an array or object: its items or members, and
/// its closing bracket.
fn open_or_write<'a>(tree: Tree<'a>, out: &mut String) -> Option<(Kids<'a>, char)> {
    match tree {
        Tree::Value(v) => match v {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if b { "true" } else { "false" }),
            Value::Number(n) => out.push_str(n.as_str()),
            Value::String(s) => string(s, out),
            Value::Array(a) => {
                out.push('[');
                return Some((Kids::Array(a.iter()), ']'));
            }
            Value::Object(o) => {
                out.push('{');
                return Some((Kids::Object(o.iter()), '}'));
            }
        },
        Tree::Item(i) => match i {
            Item::Null => out.push_str("null"),
            Item::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Item::Number(n) => out.push_str(n.as_str()),
            Item::String(s) => string(s, out),
            Item::Array(a) => {
                out.push('[');
                return Some((Kids::Items(a.iter()), ']'));
            }
            Item::Object(o) => {
                out.push('{');
                return Some((Kids::Members(o.iter()), '}'));
            }
        },
    }
    None
}

/// `s` as a JSON string, quoted and escaped, onto `out`.
pub(crate) fn string(s: &str, out: &mut String) {
    out.push('"');
    let b = s.as_bytes();
    let mut plain = 0;
    for (i, &c) in b.iter().enumerate() {
        let escape = match c {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0x08 => "\\b",
            0x0c => "\\f",
            0..0x20 => "",
            _ => continue,
        };
        out.push_str(&s[plain..i]);
        if escape.is_empty() {
            out.push_str(&format!("\\u{c:04x}"));
        } else {
            out.push_str(escape);
        }
        plain = i + 1;
    }
    out.push_str(&s[plain..]);
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_what_json_requires() {
        let mut out = String::new();
        string("a\"b\\c\n\t\u{1}\u{7f}é", &mut out);
        assert_eq!(out, "\"a\\\"b\\\\c\\n\\t\\u0001\u{7f}é\"");
    }

    #[test]
    fn lays_out_in_a_documents_style() {
        let item = Item::object([
            ("a", Item::array([1, 2])),
            ("b", Item::Object(Vec::new())),
            ("c", Item::object([("d", Item::Null)])),
        ]);
        let mut out = String::new();
        write(Tree::Item(&item), &mut out, &Layout::COMPACT);
        assert_eq!(out, r#"{"a":[1,2],"b":{},"c":{"d":null}}"#);
        let spaced = Layout {
            multiline: false,
            colon_space: true,
            comma_space: true,
            ..Layout::COMPACT
        };
        out.clear();
        write(Tree::Item(&item), &mut out, &spaced);
        assert_eq!(out, r#"{"a": [1, 2], "b": {}, "c": {"d": null}}"#);
        let nested = Layout {
            indent: "\t",
            base: "\t",
            newline: "\r\n",
            ..Layout::PRETTY
        };
        out.clear();
        write(Tree::Item(&item), &mut out, &nested);
        assert_eq!(
            out,
            "{\r\n\t\t\"a\": [\r\n\t\t\t1,\r\n\t\t\t2\r\n\t\t],\r\n\t\t\"b\": {},\r\n\t\t\"c\": {\r\n\t\t\t\"d\": null\r\n\t\t}\r\n\t}"
        );
    }
}

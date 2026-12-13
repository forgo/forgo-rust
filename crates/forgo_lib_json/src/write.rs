//! Writing values as JSON text: compact, pretty, or in a document's own
//! style (for edits).

use crate::doc::{Document, Member, Node, Text, Value};
use crate::item::Item;
use crate::swar;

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
    /// Node `n` of a document.
    Node(&'a Document, u32),
}

/// The items or members of an array or object being written.
enum Kids<'a> {
    Array(&'a Document, std::slice::Iter<'a, u32>),
    Object(&'a Document, std::slice::Iter<'a, Member>),
    Items(std::slice::Iter<'a, Item>),
    Members(std::slice::Iter<'a, (String, Item)>),
}

/// A member's key: in a document, or built in code.
enum Key<'a> {
    Text(&'a Document, Text),
    Str(&'a str),
}

impl<'a> Kids<'a> {
    fn next(&mut self) -> Option<(Option<Key<'a>>, Tree<'a>)> {
        match self {
            Kids::Array(doc, it) => it.next().map(|&n| (None, Tree::Node(doc, n))),
            Kids::Object(doc, it) => it
                .next()
                .map(|m| (Some(Key::Text(doc, m.key)), Tree::Node(doc, m.node))),
            Kids::Items(it) => it.next().map(|v| (None, Tree::Item(v))),
            Kids::Members(it) => it
                .next()
                .map(|(k, v)| (Some(Key::Str(k.as_str())), Tree::Item(v))),
        }
    }
}

/// A document's string `t`, quoted and escaped, onto `out`: as written
/// in the text, when it had no escapes there.
#[inline]
fn document_string(doc: &Document, t: Text, out: &mut String) {
    match doc.as_written(t) {
        Some(quoted) => out.push_str(quoted),
        None => string(doc.text(t), out),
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
                    match key {
                        Key::Text(doc, t) => document_string(doc, t, out),
                        Key::Str(key) => string(key, out),
                    }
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

/// An open array's items, or object's members, still to write; and
/// whether one has been written.
enum Open<'a> {
    Array(std::slice::Iter<'a, u32>, bool),
    Object(std::slice::Iter<'a, Member>, bool),
}

/// A document's array `id` as compact JSON, onto `out`: [`write`] for the
/// common case, with no layout to follow and only the document's nodes
/// to walk.
pub(crate) fn compact_array(doc: &Document, id: u32, out: &mut String) {
    out.push('[');
    compact(doc, Open::Array(doc.items_of(id).iter(), false), out);
}

/// A document's object `id` as compact JSON, onto `out` (see
/// [`compact_array`]).
pub(crate) fn compact_object(doc: &Document, id: u32, out: &mut String) {
    out.push('{');
    compact(doc, Open::Object(doc.members_of(id).iter(), false), out);
}

/// The rest of `first` (opened) as compact JSON, onto `out`.
fn compact(doc: &Document, first: Open<'_>, out: &mut String) {
    let mut open = vec![first];
    loop {
        // The next node to write, closing what is done.
        let node = loop {
            match open.last_mut() {
                None => return,
                Some(Open::Array(items, any)) => match items.next() {
                    Some(&item) => {
                        if *any {
                            out.push(',');
                        }
                        *any = true;
                        break item;
                    }
                    None => {
                        open.pop();
                        out.push(']');
                    }
                },
                Some(Open::Object(members, any)) => match members.next() {
                    Some(m) => {
                        if *any {
                            out.push(',');
                        }
                        *any = true;
                        document_string(doc, m.key, out);
                        out.push(':');
                        break m.node;
                    }
                    None => {
                        open.pop();
                        out.push('}');
                    }
                },
            }
        };
        match doc.nodes[node as usize] {
            Node::Null { .. } => out.push_str("null"),
            Node::Bool { value, .. } => out.push_str(if value { "true" } else { "false" }),
            Node::Number(t) => out.push_str(doc.text(t)),
            Node::String(t) => document_string(doc, t, out),
            Node::Array(id) => {
                out.push('[');
                open.push(Open::Array(doc.items_of(id).iter(), false));
            }
            Node::Object(id) => {
                out.push('{');
                open.push(Open::Object(doc.members_of(id).iter(), false));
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
                return Some((Kids::Array(a.doc, a.doc.items_of(a.id).iter()), ']'));
            }
            Value::Object(o) => {
                out.push('{');
                return Some((Kids::Object(o.doc, o.doc.members_of(o.id).iter()), '}'));
            }
        },
        Tree::Node(doc, n) => match doc.nodes[n as usize] {
            Node::Null { .. } => out.push_str("null"),
            Node::Bool { value, .. } => out.push_str(if value { "true" } else { "false" }),
            Node::Number(t) => out.push_str(doc.text(t)),
            Node::String(t) => document_string(doc, t, out),
            Node::Array(id) => {
                out.push('[');
                return Some((Kids::Array(doc, doc.items_of(id).iter()), ']'));
            }
            Node::Object(id) => {
                out.push('{');
                return Some((Kids::Object(doc, doc.members_of(id).iter()), '}'));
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

/// The bytes a JSON string must escape: quotes, backslashes and control
/// characters.
const ESCAPE: [bool; 256] = {
    let mut t = [false; 256];
    let mut c = 0;
    while c < 0x20 {
        t[c] = true;
        c += 1;
    }
    t[b'"' as usize] = true;
    t[b'\\' as usize] = true;
    t
};

/// The flagged bytes of `x` that a string must escape (the lowest flag is
/// exact).
#[inline(always)]
fn escaped(x: u64) -> u64 {
    swar::eq(x, b'"') | swar::eq(x, b'\\') | swar::less_than(x, 0x20)
}

/// From `i`, the first byte of `b` a JSON string must escape (with
/// `ASCII`, or that isn't ASCII), or the end: eight bytes at a time, the
/// last few as the end of the last eight.
#[inline(always)]
pub(crate) fn plain_until<const ASCII: bool>(b: &[u8], mut i: usize) -> usize {
    let stop = |x: u64| {
        if ASCII {
            escaped(x) | swar::non_ascii(x)
        } else {
            escaped(x)
        }
    };
    while let Some(x) = swar::word(b, i) {
        let m = stop(x);
        if m != 0 {
            return i + swar::first(m);
        }
        i += 8;
    }
    let left = b.len() - i;
    if left == 0 {
        return i;
    }
    if b.len() >= 8 {
        // The last eight bytes, shifted so the `left` unread ones are
        // lowest; the zeros shifted in are masked off.
        let x = swar::word(b, b.len() - 8).expect("eight bytes") >> (8 * (8 - left));
        let m = swar::below(stop(x), left);
        return if m != 0 { i + swar::first(m) } else { b.len() };
    }
    while i < b.len() && !ESCAPE[usize::from(b[i])] && (!ASCII || b[i] < 0x80) {
        i += 1;
    }
    i
}

/// `s` as a JSON string, quoted and escaped, onto `out`. The runs of
/// characters that need no escape are found eight bytes at a time.
pub(crate) fn string(s: &str, out: &mut String) {
    out.reserve(s.len() + 2);
    out.push('"');
    escaped_into(s, out);
    out.push('"');
}

/// `s` escaped as in a JSON string (without the quotes), onto `out`.
pub(crate) fn escaped_into(s: &str, out: &mut String) {
    let b = s.as_bytes();
    let mut at = 0;
    loop {
        // The next quote, backslash or control character.
        let end = plain_until::<false>(b, at);
        out.push_str(&s[at..end]);
        let Some(&c) = b.get(end) else {
            break;
        };
        match c {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x08 => out.push_str("\\b"),
            0x0c => out.push_str("\\f"),
            c => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                out.push_str("\\u00");
                out.push(HEX[usize::from(c >> 4)] as char);
                out.push(HEX[usize::from(c & 0xf)] as char);
            }
        }
        at = end + 1;
    }
}

/// The escape of `c` (a quote, backslash or control character) in a JSON
/// string, onto `out`.
#[cfg(feature = "serde")]
pub(crate) fn escape_byte(c: u8, out: &mut Vec<u8>) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    match c {
        b'"' => out.extend_from_slice(b"\\\""),
        b'\\' => out.extend_from_slice(b"\\\\"),
        b'\n' => out.extend_from_slice(b"\\n"),
        b'\r' => out.extend_from_slice(b"\\r"),
        b'\t' => out.extend_from_slice(b"\\t"),
        0x08 => out.extend_from_slice(b"\\b"),
        0x0c => out.extend_from_slice(b"\\f"),
        c => out.extend_from_slice(&[
            b'\\',
            b'u',
            b'0',
            b'0',
            HEX[usize::from(c >> 4)],
            HEX[usize::from(c & 0xf)],
        ]),
    }
}

/// The two digits of every number below 100.
pub(crate) const PAIRS: &[u8; 200] = b"0001020304050607080910111213141516171819\
2021222324252627282930313233343536373839\
4041424344454647484950515253545556575859\
6061626364656667686970717273747576777879\
8081828384858687888990919293949596979899";

macro_rules! decimal {
    ($name:ident, $t:ty) => {
        /// `n` in decimal, onto `out`, two digits at a time.
        fn $name(mut n: $t, out: &mut String) {
            let mut buf = [0u8; 40];
            let mut at = buf.len();
            while n >= 100 {
                let pair = (n % 100) as usize * 2;
                n /= 100;
                at -= 2;
                buf[at..at + 2].copy_from_slice(&PAIRS[pair..pair + 2]);
            }
            if n >= 10 {
                let pair = n as usize * 2;
                at -= 2;
                buf[at..at + 2].copy_from_slice(&PAIRS[pair..pair + 2]);
            } else {
                at -= 1;
                buf[at] = b'0' + n as u8;
            }
            // ASCII digits: pushed as they are, with no UTF-8 check.
            out.extend(buf[at..].iter().map(|&d| char::from(d)));
        }
    };
}

decimal!(decimal64, u64);
decimal!(decimal128, u128);

/// `n` in decimal, onto `out`: eight digits at a time, each eight
/// pushed whole and the leading zeros cut off (no copy of a length known
/// only when running).
#[cfg(feature = "serde")]
pub(crate) fn decimal_bytes(n: u64, out: &mut Vec<u8>) {
    if n < 10 {
        out.push(b'0' + n as u8);
        return;
    }
    let digits = n.ilog10() as usize + 1;
    let len = out.len();
    if digits <= 8 {
        out.extend_from_slice(&(eight(n) >> (8 * (8 - digits))).to_le_bytes());
    } else if digits <= 16 {
        out.extend_from_slice(&(eight(n / 100_000_000) >> (8 * (16 - digits))).to_le_bytes());
        out.truncate(len + digits - 8);
        out.extend_from_slice(&eight(n % 100_000_000).to_le_bytes());
    } else {
        let rest = n / 100_000_000;
        out.extend_from_slice(&(eight(rest / 100_000_000) >> (8 * (24 - digits))).to_le_bytes());
        out.truncate(len + digits - 16);
        out.extend_from_slice(&eight(rest % 100_000_000).to_le_bytes());
        out.extend_from_slice(&eight(n % 100_000_000).to_le_bytes());
    }
    out.truncate(len + digits);
}

/// `n` (below 10^8) as eight ASCII digits, leading zeros and all, the
/// first in the lowest byte: halves, then quarters, then digits, each
/// split in every lane at once.
#[inline(always)]
pub(crate) fn eight(n: u64) -> u64 {
    // abcdefgh: abcd and efgh in 32-bit lanes.
    let x = (n / 10_000) | ((n % 10_000) << 32);
    // ab and cd in 16-bit lanes (x * 10486 >> 20 is x / 100 below 10^4).
    let hundreds = ((x * 10_486) >> 20) & 0x0000_007f_0000_007f;
    let y = hundreds | ((x - hundreds * 100) << 16);
    // a and b in bytes (y * 103 >> 10 is y / 10 below 100).
    let tens = ((y * 103) >> 10) & 0x000f_000f_000f_000f;
    let z = tens | ((y - tens * 10) << 8);
    z | 0x3030_3030_3030_3030
}

/// `n` in decimal, onto `out`.
#[inline]
pub(crate) fn unsigned(n: u128, out: &mut String) {
    match u64::try_from(n) {
        Ok(n) => decimal64(n, out),
        Err(_) => decimal128(n, out),
    }
}

/// `n` in decimal, onto `out`.
#[inline]
pub(crate) fn signed(n: i128, out: &mut String) {
    if n < 0 {
        out.push('-');
    }
    unsigned(n.unsigned_abs(), out);
}

/// `x` (finite) as briefly as reads back the same, in JSON's syntax,
/// onto `out`.
#[inline]
pub(crate) fn float(x: f64, out: &mut String) {
    crate::shortest::write(x, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;

    /// The compact document writer against the general one, and against
    /// the same values built in code (where every string is escaped
    /// afresh).
    #[test]
    fn compact_documents_write_as_the_general_writer_does() {
        for text in [
            "[]",
            "{}",
            r#"[[], {}, [[]], {"a": {}}]"#,
            r#"{"a": [1, -2.5e+3, true, false, null], "b": {"c": "d"}}"#,
            r#"["plain", "with \"quotes\"", "tab\tand\nline", "é日", "é日", "\\", "\u0001"]"#,
            r#"{"key \"q\"": 1, "日本": [ 1 , 2 ], "": ""}"#,
            r#"  { "spaced" :  [ 1 ,  { "x" : [ ] } ] }  "#,
        ] {
            let doc = Document::parse(text).unwrap();
            let general = {
                let mut out = String::new();
                write(Tree::Value(doc.root()), &mut out, &Layout::COMPACT);
                out
            };
            let built = {
                let mut out = String::new();
                write(Tree::Item(&doc.to_item()), &mut out, &Layout::COMPACT);
                out
            };
            assert_eq!(doc.root().to_string(), general, "{text}");
            assert_eq!(general, built, "{text}");
            for (_, value) in doc.select("*") {
                let mut out = String::new();
                write(Tree::Value(value), &mut out, &Layout::COMPACT);
                assert_eq!(value.to_string(), out, "{text}");
            }
        }
    }

    #[test]
    fn writes_integers() {
        for n in [
            0u128,
            7,
            10,
            99,
            100,
            101,
            12345,
            u64::MAX as u128,
            u128::MAX,
        ] {
            let mut out = String::new();
            unsigned(n, &mut out);
            assert_eq!(out, n.to_string());
        }
        for n in [
            0i128,
            -1,
            -10,
            -99,
            -100,
            i64::MIN as i128,
            i128::MIN,
            i128::MAX,
        ] {
            let mut out = String::new();
            signed(n, &mut out);
            assert_eq!(out, n.to_string());
        }
    }

    #[test]
    #[cfg(feature = "serde")]
    fn writes_integers_as_bytes_at_every_length() {
        let check = |n: u64| {
            let mut out = b"x".to_vec();
            decimal_bytes(n, &mut out);
            assert_eq!(out, format!("x{n}").as_bytes());
        };
        (0..20_000).for_each(check);
        let mut ten = 1u64;
        for _ in 0..20 {
            for n in [
                ten - 1,
                ten,
                ten + 1,
                ten.saturating_mul(2),
                (ten / 3).saturating_mul(7),
            ] {
                check(n);
            }
            ten = ten.saturating_mul(10);
        }
        check(u64::MAX);
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..100_000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            check(state);
            check(state >> (state % 64));
        }
    }

    #[test]
    fn finds_what_needs_escaping_at_any_length() {
        for len in 0..40 {
            for at in 0..=len {
                let mut b = vec![b'x'; len];
                if at < len {
                    b[at] = b'"';
                }
                for start in 0..=at.min(len) {
                    assert_eq!(plain_until::<false>(&b, start), at, "{len} {at} {start}");
                    assert_eq!(plain_until::<true>(&b, start), at, "{len} {at} {start}");
                }
                if at < len {
                    b[at] = 0x7f;
                    assert_eq!(plain_until::<false>(&b, 0), len, "DEL needs no escape");
                    assert_eq!(plain_until::<true>(&b, 0), len, "DEL is ASCII");
                    b[at] = 0x1f;
                    assert_eq!(plain_until::<false>(&b, 0), at);
                    assert_eq!(plain_until::<true>(&b, 0), at);
                    b[at] = b'\\';
                    assert_eq!(plain_until::<false>(&b, 0), at);
                    assert_eq!(plain_until::<true>(&b, 0), at);
                    b[at] = 0xc3;
                    assert_eq!(plain_until::<false>(&b, 0), len, "no escape");
                    assert_eq!(plain_until::<true>(&b, 0), at, "not ASCII");
                }
            }
        }
    }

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

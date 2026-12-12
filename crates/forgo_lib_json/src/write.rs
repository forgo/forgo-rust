//! Writing values as JSON text.

use crate::doc::{ArrayIter, ObjectIter, Value};

/// `v` as compact JSON (no whitespace; numbers as written), onto `out`.
/// Iterative: deep values don't use stack.
pub(crate) fn compact(v: Value<'_>, out: &mut String) {
    enum Open<'a> {
        Array(ArrayIter<'a>),
        Object(ObjectIter<'a>),
    }
    let mut open: Vec<(Open<'_>, bool)> = Vec::new();
    let mut next = Some(v);
    loop {
        match next.take() {
            Some(Value::Null) => out.push_str("null"),
            Some(Value::Bool(b)) => out.push_str(if b { "true" } else { "false" }),
            Some(Value::Number(n)) => out.push_str(n.as_str()),
            Some(Value::String(s)) => string(s, out),
            Some(Value::Array(a)) => {
                out.push('[');
                open.push((Open::Array(a.iter()), true));
            }
            Some(Value::Object(o)) => {
                out.push('{');
                open.push((Open::Object(o.iter()), true));
            }
            None => {}
        }
        let Some((top, first)) = open.last_mut() else {
            return;
        };
        let comma = !std::mem::replace(first, false);
        match top {
            Open::Array(items) => match items.next() {
                Some(item) => {
                    if comma {
                        out.push(',');
                    }
                    next = Some(item);
                }
                None => {
                    out.push(']');
                    open.pop();
                }
            },
            Open::Object(members) => match members.next() {
                Some((key, value)) => {
                    if comma {
                        out.push(',');
                    }
                    string(key, out);
                    out.push(':');
                    next = Some(value);
                }
                None => {
                    out.push('}');
                    open.pop();
                }
            },
        }
    }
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
        assert_eq!(out, r#""a\"b\\c\n\t\u0001é""#.replace('é', "\u{7f}é"));
    }
}

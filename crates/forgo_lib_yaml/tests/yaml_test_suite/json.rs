//! The suite's `in.json` values, read with forgo_lib_json, as the tests
//! compare them.
//!
//! `in.json` holds one JSON value per YAML document, concatenated and
//! separated by whitespace; an empty file means an empty stream.

use std::fmt;

#[derive(Debug, Clone)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    /// Insertion-ordered; compared as an unordered map.
    Obj(Vec<(String, Json)>),
}

impl PartialEq for Json {
    fn eq(&self, other: &Self) -> bool {
        use Json::*;
        match (self, other) {
            (Null, Null) => true,
            (Bool(a), Bool(b)) => a == b,
            (Int(a), Int(b)) => a == b,
            (Float(a), Float(b)) => a == b,
            (Int(a), Float(b)) | (Float(b), Int(a)) => (*a as f64) == *b,
            (Str(a), Str(b)) => a == b,
            (Arr(a), Arr(b)) => a == b,
            (Obj(a), Obj(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .all(|(k, v)| b.iter().any(|(k2, v2)| k == k2 && v == v2))
            }
            _ => false,
        }
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Json::Null => f.write_str("null"),
            Json::Bool(b) => write!(f, "{b}"),
            Json::Int(i) => write!(f, "{i}"),
            Json::Float(x) => write!(f, "{x:?}"),
            Json::Str(s) => write_str(f, s),
            Json::Arr(items) => {
                f.write_str("[")?;
                for (i, it) in items.iter().enumerate() {
                    if i > 0 {
                        f.write_str(",")?;
                    }
                    write!(f, "{it}")?;
                }
                f.write_str("]")
            }
            Json::Obj(entries) => {
                f.write_str("{")?;
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        f.write_str(",")?;
                    }
                    write_str(f, k)?;
                    write!(f, ":{v}")?;
                }
                f.write_str("}")
            }
        }
    }
}

fn write_str(f: &mut fmt::Formatter<'_>, s: &str) -> fmt::Result {
    f.write_str("\"")?;
    for c in s.chars() {
        match c {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\t' => f.write_str("\\t")?,
            '\r' => f.write_str("\\r")?,
            c if (c as u32) < 0x20 => write!(f, "\\u{:04x}", c as u32)?,
            c => write!(f, "{c}")?,
        }
    }
    f.write_str("\"")
}

/// Every JSON value in `text`, one after another (an empty text holds
/// none), read with forgo_lib_json.
pub fn parse_many(text: &str) -> Result<Vec<Json>, String> {
    let docs = forgo_lib_json::Document::parse_many(text).map_err(|e| e.to_string())?;
    Ok(docs.iter().map(|doc| from_value(doc.root())).collect())
}

/// `v` as the suite compares it: a number written without a fraction or
/// exponent (and within `i128`) an integer, any other a float.
fn from_value(v: forgo_lib_json::Value<'_>) -> Json {
    use forgo_lib_json::Value;
    match v {
        Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(b),
        Value::Number(n) => match n.as_str().contains(['.', 'e', 'E']) {
            false => n
                .as_str()
                .parse()
                .map_or(Json::Float(n.as_f64()), Json::Int),
            true => Json::Float(n.as_f64()),
        },
        Value::String(s) => Json::Str(s.to_string()),
        Value::Array(a) => Json::Arr(a.iter().map(from_value).collect()),
        Value::Object(o) => Json::Obj(
            o.iter()
                .map(|(k, v)| (k.to_string(), from_value(v)))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_concatenated_values() {
        let v = parse_many("{\"a\": [1, 2.5, \"x\\u263A\"]}\n null \"\\ud83d\\ude00\"").unwrap();
        assert_eq!(v.len(), 3);
        assert_eq!(
            v[0],
            Json::Obj(vec![(
                "a".into(),
                Json::Arr(vec![
                    Json::Int(1),
                    Json::Float(2.5),
                    Json::Str("x\u{263A}".into())
                ])
            )])
        );
        assert_eq!(v[1], Json::Null);
        assert_eq!(v[2], Json::Str("\u{1F600}".into()));
        assert!(parse_many("").unwrap().is_empty());
    }

    #[test]
    fn numbers_compare_numerically_and_objects_unordered() {
        assert_eq!(Json::Int(12), Json::Float(12.0));
        let a = parse_many("{\"x\":1,\"y\":2}").unwrap();
        let b = parse_many("{\"y\":2.0,\"x\":1}").unwrap();
        assert_eq!(a, b);
    }
}

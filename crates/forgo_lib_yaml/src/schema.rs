//! YAML 1.2 core schema (spec §10.3): how a scalar's tag and text resolve
//! to a typed [`Scalar`].
//!
//! - Untagged plain scalars resolve by content: null, bool, int, float, or
//!   string. Quoted and block scalars are strings.
//! - The non-specific tag `!` forces a string.
//! - `!!str`, `!!null`, `!!bool`, `!!int` and `!!float` force their type
//!   when the text is a valid form of it; otherwise the text stays a string
//!   (with the tag kept on the node).
//! - Any other tag is application-specific: the value stays a string.

#[cfg(test)]
use crate::ast::Scalar;
use crate::syntax::ScalarStyle;

const CORE: &str = "tag:yaml.org,2002:";

pub(crate) fn is_null(s: &str) -> bool {
    matches!(s, "" | "~" | "null" | "Null" | "NULL")
}

pub(crate) fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "true" | "True" | "TRUE" => Some(true),
        "false" | "False" | "FALSE" => Some(false),
        _ => None,
    }
}

fn digits(s: &str, radix: u32) -> bool {
    !s.is_empty() && s.bytes().all(|c| char::from(c).is_digit(radix))
}

/// How many decimal digits `b` starts with.
#[inline]
fn leading_digits(b: &[u8]) -> usize {
    b.iter().take_while(|c| c.is_ascii_digit()).count()
}

/// `[-+]?[0-9]+ | 0o[0-7]+ | 0x[0-9a-fA-F]+`
pub(crate) fn is_int(s: &str) -> bool {
    if let Some(h) = s.strip_prefix("0x") {
        return digits(h, 16);
    }
    if let Some(o) = s.strip_prefix("0o") {
        return digits(o, 8);
    }
    digits(s.strip_prefix(['-', '+']).unwrap_or(s), 10)
}

/// `[-+]? ( \. [0-9]+ | [0-9]+ ( \. [0-9]* )? ) ( [eE] [-+]? [0-9]+ )?`,
/// `[-+]? \. (inf|Inf|INF)` and `\. (nan|NaN|NAN)`.
pub(crate) fn is_float(s: &str) -> bool {
    if matches!(s, ".nan" | ".NaN" | ".NAN") {
        return true;
    }
    let body = s.strip_prefix(['-', '+']).unwrap_or(s);
    if matches!(body, ".inf" | ".Inf" | ".INF") {
        return true;
    }
    // One pass: digits, then `.` and digits, then the exponent.
    let b = body.as_bytes();
    let int = leading_digits(b);
    let mut i = int;
    let mut frac = 0;
    if b.get(i) == Some(&b'.') {
        frac = leading_digits(&b[i + 1..]);
        i += 1 + frac;
    }
    if int + frac == 0 {
        return false;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'-' | b'+')) {
            i += 1;
        }
        let exp = leading_digits(&b[i..]);
        if exp == 0 {
            return false;
        }
        i += exp;
    }
    i == b.len()
}

/// Parse core-schema integer text.
pub(crate) fn int_value(s: &str) -> Option<i128> {
    if let Some(h) = s.strip_prefix("0x") {
        return i128::from_str_radix(h, 16).ok();
    }
    if let Some(o) = s.strip_prefix("0o") {
        return i128::from_str_radix(o, 8).ok();
    }
    s.parse().ok()
}

/// Parse core-schema integer text that doesn't fit an `i128` (but may fit
/// a `u128`).
pub(crate) fn uint_value(s: &str) -> Option<u128> {
    if let Some(h) = s.strip_prefix("0x") {
        return u128::from_str_radix(h, 16).ok();
    }
    if let Some(o) = s.strip_prefix("0o") {
        return u128::from_str_radix(o, 8).ok();
    }
    s.strip_prefix('+').unwrap_or(s).parse().ok()
}

/// Parse core-schema float (or integer) text.
pub(crate) fn float_value(s: &str) -> Option<f64> {
    let body = s.strip_prefix(['-', '+']).unwrap_or(s);
    let neg = s.starts_with('-');
    match body {
        ".inf" | ".Inf" | ".INF" => Some(if neg {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        }),
        ".nan" | ".NaN" | ".NAN" if s == body => Some(f64::NAN),
        _ if is_int(s) => int_value(s).map(|i| i as f64),
        // The core schema's float syntax is forgo_lib_num's.
        _ if is_float(s) => forgo_lib_num::parse_f64(s),
        _ => None,
    }
}

/// What a scalar resolves to, from its text, style and resolved tag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Null,
    Bool(bool),
    /// Core-schema integer text.
    Int,
    /// Core-schema float text (or an integer tagged `!!float`).
    Float,
    Str,
}

/// Resolve a scalar without taking its text.
pub(crate) fn kind(text: &str, style: ScalarStyle, tag: Option<&str>) -> Kind {
    let core = tag.and_then(|t| t.strip_prefix(CORE));
    match (tag, core) {
        (None, _) if style == ScalarStyle::Plain => plain_kind(text),
        (None, _) | (Some("!"), _) => Kind::Str,
        (_, Some("str")) => Kind::Str,
        (_, Some("null")) if is_null(text) => Kind::Null,
        (_, Some("bool")) => parse_bool(text).map_or(Kind::Str, Kind::Bool),
        (_, Some("int")) if is_int(text) => Kind::Int,
        (_, Some("float")) if is_float(text) || is_int(text) => Kind::Float,
        _ => Kind::Str,
    }
}

/// An untagged plain scalar's type. Most are strings, told apart by their
/// first byte: only digits, signs and `.` start numbers, and only `~`,
/// `n`, `N`, `t`, `T`, `f` and `F` start nulls and booleans.
#[inline]
fn plain_kind(text: &str) -> Kind {
    match text.as_bytes().first() {
        None => Kind::Null,
        Some(b'0'..=b'9' | b'-' | b'+' | b'.') => {
            if is_int(text) {
                Kind::Int
            } else if is_float(text) {
                Kind::Float
            } else {
                Kind::Str
            }
        }
        Some(b'~' | b'n' | b'N') if is_null(text) => Kind::Null,
        Some(b't' | b'T' | b'f' | b'F') => parse_bool(text).map_or(Kind::Str, Kind::Bool),
        Some(_) => Kind::Str,
    }
}

/// Resolve a scalar's text using its style and resolved tag.
#[cfg(test)]
pub(crate) fn resolve(text: String, style: ScalarStyle, tag: Option<&str>) -> Scalar {
    match kind(&text, style, tag) {
        Kind::Null => Scalar::Null,
        Kind::Bool(b) => Scalar::Bool(b),
        Kind::Int | Kind::Float => Scalar::Num { text: text.into() },
        Kind::Str => Scalar::Str(text.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(s: &str) -> Scalar {
        resolve(s.to_string(), ScalarStyle::Plain, None)
    }

    #[test]
    fn core_schema_plain_resolution() {
        for s in ["", "~", "null", "Null", "NULL"] {
            assert_eq!(plain(s), Scalar::Null, "{s:?}");
        }
        assert_eq!(plain("True"), Scalar::Bool(true));
        assert_eq!(plain("FALSE"), Scalar::Bool(false));
        for s in [
            "0", "-12", "+7", "0o17", "0x1F", "1.5", ".5", "1.", "1e3", "-1.2E-3", ".inf", "-.Inf",
            ".NaN",
        ] {
            assert!(matches!(plain(s), Scalar::Num { .. }), "{s:?}");
        }
        for s in [
            "nULL", "yes", "on", "1_000", "0b11", "0x", "1e", "+.nan", "1.2.3", ".",
        ] {
            assert!(matches!(plain(s), Scalar::Str(_)), "{s:?}");
        }
    }

    #[test]
    fn the_first_byte_shortcut_agrees_with_the_rules() {
        let slow = |s: &str| {
            if is_null(s) {
                Kind::Null
            } else if let Some(b) = parse_bool(s) {
                Kind::Bool(b)
            } else if is_int(s) {
                Kind::Int
            } else if is_float(s) {
                Kind::Float
            } else {
                Kind::Str
            }
        };
        for s in [
            "", "~", "~~", "null", "nul", "Null", "NULL", "nULL", "true", "True", "TRUE", "tru",
            "t", "false", "False", "FALSE", "f", "N", "n", "0", "-12", "+7", "0o17", "0x1F", "0x",
            "1.5", ".5", "1.", "1e3", "-1.2E-3", ".inf", "-.Inf", "+.inf", ".NaN", "+.nan", ".",
            "-", "+", "1.2.3", "e3", "inf", "nan", "yes", "web", "1_000", "é",
        ] {
            assert_eq!(plain_kind(s), slow(s), "{s:?}");
        }
    }

    #[test]
    fn floats_read_in_one_pass_as_the_grammar_says() {
        // The grammar as written, for comparison.
        fn spec(s: &str) -> bool {
            if matches!(s, ".nan" | ".NaN" | ".NAN") {
                return true;
            }
            let body = s.strip_prefix(['-', '+']).unwrap_or(s);
            if matches!(body, ".inf" | ".Inf" | ".INF") {
                return true;
            }
            let (mantissa, exp) = match body.find(['e', 'E']) {
                Some(i) => (&body[..i], Some(&body[i + 1..])),
                None => (body, None),
            };
            let ok_mantissa = match mantissa.split_once('.') {
                Some((int, frac)) => {
                    (int.is_empty() && digits(frac, 10))
                        || (digits(int, 10) && (frac.is_empty() || digits(frac, 10)))
                }
                None => digits(mantissa, 10),
            };
            ok_mantissa && exp.is_none_or(|e| digits(e.strip_prefix(['-', '+']).unwrap_or(e), 10))
        }
        let alphabet = ['0', '7', '.', 'e', 'E', '+', '-', 'x', 'é'];
        let mut words = vec![String::new()];
        for _ in 0..5 {
            let longer: Vec<String> = words
                .iter()
                .flat_map(|w| alphabet.iter().map(move |c| format!("{w}{c}")))
                .collect();
            for w in &longer {
                assert_eq!(is_float(w), spec(w), "{w:?}");
            }
            words = longer;
        }
    }

    #[test]
    fn tags_and_styles_override() {
        let q = resolve("12".into(), ScalarStyle::DoubleQuoted, None);
        assert_eq!(q, Scalar::Str("12".into()));
        let ns = resolve("12".into(), ScalarStyle::Plain, Some("!"));
        assert_eq!(ns, Scalar::Str("12".into()));
        let int = resolve(
            "12".into(),
            ScalarStyle::DoubleQuoted,
            Some("tag:yaml.org,2002:int"),
        );
        assert!(matches!(int, Scalar::Num { .. }));
        let custom = resolve(
            "12".into(),
            ScalarStyle::Plain,
            Some("tag:example.com,2000:app/int"),
        );
        assert_eq!(custom, Scalar::Str("12".into()));
        let bad = resolve(
            "x".into(),
            ScalarStyle::Plain,
            Some("tag:yaml.org,2002:int"),
        );
        assert_eq!(bad, Scalar::Str("x".into()));
    }

    #[test]
    fn numeric_values() {
        assert_eq!(int_value("0x1F"), Some(31));
        assert_eq!(int_value("0o17"), Some(15));
        assert_eq!(float_value("-.inf"), Some(f64::NEG_INFINITY));
        assert!(float_value(".nan").unwrap().is_nan());
        assert_eq!(float_value("1e3"), Some(1000.0));
    }
}

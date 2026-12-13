//! serde: JSON into Rust types and back (the `serde` feature).
//!
//! [`from_str`] deserializes straight from the text, with no tree in
//! between, and lends strings without escapes to the result. Its errors
//! are the parser's own for invalid JSON, and for a value that doesn't fit,
//! say where it is and its path: ``"`servers[1].port`: invalid type:
//! string \"80\", expected u16 at line 4, column 13"``. [`from_document`]
//! and [`from_value`] deserialize what is already parsed. [`to_string`]
//! and [`to_string_pretty`] write JSON; [`to_item`] builds an [`Item`].

use crate::doc::{Array, ArrayIter, Document, Node, Number, Object, ObjectIter, Value};
use crate::error::{Error, ErrorKind, Result};
use crate::item::{Item, NumberBuf};
use crate::num::Read;
use crate::parse::{ParseOptions, hex4, number_len, scan, utf8};
use crate::path::{Path, Seg};
use serde_core::de::{
    self, DeserializeOwned, DeserializeSeed, Deserializer, EnumAccess, IntoDeserializer, MapAccess,
    SeqAccess, VariantAccess, Visitor,
};
use serde_core::ser::{self, Serialize, Serializer};
use serde_core::{Deserialize, forward_to_deserialize_any};
use std::fmt;

/// The newtype name under which [`Item`] and [`NumberBuf`] ask for
/// numbers as their text.
const ITEM: &str = "$__forgo_lib_json_item";
/// The key of the one-entry map a number is read as, as its text.
const NUMBER_KEY: &str = "$__forgo_lib_json_number";

/// How deep serde reads nest. Deserializing recurses, a few stack frames
/// a level, so (as serde_json does) it stops at 128 levels: deep enough
/// for real data, and safe on a thread's 2 MiB stack even in a debug
/// build. [`Document::parse`] reads deeper, without recursion.
const DEPTH: usize = 128;

/// The error for a value nested deeper than serde reads.
#[cold]
fn too_deep() -> Error {
    Error::new(
        ErrorKind::Depth,
        format!(
            "nested deeper than {DEPTH} levels, as serde reads go (they recurse; `Document::parse` reads deeper)"
        ),
    )
}

// ---------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------

/// Deserialize JSON text as `T`, straight from the text: no tree is built.
/// `T` may borrow strings that have no escapes (`&str` fields); use
/// `String` or `Cow<str>` for any string.
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Debug, Deserialize)]
/// struct Package<'a> {
///     name: &'a str,
///     version: String,
///     #[serde(default)]
///     private: bool,
///     keywords: Vec<String>,
/// }
///
/// let p: Package = forgo_lib_json::from_str(r#"{"name": "demo", "version": "0.1.0", "keywords": ["json"]}"#)?;
/// assert_eq!((p.name, p.version.as_str(), p.private), ("demo", "0.1.0", false));
///
/// let err = forgo_lib_json::from_str::<Package>(r#"{"name": "demo", "version": 1, "keywords": []}"#).unwrap_err();
/// assert_eq!(err.to_string(), "`version`: invalid type: integer `1`, expected a string at line 1, column 29");
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
///
/// # Errors
///
/// For text that isn't JSON, the error [`Document::parse`] gives (even
/// when a value before the mistake doesn't fit `T`). For a value that
/// doesn't fit `T`, an error with its position and path ([`Error::path`]).
/// Arrays and objects nested deeper than 128 levels are an
/// [`ErrorKind::Depth`] error: deserializing recurses, and this keeps it
/// within a thread's stack.
pub fn from_str<'de, T: Deserialize<'de>>(text: &'de str) -> Result<T> {
    let options = ParseOptions::default();
    let mut de = StrDe::new(text, DEPTH);
    let result = T::deserialize(&mut de).and_then(|t| de.end().map(|()| t));
    result.map_err(|e| explain(text, e, &options))
}

/// [`from_str`] with options: JSONC (comments and trailing commas), the
/// nesting limit. JSONC is read through a [`Document`], so `T` owns its
/// strings.
///
/// ```
/// use forgo_lib_json::ParseOptions;
/// use std::collections::BTreeMap;
///
/// let settings: BTreeMap<String, bool> =
///     forgo_lib_json::from_str_with("{\"a\": true, // on\n}", &ParseOptions::jsonc())?;
/// assert_eq!(settings["a"], true);
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
///
/// # Errors
///
/// As [`from_str`].
pub fn from_str_with<T: DeserializeOwned>(text: &str, options: &ParseOptions) -> Result<T> {
    if options.comments || options.trailing_commas {
        let doc = Document::parse_with(text, options)?;
        return from_document(&doc);
    }
    let mut de = StrDe::new(text, options.max_depth.min(DEPTH));
    let result = T::deserialize(&mut de).and_then(|t| de.end().map(|()| t));
    result.map_err(|e| explain(text, e, options))
}

/// Deserialize bytes (UTF-8, with or without a byte order mark) as `T`.
///
/// # Errors
///
/// As [`from_str`], and [`ErrorKind::Encoding`] for bytes that aren't
/// UTF-8.
pub fn from_slice<'de, T: Deserialize<'de>>(bytes: &'de [u8]) -> Result<T> {
    from_str(utf8(bytes)?)
}

/// Deserialize a parsed document as `T`, which may borrow any string from
/// it (escapes and all).
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Entry<'a> {
///     path: &'a str,
/// }
///
/// let doc = forgo_lib_json::Document::parse(r#"{"path": "C:\\tmp"}"#)?;
/// let e: Entry = forgo_lib_json::from_document(&doc)?;
/// assert_eq!(e.path, r"C:\tmp");
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
///
/// # Errors
///
/// The first value that doesn't fit `T`, with its path and position, and
/// the document's file if it was read from one.
pub fn from_document<'de, T: Deserialize<'de>>(doc: &'de Document) -> Result<T> {
    from_value(doc.root())
}

/// Deserialize one value of a document as `T` (a value of a [`Lines`](crate::Lines),
/// for example).
///
/// # Errors
///
/// The first value that doesn't fit `T`, with its path from `value`.
pub fn from_value<'de, T: Deserialize<'de>>(value: Value<'de>) -> Result<T> {
    T::deserialize(Deser::new(value)).map_err(|e| {
        if e.path().is_some() {
            return value.locate(e);
        }
        // About `value` itself: where it is written, without a path.
        value.locate(e.within(&Path::root())).without_path()
    })
}

/// Serialize `value` as compact JSON.
///
/// ```
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct Package {
///     name: &'static str,
///     keywords: Vec<&'static str>,
///     license: Option<&'static str>,
/// }
///
/// let p = Package { name: "demo", keywords: vec!["json"], license: None };
/// assert_eq!(forgo_lib_json::to_string(&p)?, r#"{"name":"demo","keywords":["json"],"license":null}"#);
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
///
/// # Errors
///
/// [`ErrorKind::Type`] for a map whose keys aren't strings (numbers and
/// booleans are written as strings), and any error of `value`'s
/// `Serialize` implementation. NaN and the infinities are written as
/// `null`, as JSON has no way to write them.
pub fn to_string<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    let mut ser = JsonSer {
        out: Out::default(),
        pretty: false,
        depth: 0,
    };
    value.serialize(&mut ser)?;
    Ok(ser.out.finish())
}

/// Serialize `value` as pretty JSON, indented by two spaces (as `{:#}`
/// writes a [`Value`]).
///
/// # Errors
///
/// As [`to_string`].
pub fn to_string_pretty<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    let mut ser = JsonSer {
        out: Out::default(),
        pretty: true,
        depth: 0,
    };
    value.serialize(&mut ser)?;
    Ok(ser.out.finish())
}

/// Serialize `value` as an [`Item`], to put into a document with
/// [`Document::set`] and the like.
///
/// ```
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct Dep {
///     version: &'static str,
///     optional: bool,
/// }
///
/// let mut doc = forgo_lib_json::Document::parse("{\"deps\": {}}")?;
/// doc.set("deps.serde", forgo_lib_json::to_item(&Dep { version: "1", optional: true })?)?;
/// assert_eq!(doc.to_string(), r#"{"deps": {"serde": {"version": "1", "optional": true}}}"#);
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
///
/// # Errors
///
/// As [`to_string`].
pub fn to_item<T: Serialize + ?Sized>(value: &T) -> Result<Item> {
    value.serialize(ItemSer)
}

/// The error to give for `e`, from deserializing `text` straight: for
/// text that isn't JSON, the parser's own error; for a value that
/// doesn't fit, `e` with the value's path.
#[cold]
#[inline(never)]
fn explain(text: &str, e: Error, options: &ParseOptions) -> Error {
    if matches!(
        e.kind(),
        ErrorKind::Syntax | ErrorKind::String | ErrorKind::Number | ErrorKind::Depth
    ) {
        return match crate::parse::parse(text, options, false) {
            Err(parse) => parse,
            Ok(_) => e,
        };
    }
    // Parse the text whole: if it isn't JSON, that's the error to fix
    // first; if it is, the path of the value at the error.
    match crate::parse::parse(text, options, true) {
        Err(parse) => parse,
        Ok(doc) => match (e.offset(), e.path()) {
            (Some(at), None) => {
                let path = path_at(&doc, at);
                if path.is_empty() { e } else { e.within(&path) }
            }
            _ => e,
        },
    }
}

/// The path of the innermost value written at `at` (or whose key is).
fn path_at(doc: &Document, at: usize) -> Path<'static> {
    let spans = doc.spans.as_deref().expect("parsed with spans");
    let span = |n: u32| {
        let (s, e) = spans.node[n as usize];
        (s as usize, e as usize)
    };
    // The last of `n` children that starts at or before `at`.
    let last_before = |n: usize, start: &dyn Fn(usize) -> usize| {
        let (mut lo, mut hi) = (0, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if start(mid) <= at {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo.checked_sub(1)
    };
    let mut path = Path::root();
    let mut node = doc.root;
    loop {
        match doc.nodes[node as usize] {
            Node::Array(id) => {
                let items = doc.items_of(id);
                match last_before(items.len(), &|k| span(items[k]).0) {
                    Some(k) if at < span(items[k]).1 => {
                        path.push(Seg::Index(k));
                        node = items[k];
                    }
                    _ => return path,
                }
            }
            Node::Object(id) => {
                let first = doc.objects[id as usize].start as usize;
                let members = doc.members_of(id);
                match last_before(members.len(), &|k| spans.key[first + k] as usize) {
                    Some(k) if at < span(members[k].node).1 => {
                        path.push(Seg::key(doc.text(members[k].key).to_string()));
                        if at < span(members[k].node).0 {
                            // The key itself.
                            return path;
                        }
                        node = members[k].node;
                    }
                    _ => return path,
                }
            }
            _ => return path,
        }
    }
}

// ---------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------

impl de::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Error::custom(msg)
    }

    fn invalid_type(unexp: de::Unexpected<'_>, exp: &dyn de::Expected) -> Self {
        Error::new(
            ErrorKind::Type,
            format!("invalid type: {unexp}, expected {exp}"),
        )
    }

    fn invalid_value(unexp: de::Unexpected<'_>, exp: &dyn de::Expected) -> Self {
        Error::new(
            ErrorKind::Type,
            format!("invalid value: {unexp}, expected {exp}"),
        )
    }

    fn invalid_length(len: usize, exp: &dyn de::Expected) -> Self {
        Error::new(
            ErrorKind::Type,
            format!("invalid length {len}, expected {exp}"),
        )
    }

    fn missing_field(field: &'static str) -> Self {
        Error::new(ErrorKind::NotFound, format!("missing field `{field}`"))
    }

    fn duplicate_field(field: &'static str) -> Self {
        Error::new(ErrorKind::Type, format!("duplicate field `{field}`"))
    }

    fn unknown_field(field: &str, expected: &'static [&'static str]) -> Self {
        Error::new(
            ErrorKind::Type,
            match expected {
                [] => format!("unknown field `{field}`, there are no fields"),
                names => format!("unknown field `{field}`, expected {}", one_of(names)),
            },
        )
    }

    fn unknown_variant(variant: &str, expected: &'static [&'static str]) -> Self {
        Error::new(
            ErrorKind::Type,
            match expected {
                [] => format!("unknown variant `{variant}`, there are no variants"),
                names => format!("unknown variant `{variant}`, expected {}", one_of(names)),
            },
        )
    }
}

/// `` `a` ``, `` `a` or `b` ``, or `` one of `a`, `b`, `c` ``, as serde
/// words it.
fn one_of(names: &[&str]) -> String {
    match names {
        [a] => format!("`{a}`"),
        [a, b] => format!("`{a}` or `{b}`"),
        _ => {
            let all: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
            format!("one of {}", all.join(", "))
        }
    }
}

impl ser::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Error::custom(msg)
    }
}

// ---------------------------------------------------------------------
// Deserializing straight from the text
// ---------------------------------------------------------------------

/// A deserializer reading JSON text as serde asks for it.
struct StrDe<'de> {
    src: &'de str,
    b: &'de [u8],
    i: usize,
    depth: usize,
    max_depth: usize,
    /// A string with escapes, decoded.
    scratch: String,
    /// Numbers as their text (for [`Item`] and [`NumberBuf`]).
    raw_numbers: bool,
}

/// A string read: borrowed from the text, or decoded into the scratch
/// buffer.
enum Str<'de> {
    Borrowed(&'de str),
    Scratch,
}

impl<'de> StrDe<'de> {
    fn new(src: &'de str, max_depth: usize) -> StrDe<'de> {
        StrDe {
            src,
            b: src.as_bytes(),
            i: if src.starts_with('\u{feff}') { 3 } else { 0 },
            depth: 0,
            max_depth,
            scratch: String::new(),
            raw_numbers: false,
        }
    }

    #[inline(always)]
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    /// Skip whitespace; after a line break, its indentation eight spaces
    /// at a time.
    #[inline(always)]
    fn ws(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            match crate::parse::WS[usize::from(c)] {
                0 => return,
                1 => self.i += 1,
                _ => {
                    self.i += 1;
                    while crate::swar::word(self.b, self.i) == Some(crate::swar::SPACES) {
                        self.i += 8;
                    }
                }
            }
        }
    }

    /// The text isn't JSON here: [`explain`] asks the parser what's wrong.
    #[cold]
    #[inline(never)]
    fn syntax(&self) -> Error {
        Error::at(self.src, self.i, ErrorKind::Syntax, "invalid JSON")
    }

    /// `e`, about the value at `at`.
    #[cold]
    #[inline(never)]
    fn at(&self, e: Error, at: usize) -> Error {
        e.or_at(self.src, at)
    }

    /// Only whitespace after the value.
    fn end(&mut self) -> Result<()> {
        self.ws();
        if self.i < self.b.len() {
            return Err(self.syntax());
        }
        Ok(())
    }

    #[inline]
    fn literal(&mut self, lit: &[u8]) -> Result<()> {
        if self.b.get(self.i..self.i + lit.len()) == Some(lit) {
            self.i += lit.len();
            Ok(())
        } else {
            Err(self.syntax())
        }
    }

    /// The string at its opening quote.
    #[inline]
    fn string(&mut self) -> Result<Str<'de>> {
        let start = self.i + 1;
        let end = scan(self.b, start);
        match self.b.get(end) {
            Some(b'"') => {
                self.i = end + 1;
                Ok(Str::Borrowed(&self.src[start..end]))
            }
            Some(b'\\') => {
                self.scratch.clear();
                self.scratch.push_str(&self.src[start..end]);
                self.i = end;
                self.escaped()?;
                Ok(Str::Scratch)
            }
            _ => Err(self.syntax()),
        }
    }

    /// The rest of a string from a backslash, decoded into the scratch
    /// buffer.
    #[cold]
    fn escaped(&mut self) -> Result<()> {
        loop {
            match self.peek() {
                Some(b'"') => {
                    self.i += 1;
                    return Ok(());
                }
                Some(b'\\') => {
                    let (c, len) = match self.b.get(self.i + 1) {
                        Some(b'"') => ('"', 2),
                        Some(b'\\') => ('\\', 2),
                        Some(b'/') => ('/', 2),
                        Some(b'b') => ('\u{8}', 2),
                        Some(b'f') => ('\u{c}', 2),
                        Some(b'n') => ('\n', 2),
                        Some(b'r') => ('\r', 2),
                        Some(b't') => ('\t', 2),
                        Some(b'u') => {
                            let unit = hex4(self.b, self.i + 2).ok_or_else(|| self.syntax())?;
                            let (c, len) = match unit {
                                0xd800..=0xdbff => {
                                    let low = (self.b.get(self.i + 6..self.i + 8) == Some(b"\\u"))
                                        .then(|| hex4(self.b, self.i + 8))
                                        .flatten()
                                        .filter(|u| (0xdc00..=0xdfff).contains(u))
                                        .ok_or_else(|| self.syntax())?;
                                    (0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00), 12)
                                }
                                0xdc00..=0xdfff => return Err(self.syntax()),
                                c => (c, 6),
                            };
                            (char::from_u32(c).expect("surrogates are handled"), len)
                        }
                        _ => return Err(self.syntax()),
                    };
                    self.scratch.push(c);
                    self.i += len;
                }
                _ => return Err(self.syntax()),
            }
            let end = scan(self.b, self.i);
            self.scratch.push_str(&self.src[self.i..end]);
            self.i = end;
        }
    }

    /// The number here, as `visitor` takes it.
    #[inline]
    fn number<V: Visitor<'de>>(&mut self, visitor: V) -> Result<V::Value> {
        let start = self.i;
        if self.raw_numbers {
            let len = number_len(&self.b[start..]).ok_or_else(|| self.syntax())?;
            self.i += len;
            return visitor.visit_map(RawNumber(Some(&self.src[start..start + len])));
        }
        let (len, read) = crate::num::read_number(&self.b[start..]).ok_or_else(|| self.syntax())?;
        self.i += len;
        match read {
            Read::Integer(false, n) => visitor.visit_u64(n),
            // `-0` is the integer 0.
            Read::Integer(true, n) if n <= i64::MAX as u64 + 1 => {
                visitor.visit_i64((n as i64).wrapping_neg())
            }
            Read::Integer(true, n) => visitor.visit_f64(-(n as f64)),
            Read::Float(x) => visitor.visit_f64(x),
            Read::Text => visit_number(&self.src[start..start + len], visitor),
        }
    }

    /// Open an array or object: one level deeper.
    #[inline]
    fn deeper(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > self.max_depth {
            return Err(too_deep().or_at(self.src, self.i));
        }
        self.i += 1;
        Ok(())
    }

    /// Skip a value, checking that it is JSON.
    fn skip(&mut self) -> Result<()> {
        // The closing brackets of the arrays and objects open inside it.
        let mut open: Vec<u8> = Vec::new();
        loop {
            self.ws();
            match self.peek() {
                Some(b'"') => {
                    self.string()?;
                }
                Some(b'-' | b'0'..=b'9') => {
                    let len = number_len(&self.b[self.i..]).ok_or_else(|| self.syntax())?;
                    self.i += len;
                }
                Some(b't') => self.literal(b"true")?,
                Some(b'f') => self.literal(b"false")?,
                Some(b'n') => self.literal(b"null")?,
                Some(b'[') => {
                    self.deeper()?;
                    self.ws();
                    if self.peek() == Some(b']') {
                        self.i += 1;
                        self.depth -= 1;
                    } else {
                        open.push(b']');
                        continue;
                    }
                }
                Some(b'{') => {
                    self.deeper()?;
                    self.ws();
                    if self.peek() == Some(b'}') {
                        self.i += 1;
                        self.depth -= 1;
                    } else {
                        open.push(b'}');
                        self.key_and_colon()?;
                        continue;
                    }
                }
                _ => return Err(self.syntax()),
            }
            // After a value: a comma, or closing brackets.
            loop {
                let Some(&close) = open.last() else {
                    return Ok(());
                };
                self.ws();
                match self.peek() {
                    Some(b',') => {
                        self.i += 1;
                        if close == b'}' {
                            self.ws();
                            self.key_and_colon()?;
                        }
                        break;
                    }
                    Some(c) if c == close => {
                        self.i += 1;
                        self.depth -= 1;
                        open.pop();
                    }
                    _ => return Err(self.syntax()),
                }
            }
        }
    }

    /// A key and its colon, skipped.
    fn key_and_colon(&mut self) -> Result<()> {
        if self.peek() != Some(b'"') {
            return Err(self.syntax());
        }
        self.string()?;
        self.ws();
        if self.peek() != Some(b':') {
            return Err(self.syntax());
        }
        self.i += 1;
        Ok(())
    }
}

/// A float's value: one copy, not inlined, for every visitor's
/// deserializer (the parser is large; integers are read inline).
#[inline(never)]
fn float_value(text: &str) -> f64 {
    crate::num::parse_f64(text)
}

/// The number `text` (valid JSON), as `visitor` takes it: integers that
/// fit as `u64` or `i64`, the rest as `f64`.
#[inline]
fn visit_number<'de, V: Visitor<'de>>(text: &str, visitor: V) -> Result<V::Value> {
    let b = text.as_bytes();
    let (negative, digits) = match b.first() {
        Some(b'-') => (true, &b[1..]),
        _ => (false, b),
    };
    if digits.len() <= 19 && digits.iter().all(u8::is_ascii_digit) {
        let mut n: u64 = 0;
        for &d in digits {
            n = n * 10 + u64::from(d - b'0');
        }
        return match negative {
            false => visitor.visit_u64(n),
            // `-0` is the integer 0.
            true if n <= i64::MAX as u64 + 1 => visitor.visit_i64((n as i64).wrapping_neg()),
            true => visitor.visit_f64(-(n as f64)),
        };
    }
    if !negative
        && digits.iter().all(u8::is_ascii_digit)
        && let Ok(n) = text.parse::<u64>()
    {
        return visitor.visit_u64(n);
    }
    visitor.visit_f64(float_value(text))
}

impl<'de> Deserializer<'de> for &mut StrDe<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.ws();
        let start = self.i;
        self.any(visitor).map_err(|e| self.at(e, start))
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.ws();
        if self.peek() == Some(b'n') {
            self.literal(b"null")?;
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        if name == ITEM {
            let raw = std::mem::replace(&mut self.raw_numbers, true);
            let result = visitor.visit_newtype_struct(&mut *self);
            self.raw_numbers = raw;
            result
        } else {
            visitor.visit_newtype_struct(self)
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        self.ws();
        let start = self.i;
        self.enumeration(visitor).map_err(|e| self.at(e, start))
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.skip()?;
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct
        identifier
    }
}

impl<'de> StrDe<'de> {
    /// Any value, as `visitor` takes it.
    fn any<V: Visitor<'de>>(&mut self, visitor: V) -> Result<V::Value> {
        match self.peek() {
            Some(b'"') => match self.string()? {
                Str::Borrowed(s) => visitor.visit_borrowed_str(s),
                Str::Scratch => visitor.visit_str(&self.scratch),
            },
            Some(b'-' | b'0'..=b'9') => self.number(visitor),
            Some(b'{') => {
                self.deeper()?;
                let value = visitor.visit_map(MapAcc {
                    de: &mut *self,
                    first: true,
                })?;
                self.ws();
                match self.peek() {
                    Some(b'}') => {
                        self.i += 1;
                        self.depth -= 1;
                        Ok(value)
                    }
                    // The type took fewer members than there are.
                    Some(_) => Err(Error::new(
                        ErrorKind::Type,
                        "the object has more members than the type takes",
                    )),
                    None => Err(self.syntax()),
                }
            }
            Some(b'[') => {
                self.deeper()?;
                let value = visitor.visit_seq(SeqAcc {
                    de: &mut *self,
                    first: true,
                })?;
                self.ws();
                match self.peek() {
                    Some(b']') => {
                        self.i += 1;
                        self.depth -= 1;
                        Ok(value)
                    }
                    // The type took fewer items than there are.
                    Some(_) => Err(Error::new(
                        ErrorKind::Type,
                        "the array has more items than the type takes",
                    )),
                    None => Err(self.syntax()),
                }
            }
            Some(b't') => {
                self.literal(b"true")?;
                visitor.visit_bool(true)
            }
            Some(b'f') => {
                self.literal(b"false")?;
                visitor.visit_bool(false)
            }
            Some(b'n') => {
                self.literal(b"null")?;
                visitor.visit_unit()
            }
            _ => Err(self.syntax()),
        }
    }

    /// An enum: a variant's name, or an object with one member.
    fn enumeration<V: Visitor<'de>>(&mut self, visitor: V) -> Result<V::Value> {
        let start = self.i;
        match self.peek() {
            Some(b'"') => match self.string()? {
                Str::Borrowed(s) => visitor.visit_enum(s.into_deserializer()),
                Str::Scratch => {
                    let s = std::mem::take(&mut self.scratch);
                    visitor.visit_enum(s.into_deserializer())
                }
            },
            Some(b'{') => {
                self.deeper()?;
                self.ws();
                let value = visitor.visit_enum(VariantAcc { de: &mut *self })?;
                self.ws();
                if self.peek() != Some(b'}') {
                    return Err(match self.peek() {
                        Some(b',') => self.at(
                            Error::new(
                                ErrorKind::Type,
                                "an enum is an object with one member, the variant",
                            ),
                            start,
                        ),
                        _ => self.syntax(),
                    });
                }
                self.i += 1;
                self.depth -= 1;
                Ok(value)
            }
            Some(b'-' | b'0'..=b'9' | b'[' | b't' | b'f' | b'n') => Err(Error::new(
                ErrorKind::Type,
                "invalid type: expected an enum (a string, or an object with one member)",
            )),
            _ => Err(self.syntax()),
        }
    }
}

struct SeqAcc<'a, 'de> {
    de: &'a mut StrDe<'de>,
    first: bool,
}

impl<'de> SeqAccess<'de> for SeqAcc<'_, 'de> {
    type Error = Error;

    #[inline]
    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        self.de.ws();
        match self.de.peek() {
            Some(b']') => return Ok(None),
            Some(b',') if !self.first => {
                self.de.i += 1;
            }
            _ if self.first => {}
            _ => return Err(self.de.syntax()),
        }
        self.first = false;
        seed.deserialize(&mut *self.de).map(Some)
    }
}

struct MapAcc<'a, 'de> {
    de: &'a mut StrDe<'de>,
    first: bool,
}

impl<'de> MapAccess<'de> for MapAcc<'_, 'de> {
    type Error = Error;

    #[inline]
    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        let de = &mut *self.de;
        de.ws();
        match de.peek() {
            Some(b'}') => return Ok(None),
            Some(b',') if !self.first => {
                de.i += 1;
                de.ws();
            }
            _ if self.first => {}
            _ => return Err(de.syntax()),
        }
        self.first = false;
        if de.peek() != Some(b'"') {
            return Err(de.syntax());
        }
        let (at, src) = (de.i, de.src);
        let key = seed
            .deserialize(KeyDe { de: &mut *de })
            .map_err(|e| e.or_at(src, at))?;
        de.ws();
        if de.peek() != Some(b':') {
            return Err(de.syntax());
        }
        de.i += 1;
        Ok(Some(key))
    }

    #[inline]
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        seed.deserialize(&mut *self.de)
    }
}

/// A key: a string, read as the type asked for (numbers and booleans
/// from their text, for maps keyed by them).
struct KeyDe<'a, 'de> {
    de: &'a mut StrDe<'de>,
}

macro_rules! parsed_key {
    ($($method:ident: $t:ty => $visit:ident),*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            let s = match self.de.string()? {
                Str::Borrowed(s) => s,
                Str::Scratch => self.de.scratch.as_str(),
            };
            match s.parse::<$t>() {
                Ok(v) => visitor.$visit(v.into()),
                Err(_) => Err(de::Error::invalid_type(de::Unexpected::Str(s), &visitor)),
            }
        }
    )*};
}

impl<'de> Deserializer<'de> for KeyDe<'_, 'de> {
    type Error = Error;

    #[inline]
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.de.string()? {
            Str::Borrowed(s) => visitor.visit_borrowed_str(s),
            Str::Scratch => visitor.visit_str(&self.de.scratch),
        }
    }

    parsed_key! {
        deserialize_bool: bool => visit_bool,
        deserialize_i8: i8 => visit_i64,
        deserialize_i16: i16 => visit_i64,
        deserialize_i32: i32 => visit_i64,
        deserialize_i64: i64 => visit_i64,
        deserialize_i128: i128 => visit_i128,
        deserialize_u8: u8 => visit_u64,
        deserialize_u16: u16 => visit_u64,
        deserialize_u32: u32 => visit_u64,
        deserialize_u64: u64 => visit_u64,
        deserialize_u128: u128 => visit_u128,
        deserialize_f32: f32 => visit_f64,
        deserialize_f64: f64 => visit_f64
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        match self.de.string()? {
            Str::Borrowed(s) => visitor.visit_enum(s.into_deserializer()),
            Str::Scratch => {
                let s = std::mem::take(&mut self.de.scratch);
                visitor.visit_enum(s.into_deserializer())
            }
        }
    }

    forward_to_deserialize_any! {
        char str string bytes byte_buf unit unit_struct seq tuple tuple_struct
        map struct identifier ignored_any
    }
}

/// An enum written as an object with one member: `{"Variant": value}`.
struct VariantAcc<'a, 'de> {
    de: &'a mut StrDe<'de>,
}

impl<'de> EnumAccess<'de> for VariantAcc<'_, 'de> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self)> {
        if self.de.peek() != Some(b'"') {
            return Err(self.de.syntax());
        }
        let variant = seed.deserialize(KeyDe { de: &mut *self.de })?;
        self.de.ws();
        if self.de.peek() != Some(b':') {
            return Err(self.de.syntax());
        }
        self.de.i += 1;
        Ok((variant, self))
    }
}

impl<'de> VariantAccess<'de> for VariantAcc<'_, 'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        Deserialize::deserialize(self.de)
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value> {
        seed.deserialize(self.de)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value> {
        self.de.deserialize_any(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        self.de.deserialize_any(visitor)
    }
}

/// A number as `{"$__forgo_lib_json_number": "1.50"}`, for [`Item`]'s and
/// [`NumberBuf`]'s deserializers.
struct RawNumber<'de>(Option<&'de str>);

impl<'de> MapAccess<'de> for RawNumber<'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        if self.0.is_none() {
            return Ok(None);
        }
        seed.deserialize(de::value::BorrowedStrDeserializer::new(NUMBER_KEY))
            .map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let text = self.0.take().ok_or_else(|| Error::custom("no number"))?;
        seed.deserialize(de::value::BorrowedStrDeserializer::new(text))
    }
}

// ---------------------------------------------------------------------
// Deserializing a document's values
// ---------------------------------------------------------------------

fn under(seg: Seg<'_>) -> impl FnOnce(Error) -> Error + '_ {
    move |e| e.within(&Path::from(vec![seg]))
}

#[derive(Clone, Copy)]
struct Deser<'de> {
    value: Value<'de>,
    /// Numbers as their text (for [`Item`] and [`NumberBuf`]).
    raw_numbers: bool,
    /// How many arrays and objects it is in.
    depth: usize,
}

impl<'de> Deser<'de> {
    fn new(value: Value<'de>) -> Self {
        Deser {
            value,
            raw_numbers: false,
            depth: 0,
        }
    }

    /// A value inside this one (one level deeper).
    fn child(&self, value: Value<'de>) -> Self {
        Deser {
            value,
            raw_numbers: self.raw_numbers,
            depth: self.depth + 1,
        }
    }
}

impl<'de> Deserializer<'de> for Deser<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.value {
            Value::Null => visitor.visit_unit(),
            Value::Bool(b) => visitor.visit_bool(b),
            Value::Number(n) if self.raw_numbers => visitor.visit_map(RawNumber(Some(n.as_str()))),
            Value::Number(n) => visit_number(n.as_str(), visitor),
            Value::String(s) => visitor.visit_borrowed_str(s),
            Value::Array(_) | Value::Object(_) if self.depth >= DEPTH => Err(too_deep()),
            Value::Array(a) => visitor.visit_seq(Seq {
                items: a.iter(),
                next: 0,
                parent: self,
            }),
            Value::Object(o) => visitor.visit_map(Map {
                iter: o.iter(),
                pending: None,
                parent: self,
            }),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.value {
            Value::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        if name == ITEM {
            visitor.visit_newtype_struct(Deser {
                raw_numbers: true,
                ..self
            })
        } else {
            visitor.visit_newtype_struct(self)
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        match self.value {
            Value::String(s) => visitor.visit_enum(de::value::BorrowedStrDeserializer::new(s)),
            Value::Object(o) if o.len() == 1 => {
                let (variant, value) = o.iter().next().expect("one member");
                visitor
                    .visit_enum(Enum {
                        variant,
                        de: self.child(value),
                    })
                    .map_err(under(Seg::key(variant)))
            }
            other => Err(Error::new(
                ErrorKind::Type,
                format!(
                    "invalid type: {}, expected an enum (a string, or an object with one member)",
                    crate::typed::a(other.type_name())
                ),
            )),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct
        identifier
    }
}

struct Seq<'de> {
    items: ArrayIter<'de>,
    next: usize,
    /// The array's deserializer (for its children's).
    parent: Deser<'de>,
}

impl<'de> SeqAccess<'de> for Seq<'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        let Some(value) = self.items.next() else {
            return Ok(None);
        };
        let i = self.next;
        self.next += 1;
        seed.deserialize(self.parent.child(value))
            .map(Some)
            .map_err(under(Seg::Index(i)))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

struct Map<'de> {
    iter: ObjectIter<'de>,
    pending: Option<(&'de str, Value<'de>)>,
    /// The object's deserializer (for its children's).
    parent: Deser<'de>,
}

impl<'de> MapAccess<'de> for Map<'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        let Some((key, value)) = self.iter.next() else {
            return Ok(None);
        };
        self.pending = Some((key, value));
        seed.deserialize(MapKey(key))
            .map(Some)
            .map_err(under(Seg::key(key)))
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let (key, value) = self
            .pending
            .take()
            .ok_or_else(|| Error::custom("a value asked for before its key"))?;
        seed.deserialize(self.parent.child(value))
            .map_err(under(Seg::key(key)))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

/// A key of a document's object, read as the type asked for.
struct MapKey<'de>(&'de str);

macro_rules! parsed_map_key {
    ($($method:ident: $t:ty => $visit:ident),*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            match self.0.parse::<$t>() {
                Ok(v) => visitor.$visit(v.into()),
                Err(_) => Err(de::Error::invalid_type(de::Unexpected::Str(self.0), &visitor)),
            }
        }
    )*};
}

impl<'de> Deserializer<'de> for MapKey<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_borrowed_str(self.0)
    }

    parsed_map_key! {
        deserialize_bool: bool => visit_bool,
        deserialize_i8: i8 => visit_i64,
        deserialize_i16: i16 => visit_i64,
        deserialize_i32: i32 => visit_i64,
        deserialize_i64: i64 => visit_i64,
        deserialize_i128: i128 => visit_i128,
        deserialize_u8: u8 => visit_u64,
        deserialize_u16: u16 => visit_u64,
        deserialize_u32: u32 => visit_u64,
        deserialize_u64: u64 => visit_u64,
        deserialize_u128: u128 => visit_u128,
        deserialize_f32: f32 => visit_f64,
        deserialize_f64: f64 => visit_f64
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_enum(de::value::BorrowedStrDeserializer::new(self.0))
    }

    forward_to_deserialize_any! {
        char str string bytes byte_buf unit unit_struct seq tuple tuple_struct
        map struct identifier ignored_any
    }
}

struct Enum<'de> {
    variant: &'de str,
    de: Deser<'de>,
}

impl<'de> EnumAccess<'de> for Enum<'de> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self)> {
        let v = seed.deserialize(de::value::BorrowedStrDeserializer::<Error>::new(
            self.variant,
        ))?;
        Ok((v, self))
    }
}

impl<'de> VariantAccess<'de> for Enum<'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        Deserialize::deserialize(self.de)
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value> {
        seed.deserialize(self.de)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value> {
        self.de.deserialize_any(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        self.de.deserialize_any(visitor)
    }
}

// ---------------------------------------------------------------------
// Serialize and Deserialize for the crate's types
// ---------------------------------------------------------------------

impl Serialize for Value<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Value::Null => s.serialize_unit(),
            Value::Bool(b) => s.serialize_bool(*b),
            Value::Number(n) => n.serialize(s),
            Value::String(v) => s.serialize_str(v),
            Value::Array(a) => a.serialize(s),
            Value::Object(o) => o.serialize(s),
        }
    }
}

impl Serialize for Number<'_> {
    /// As the Rust number that holds it: `u64` or `i64`, or `u128` or
    /// `i128`, or else the nearest `f64`.
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        if self.is_integer() {
            if let Some(n) = self.as_u64() {
                return s.serialize_u64(n);
            }
            if let Some(n) = self.as_i64() {
                return s.serialize_i64(n);
            }
            if let Some(n) = self.as_u128() {
                return s.serialize_u128(n);
            }
            if let Some(n) = self.as_i128() {
                return s.serialize_i128(n);
            }
        }
        s.serialize_f64(self.as_f64())
    }
}

impl Serialize for Array<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(self.iter())
    }
}

impl Serialize for Object<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_map(self.iter())
    }
}

impl Serialize for Document {
    /// The document's value.
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.root().serialize(s)
    }
}

impl Serialize for NumberBuf {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.as_number().serialize(s)
    }
}

impl Serialize for Item {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Item::Null => s.serialize_unit(),
            Item::Bool(b) => s.serialize_bool(*b),
            Item::Number(n) => n.serialize(s),
            Item::String(v) => s.serialize_str(v),
            Item::Array(a) => s.collect_seq(a),
            Item::Object(o) => s.collect_map(o.iter().map(|(k, v)| (k, v))),
        }
    }
}

impl<'de> Deserialize<'de> for Item {
    /// Any value. From this crate's deserializers, numbers keep their
    /// text (`1.50`, integers past 64 bits); from others, they come as
    /// the Rust numbers those give.
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Item, D::Error> {
        d.deserialize_newtype_struct(ITEM, ItemVisitor)
    }
}

struct ItemVisitor;

impl<'de> Visitor<'de> for ItemVisitor {
    type Value = Item;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any JSON value")
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        d: D,
    ) -> std::result::Result<Item, D::Error> {
        d.deserialize_any(self)
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Item, E> {
        Ok(Item::Null)
    }

    fn visit_none<E: de::Error>(self) -> std::result::Result<Item, E> {
        Ok(Item::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, d: D) -> std::result::Result<Item, D::Error> {
        Item::deserialize(d)
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<Item, E> {
        Ok(Item::Bool(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Item, E> {
        Ok(v.into())
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Item, E> {
        Ok(v.into())
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> std::result::Result<Item, E> {
        Ok(v.into())
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> std::result::Result<Item, E> {
        Ok(v.into())
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Item, E> {
        Ok(v.into())
    }

    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Item, E> {
        Ok(Item::String(v.to_string()))
    }

    fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Item, E> {
        Ok(Item::String(v))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Item, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(item) = seq.next_element::<Item>()? {
            items.push(item);
        }
        Ok(Item::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Item, A::Error> {
        let mut members = Vec::with_capacity(map.size_hint().unwrap_or(0).min(4096));
        while let Some(key) = map.next_key::<String>()? {
            if members.is_empty() && key == NUMBER_KEY {
                let text: &str = map.next_value()?;
                return NumberBuf::parse(text)
                    .map(Item::Number)
                    .map_err(de::Error::custom);
            }
            let value = map.next_value::<Item>()?;
            members.push((key, value));
        }
        Ok(Item::Object(members))
    }
}

impl<'de> Deserialize<'de> for NumberBuf {
    /// A number. From this crate's deserializers, as written.
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<NumberBuf, D::Error> {
        match Item::deserialize(d)? {
            Item::Number(n) => Ok(n),
            other => Err(de::Error::invalid_type(
                match &other {
                    Item::String(s) => de::Unexpected::Str(s),
                    Item::Bool(b) => de::Unexpected::Bool(*b),
                    Item::Null => de::Unexpected::Unit,
                    Item::Array(_) => de::Unexpected::Seq,
                    _ => de::Unexpected::Map,
                },
                &"a number",
            )),
        }
    }
}

// ---------------------------------------------------------------------
// Serializing to JSON text
// ---------------------------------------------------------------------

/// Where serde's JSON text goes. Text that is ASCII (punctuation,
/// numbers, and strings of ASCII alone) gathers as bytes and goes into the
/// text in one checked piece when a string of other characters comes, and
/// at the end: a `String` takes bytes only checked as UTF-8, and checking
/// each number on its own costs more than writing it.
#[derive(Default)]
struct Out {
    text: String,
    ascii: Vec<u8>,
}

impl Out {
    /// `b` (ASCII).
    #[inline(always)]
    fn byte(&mut self, b: u8) {
        self.ascii.push(b);
    }

    /// `s` (ASCII).
    #[inline(always)]
    fn ascii(&mut self, s: &str) {
        self.ascii.extend_from_slice(s.as_bytes());
    }

    /// The ASCII so far, into the text. (`from_utf8` checks two words at
    /// a time; `from_utf8_lossy`, a byte at a time, so it's only the
    /// fallback for what can't happen.)
    fn flush(&mut self) {
        match std::str::from_utf8(&self.ascii) {
            Ok(ascii) => self.text.push_str(ascii),
            Err(_) => self.text.push_str(&String::from_utf8_lossy(&self.ascii)),
        }
        self.ascii.clear();
    }

    /// All of it (when all of it is ASCII, without a copy).
    fn finish(mut self) -> String {
        if self.text.is_empty() {
            return String::from_utf8(self.ascii)
                .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
        }
        self.flush();
        self.text
    }

    /// `s` as a JSON string, quoted and escaped. Its ASCII is gathered
    /// as bytes, up to a character that isn't; from there on, it goes
    /// into the text.
    fn string(&mut self, s: &str) {
        let b = s.as_bytes();
        let mut at = crate::write::plain_until::<true>(b, 0);
        if at == b.len() && b.len() <= 32 {
            if b.len() <= 16 {
                quoted(b, &mut self.ascii);
            } else {
                quoted32(b, &mut self.ascii);
            }
            return;
        }
        self.ascii.reserve(b.len() + 2);
        self.ascii.push(b'"');
        self.ascii.extend_from_slice(&b[..at]);
        while let Some(&c) = b.get(at) {
            if c >= 0x80 {
                self.flush();
                crate::write::escaped_into(&s[at..], &mut self.text);
                break;
            }
            crate::write::escape_byte(c, &mut self.ascii);
            let next = crate::write::plain_until::<true>(b, at + 1);
            self.ascii.extend_from_slice(&b[at + 1..next]);
            at = next;
        }
        self.ascii.push(b'"');
    }

    /// `n` in decimal.
    #[inline]
    fn unsigned(&mut self, n: u128) {
        if let Ok(n) = u64::try_from(n) {
            crate::write::decimal_bytes(n, &mut self.ascii);
        } else {
            let mut text = String::new();
            crate::write::unsigned(n, &mut text);
            self.ascii(&text);
        }
    }

    /// `n` in decimal.
    #[inline]
    fn signed(&mut self, n: i128) {
        if n < 0 {
            self.byte(b'-');
        }
        self.unsigned(n.unsigned_abs());
    }

    /// `x` (finite) as briefly as reads back the same.
    #[inline]
    fn float(&mut self, x: f64) {
        crate::shortest::write_bytes(x, &mut self.ascii);
    }
}

/// `b` (at most 16 bytes, plain ASCII) in quotes, onto `out`: built with
/// overlapping copies of fixed sizes, and pushed as a fixed 24 bytes then
/// cut, so no copy waits on a length known only when running.
#[inline(always)]
fn quoted(b: &[u8], out: &mut Vec<u8>) {
    let len = b.len();
    let mut q = [0u8; 24];
    q[0] = b'"';
    if len >= 8 {
        q[1..9].copy_from_slice(&b[..8]);
        q[len - 7..len + 1].copy_from_slice(&b[len - 8..]);
    } else if len >= 4 {
        q[1..5].copy_from_slice(&b[..4]);
        q[len - 3..len + 1].copy_from_slice(&b[len - 4..]);
    } else if len > 0 {
        q[1] = b[0];
        q[1 + len / 2] = b[len / 2];
        q[len] = b[len - 1];
    }
    q[len + 1] = b'"';
    let at = out.len();
    out.extend_from_slice(&q);
    out.truncate(at + len + 2);
}

/// [`quoted`], for 17 to 32 bytes.
#[inline(always)]
fn quoted32(b: &[u8], out: &mut Vec<u8>) {
    let len = b.len();
    let mut q = [0u8; 40];
    q[0] = b'"';
    q[1..17].copy_from_slice(&b[..16]);
    q[len - 15..len + 1].copy_from_slice(&b[len - 16..]);
    q[len + 1] = b'"';
    let at = out.len();
    out.extend_from_slice(&q);
    out.truncate(at + len + 2);
}

/// Writes JSON text, compact or pretty.
struct JsonSer {
    out: Out,
    pretty: bool,
    depth: usize,
}

impl JsonSer {
    /// A line break and the indentation, when pretty.
    #[inline(always)]
    fn line(&mut self) {
        if self.pretty {
            self.out.byte(b'\n');
            for _ in 0..self.depth {
                self.out.ascii("  ");
            }
        }
    }

    #[inline]
    fn open(&mut self, bracket: u8) {
        self.out.byte(bracket);
        self.depth += 1;
    }

    #[inline]
    fn close(&mut self, bracket: u8, any: bool) {
        self.depth -= 1;
        if any {
            self.line();
        }
        self.out.byte(bracket);
    }

    /// `{"variant":` (pretty: on its own line), for a variant with data.
    fn variant(&mut self, variant: &str) {
        self.open(b'{');
        self.line();
        self.out.string(variant);
        self.out.byte(b':');
        if self.pretty {
            self.out.byte(b' ');
        }
    }

    fn float(&mut self, x: f64, f32: bool) {
        if !x.is_finite() {
            self.out.ascii("null");
        } else if f32 {
            // As briefly as reads back the same `f32`.
            self.out.ascii(&format!("{:?}", x as f32));
        } else {
            self.out.float(x);
        }
    }
}

/// An array or object being written.
struct Compound<'a> {
    ser: &'a mut JsonSer,
    any: bool,
    close: u8,
    /// In a variant's object, closed after.
    variant: bool,
}

impl Compound<'_> {
    #[inline]
    fn next(&mut self) {
        if self.any {
            self.ser.out.byte(b',');
        }
        self.any = true;
        self.ser.line();
    }

    #[inline]
    fn finish(self) {
        self.ser.close(self.close, self.any);
        if self.variant {
            self.ser.close(b'}', true);
        }
    }
}

macro_rules! write_integer {
    ($($method:ident: $t:ty => $write:ident),*) => {$(
        #[inline]
        fn $method(self, v: $t) -> Result<()> {
            self.out.$write(v.into());
            Ok(())
        }
    )*};
}

impl<'a> Serializer for &'a mut JsonSer {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = Compound<'a>;
    type SerializeTuple = Compound<'a>;
    type SerializeTupleStruct = Compound<'a>;
    type SerializeTupleVariant = Compound<'a>;
    type SerializeMap = Compound<'a>;
    type SerializeStruct = Compound<'a>;
    type SerializeStructVariant = Compound<'a>;

    fn serialize_bool(self, v: bool) -> Result<()> {
        self.out.ascii(if v { "true" } else { "false" });
        Ok(())
    }

    write_integer! {
        serialize_i8: i8 => signed, serialize_i16: i16 => signed, serialize_i32: i32 => signed,
        serialize_i64: i64 => signed, serialize_i128: i128 => signed, serialize_u8: u8 => unsigned,
        serialize_u16: u16 => unsigned, serialize_u32: u32 => unsigned,
        serialize_u64: u64 => unsigned, serialize_u128: u128 => unsigned
    }

    fn serialize_f32(self, v: f32) -> Result<()> {
        self.float(f64::from(v), true);
        Ok(())
    }

    fn serialize_f64(self, v: f64) -> Result<()> {
        self.float(v, false);
        Ok(())
    }

    fn serialize_char(self, v: char) -> Result<()> {
        self.out.string(v.encode_utf8(&mut [0; 4]));
        Ok(())
    }

    fn serialize_str(self, v: &str) -> Result<()> {
        self.out.string(v);
        Ok(())
    }

    fn serialize_bytes(self, v: &[u8]) -> Result<()> {
        let mut seq = self.serialize_seq(Some(v.len()))?;
        for b in v {
            ser::SerializeSeq::serialize_element(&mut seq, b)?;
        }
        ser::SerializeSeq::end(seq)
    }

    fn serialize_none(self) -> Result<()> {
        self.serialize_unit()
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<()> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<()> {
        self.out.ascii("null");
        Ok(())
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<()> {
        self.serialize_unit()
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<()> {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<()> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<()> {
        self.variant(variant);
        value.serialize(&mut *self)?;
        self.close(b'}', true);
        Ok(())
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Compound<'a>> {
        self.open(b'[');
        Ok(Compound {
            ser: self,
            any: false,
            close: b']',
            variant: false,
        })
    }

    fn serialize_tuple(self, len: usize) -> Result<Compound<'a>> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_struct(self, _name: &'static str, len: usize) -> Result<Compound<'a>> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Compound<'a>> {
        self.variant(variant);
        self.open(b'[');
        Ok(Compound {
            ser: self,
            any: false,
            close: b']',
            variant: true,
        })
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Compound<'a>> {
        self.open(b'{');
        Ok(Compound {
            ser: self,
            any: false,
            close: b'}',
            variant: false,
        })
    }

    fn serialize_struct(self, _name: &'static str, len: usize) -> Result<Compound<'a>> {
        self.serialize_map(Some(len))
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Compound<'a>> {
        self.variant(variant);
        self.open(b'{');
        Ok(Compound {
            ser: self,
            any: false,
            close: b'}',
            variant: true,
        })
    }
}

impl ser::SerializeSeq for Compound<'_> {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        self.next();
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<()> {
        self.finish();
        Ok(())
    }
}

impl ser::SerializeTuple for Compound<'_> {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        ser::SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<()> {
        ser::SerializeSeq::end(self)
    }
}

impl ser::SerializeTupleStruct for Compound<'_> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        ser::SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<()> {
        ser::SerializeSeq::end(self)
    }
}

impl ser::SerializeTupleVariant for Compound<'_> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        ser::SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<()> {
        ser::SerializeSeq::end(self)
    }
}

impl ser::SerializeMap for Compound<'_> {
    type Ok = ();
    type Error = Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        self.next();
        key.serialize(KeySer {
            out: KeyOut::Json(&mut self.ser.out),
        })?;
        self.ser.out.byte(b':');
        if self.ser.pretty {
            self.ser.out.byte(b' ');
        }
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<()> {
        self.finish();
        Ok(())
    }
}

impl ser::SerializeStruct for Compound<'_> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<()> {
        self.next();
        self.ser.out.string(key);
        self.ser.out.byte(b':');
        if self.ser.pretty {
            self.ser.out.byte(b' ');
        }
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<()> {
        ser::SerializeMap::end(self)
    }
}

impl ser::SerializeStructVariant for Compound<'_> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<()> {
        ser::SerializeMap::serialize_key(self, key)?;
        ser::SerializeMap::serialize_value(self, value)
    }

    fn end(self) -> Result<()> {
        ser::SerializeMap::end(self)
    }
}

/// Writes a map key: a string, or a number or boolean as a string;
/// quoted and escaped as JSON writes it, or as it is.
struct KeySer<'o> {
    out: KeyOut<'o>,
}

/// Where [`KeySer`] writes: JSON text, or an item's key.
enum KeyOut<'o> {
    Json(&'o mut Out),
    Text(&'o mut String),
}

impl KeySer<'_> {
    fn text(self, v: &str) {
        match self.out {
            KeyOut::Json(out) => out.string(v),
            KeyOut::Text(text) => text.push_str(v),
        }
    }
}

#[cold]
fn not_a_key() -> Error {
    Error::new(
        ErrorKind::Type,
        "a map key must be a string (or a number, boolean or unit variant, written as one)",
    )
}

macro_rules! key_display {
    ($($method:ident: $t:ty),*) => {$(
        fn $method(self, v: $t) -> Result<()> {
            self.text(&v.to_string());
            Ok(())
        }
    )*};
}

impl Serializer for KeySer<'_> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = ser::Impossible<(), Error>;
    type SerializeTuple = ser::Impossible<(), Error>;
    type SerializeTupleStruct = ser::Impossible<(), Error>;
    type SerializeTupleVariant = ser::Impossible<(), Error>;
    type SerializeMap = ser::Impossible<(), Error>;
    type SerializeStruct = ser::Impossible<(), Error>;
    type SerializeStructVariant = ser::Impossible<(), Error>;

    fn serialize_str(self, v: &str) -> Result<()> {
        self.text(v);
        Ok(())
    }

    key_display! {
        serialize_bool: bool, serialize_i8: i8, serialize_i16: i16, serialize_i32: i32,
        serialize_i64: i64, serialize_i128: i128, serialize_u8: u8, serialize_u16: u16,
        serialize_u32: u32, serialize_u64: u64, serialize_u128: u128, serialize_char: char
    }

    fn serialize_f32(self, _v: f32) -> Result<()> {
        Err(not_a_key())
    }

    fn serialize_f64(self, _v: f64) -> Result<()> {
        Err(not_a_key())
    }

    fn serialize_bytes(self, _v: &[u8]) -> Result<()> {
        Err(not_a_key())
    }

    fn serialize_none(self) -> Result<()> {
        Err(not_a_key())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, _value: &T) -> Result<()> {
        Err(not_a_key())
    }

    fn serialize_unit(self) -> Result<()> {
        Err(not_a_key())
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<()> {
        Err(not_a_key())
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<()> {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<()> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<()> {
        Err(not_a_key())
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq> {
        Err(not_a_key())
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple> {
        Err(not_a_key())
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct> {
        Err(not_a_key())
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant> {
        Err(not_a_key())
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap> {
        Err(not_a_key())
    }

    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Self::SerializeStruct> {
        Err(not_a_key())
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant> {
        Err(not_a_key())
    }
}

// ---------------------------------------------------------------------
// Serializing to an Item
// ---------------------------------------------------------------------

/// Builds an [`Item`].
struct ItemSer;

/// An array or object being built.
struct ItemCompound {
    items: Vec<Item>,
    members: Vec<(String, Item)>,
    key: Option<String>,
    /// The variant the result is wrapped in, if any.
    variant: Option<&'static str>,
    object: bool,
}

impl ItemCompound {
    fn new(object: bool, variant: Option<&'static str>, len: Option<usize>) -> ItemCompound {
        let cap = len.unwrap_or(0).min(4096);
        ItemCompound {
            items: if object {
                Vec::new()
            } else {
                Vec::with_capacity(cap)
            },
            members: if object {
                Vec::with_capacity(cap)
            } else {
                Vec::new()
            },
            key: None,
            variant,
            object,
        }
    }

    fn finish(self) -> Item {
        let item = if self.object {
            Item::Object(self.members)
        } else {
            Item::Array(self.items)
        };
        match self.variant {
            Some(v) => Item::object([(v, item)]),
            None => item,
        }
    }
}

macro_rules! item_from {
    ($($method:ident: $t:ty),*) => {$(
        fn $method(self, v: $t) -> Result<Item> {
            Ok(v.into())
        }
    )*};
}

impl Serializer for ItemSer {
    type Ok = Item;
    type Error = Error;
    type SerializeSeq = ItemCompound;
    type SerializeTuple = ItemCompound;
    type SerializeTupleStruct = ItemCompound;
    type SerializeTupleVariant = ItemCompound;
    type SerializeMap = ItemCompound;
    type SerializeStruct = ItemCompound;
    type SerializeStructVariant = ItemCompound;

    item_from! {
        serialize_bool: bool, serialize_i8: i8, serialize_i16: i16, serialize_i32: i32,
        serialize_i64: i64, serialize_i128: i128, serialize_u8: u8, serialize_u16: u16,
        serialize_u32: u32, serialize_u64: u64, serialize_u128: u128, serialize_f32: f32,
        serialize_f64: f64, serialize_str: &str
    }

    fn serialize_char(self, v: char) -> Result<Item> {
        Ok(Item::String(v.to_string()))
    }

    fn serialize_bytes(self, v: &[u8]) -> Result<Item> {
        Ok(Item::array(v.iter().copied()))
    }

    fn serialize_none(self) -> Result<Item> {
        Ok(Item::Null)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Item> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<Item> {
        Ok(Item::Null)
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<Item> {
        Ok(Item::Null)
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<Item> {
        Ok(Item::from(variant))
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<Item> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Item> {
        Ok(Item::object([(variant, value.serialize(ItemSer)?)]))
    }

    fn serialize_seq(self, len: Option<usize>) -> Result<ItemCompound> {
        Ok(ItemCompound::new(false, None, len))
    }

    fn serialize_tuple(self, len: usize) -> Result<ItemCompound> {
        Ok(ItemCompound::new(false, None, Some(len)))
    }

    fn serialize_tuple_struct(self, _name: &'static str, len: usize) -> Result<ItemCompound> {
        Ok(ItemCompound::new(false, None, Some(len)))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<ItemCompound> {
        Ok(ItemCompound::new(false, Some(variant), Some(len)))
    }

    fn serialize_map(self, len: Option<usize>) -> Result<ItemCompound> {
        Ok(ItemCompound::new(true, None, len))
    }

    fn serialize_struct(self, _name: &'static str, len: usize) -> Result<ItemCompound> {
        Ok(ItemCompound::new(true, None, Some(len)))
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<ItemCompound> {
        Ok(ItemCompound::new(true, Some(variant), Some(len)))
    }
}

impl ser::SerializeSeq for ItemCompound {
    type Ok = Item;
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        self.items.push(value.serialize(ItemSer)?);
        Ok(())
    }

    fn end(self) -> Result<Item> {
        Ok(self.finish())
    }
}

impl ser::SerializeTuple for ItemCompound {
    type Ok = Item;
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        ser::SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Item> {
        Ok(self.finish())
    }
}

impl ser::SerializeTupleStruct for ItemCompound {
    type Ok = Item;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        ser::SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Item> {
        Ok(self.finish())
    }
}

impl ser::SerializeTupleVariant for ItemCompound {
    type Ok = Item;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        ser::SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Item> {
        Ok(self.finish())
    }
}

impl ser::SerializeMap for ItemCompound {
    type Ok = Item;
    type Error = Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        let mut text = String::new();
        key.serialize(KeySer {
            out: KeyOut::Text(&mut text),
        })?;
        self.key = Some(text);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        let key = self
            .key
            .take()
            .ok_or_else(|| Error::custom("a value without its key"))?;
        self.members.push((key, value.serialize(ItemSer)?));
        Ok(())
    }

    fn end(self) -> Result<Item> {
        Ok(self.finish())
    }
}

impl ser::SerializeStruct for ItemCompound {
    type Ok = Item;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<()> {
        self.members
            .push((key.to_string(), value.serialize(ItemSer)?));
        Ok(())
    }

    fn end(self) -> Result<Item> {
        Ok(self.finish())
    }
}

impl ser::SerializeStructVariant for ItemCompound {
    type Ok = Item;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<()> {
        ser::SerializeStruct::serialize_field(self, key, value)
    }

    fn end(self) -> Result<Item> {
        Ok(self.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Out::string` against `write::string`, and the order kept around
    /// the text it hands over.
    #[test]
    fn strings_gather_ascii_and_hand_over_the_rest() {
        let mut cases: Vec<String> = [
            "",
            "a",
            "plain ascii",
            "héllo",
            "日本語",
            "a\"b",
            "x\u{1}y",
            "é\"\n",
            "tab\tend",
            "\\",
            "naïve \"quote\" and \u{1f600}",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        for len in 0..24 {
            cases.push(('a'..='z').cycle().take(len).collect());
            for at in 0..len {
                for special in ["é", "\"", "\u{7}", "語"] {
                    let mut s = "x".repeat(len);
                    s.replace_range(at..at + 1, special);
                    cases.push(s);
                }
            }
        }
        for case in &cases {
            let mut want = String::from("[1,");
            crate::write::string(case, &mut want);
            want.push_str(",2]");
            let mut out = Out::default();
            out.ascii("[1,");
            out.string(case);
            out.ascii(",2]");
            assert_eq!(out.finish(), want, "{case:?}");
        }
        // Many strings, some not ASCII: everything in order.
        let all: Vec<&str> = cases.iter().map(String::as_str).collect();
        let mut want = String::from("[");
        for (i, case) in all.iter().enumerate() {
            if i > 0 {
                want.push(',');
            }
            crate::write::string(case, &mut want);
        }
        want.push(']');
        assert_eq!(to_string(&all).unwrap(), want);
    }

    /// Many strings not ASCII among numbers and the rest.
    #[test]
    fn writes_the_same_among_strings_not_ascii() {
        #[derive(serde::Serialize)]
        struct Row<'a> {
            name: &'a str,
            n: u64,
            x: f64,
            m: i128,
            ok: bool,
            none: Option<u8>,
        }
        let rows: Vec<Row> = (0..200)
            .map(|i| Row {
                name: if i % 2 == 0 {
                    "日本語のテキスト"
                } else {
                    "plain"
                },
                n: i * 1_000_000_007,
                x: i as f64 / 7.0,
                m: -(i as i128) << 70,
                ok: i % 3 == 0,
                none: None,
            })
            .collect();
        let mut want = String::from("[");
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                want.push(',');
            }
            want.push_str(&format!(
                r#"{{"name":"{}","n":{},"x":{:?},"m":{},"ok":{},"none":null}}"#,
                r.name, r.n, r.x, r.m, r.ok
            ));
        }
        want.push(']');
        assert_eq!(to_string(&rows).unwrap(), want);
    }

    #[test]
    fn numbers_and_keys_through_the_bytes() {
        let mut map = std::collections::BTreeMap::new();
        map.insert("ключ", vec![0.5, -1e300, 2.0]);
        map.insert("key", vec![f64::NAN, 1e-7, -0.0]);
        assert_eq!(
            to_string(&map).unwrap(),
            r#"{"key":[null,1e-7,-0.0],"ключ":[0.5,-1e300,2.0]}"#
        );
        let ints: Vec<i128> = vec![
            0,
            -1,
            9,
            10,
            i64::MIN.into(),
            u64::MAX.into(),
            i128::MIN,
            i128::MAX,
        ];
        let want: Vec<String> = ints.iter().map(|n| n.to_string()).collect();
        assert_eq!(to_string(&ints).unwrap(), format!("[{}]", want.join(",")));
        assert_eq!(to_string(&1.5f32).unwrap(), "1.5");
        assert_eq!(
            to_string_pretty(&map).unwrap(),
            "{\n  \"key\": [\n    null,\n    1e-7,\n    -0.0\n  ],\n  \"ключ\": [\n    0.5,\n    -1e300,\n    2.0\n  ]\n}"
        );
    }
}

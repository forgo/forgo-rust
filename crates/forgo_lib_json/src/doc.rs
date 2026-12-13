//! [`Document`]: a parsed JSON document, stored as an arena.
//!
//! Values live in one vector and refer to each other by index. An array's
//! items and an object's members are each one contiguous slice (a value
//! is complete when its closing bracket is read). Strings, keys and
//! numbers are byte ranges into the source text; strings with escapes are
//! decoded into a side buffer. Large objects get a hash index, built on
//! the first lookup that needs it. [`Value`], [`Array`], [`Object`] and
//! [`Number`] are borrowed views.

use crate::error::{Error, ErrorKind};
use crate::path::Seg;
use std::fmt;
use std::sync::OnceLock;

/// Text in the document: a range of the source, or of the side buffer
/// (the top bit of `end`, so a text takes 8 bytes; documents are smaller
/// than 2 GiB).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Text {
    start: u32,
    end: u32,
}

/// The bit of [`Text::end`] that marks side-buffer text.
const SIDE: u32 = 1 << 31;

/// The size a document must stay under: positions are 31-bit.
pub(crate) const MAX_LEN: usize = SIDE as usize;

impl Text {
    #[inline]
    pub(crate) fn new(start: u32, end: u32, side: bool) -> Text {
        debug_assert!(start < SIDE && end < SIDE);
        Text {
            start,
            end: end | if side { SIDE } else { 0 },
        }
    }

    #[inline]
    pub(crate) fn end(self) -> u32 {
        self.end & !SIDE
    }

    /// Text in the side buffer (it had escapes), not the source.
    #[inline]
    pub(crate) fn side(self) -> bool {
        self.end & SIDE != 0
    }
}

/// A value as the document stores it: 12 bytes. Every kind knows where
/// it is written (`at`, or its text), for errors about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    Null {
        at: u32,
    },
    Bool {
        value: bool,
        at: u32,
    },
    /// The number's text, always in the source.
    Number(Text),
    /// The string's contents (without quotes).
    String(Text),
    Array(u32),
    Object(u32),
}

/// An array: items `start..start + len` of [`Document::items`], written
/// from `at` (its `[`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArrayData {
    pub(crate) start: u32,
    pub(crate) len: u32,
    pub(crate) at: u32,
}

/// An object: members `start..start + len` of [`Document::members`],
/// written from `at` (its `{`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ObjectData {
    pub(crate) start: u32,
    pub(crate) len: u32,
    pub(crate) at: u32,
}

/// A key and its value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Member {
    pub(crate) key: Text,
    pub(crate) node: u32,
}

/// Where each part of a document is written, recorded by a parse for an
/// edit.
#[derive(Clone, Debug, Default)]
pub(crate) struct Spans {
    /// Per node: the range of its text (a string's quotes included).
    pub(crate) node: Vec<(u32, u32)>,
    /// Per member (as [`Document::members`]): where its key's opening
    /// quote is.
    pub(crate) key: Vec<u32>,
}

/// Objects with more members than this get a hash index for lookups.
const INDEX_FROM: u32 = 16;

/// A parsed JSON document: its text and its values.
///
/// ```
/// use forgo_lib_json::Document;
///
/// let doc = Document::parse(r#"{"name": "demo", "tags": ["a", "b"], "port": 8080}"#)?;
/// assert_eq!(doc.get_as::<&str>("name")?, "demo");
/// assert_eq!(doc.get_as::<Vec<String>>("tags")?, ["a", "b"]);
/// assert_eq!(doc.get_as::<u16>("port")?, 8080);
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
pub struct Document {
    /// The text (shared by the parts of a [`Lines`](crate::Lines)).
    pub(crate) src: std::sync::Arc<str>,
    pub(crate) side: String,
    pub(crate) nodes: Vec<Node>,
    pub(crate) arrays: Vec<ArrayData>,
    pub(crate) items: Vec<u32>,
    pub(crate) objects: Vec<ObjectData>,
    pub(crate) members: Vec<Member>,
    pub(crate) root: u32,
    /// Hash indexes of large objects, built on the first lookup in one.
    pub(crate) index: OnceLock<Indexes>,
    /// The file it was read from ([`Document::read`]), for errors.
    pub(crate) file: Option<std::sync::Arc<std::path::Path>>,
    /// The options it was parsed with, to parse it again after an edit.
    pub(crate) options: crate::ParseOptions,
    /// Where its parts are, once it has been edited.
    pub(crate) spans: Option<Box<Spans>>,
    /// The lines and bytes before its text in a larger one (a line read
    /// by a [`LineReader`](crate::LineReader), a value of
    /// [`Document::parse_many`]), and the characters before it on its
    /// first line, for positions in errors.
    pub(crate) base: (usize, usize, usize),
}

impl Clone for Document {
    fn clone(&self) -> Document {
        Document {
            src: self.src.clone(),
            side: self.side.clone(),
            nodes: self.nodes.clone(),
            arrays: self.arrays.clone(),
            items: self.items.clone(),
            objects: self.objects.clone(),
            members: self.members.clone(),
            root: self.root,
            index: OnceLock::new(),
            file: self.file.clone(),
            options: self.options,
            spans: self.spans.clone(),
            base: self.base,
        }
    }
}

/// Open-addressing tables over large objects' members (member index + 1;
/// 0 is empty), by object.
#[derive(Debug, Default)]
pub(crate) struct Indexes {
    /// Per object: its table's range in `slots`, or empty.
    tables: Vec<(u32, u32)>,
    slots: Vec<u32>,
}

/// FNV-1a: small and fast for short keys.
#[inline]
fn hash(key: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in key {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

impl Document {
    /// The text of `t`.
    #[inline]
    pub(crate) fn text(&self, t: Text) -> &str {
        let range = t.start as usize..t.end() as usize;
        if t.side() {
            &self.side[range]
        } else {
            &self.src[range]
        }
    }

    /// String `t` as written in the text, quotes and all, if it is
    /// there as it reads (it had no escapes). JSON's rules leave such a
    /// string nothing to escape when written again.
    #[inline]
    pub(crate) fn as_written(&self, t: Text) -> Option<&str> {
        if t.side() {
            return None;
        }
        let quoted = &self.src[t.start as usize - 1..t.end() as usize + 1];
        debug_assert!(quoted.starts_with('"') && quoted.ends_with('"'));
        Some(quoted)
    }

    /// The view of node `n`.
    #[inline]
    pub(crate) fn value(&self, n: u32) -> Value<'_> {
        match self.nodes[n as usize] {
            Node::Null { .. } => Value::Null,
            Node::Bool { value, .. } => Value::Bool(value),
            Node::Number(t) => Value::Number(Number(self.text(t))),
            Node::String(t) => Value::String(self.text(t)),
            Node::Array(id) => Value::Array(Array { doc: self, id }),
            Node::Object(id) => Value::Object(Object { doc: self, id }),
        }
    }

    /// Where node `n` is written: its first byte (a string's quote).
    pub(crate) fn node_offset(&self, n: u32) -> usize {
        (match self.nodes[n as usize] {
            Node::Null { at } | Node::Bool { at, .. } => at,
            Node::Number(t) => t.start,
            // Strings with escapes are in the side buffer: their position
            // isn't kept.
            Node::String(t) if t.side() => return usize::MAX,
            Node::String(t) => t.start.saturating_sub(1),
            Node::Array(id) => self.arrays[id as usize].at,
            Node::Object(id) => self.objects[id as usize].at,
        }) as usize
    }

    pub(crate) fn items_of(&self, id: u32) -> &[u32] {
        let a = self.arrays[id as usize];
        &self.items[a.start as usize..(a.start + a.len) as usize]
    }

    pub(crate) fn members_of(&self, id: u32) -> &[Member] {
        let o = self.objects[id as usize];
        &self.members[o.start as usize..(o.start + o.len) as usize]
    }

    /// The member for `key` in object `id`: the last, if it repeats.
    #[inline]
    fn find(&self, id: u32, key: &str) -> Option<&Member> {
        self.find_index(id, key).map(|m| &self.members[m])
    }

    /// The index in [`Document::members`] of the member for `key` in
    /// object `id`: the last, if it repeats.
    pub(crate) fn find_index(&self, id: u32, key: &str) -> Option<usize> {
        let o = self.objects[id as usize];
        if o.len <= INDEX_FROM {
            return self
                .members_of(id)
                .iter()
                .rposition(|m| self.text(m.key) == key)
                .map(|i| o.start as usize + i);
        }
        let index = self.index.get_or_init(|| self.build_indexes());
        let (start, len) = index.tables[id as usize];
        let slots = &index.slots[start as usize..(start + len) as usize];
        let mask = slots.len() - 1;
        let mut i = hash(key.as_bytes()) as usize & mask;
        loop {
            match slots[i] {
                0 => return None,
                m => {
                    let member = &self.members[m as usize - 1];
                    if self.text(member.key) == key {
                        return Some(m as usize - 1);
                    }
                }
            }
            i = (i + 1) & mask;
        }
    }

    #[cold]
    fn build_indexes(&self) -> Indexes {
        let mut index = Indexes {
            tables: vec![(0, 0); self.objects.len()],
            slots: Vec::new(),
        };
        for (id, o) in self.objects.iter().enumerate() {
            if o.len <= INDEX_FROM {
                continue;
            }
            let cap = (2 * o.len as usize).next_power_of_two();
            let start = index.slots.len();
            index.slots.resize(start + cap, 0);
            let slots = &mut index.slots[start..];
            // Later members win: insert in order, replacing equal keys.
            for m in o.start..o.start + o.len {
                let key = self.text(self.members[m as usize].key);
                let mut i = hash(key.as_bytes()) as usize & (cap - 1);
                loop {
                    match slots[i] {
                        0 => {
                            slots[i] = m + 1;
                            break;
                        }
                        n if self.text(self.members[n as usize - 1].key) == key => {
                            slots[i] = m + 1;
                            break;
                        }
                        _ => i = (i + 1) & (cap - 1),
                    }
                }
            }
            index.tables[id] = (start as u32, cap as u32);
        }
        index
    }

    /// The document's root value.
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let doc = Document::parse("[1, 2, 3]")?;
    /// assert_eq!(doc.root().as_array().map(|a| a.len()), Some(3));
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    #[inline]
    pub fn root(&self) -> Value<'_> {
        self.value(self.root)
    }

    /// The document's text, which error positions index: as it was
    /// parsed, with any edits made since. `to_string()` gives the same.
    #[inline]
    pub fn source(&self) -> &str {
        &self.src
    }

    /// `e` (about the value at its path from `start`, an object or array
    /// node) with where that value is written, and the document's file.
    pub(crate) fn tag_from(&self, start: Node, e: Error) -> Error {
        let e = self.locate(start, e);
        match &self.file {
            Some(f) if e.file().is_none() => e.with_file(f.to_path_buf()),
            _ => e,
        }
    }

    /// `e` with where the value at its path from `start` is written. An
    /// error that has a position, or whose path doesn't lead to a value,
    /// is returned as it is.
    #[cold]
    fn locate(&self, start: Node, e: Error) -> Error {
        let Some(path) = e.path().filter(|_| e.offset().is_none()) else {
            return e;
        };
        let mut node = start;
        let mut n = None;
        for seg in path.segments() {
            let next = match (seg, node) {
                (Seg::Key(k), Node::Object(id)) => Object { doc: self, id }.node(k),
                (Seg::Index(i), Node::Array(id)) => self.items_of(id).get(*i).copied(),
                _ => None,
            };
            let Some(next) = next else {
                return e;
            };
            n = Some(next);
            node = self.nodes[next as usize];
        }
        let at = match n {
            Some(n) => self.node_offset(n),
            None => match start {
                Node::Object(id) => self.objects[id as usize].at as usize,
                Node::Array(id) => self.arrays[id as usize].at as usize,
                _ => usize::MAX,
            },
        };
        if at == usize::MAX {
            e
        } else {
            e.or_at(&self.src, at).shifted(self.base)
        }
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.root(), f)
    }
}

impl fmt::Display for Document {
    /// The document's text, as it was parsed, with any edits made since
    /// ([`Document::source`]). For the value as compact JSON, write its
    /// root (`doc.root().to_string()`); `{:#}` writes the root pretty.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() {
            fmt::Display::fmt(&self.root(), f)
        } else {
            f.write_str(&self.src)
        }
    }
}

impl PartialEq for Document {
    /// Equal values (see [`Value`]'s `==`); the text's layout, and its
    /// comments, don't count.
    fn eq(&self, other: &Document) -> bool {
        self.root() == other.root()
    }
}

// ---------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------

/// A value in a [`Document`].
///
/// `==` compares values: numbers by what they are (`1`, `1.0` and `1e0`
/// are equal), objects by their keys and values in any order.
#[derive(Clone, Copy)]
pub enum Value<'a> {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number, kept as written.
    Number(Number<'a>),
    /// A string (escapes decoded).
    String(&'a str),
    /// An array.
    Array(Array<'a>),
    /// An object.
    Object(Object<'a>),
}

impl<'a> Value<'a> {
    /// `null`, `boolean`, `number`, `string`, `array` or `object`.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        }
    }

    /// Whether this is `null`.
    #[inline]
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    /// The boolean, if this is one.
    #[inline]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The string, if this is one.
    #[inline]
    pub fn as_str(&self) -> Option<&'a str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    /// The number, if this is one.
    #[inline]
    pub fn as_number(&self) -> Option<Number<'a>> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// The number as an `i64`, if it is an integer that fits.
    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        self.as_number()?.as_i64()
    }

    /// The number as a `u64`, if it is an integer that fits.
    #[inline]
    pub fn as_u64(&self) -> Option<u64> {
        self.as_number()?.as_u64()
    }

    /// The number as an `f64` (the nearest one).
    #[inline]
    pub fn as_f64(&self) -> Option<f64> {
        self.as_number().map(|n| n.as_f64())
    }

    /// The array, if this is one.
    #[inline]
    pub fn as_array(&self) -> Option<Array<'a>> {
        match self {
            Value::Array(a) => Some(*a),
            _ => None,
        }
    }

    /// The object, if this is one.
    #[inline]
    pub fn as_object(&self) -> Option<Object<'a>> {
        match self {
            Value::Object(o) => Some(*o),
            _ => None,
        }
    }
}

impl PartialEq for Value<'_> {
    fn eq(&self, other: &Value<'_>) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Array(a), Value::Array(b)) => a == b,
            (Value::Object(a), Value::Object(b)) => a == b,
            _ => false,
        }
    }
}

impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => f.write_str("null"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Number(n) => f.write_str(n.as_str()),
            Value::String(s) => write!(f, "{s:?}"),
            Value::Array(a) => fmt::Debug::fmt(a, f),
            Value::Object(o) => fmt::Debug::fmt(o, f),
        }
    }
}

impl fmt::Display for Value<'_> {
    /// The value as compact JSON, numbers as written; with `{:#}`,
    /// pretty, indented by two spaces.
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let doc = Document::parse(r#"{"a": [1, 2], "b": {}}"#)?;
    /// assert_eq!(doc.root().to_string(), r#"{"a":[1,2],"b":{}}"#);
    /// assert_eq!(format!("{:#}", doc.root()), "{\n  \"a\": [\n    1,\n    2\n  ],\n  \"b\": {}\n}");
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        match self {
            Value::Array(a) if !f.alternate() => crate::write::compact_array(a.doc, a.id, &mut out),
            Value::Object(o) if !f.alternate() => {
                crate::write::compact_object(o.doc, o.id, &mut out)
            }
            _ => {
                let layout = if f.alternate() {
                    crate::write::Layout::PRETTY
                } else {
                    crate::write::Layout::COMPACT
                };
                crate::write::write(crate::write::Tree::Value(*self), &mut out, &layout);
            }
        }
        f.write_str(&out)
    }
}

/// A number, kept as written: read it as the type you need.
///
/// ```
/// use forgo_lib_json::Document;
///
/// let doc = Document::parse("[18446744073709551615, -1, 2.5, 1e400]")?;
/// let n = |i: usize| doc.root().as_array().unwrap().get(i).unwrap().as_number().unwrap();
/// assert_eq!(n(0).as_u64(), Some(u64::MAX));
/// assert_eq!(n(0).as_i64(), None);
/// assert_eq!(n(1).as_i64(), Some(-1));
/// assert_eq!(n(2).as_f64(), 2.5);
/// assert!(n(3).as_f64().is_infinite());
/// assert_eq!(n(3).as_str(), "1e400");
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
#[derive(Clone, Copy)]
pub struct Number<'a>(&'a str);

impl<'a> Number<'a> {
    /// The number with this text (valid JSON).
    #[inline]
    pub(crate) fn new(text: &'a str) -> Number<'a> {
        Number(text)
    }

    /// The number as written.
    #[inline]
    pub fn as_str(&self) -> &'a str {
        self.0
    }

    /// Whether it is written as an integer (no fraction or exponent).
    #[inline]
    pub fn is_integer(&self) -> bool {
        !self.0.bytes().any(|b| matches!(b, b'.' | b'e' | b'E'))
    }

    /// The number as an `i64`, if it is an integer that fits.
    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        match crate::num::integer(self.0.as_bytes())? {
            (false, n) => i64::try_from(n).ok(),
            (true, n) if n <= i64::MAX as u64 + 1 => Some((n as i64).wrapping_neg()),
            (true, _) => None,
        }
    }

    /// The number as a `u64`, if it is an integer that fits.
    #[inline]
    pub fn as_u64(&self) -> Option<u64> {
        match crate::num::integer(self.0.as_bytes())? {
            (false, n) => Some(n),
            (true, _) => None,
        }
    }

    /// The number as an `i128`, if it is an integer that fits.
    #[inline]
    pub fn as_i128(&self) -> Option<i128> {
        match crate::num::integer(self.0.as_bytes()) {
            Some((negative, n)) => Some(if negative {
                -i128::from(n)
            } else {
                i128::from(n)
            }),
            // Past 64 bits (or not an integer).
            None if self.is_integer() => self.0.parse().ok(),
            None => None,
        }
    }

    /// The number as a `u128`, if it is an integer that fits.
    #[inline]
    pub fn as_u128(&self) -> Option<u128> {
        match crate::num::integer(self.0.as_bytes()) {
            Some((false, n)) => Some(u128::from(n)),
            Some((true, _)) => None,
            None if self.is_integer() => self.0.parse().ok(),
            None => None,
        }
    }

    /// The nearest `f64` (correctly rounded; infinite past its range).
    #[inline]
    pub fn as_f64(&self) -> f64 {
        crate::num::parse_f64(self.0)
    }
}

impl PartialEq for Number<'_> {
    /// Equal values: `1`, `1.0` and `1e0` are equal.
    fn eq(&self, other: &Number<'_>) -> bool {
        if self.0 == other.0 {
            return true;
        }
        match (self.as_i128(), other.as_i128()) {
            (Some(a), Some(b)) => a == b,
            _ => self.as_f64() == other.as_f64(),
        }
    }
}

impl fmt::Debug for Number<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl fmt::Display for Number<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// An array in a [`Document`].
#[derive(Clone, Copy)]
pub struct Array<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) id: u32,
}

impl<'a> Array<'a> {
    /// How many items it has.
    #[inline]
    pub fn len(&self) -> usize {
        self.doc.arrays[self.id as usize].len as usize
    }

    /// Whether it has no items.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The item at `index`.
    #[inline]
    pub fn get(&self, index: usize) -> Option<Value<'a>> {
        self.doc
            .items_of(self.id)
            .get(index)
            .map(|&n| self.doc.value(n))
    }

    /// The items, in order. (`for item in array` does the same.)
    #[inline]
    pub fn iter(&self) -> ArrayIter<'a> {
        ArrayIter {
            doc: self.doc,
            items: self.doc.items_of(self.id).iter(),
        }
    }
}

impl PartialEq for Array<'_> {
    fn eq(&self, other: &Array<'_>) -> bool {
        self.len() == other.len() && self.iter().zip(other.iter()).all(|(a, b)| a == b)
    }
}

impl fmt::Debug for Array<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<'a> IntoIterator for Array<'a> {
    type Item = Value<'a>;
    type IntoIter = ArrayIter<'a>;

    #[inline]
    fn into_iter(self) -> ArrayIter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &Array<'a> {
    type Item = Value<'a>;
    type IntoIter = ArrayIter<'a>;

    #[inline]
    fn into_iter(self) -> ArrayIter<'a> {
        self.iter()
    }
}

/// The items of an [`Array`].
#[derive(Clone)]
pub struct ArrayIter<'a> {
    doc: &'a Document,
    items: std::slice::Iter<'a, u32>,
}

impl<'a> Iterator for ArrayIter<'a> {
    type Item = Value<'a>;

    #[inline]
    fn next(&mut self) -> Option<Value<'a>> {
        self.items.next().map(|&n| self.doc.value(n))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.items.size_hint()
    }
}

impl DoubleEndedIterator for ArrayIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.items.next_back().map(|&n| self.doc.value(n))
    }
}

impl ExactSizeIterator for ArrayIter<'_> {}

/// An object in a [`Document`]: its members in the order written. A key
/// that repeats keeps every member; [`Object::get`] finds the last, as
/// most JSON readers do.
#[derive(Clone, Copy)]
pub struct Object<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) id: u32,
}

impl<'a> Object<'a> {
    /// How many members it has.
    #[inline]
    pub fn len(&self) -> usize {
        self.doc.objects[self.id as usize].len as usize
    }

    /// Whether it has no members.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The value of `key` (the last member with it).
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let doc = Document::parse(r#"{"a": 1, "b": 2, "a": 3}"#)?;
    /// let o = doc.root().as_object().unwrap();
    /// assert_eq!(o.get("a").and_then(|v| v.as_i64()), Some(3));
    /// assert_eq!(o.len(), 3);
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    #[inline]
    pub fn get(&self, key: &str) -> Option<Value<'a>> {
        self.doc.find(self.id, key).map(|m| self.doc.value(m.node))
    }

    /// The node of `key`'s value.
    #[inline]
    pub(crate) fn node(&self, key: &str) -> Option<u32> {
        self.doc.find(self.id, key).map(|m| m.node)
    }

    /// Whether `key` is there.
    #[inline]
    pub fn contains_key(&self, key: &str) -> bool {
        self.doc.find(self.id, key).is_some()
    }

    /// The keys and values, in the order written. (`for (key, value) in
    /// object` does the same.)
    #[inline]
    pub fn iter(&self) -> ObjectIter<'a> {
        ObjectIter {
            doc: self.doc,
            members: self.doc.members_of(self.id).iter(),
        }
    }

    /// The keys, in the order written.
    #[inline]
    pub fn keys(&self) -> impl ExactSizeIterator<Item = &'a str> + DoubleEndedIterator + 'a {
        self.iter().map(|(k, _)| k)
    }

    /// The values, in the order written.
    #[inline]
    pub fn values(&self) -> impl ExactSizeIterator<Item = Value<'a>> + DoubleEndedIterator + 'a {
        self.iter().map(|(_, v)| v)
    }
}

impl PartialEq for Object<'_> {
    /// The same keys with equal values, in any order (a repeated key
    /// counts by its last value).
    fn eq(&self, other: &Object<'_>) -> bool {
        let distinct = |o: &Object<'_>| {
            o.iter()
                .enumerate()
                .filter(|(i, (k, _))| !o.keys().skip(i + 1).any(|later| later == *k))
                .count()
        };
        distinct(self) == distinct(other)
            && self
                .iter()
                .all(|(k, _)| self.get(k).is_some_and(|v| other.get(k) == Some(v)))
    }
}

impl fmt::Debug for Object<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<'a> IntoIterator for Object<'a> {
    type Item = (&'a str, Value<'a>);
    type IntoIter = ObjectIter<'a>;

    #[inline]
    fn into_iter(self) -> ObjectIter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &Object<'a> {
    type Item = (&'a str, Value<'a>);
    type IntoIter = ObjectIter<'a>;

    #[inline]
    fn into_iter(self) -> ObjectIter<'a> {
        self.iter()
    }
}

/// The members of an [`Object`].
#[derive(Clone)]
pub struct ObjectIter<'a> {
    doc: &'a Document,
    members: std::slice::Iter<'a, Member>,
}

impl<'a> Iterator for ObjectIter<'a> {
    type Item = (&'a str, Value<'a>);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.members
            .next()
            .map(|m| (self.doc.text(m.key), self.doc.value(m.node)))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.members.size_hint()
    }
}

impl DoubleEndedIterator for ObjectIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.members
            .next_back()
            .map(|m| (self.doc.text(m.key), self.doc.value(m.node)))
    }
}

impl ExactSizeIterator for ObjectIter<'_> {}

/// An error that no value is of the type asked for.
pub(crate) fn expected(what: &str, found: &Value<'_>) -> Error {
    Error::new(
        ErrorKind::Type,
        format!(
            "expected {what}, found {}",
            crate::typed::a(found.type_name())
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_exactly() {
        // Integers, at the edges of each type.
        for (text, i, u) in [
            ("0", Some(0), Some(0)),
            ("-0", Some(0), None),
            ("9223372036854775807", Some(i64::MAX), Some(i64::MAX as u64)),
            ("-9223372036854775808", Some(i64::MIN), None),
            ("9223372036854775808", None, Some(1 << 63)),
            ("-9223372036854775809", None, None),
            ("18446744073709551615", None, Some(u64::MAX)),
            ("18446744073709551616", None, None),
            ("1.0", None, None),
            ("1e2", None, None),
        ] {
            let n = Number(text);
            assert_eq!((n.as_i64(), n.as_u64()), (i, u), "{text}");
            assert_eq!(n.as_i128(), text.parse().ok(), "{text}");
        }
        assert_eq!(
            Number("-170141183460469231731687303715884105728").as_i128(),
            Some(i128::MIN)
        );
    }

    #[test]
    fn records_are_small() {
        use std::mem::size_of;
        assert_eq!(size_of::<Text>(), 8);
        assert_eq!(size_of::<Node>(), 12);
        assert_eq!(size_of::<Member>(), 12);
    }
}

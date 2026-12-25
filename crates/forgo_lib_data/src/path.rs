//! [`Path`]: where a value is in a document: `compilerOptions.paths`,
//! `dependencies."@types/node"`, `items[0].*`. forgo_lib_json,
//! forgo_lib_toml and forgo_lib_yaml all take it.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

/// One step of a [`Path`].
///
/// ```
/// use forgo_lib_data::{Path, Seg};
///
/// let path = Path::parse("bin[1].name")?;
/// assert_eq!(path.segments(), [Seg::key("bin"), Seg::Index(1), Seg::key("name")]);
/// # Ok::<(), forgo_lib_data::PathError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Seg<'a> {
    /// The value of this key in an object.
    Key(Cow<'a, str>),
    /// The item at this index in an array.
    Index(usize),
    /// Every value of an object, or every item of an array (`*`).
    Wildcard,
}

impl<'a> Seg<'a> {
    /// A key step.
    pub fn key(key: impl Into<Cow<'a, str>>) -> Seg<'a> {
        Seg::Key(key.into())
    }

    /// The same step, owning its key.
    pub fn into_owned(self) -> Seg<'static> {
        match self {
            Seg::Key(k) => Seg::Key(Cow::Owned(k.into_owned())),
            Seg::Index(i) => Seg::Index(i),
            Seg::Wildcard => Seg::Wildcard,
        }
    }
}

impl<'a> From<&'a str> for Seg<'a> {
    fn from(key: &'a str) -> Seg<'a> {
        Seg::Key(Cow::Borrowed(key))
    }
}

impl<'a> From<&'a String> for Seg<'a> {
    fn from(key: &'a String) -> Seg<'a> {
        Seg::Key(Cow::Borrowed(key))
    }
}

impl From<String> for Seg<'static> {
    fn from(key: String) -> Seg<'static> {
        Seg::Key(Cow::Owned(key))
    }
}

impl From<usize> for Seg<'_> {
    fn from(index: usize) -> Self {
        Seg::Index(index)
    }
}

/// Where a value is: keys of objects, indexes of arrays, and wildcards,
/// from the root.
///
/// Keys joined by dots, with `[N]` for an index and `*` for every value
/// of an object or item of an array: `compilerOptions.strict`,
/// `dependencies."@types/node"`, `scripts.*`. Keys are bare
/// (`A-Za-z0-9_-`) or quoted, `"basic"` (with escapes) or `'literal'`;
/// spaces around the dots are allowed. The empty path is the root. The
/// syntax is forgo_lib_toml's and forgo_lib_yaml's.
///
/// Every method that takes a path takes a string in this syntax, or keys
/// as they are, with no syntax: `["package", "version"]`, or steps
/// (`[Seg::key("bin"), Seg::Index(0)]`); see [`IntoPath`].
///
/// ```
/// use forgo_lib_data::Path;
///
/// let path = Path::parse(r#"dependencies."my.crate".features[0]"#)?;
/// assert_eq!(path.len(), 4);
/// assert_eq!(path.to_string(), r#"dependencies."my.crate".features[0]"#);
/// assert!(Path::parse("a..b").is_err());
/// # Ok::<(), forgo_lib_data::PathError>(())
/// ```
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Path<'a> {
    segs: Segs<'a>,
}

impl fmt::Debug for Path<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Path").field(&self.segs.as_slice()).finish()
    }
}

/// Up to four steps inline, so most paths (`dependencies.serde.version`)
/// cost no allocation; more go to the heap.
#[derive(Clone)]
enum Segs<'a> {
    Inline(u8, [Seg<'a>; INLINE]),
    Heap(Vec<Seg<'a>>),
}

const INLINE: usize = 4;

impl<'a> Segs<'a> {
    fn as_slice(&self) -> &[Seg<'a>] {
        match self {
            Segs::Inline(n, a) => &a[..*n as usize],
            Segs::Heap(v) => v,
        }
    }

    fn push(&mut self, seg: Seg<'a>) {
        let mut spilled = match self {
            Segs::Inline(n, a) if (*n as usize) < INLINE => {
                a[*n as usize] = seg;
                *n += 1;
                return;
            }
            Segs::Inline(_, a) => {
                let mut v = Vec::with_capacity(INLINE * 2);
                v.extend(a.iter_mut().map(|x| std::mem::replace(x, Seg::Index(0))));
                v
            }
            Segs::Heap(v) => {
                v.push(seg);
                return;
            }
        };
        spilled.push(seg);
        *self = Segs::Heap(spilled);
    }

    fn pop(&mut self) -> Option<Seg<'a>> {
        match self {
            Segs::Inline(0, _) => None,
            Segs::Inline(n, a) => {
                *n -= 1;
                Some(std::mem::replace(&mut a[*n as usize], Seg::Index(0)))
            }
            Segs::Heap(v) => v.pop(),
        }
    }

    fn into_vec(self) -> Vec<Seg<'a>> {
        match self {
            Segs::Inline(n, a) => a.into_iter().take(n as usize).collect(),
            Segs::Heap(v) => v,
        }
    }
}

impl Default for Segs<'_> {
    fn default() -> Self {
        Segs::Inline(
            0,
            [Seg::Index(0), Seg::Index(0), Seg::Index(0), Seg::Index(0)],
        )
    }
}

impl PartialEq for Segs<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for Segs<'_> {}

impl std::hash::Hash for Segs<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_slice().hash(state);
    }
}

impl<'a> FromIterator<Seg<'a>> for Segs<'a> {
    fn from_iter<I: IntoIterator<Item = Seg<'a>>>(iter: I) -> Self {
        let mut s = Segs::default();
        for seg in iter {
            s.push(seg);
        }
        s
    }
}

impl<'a> Path<'a> {
    /// The root (no steps).
    pub fn root() -> Path<'a> {
        Path {
            segs: Segs::default(),
        }
    }

    /// Reads a path written in the syntax above. Bare keys and quoted keys
    /// without escapes borrow from `text`.
    ///
    /// # Errors
    ///
    /// [`PathError`] when `text` isn't a path, saying where.
    pub fn parse(text: &'a str) -> Result<Path<'a>, PathError> {
        Parser { text, at: 0 }.path()
    }

    /// The steps.
    pub fn segments(&self) -> &[Seg<'a>] {
        self.segs.as_slice()
    }

    /// How many steps.
    pub fn len(&self) -> usize {
        self.segs.as_slice().len()
    }

    /// Whether this is the root (no steps).
    pub fn is_empty(&self) -> bool {
        self.segs.as_slice().is_empty()
    }

    /// Whether a step is a wildcard (the path can match many values).
    pub fn has_wildcard(&self) -> bool {
        self.segs.as_slice().contains(&Seg::Wildcard)
    }

    /// Adds a step at the end.
    pub fn push(&mut self, seg: impl Into<Seg<'a>>) {
        self.segs.push(seg.into());
    }

    /// Removes the last step, and returns it.
    pub fn pop(&mut self) -> Option<Seg<'a>> {
        self.segs.pop()
    }

    /// The path with a step added at the end.
    pub fn join(mut self, seg: impl Into<Seg<'a>>) -> Path<'a> {
        self.push(seg);
        self
    }

    /// The last step's key, if it is a key: in a format's `select` over
    /// the values of an object, the name of each one.
    ///
    /// ```
    /// use forgo_lib_data::Path;
    ///
    /// assert_eq!(Path::parse("dependencies.serde")?.last_key(), Some("serde"));
    /// assert_eq!(Path::parse("bin[0]")?.last_key(), None);
    /// # Ok::<(), forgo_lib_data::PathError>(())
    /// ```
    pub fn last_key(&self) -> Option<&str> {
        match self.segs.as_slice().last()? {
            Seg::Key(k) => Some(k),
            _ => None,
        }
    }

    /// The path without its last step (`None` for the root).
    pub fn parent(&self) -> Option<Path<'a>> {
        let (_, rest) = self.segs.as_slice().split_last()?;
        Some(Path {
            segs: rest.iter().cloned().collect(),
        })
    }

    /// The same path, owning its keys.
    pub fn into_owned(self) -> Path<'static> {
        Path {
            segs: self
                .segs
                .into_vec()
                .into_iter()
                .map(Seg::into_owned)
                .collect(),
        }
    }
}

impl<'a> From<Vec<Seg<'a>>> for Path<'a> {
    fn from(segs: Vec<Seg<'a>>) -> Path<'a> {
        Path {
            segs: segs.into_iter().collect(),
        }
    }
}

impl<'a> FromIterator<Seg<'a>> for Path<'a> {
    fn from_iter<I: IntoIterator<Item = Seg<'a>>>(iter: I) -> Path<'a> {
        Path {
            segs: iter.into_iter().collect(),
        }
    }
}

impl<'a> IntoIterator for Path<'a> {
    type Item = Seg<'a>;
    type IntoIter = std::vec::IntoIter<Seg<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.segs.into_vec().into_iter()
    }
}

impl FromStr for Path<'static> {
    type Err = PathError;

    fn from_str(text: &str) -> Result<Path<'static>, PathError> {
        Path::parse(text).map(Path::into_owned)
    }
}

impl fmt::Display for Path<'_> {
    /// The path in the syntax [`Path::parse`] reads back; the root is the
    /// empty string.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        for (i, seg) in self.segs.as_slice().iter().enumerate() {
            match seg {
                Seg::Key(k) => {
                    if i > 0 {
                        out.push('.');
                    }
                    key(&mut out, k);
                }
                Seg::Index(n) => {
                    out.push('[');
                    out.push_str(&n.to_string());
                    out.push(']');
                }
                Seg::Wildcard => {
                    if i > 0 {
                        out.push('.');
                    }
                    out.push('*');
                }
            }
        }
        f.write_str(&out)
    }
}

/// Anything a method can take as a path:
///
/// - a string (`&str` or `String`), read in the [`Path`] syntax: `"package.version"`,
///   `"bin[0].name"`, `"target.*.dependencies"`;
/// - keys as they are, with no syntax: `["package", "version"]`, a slice
///   or a `Vec` of `&str` or `String` (so a key may contain dots);
/// - an index (`0`), steps (`[Seg::key("bin"), Seg::Index(0)]`), or a
///   [`Path`].
pub trait IntoPath<'a> {
    /// The path.
    ///
    /// # Errors
    ///
    /// [`PathError`] when a string isn't a path.
    fn into_path(self) -> Result<Path<'a>, PathError>;
}

impl<'a> IntoPath<'a> for &'a str {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Path::parse(self)
    }
}

impl<'a> IntoPath<'a> for &'a String {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Path::parse(self)
    }
}

impl<'a> IntoPath<'a> for String {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Path::parse(&self).map(Path::into_owned)
    }
}

impl<'a, const N: usize> IntoPath<'a> for [&'a str; N] {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.into_iter().map(Seg::from).collect())
    }
}

impl<'a, const N: usize> IntoPath<'a> for &[&'a str; N] {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.iter().map(|&k| Seg::from(k)).collect())
    }
}

impl<'a> IntoPath<'a> for &[&'a str] {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.iter().map(|&k| Seg::from(k)).collect())
    }
}

impl<'a> IntoPath<'a> for &Vec<&'a str> {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.iter().map(|&k| Seg::from(k)).collect())
    }
}

impl<'a> IntoPath<'a> for &'a [String] {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.iter().map(Seg::from).collect())
    }
}

impl<'a> IntoPath<'a> for &'a Vec<String> {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.iter().map(Seg::from).collect())
    }
}

impl<'a, const N: usize> IntoPath<'a> for [&'a String; N] {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.into_iter().map(Seg::from).collect())
    }
}

impl<'a> IntoPath<'a> for usize {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(Path::root().join(Seg::Index(self)))
    }
}

impl<'a> IntoPath<'a> for Seg<'a> {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(Path::root().join(self))
    }
}

impl<'a, const N: usize> IntoPath<'a> for [Seg<'a>; N] {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.into_iter().collect())
    }
}

impl<'a, const N: usize> IntoPath<'a> for &[Seg<'a>; N] {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.iter().cloned().collect())
    }
}

impl<'a> IntoPath<'a> for &[Seg<'a>] {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.iter().cloned().collect())
    }
}

impl<'a> IntoPath<'a> for Vec<Seg<'a>> {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(Path::from(self))
    }
}

impl<'a> IntoPath<'a> for Path<'a> {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self)
    }
}

impl<'a> IntoPath<'a> for &Path<'a> {
    fn into_path(self) -> Result<Path<'a>, PathError> {
        Ok(self.clone())
    }
}

// ---------------------------------------------------------------------
// Reading the syntax
// ---------------------------------------------------------------------

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Parser<'a> {
    fn fail(&self, what: &str) -> PathError {
        let column = self.text[..self.at].chars().count() + 1;
        PathError(format!(
            "`{}` isn't a path: {what} at column {column}",
            self.text
        ))
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.at += 1;
        }
    }

    fn path(mut self) -> Result<Path<'a>, PathError> {
        let mut segs = Segs::default();
        self.spaces();
        if self.peek().is_none() {
            return Ok(Path { segs });
        }
        loop {
            self.spaces();
            match self.peek() {
                // Indexes may lead: `[0].name`.
                Some(b'[') if segs.as_slice().is_empty() => {}
                Some(b'*') => {
                    self.at += 1;
                    segs.push(Seg::Wildcard);
                }
                Some(_) => segs.push(Seg::Key(self.key()?)),
                None => return Err(self.fail("expected a key")),
            }
            while self.peek() == Some(b'[') {
                segs.push(self.index()?);
            }
            self.spaces();
            match self.peek() {
                None => return Ok(Path { segs }),
                Some(b'.') => self.at += 1,
                Some(_) => return Err(self.unexpected("expected `.`, `[` or the end")),
            }
        }
    }

    /// The error for an unexpected character: a key with it must be
    /// quoted, when quotes would allow it.
    fn unexpected(&self, what: &str) -> PathError {
        let after_space = self.text[..self.at].ends_with([' ', '\t']);
        match self.text[self.at..].chars().next() {
            Some(c) if !matches!(c, '.' | '[' | ']' | '*' | '"' | '\'') && !c.is_control() => {
                if after_space {
                    self.fail("a space can only be in a quoted key, as in `\"a b\"`")
                } else {
                    self.fail(&format!(
                        "`{c}` can only be in a quoted key, as in `\"a{c}b\"`"
                    ))
                }
            }
            _ => self.fail(what),
        }
    }

    fn key(&mut self) -> Result<Cow<'a, str>, PathError> {
        let b = self.text.as_bytes();
        match self.peek() {
            Some(b'"') => self.basic(),
            Some(b'\'') => {
                let start = self.at + 1;
                let end = self.text[start..]
                    .find('\'')
                    .map(|i| start + i)
                    .ok_or_else(|| self.fail("a literal key without its closing `'`"))?;
                let key = &self.text[start..end];
                if key.contains(['\n', '\r']) {
                    return Err(self.fail("a line break in a key"));
                }
                self.at = end + 1;
                Ok(Cow::Borrowed(key))
            }
            Some(c) if is_bare(c) => {
                let start = self.at;
                while self.at < b.len() && is_bare(b[self.at]) {
                    self.at += 1;
                }
                Ok(Cow::Borrowed(&self.text[start..self.at]))
            }
            _ => Err(self.unexpected("expected a key")),
        }
    }

    /// A `"basic"` key, decoding escapes (`\n`, `\u00e9`...).
    fn basic(&mut self) -> Result<Cow<'a, str>, PathError> {
        let start = self.at + 1;
        let mut i = start;
        let b = self.text.as_bytes();
        let mut owned: Option<String> = None;
        loop {
            let Some(&c) = b.get(i) else {
                return Err(self.fail("a quoted key without its closing `\"`"));
            };
            match c {
                b'"' => break,
                b'\\' => {
                    let s = owned.get_or_insert_with(|| self.text[start..i].to_string());
                    let (ch, len) = self.escape(i)?;
                    s.push(ch);
                    i += len;
                }
                b'\n' | b'\r' => return Err(self.fail("a line break in a key")),
                _ => {
                    let ch_len = utf8_len(c);
                    if let Some(s) = owned.as_mut() {
                        s.push_str(&self.text[i..i + ch_len]);
                    }
                    i += ch_len;
                }
            }
        }
        let key = match owned {
            Some(s) => Cow::Owned(s),
            None => Cow::Borrowed(&self.text[start..i]),
        };
        self.at = i + 1;
        Ok(key)
    }

    /// The escape at byte `i` (a `\`): the character, and its length.
    fn escape(&mut self, i: usize) -> Result<(char, usize), PathError> {
        let b = self.text.as_bytes();
        let simple = match b.get(i + 1) {
            Some(b'b') => Some('\u{8}'),
            Some(b't') => Some('\t'),
            Some(b'n') => Some('\n'),
            Some(b'f') => Some('\u{c}'),
            Some(b'r') => Some('\r'),
            Some(b'e') => Some('\u{1b}'),
            Some(b'"') => Some('"'),
            Some(b'\\') => Some('\\'),
            _ => None,
        };
        if let Some(c) = simple {
            return Ok((c, 2));
        }
        let digits = match b.get(i + 1) {
            Some(b'x') => 2,
            Some(b'u') => 4,
            Some(b'U') => 8,
            _ => {
                self.at = i;
                return Err(self.fail("an unknown escape"));
            }
        };
        let hex = self.text.get(i + 2..i + 2 + digits);
        let ch = hex
            .filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .and_then(char::from_u32);
        match ch {
            Some(c) => Ok((c, 2 + digits)),
            None => {
                self.at = i;
                Err(self.fail("an escape that isn't a Unicode scalar value"))
            }
        }
    }

    /// `[N]` or `[*]`.
    fn index(&mut self) -> Result<Seg<'a>, PathError> {
        self.at += 1;
        self.spaces();
        let seg = if self.peek() == Some(b'*') {
            self.at += 1;
            Seg::Wildcard
        } else {
            let start = self.at;
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.at += 1;
            }
            let n = self.text[start..self.at]
                .parse()
                .map_err(|_| self.fail("expected an index"))?;
            Seg::Index(n)
        };
        self.spaces();
        if self.peek() != Some(b']') {
            return Err(self.fail("expected `]`"));
        }
        self.at += 1;
        Ok(seg)
    }
}

/// `k` as a path writes it: bare when it can be, else quoted with the
/// escapes [`Path::parse`] reads.
fn key(out: &mut String, k: &str) {
    if !k.is_empty() && k.bytes().all(is_bare) {
        out.push_str(k);
        return;
    }
    out.push('"');
    for c in k.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn is_bare(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

/// A string that isn't a path: what's wrong, and at which column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathError(String);

impl PathError {
    /// What's wrong.
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PathError {}

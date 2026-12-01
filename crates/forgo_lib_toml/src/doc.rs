//! [`Document`]: a parsed TOML document, stored as an arena.
//!
//! Values, tables and arrays live in vectors and refer to each other by
//! index. Strings and keys are byte ranges into the source text, or into
//! a side buffer when escapes made them differ from it. Large tables get
//! a hash index (seeded per process); small ones are searched in order.
//! [`Table`], [`Array`] and [`Value`] are borrowed views.

use crate::datetime::Datetime;
use crate::error::Error;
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
    pub(crate) fn start(self) -> u32 {
        self.start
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

    #[inline]
    pub(crate) fn len(self) -> u32 {
        self.end() - self.start
    }

    /// Source text's start and end, to move after an edit.
    #[inline]
    fn source_range_mut(&mut self) -> Option<(&mut u32, &mut u32)> {
        (!self.side()).then_some((&mut self.start, &mut self.end))
    }
}

/// A value as the document stores it: 12 bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Node {
    String(Text),
    Integer(Bits),
    Float(Bits),
    Boolean(bool),
    /// An index into [`Document::datetimes`] (kept out of line, so nodes
    /// stay 16 bytes).
    Datetime(u32),
    Array(u32),
    Table(u32),
}

impl Node {
    #[inline]
    pub(crate) fn int(i: i64) -> Node {
        Node::Integer(Bits::of(i as u64))
    }

    #[inline]
    pub(crate) fn float(f: f64) -> Node {
        Node::Float(Bits::of(f.to_bits()))
    }
}

/// Eight bytes as two halves, so a [`Node`] needs only 4-byte alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bits([u32; 2]);

impl Bits {
    #[inline]
    fn of(x: u64) -> Bits {
        Bits([x as u32, (x >> 32) as u32])
    }

    #[inline]
    fn get(self) -> u64 {
        u64::from(self.0[0]) | (u64::from(self.0[1]) << 32)
    }

    #[inline]
    pub(crate) fn int(self) -> i64 {
        self.get() as i64
    }

    #[inline]
    pub(crate) fn float(self) -> f64 {
        f64::from_bits(self.get())
    }
}

/// How a table came to be, for TOML's rules on defining tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Root,
    /// Created by a header path (`[a.b.c]` creates `a` and `a.b`) and not
    /// yet defined.
    Implicit,
    /// Defined by a `[header]`.
    Header,
    /// Created by dotted keys in the given section (a header's table, an
    /// array element, the root, or an inline table).
    Dotted(u32),
    /// An inline table: closed to any additions.
    Inline,
    /// An element of an array of tables (`[[header]]`).
    Element,
}

/// No entry (the end of a table's list).
pub(crate) const NONE: u32 = u32::MAX;

/// A key and its value, in [`Document::entries`]; each table's entries are
/// linked in the order they were defined.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub(crate) key: Text,
    pub(crate) node: u32,
    pub(crate) next: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct TableData {
    first: u32,
    last: u32,
    len: u32,
    /// For an element of an array of tables, while parsing: the next
    /// element's node.
    pub(crate) next: u32,
    pub(crate) kind: Kind,
    /// The table's hash index in [`Document::indexes`], once it is large
    /// ([`NONE`] before).
    index: u32,
}

/// An array: items `start..start + len` of [`Document::items`].
///
/// An array of tables (`[[header]]`) grows as headers add elements, so
/// while parsing its elements are a list instead: `start` is the first
/// element's node, `last` the last one's, linked through
/// [`TableData::next`]. [`Document::finish`] moves them to `items`.
#[derive(Clone, Debug)]
pub(crate) struct ArrayData {
    pub(crate) start: u32,
    pub(crate) len: u32,
    /// The last element of an array of tables; [`NONE`] for other arrays.
    pub(crate) last: u32,
}

impl ArrayData {
    pub(crate) fn is_tables(&self) -> bool {
        self.last != NONE
    }
}

/// A parsed TOML document.
///
/// ```
/// use forgo_lib_toml::Document;
///
/// let doc = Document::parse(r#"
/// [package]
/// name = "demo"
/// version = "1.2.3"
///
/// [dependencies]
/// serde = { version = "1", features = ["derive"] }
/// "#)?;
/// assert_eq!(doc.get("package.version").and_then(|v| v.as_str()), Some("1.2.3"));
/// let features: Vec<&str> = doc.get_as("dependencies.serde.features")?;
/// assert_eq!(features, ["derive"]);
/// # Ok::<(), forgo_lib_toml::Error>(())
/// ```
///
/// # Paths
///
/// Every method that reads or edits a value takes its path: a string in
/// TOML's key syntax (`package.version`, `bin[0].name`,
/// `dependencies."my.crate"`), keys as they are (`["package",
/// "version"]`), or a [`Path`](crate::Path). See [`IntoPath`](crate::IntoPath).
///
/// # Wildcards
///
/// A `*` step matches every value of a table, or every item of an array.
/// [`Document::select`] gives every match; [`Document::get`],
/// [`Document::get_as`] and [`Document::contains`] look at the first.
///
/// The edits ([`set`](Document::set), [`insert`](Document::insert),
/// [`remove`](Document::remove), [`edit_array`](Document::edit_array),
/// [`edit_string_set`](Document::edit_string_set)) are made at every
/// match, or, if one fails, at none: the document is left as it was. The
/// steps up to the last `*` select values that exist; the steps after it
/// may lead to new ones, so `bin[*].test` adds `test` to every `[[bin]]`.
///
/// ```
/// use forgo_lib_toml::Document;
///
/// let mut doc = Document::parse("[[bin]]\nname = \"a\"\n\n[[bin]]\nname = \"b\"\n")?;
/// doc.set("bin[*].test", false)?;
/// assert_eq!(doc.select("bin[*].test").count(), 2);
/// # Ok::<(), forgo_lib_toml::Error>(())
/// ```
#[derive(Clone)]
pub struct Document {
    pub(crate) src: Box<str>,
    pub(crate) side: String,
    pub(crate) nodes: Vec<Node>,
    pub(crate) tables: Vec<TableData>,
    pub(crate) arrays: Vec<ArrayData>,
    /// Every table's entries.
    pub(crate) entries: Vec<Entry>,
    /// Every static array's items.
    pub(crate) items: Vec<u32>,
    pub(crate) datetimes: Vec<Datetime>,
    /// Hash indexes of large tables: open addressing over a table's
    /// entries (index in [`Document::entries`] + 1; 0 is empty).
    indexes: Vec<Vec<u32>>,
    /// The options it was parsed with (edits parse again with them).
    pub(crate) options: ParseOptions,
    /// Where its parts are, once an edit has needed them.
    pub(crate) spans: Option<Box<Spans>>,
    /// The file it was read from ([`Document::read`]), for errors.
    pub(crate) file: Option<std::sync::Arc<std::path::Path>>,
    /// While parsing: how far the parser has got (as of its last section
    /// or array), and how long the text is: vectors that fill up grow by
    /// what the text so far needed.
    pub(crate) progress: (usize, usize),
}

/// Make room in `v` for `extra` more. A full vector grows to what the
/// share of the text parsed so far (`progress`) suggests the whole needs,
/// and an eighth more: at least by half, at most fourfold.
#[inline]
pub(crate) fn room<T>(v: &mut Vec<T>, extra: usize, progress: (usize, usize)) {
    if v.capacity() - v.len() < extra {
        grow(v, extra, progress);
    }
}

#[cold]
#[inline(never)]
fn grow<T>(v: &mut Vec<T>, extra: usize, progress: (usize, usize)) {
    let len = v.len();
    v.reserve_exact(grown(len, extra, progress) - len);
}

/// What a full vector of `len` grows to (see [`room`]).
fn grown(len: usize, extra: usize, (parsed, size): (usize, usize)) -> usize {
    let guess = if parsed > 0 && parsed < size {
        (len as u128 * size as u128 * 9 / (8 * parsed as u128)) as usize
    } else {
        0
    };
    guess
        .min(4 * len + 64)
        .max(len + len / 2 + 16)
        .max(len + extra)
}

/// [`room`] for text.
#[inline]
pub(crate) fn room_text(s: &mut String, extra: usize, progress: (usize, usize)) {
    if s.capacity() - s.len() < extra {
        grow_text(s, extra, progress);
    }
}

#[cold]
#[inline(never)]
fn grow_text(s: &mut String, extra: usize, progress: (usize, usize)) {
    let len = s.len();
    s.reserve_exact(grown(len, extra, progress) - len);
}

/// Where the parts of a document are in its text, for editing: recorded
/// when [`crate::parse::parse_spans`] parses it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Spans {
    /// Per node: its value's text (strings with their quotes, arrays with
    /// their brackets, inline tables with their braces). `(NONE, NONE)`
    /// for tables made by headers or dotted keys, and arrays of tables.
    pub(crate) node: Vec<(u32, u32)>,
    /// Per entry: where it was defined (a key/value pair's whole, dotted
    /// key; the header or the dotted key that made a table), and, for a
    /// key/value pair, where its value ends ([`NONE`] for other entries).
    /// Entries are made in the order of these positions.
    pub(crate) entry: Vec<(u32, u32)>,
    /// Per table: its section, for the root and tables with a header.
    pub(crate) table: Vec<TableSpan>,
}

/// A table's section: its header line and the key/value lines under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TableSpan {
    /// Where the header (`[` or `[[`) starts; [`NONE`] for the root and
    /// tables without a header.
    pub(crate) header: u32,
    /// The end of the header line (after its newline); 0 for the root.
    pub(crate) head_end: u32,
    /// Where the last key/value line's key starts; [`NONE`] if none.
    pub(crate) last_key: u32,
    /// The end of the last key/value line (after its newline), else
    /// `head_end`.
    pub(crate) end: u32,
}

impl TableSpan {
    pub(crate) const NONE: TableSpan = TableSpan {
        header: NONE,
        head_end: NONE,
        last_key: NONE,
        end: NONE,
    };
    pub(crate) const ROOT: TableSpan = TableSpan {
        header: NONE,
        head_end: 0,
        last_key: NONE,
        end: 0,
    };
}

/// The TOML version to parse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TomlVersion {
    /// TOML 1.0.0 (2021).
    V1_0,
    /// TOML 1.1.0 (2025): newlines and trailing commas in inline tables,
    /// `\e` and `\xHH` escapes, optional seconds.
    #[default]
    V1_1,
}

/// Parsing options.
///
/// ```
/// use forgo_lib_toml::{Document, ParseOptions, TomlVersion};
///
/// let v1_0 = ParseOptions::default().with_version(TomlVersion::V1_0);
/// assert!(Document::parse_with("t = 07:32", &v1_0).is_err()); // seconds required in 1.0
/// assert!(Document::parse("t = 07:32").is_ok());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ParseOptions {
    /// The TOML version (default 1.1).
    pub version: TomlVersion,
    /// The deepest nesting of arrays and inline tables (default 128).
    pub max_depth: usize,
    /// Record where each part of the document is while parsing, for
    /// editing (default `false`). Any document can be edited; without
    /// this, the first edit parses the text again to find its parts.
    pub editing: bool,
}

impl Default for ParseOptions {
    fn default() -> ParseOptions {
        ParseOptions {
            version: TomlVersion::V1_1,
            max_depth: 128,
            editing: false,
        }
    }
}

impl ParseOptions {
    /// These options with `version`.
    pub fn with_version(mut self, version: TomlVersion) -> ParseOptions {
        self.version = version;
        self
    }

    /// These options with `max_depth`.
    pub fn with_max_depth(mut self, max_depth: usize) -> ParseOptions {
        self.max_depth = max_depth;
        self
    }

    /// These options for a document that will be edited: see
    /// [`editing`](ParseOptions::editing). Parsing takes 5 to 15% longer,
    /// and the first edit no longer parses the document again.
    ///
    /// ```
    /// use forgo_lib_toml::{Document, ParseOptions};
    ///
    /// let mut doc = Document::parse_with("version = \"1.0.0\"\n", &ParseOptions::default().for_editing())?;
    /// doc.set(["version"], "1.1.0")?;
    /// assert_eq!(doc.to_string(), "version = \"1.1.0\"\n");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn for_editing(mut self) -> ParseOptions {
        self.editing = true;
        self
    }
}

/// Tables with more entries than this get a hash index.
const INDEX_FROM: usize = 12;

fn seed() -> u64 {
    static SEED: OnceLock<u64> = OnceLock::new();
    *SEED.get_or_init(|| {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(0x5eed);
        h.finish() | 1
    })
}

fn hash(s: &[u8]) -> u64 {
    let mut h = seed();
    let (chunks, rest) = s.as_chunks::<8>();
    for &c in chunks {
        h = (h.rotate_left(23) ^ u64::from_le_bytes(c)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    let mut last = [0u8; 8];
    last[..rest.len()].copy_from_slice(rest);
    h = (h.rotate_left(23) ^ u64::from_le_bytes(last) ^ s.len() as u64)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h ^ (h >> 29)
}

/// Equal keys. Keys are short, so a loop beats calling `memcmp`.
#[inline(always)]
fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for i in 0..a.len() {
        if a[i] != b[i] {
            return false;
        }
    }
    true
}

impl TableData {
    pub(crate) fn new(kind: Kind) -> TableData {
        TableData {
            first: NONE,
            last: NONE,
            len: 0,
            next: NONE,
            kind,
            index: NONE,
        }
    }
}

impl Document {
    pub(crate) fn empty(src: &str) -> Document {
        // Room for what real files (manifests, lock files, configuration)
        // hold per byte at their sparsest; denser text grows its vectors
        // once or twice, by what it needed so far (see `room`). Small
        // documents get room for a few edits too.
        let per = |bytes: usize, min: usize| (src.len() / bytes).clamp(min, 1 << 20);
        let mut nodes = Vec::with_capacity(per(40, 96));
        nodes.push(Node::Table(0));
        let mut tables = Vec::with_capacity(per(256, 16));
        tables.push(TableData::new(Kind::Root));
        Document {
            src: Box::from(""),
            side: String::new(),
            nodes,
            tables,
            arrays: Vec::with_capacity(per(320, 16)),
            entries: Vec::with_capacity(per(60, 48)),
            items: Vec::with_capacity(per(40, 32)),
            datetimes: Vec::new(),
            indexes: Vec::new(),
            options: ParseOptions::default(),
            spans: None,
            file: None,
            progress: (0, src.len()),
        }
    }

    /// A document holding nothing, not even a root (a stand-in while its
    /// parts are moved).
    pub(crate) fn placeholder() -> Document {
        Document {
            src: Box::from(""),
            side: String::new(),
            nodes: Vec::new(),
            tables: Vec::new(),
            arrays: Vec::new(),
            entries: Vec::new(),
            items: Vec::new(),
            datetimes: Vec::new(),
            indexes: Vec::new(),
            options: ParseOptions::default(),
            spans: None,
            file: None,
            progress: (0, 0),
        }
    }

    /// Move positions in the text after an edit replaced `start..end`
    /// with `len` bytes. Starts at or after `end` move; so do ends after
    /// `start` (an end at the point of an insertion belongs before it).
    /// Positions inside the replaced text belong to values the edit
    /// replaces.
    pub(crate) fn shift(&mut self, start: usize, end: usize, len: usize) {
        let delta = len as i64 - (end - start) as i64;
        if delta == 0 {
            return;
        }
        let (s, e) = (start as u32, end as u32);
        let starts = |p: &mut u32| {
            if *p != NONE && *p >= e {
                *p = (i64::from(*p) + delta) as u32;
            }
        };
        let ends = |p: &mut u32| {
            if *p != NONE && *p >= e && (*p > s || e > s) {
                *p = (i64::from(*p) + delta) as u32;
            }
        };
        for node in &mut self.nodes {
            if let Node::String(t) = node
                && let Some((start, end)) = t.source_range_mut()
            {
                starts(start);
                ends(end);
            }
        }
        for entry in &mut self.entries {
            if let Some((start, end)) = entry.key.source_range_mut() {
                starts(start);
                ends(end);
            }
        }
        if let Some(spans) = &mut self.spans {
            for (a, b) in spans.node.iter_mut().chain(&mut spans.entry) {
                starts(a);
                ends(b);
            }
            for t in &mut spans.table {
                starts(&mut t.header);
                ends(&mut t.head_end);
                starts(&mut t.last_key);
                ends(&mut t.end);
            }
        }
    }

    /// Put the entries made since entry `mark` (added at the ends of their
    /// tables) in the order of where they are defined, as parsing the
    /// text would have.
    pub(crate) fn reorder_since(&mut self, mark: u32) {
        let Some(spans) = self.spans.as_deref() else {
            return;
        };
        for t in 0..self.tables.len() {
            let table = &self.tables[t];
            if table.last == NONE || table.last < mark {
                continue;
            }
            // Already in order (as when the new entries are defined last)?
            let mut e = table.first;
            let mut ordered = true;
            while e != NONE {
                let next = self.entries[e as usize].next;
                if next != NONE && spans.entry[e as usize].0 > spans.entry[next as usize].0 {
                    ordered = false;
                    break;
                }
                e = next;
            }
            if ordered {
                continue;
            }
            let mut ids = Vec::with_capacity(table.len as usize);
            let mut e = table.first;
            while e != NONE {
                ids.push(e);
                e = self.entries[e as usize].next;
            }
            ids.sort_by_key(|&e| spans.entry[e as usize].0);
            for w in ids.windows(2) {
                self.entries[w[0] as usize].next = w[1];
            }
            let last = *ids.last().expect("entries");
            self.entries[last as usize].next = NONE;
            self.tables[t].first = ids[0];
            self.tables[t].last = last;
        }
    }

    /// Empty the document back to a root table, keeping its memory.
    pub(crate) fn clear(&mut self) {
        self.side.clear();
        self.nodes.clear();
        self.nodes.push(Node::Table(0));
        self.tables.clear();
        self.tables.push(TableData::new(Kind::Root));
        self.arrays.clear();
        self.entries.clear();
        self.items.clear();
        self.datetimes.clear();
        self.indexes.clear();
        self.spans = None;
    }

    /// After parsing: move the elements of arrays of tables to `items`.
    pub(crate) fn finish(&mut self) {
        let elements: u32 = self
            .arrays
            .iter()
            .filter(|a| a.is_tables())
            .map(|a| a.len)
            .sum();
        self.items.reserve_exact(elements as usize);
        for a in &mut self.arrays {
            if a.last == NONE {
                continue;
            }
            let start = self.items.len() as u32;
            let mut node = a.start;
            while node != NONE {
                self.items.push(node);
                let Node::Table(id) = self.nodes[node as usize] else {
                    unreachable!("arrays of tables hold tables")
                };
                node = self.tables[id as usize].next;
            }
            a.start = start;
        }
    }

    /// An empty document, to fill with [`Document::set`] (the same as
    /// parsing `""`).
    ///
    /// ```
    /// use forgo_lib_toml::Document;
    ///
    /// let mut doc = Document::new();
    /// doc.set("package.name", "demo")?;
    /// doc.set("package.version", "0.1.0")?;
    /// assert_eq!(doc.to_string(), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n");
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    pub fn new() -> Document {
        Document::parse("").expect("an empty text is a document")
    }

    /// Parse TOML 1.1 text.
    ///
    /// # Errors
    ///
    /// When `text` isn't valid TOML: the [`Error`] says what is wrong and
    /// where (its line and column).
    pub fn parse(text: &str) -> Result<Document, Error> {
        crate::parse::parse(text, &ParseOptions::default())
    }

    /// Parse with options (the TOML version, the nesting limit, editing).
    ///
    /// # Errors
    ///
    /// As [`Document::parse`].
    pub fn parse_with(text: &str, options: &ParseOptions) -> Result<Document, Error> {
        crate::parse::parse(text, options)
    }

    /// Parse bytes: UTF-8, with or without a byte order mark (one; the
    /// parser skips it).
    ///
    /// # Errors
    ///
    /// As [`Document::parse`], and [`ErrorKind::Encoding`](crate::ErrorKind::Encoding)
    /// for bytes that aren't UTF-8.
    pub fn from_slice(bytes: &[u8]) -> Result<Document, Error> {
        Document::from_slice_with(bytes, &ParseOptions::default())
    }

    /// Parse bytes with options.
    ///
    /// # Errors
    ///
    /// As [`Document::from_slice`].
    pub fn from_slice_with(bytes: &[u8], options: &ParseOptions) -> Result<Document, Error> {
        match std::str::from_utf8(bytes) {
            Ok(text) => crate::parse::parse(text, options),
            Err(e) => {
                let valid = std::str::from_utf8(&bytes[..e.valid_up_to()]).expect("valid prefix");
                Err(Error::at(
                    valid,
                    valid.len(),
                    crate::ErrorKind::Encoding,
                    "invalid UTF-8",
                ))
            }
        }
    }

    #[inline(always)]
    pub(crate) fn text(&self, t: Text) -> &str {
        let range = t.start() as usize..t.end() as usize;
        if t.side() {
            &self.side[range]
        } else {
            &self.src[range]
        }
    }

    /// Read and parse a file. The document remembers the file: every error
    /// it returns later names it, as [`Error::file`].
    ///
    /// ```no_run
    /// use forgo_lib_toml::Document;
    ///
    /// let manifest = Document::read("Cargo.toml")?;
    /// let name: &str = manifest.get_as("package.name")?;
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Io`](crate::ErrorKind::Io) when the file can't be read
    /// (with the I/O error as its source), and as [`Document::from_slice`];
    /// with the file.
    pub fn read(path: impl AsRef<std::path::Path>) -> Result<Document, Error> {
        Document::read_with(path, &ParseOptions::default())
    }

    /// Read and parse a file with options.
    ///
    /// # Errors
    ///
    /// As [`Document::read`].
    pub fn read_with(
        path: impl AsRef<std::path::Path>,
        options: &ParseOptions,
    ) -> Result<Document, Error> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|e| Error::from(e).with_file(path))?;
        let mut doc = Document::from_slice_with(&bytes, options).map_err(|e| e.with_file(path))?;
        doc.file = Some(std::sync::Arc::from(path));
        Ok(doc)
    }

    /// The file the document was read from ([`Document::read`]).
    pub fn file(&self) -> Option<&std::path::Path> {
        self.file.as_deref()
    }

    /// An error from this document: with where its value is written (for
    /// an error about the value at its path), and the document's file.
    pub(crate) fn tag(&self, e: Error) -> Error {
        self.tag_from(Node::Table(0), e)
    }

    /// [`Document::tag`], for an error whose path starts at `start` (a
    /// table or array node).
    pub(crate) fn tag_from(&self, start: Node, e: Error) -> Error {
        let e = self.locate(start, e);
        match &self.file {
            Some(f) if e.file().is_none() => e.with_file(f.to_path_buf()),
            _ => e,
        }
    }

    /// `e` (about the value at its path from `start`, a table or array
    /// node) with where that value is written. An error that has a
    /// position, or whose path doesn't lead to a value, is returned as it
    /// is.
    #[cold]
    fn locate(&self, start: Node, e: Error) -> Error {
        let Some(path) = e.path().filter(|_| e.offset().is_none()) else {
            return e;
        };
        let src = self.src.as_bytes();
        let mut node = start;
        let mut at = None;
        for seg in path.segments() {
            node = match (seg, node) {
                (Seg::Key(k), Node::Table(t)) => {
                    let Some(i) = self.find_entry(&self.src, t, k.as_bytes()) else {
                        return e;
                    };
                    let entry = self.entries[i as usize];
                    // A key's text is in the source unless it had escapes.
                    // Its value is after the `=`; a table's key, in a
                    // header or dotted, is where the key is.
                    at = None;
                    if !entry.key.side() {
                        let (start, end) = (entry.key.start() as usize, entry.key.end() as usize);
                        let quote = start > 0 && matches!(src[start - 1], b'"' | b'\'');
                        let mut v = end + usize::from(quote);
                        let blank = |v: &mut usize| {
                            while src.get(*v).is_some_and(|b| matches!(b, b' ' | b'\t')) {
                                *v += 1;
                            }
                        };
                        blank(&mut v);
                        at = Some(if src.get(v) == Some(&b'=') {
                            v += 1;
                            blank(&mut v);
                            v
                        } else {
                            start - usize::from(quote)
                        });
                    }
                    self.nodes[entry.node as usize]
                }
                (Seg::Index(n), Node::Array(a)) => {
                    let Some(&item) = self.array_items(a).get(*n) else {
                        return e;
                    };
                    let item = self.nodes[item as usize];
                    // A string item is where its quotes are; other items,
                    // where the array is.
                    if let Node::String(t) = item
                        && !t.side()
                    {
                        let start = t.start() as usize;
                        let quotes = match src[..start] {
                            [.., b'"', b'"', b'"'] | [.., b'\'', b'\'', b'\''] => 3,
                            [.., b'"' | b'\''] => 1,
                            _ => 0,
                        };
                        at = Some(start - quotes);
                    }
                    item
                }
                _ => return e,
            };
        }
        match at {
            Some(offset) => e.or_at(&self.src, offset),
            None => e,
        }
    }

    /// The root table.
    #[inline]
    pub fn root(&self) -> Table<'_> {
        Table { doc: self, id: 0 }
    }

    /// The document's text, which error positions index: as parsed, with
    /// the edits made since (what `to_string` writes).
    #[inline]
    pub fn source(&self) -> &str {
        &self.src
    }

    pub(crate) fn push_node(&mut self, n: Node) -> u32 {
        room(&mut self.nodes, 1, self.progress);
        self.nodes.push(n);
        (self.nodes.len() - 1) as u32
    }

    pub(crate) fn new_table(&mut self, kind: Kind) -> (u32, u32) {
        room(&mut self.tables, 1, self.progress);
        self.tables.push(TableData::new(kind));
        let id = (self.tables.len() - 1) as u32;
        (id, self.push_node(Node::Table(id)))
    }

    /// The node for `key` in table `t`.
    #[inline]
    pub(crate) fn find(&self, src: &str, t: u32, key: &[u8]) -> Option<u32> {
        self.find_entry(src, t, key)
            .map(|e| self.entries[e as usize].node)
    }

    /// The entry for `key` in table `t`.
    #[inline]
    pub(crate) fn find_entry(&self, src: &str, t: u32, key: &[u8]) -> Option<u32> {
        let table = &self.tables[t as usize];
        if table.index == NONE {
            let mut e = table.first;
            while e != NONE {
                let entry = &self.entries[e as usize];
                if entry.key.len() as usize == key.len()
                    && same(self.key_bytes(src, entry.key), key)
                {
                    return Some(e);
                }
                e = entry.next;
            }
            return None;
        }
        let index = &self.indexes[table.index as usize];
        let mask = index.len() - 1;
        let mut slot = hash(key) as usize & mask;
        loop {
            match index[slot] {
                0 => return None,
                n => {
                    let e = &self.entries[n as usize - 1];
                    if same(self.key_bytes(src, e.key), key) {
                        return Some(n - 1);
                    }
                }
            }
            slot = (slot + 1) & mask;
        }
    }

    /// Table `t`'s first entry ([`NONE`] when it is empty).
    #[inline]
    pub(crate) fn first_entry(&self, t: u32) -> u32 {
        self.tables[t as usize].first
    }

    /// How many keys table `t` has.
    #[inline]
    pub(crate) fn table_len(&self, t: u32) -> usize {
        self.tables[t as usize].len as usize
    }

    /// Table `t`'s entries (indexes into `entries`), in order.
    pub(crate) fn entry_ids(&self, t: u32) -> impl Iterator<Item = u32> + '_ {
        let mut e = self.tables[t as usize].first;
        std::iter::from_fn(move || {
            (e != NONE).then(|| {
                let id = e;
                e = self.entries[e as usize].next;
                id
            })
        })
    }

    /// The node for the key `k` (text of this document) in table `t`.
    #[inline]
    pub(crate) fn find_key(&self, src: &str, t: u32, k: Text) -> Option<u32> {
        self.find(src, t, self.key_bytes(src, k))
    }

    /// Add `key` (not already in `t`) for `node`.
    pub(crate) fn insert_entry(&mut self, src: &str, t: u32, key: Text, node: u32) {
        let idx = self.entries.len() as u32;
        room(&mut self.entries, 1, self.progress);
        self.entries.push(Entry {
            key,
            node,
            next: NONE,
        });
        let table = &mut self.tables[t as usize];
        let last = table.last;
        if last == NONE {
            table.first = idx;
        }
        table.last = idx;
        table.len += 1;
        let len = table.len as usize;
        let index = table.index;
        if last != NONE {
            self.entries[last as usize].next = idx;
        }
        if len <= INDEX_FROM {
            return;
        }
        if index == NONE || 2 * len > self.indexes[index as usize].len() {
            self.rebuild_index(src, t);
        } else {
            let h = hash(self.key_bytes(src, key));
            let index = &mut self.indexes[index as usize];
            let mask = index.len() - 1;
            let mut slot = h as usize & mask;
            while index[slot] != 0 {
                slot = (slot + 1) & mask;
            }
            index[slot] = idx + 1;
        }
    }

    #[inline]
    pub(crate) fn key_bytes<'s>(&'s self, src: &'s str, k: Text) -> &'s [u8] {
        let range = k.start() as usize..k.end() as usize;
        if k.side() {
            &self.side.as_bytes()[range]
        } else {
            &src.as_bytes()[range]
        }
    }

    fn rebuild_index(&mut self, src: &str, t: u32) {
        // A growing table is indexed again when half full. A small one
        // gets room for eight times its keys (fewer rebuilds), a large one
        // for four (less memory).
        let n = self.tables[t as usize].len as usize;
        let cap = (if n <= 256 { 8 * n } else { 4 * n }).next_power_of_two();
        let mut index = vec![0u32; cap];
        let mut e = self.tables[t as usize].first;
        while e != NONE {
            let entry = self.entries[e as usize];
            let mut slot = hash(self.key_bytes(src, entry.key)) as usize & (cap - 1);
            while index[slot] != 0 {
                slot = (slot + 1) & (cap - 1);
            }
            index[slot] = e + 1;
            e = entry.next;
        }
        match self.tables[t as usize].index {
            NONE => {
                self.tables[t as usize].index = self.indexes.len() as u32;
                if self.indexes.is_empty() {
                    self.indexes.reserve_exact(8);
                }
                self.indexes.push(index);
            }
            i => self.indexes[i as usize] = index,
        }
    }

    /// An array's item nodes.
    #[inline]
    pub(crate) fn array_items(&self, a: u32) -> &[u32] {
        let a = &self.arrays[a as usize];
        &self.items[a.start as usize..(a.start + a.len) as usize]
    }

    #[inline(always)]
    pub(crate) fn value(&self, node: u32) -> Value<'_> {
        match self.nodes[node as usize] {
            Node::String(t) => Value::String(self.text(t)),
            Node::Integer(i) => Value::Integer(i.int()),
            Node::Float(f) => Value::Float(f.float()),
            Node::Boolean(b) => Value::Boolean(b),
            Node::Datetime(d) => Value::Datetime(self.datetimes[d as usize]),
            Node::Array(id) => Value::Array(Array { doc: self, id }),
            Node::Table(id) => Value::Table(Table { doc: self, id }),
        }
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.root(), f)
    }
}

/// A value in a [`Document`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    /// A string (escapes decoded).
    String(&'a str),
    /// A 64-bit integer.
    Integer(i64),
    /// A 64-bit float.
    Float(f64),
    /// `true` or `false`.
    Boolean(bool),
    /// A date and/or time.
    Datetime(Datetime),
    /// An array.
    Array(Array<'a>),
    /// A table (a `[header]`, an inline table, or one made by dotted
    /// keys).
    Table(Table<'a>),
}

impl<'a> Value<'a> {
    /// The string, if this is one.
    #[inline]
    pub fn as_str(&self) -> Option<&'a str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    /// The integer, if this is one.
    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Integer(i) => Some(*i),
            _ => None,
        }
    }

    /// The integer, if this is one and isn't negative.
    #[inline]
    pub fn as_u64(&self) -> Option<u64> {
        self.as_i64().and_then(|i| u64::try_from(i).ok())
    }

    /// The float; an integer too, when it converts exactly.
    #[inline]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(f) => Some(*f),
            Value::Integer(i) => crate::item::exact_f64(*i),
            _ => None,
        }
    }

    /// The boolean, if this is one.
    #[inline]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    /// The date-time, if this is one.
    #[inline]
    pub fn as_datetime(&self) -> Option<Datetime> {
        match self {
            Value::Datetime(d) => Some(*d),
            _ => None,
        }
    }

    /// The array, if this is one.
    #[inline]
    pub fn as_array(&self) -> Option<Array<'a>> {
        match self {
            Value::Array(a) => Some(*a),
            _ => None,
        }
    }

    /// The table, if this is one.
    #[inline]
    pub fn as_table(&self) -> Option<Table<'a>> {
        match self {
            Value::Table(t) => Some(*t),
            _ => None,
        }
    }

    /// The type, as TOML names it: `string`, `integer`, `float`,
    /// `boolean`, `datetime`, `array` or `table`.
    #[inline]
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::String(_) => "string",
            Value::Integer(_) => "integer",
            Value::Float(_) => "float",
            Value::Boolean(_) => "boolean",
            Value::Datetime(_) => "datetime",
            Value::Array(_) => "array",
            Value::Table(_) => "table",
        }
    }
}

/// A table in a [`Document`]: its keys in the order they were defined.
#[derive(Clone, Copy)]
pub struct Table<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) id: u32,
}

impl<'a> Table<'a> {
    #[inline]
    fn data(&self) -> &'a TableData {
        &self.doc.tables[self.id as usize]
    }

    /// The number of keys.
    #[inline]
    pub fn len(&self) -> usize {
        self.data().len as usize
    }

    /// Whether there are no keys.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The value for `key`: one key, as it is (`"my.crate"` is a key with
    /// a dot). To read below a table by path, use [`Value::get`].
    #[inline]
    pub fn get(&self, key: &str) -> Option<Value<'a>> {
        self.doc
            .find(&self.doc.src, self.id, key.as_bytes())
            .map(|n| self.doc.value(n))
    }

    /// Whether `key` is defined.
    #[inline]
    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// The keys and values, in the order they were defined. (`for (key,
    /// value) in table` does the same.)
    #[inline]
    pub fn iter(&self) -> TableIter<'a> {
        TableIter {
            doc: self.doc,
            next: self.data().first,
            left: self.len(),
        }
    }

    /// The keys, in the order they were defined.
    #[inline]
    pub fn keys(&self) -> impl ExactSizeIterator<Item = &'a str> + 'a {
        self.iter().map(|(k, _)| k)
    }

    /// Whether the table was written inline (`{ … }`).
    #[inline]
    pub fn is_inline(&self) -> bool {
        self.data().kind == Kind::Inline
    }
}

/// The keys and values of a [`Table`], in the order they were defined:
/// see [`Table::iter`].
#[derive(Clone)]
pub struct TableIter<'a> {
    doc: &'a Document,
    next: u32,
    left: usize,
}

#[cfg(feature = "serde")]
impl<'a> TableIter<'a> {
    /// The next entry (for [`TableIter::key_offset`] once it has been
    /// read).
    pub(crate) fn position(&self) -> u32 {
        self.next
    }

    /// Where entry `entry`'s key is written in the document's text (at its
    /// quote, if quoted); `None` past the end, or for a key with escapes.
    pub(crate) fn key_offset(&self, entry: u32) -> Option<usize> {
        let key = self.doc.entries.get(entry as usize)?.key;
        if key.side() {
            return None;
        }
        let start = key.start() as usize;
        let quoted = start > 0 && matches!(self.doc.src.as_bytes()[start - 1], b'"' | b'\'');
        Some(start - usize::from(quoted))
    }

    /// The document's text.
    pub(crate) fn source(&self) -> &'a str {
        &self.doc.src
    }
}

impl<'a> IntoIterator for Table<'a> {
    type Item = (&'a str, Value<'a>);
    type IntoIter = TableIter<'a>;

    #[inline]
    fn into_iter(self) -> TableIter<'a> {
        self.iter()
    }
}

impl<'a> Iterator for TableIter<'a> {
    type Item = (&'a str, Value<'a>);

    #[inline]
    fn next(&mut self) -> Option<(&'a str, Value<'a>)> {
        if self.next == NONE {
            return None;
        }
        let e = &self.doc.entries[self.next as usize];
        self.next = e.next;
        self.left -= 1;
        Some((self.doc.text(e.key), self.doc.value(e.node)))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

impl ExactSizeIterator for TableIter<'_> {}

impl PartialEq for Table<'_> {
    /// Equal keys with equal values, in any order.
    fn eq(&self, other: &Table<'_>) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

impl fmt::Debug for Table<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

/// An array in a [`Document`].
#[derive(Clone, Copy)]
pub struct Array<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) id: u32,
}

impl<'a> Array<'a> {
    #[inline]
    fn items(&self) -> &'a [u32] {
        self.doc.array_items(self.id)
    }

    /// The number of items.
    #[inline]
    pub fn len(&self) -> usize {
        self.items().len()
    }

    /// Whether there are no items.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The item at `index`.
    #[inline]
    pub fn get(&self, index: usize) -> Option<Value<'a>> {
        self.items().get(index).map(|&n| self.doc.value(n))
    }

    /// The items, in order. (`for item in array` does the same.)
    #[inline]
    pub fn iter(&self) -> ArrayIter<'a> {
        ArrayIter {
            doc: self.doc,
            items: self.items().iter(),
        }
    }

    /// Whether this is an array of tables (`[[header]]`).
    #[inline]
    pub fn is_array_of_tables(&self) -> bool {
        self.doc.arrays[self.id as usize].is_tables()
    }
}

/// The items of an [`Array`], in order: see [`Array::iter`].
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

    // The slice's own loop, for `for_each` and the like.
    #[inline]
    fn fold<B, F: FnMut(B, Value<'a>) -> B>(self, init: B, mut f: F) -> B {
        let doc = self.doc;
        self.items.fold(init, move |acc, &n| f(acc, doc.value(n)))
    }
}

impl DoubleEndedIterator for ArrayIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.items.next_back().map(|&n| self.doc.value(n))
    }
}

impl ExactSizeIterator for ArrayIter<'_> {}

impl<'a> IntoIterator for Array<'a> {
    type Item = Value<'a>;
    type IntoIter = ArrayIter<'a>;

    #[inline]
    fn into_iter(self) -> ArrayIter<'a> {
        self.iter()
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

impl Default for Document {
    /// [`Document::new`].
    fn default() -> Document {
        Document::new()
    }
}

impl std::str::FromStr for Document {
    type Err = Error;

    /// [`Document::parse`].
    fn from_str(text: &str) -> Result<Document, Error> {
        Document::parse(text)
    }
}

impl fmt::Display for Value<'_> {
    /// The value as TOML writes it inline: `"text"`, `1.5`, `[1, 2]`,
    /// `{ a = 1 }`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.to_item(), f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_vectors_grow_by_what_the_text_so_far_needed() {
        // A quarter through the text with 100: room for the whole, and an
        // eighth more.
        assert_eq!(grown(100, 1, (250, 1000)), 450);
        // Early on, at most fourfold; at the end, by half.
        assert_eq!(grown(10, 1, (10, 1000)), 104);
        assert_eq!(grown(100, 1, (1000, 1000)), 166);
        // Always room for what is asked.
        assert_eq!(grown(10, 1000, (500, 1000)), 1010);
    }

    #[test]
    fn records_are_small() {
        use std::mem::size_of;
        assert_eq!(size_of::<Text>(), 8);
        assert_eq!(size_of::<Node>(), 12);
        assert_eq!(size_of::<Entry>(), 16);
        let side = Text::new(3, 9, true);
        assert_eq!(
            (side.start(), side.end(), side.side(), side.len()),
            (3, 9, true, 6)
        );
        assert!(!Text::new(3, 9, false).side());
        assert_eq!(
            Node::int(i64::MIN),
            Node::Integer(Bits::of(i64::MIN as u64))
        );
        let Node::Integer(b) = Node::int(-5) else {
            unreachable!()
        };
        assert_eq!(b.int(), -5);
        let Node::Float(b) = Node::float(-0.5) else {
            unreachable!()
        };
        assert_eq!(b.float(), -0.5);
    }

    #[test]
    fn dense_and_sparse_text_parse_alike() {
        // Vectors that start too small for the text grow while parsing.
        let dense: String = (0..5000).map(|i| format!("k{i} = [{i}, {i}]\n")).collect();
        let doc = Document::parse(&dense).unwrap();
        assert_eq!(doc.get_as::<Vec<i64>>("k4999").unwrap(), [4999, 4999]);
        let sparse = format!("# {}\nk = 1\n", "x".repeat(100_000));
        assert_eq!(
            Document::parse(&sparse)
                .unwrap()
                .get_as::<i64>("k")
                .unwrap(),
            1
        );
    }
}

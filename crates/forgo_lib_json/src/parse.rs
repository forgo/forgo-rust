//! The parser: JSON text (RFC 8259), or JSONC, to a [`Document`], in one
//! pass, without recursion (nesting costs heap, not stack).

use crate::doc::{ArrayData, Document, MAX_LEN, Member, Node, ObjectData, Spans, Text};
use crate::error::{Error, ErrorKind, Result};
use crate::swar;
use std::sync::{Arc, OnceLock};

/// Parsing options: plain JSON (the default) or JSONC, and the nesting
/// limit.
///
/// ```
/// use forgo_lib_json::{Document, ErrorKind, ParseOptions};
///
/// let shallow = ParseOptions::default().with_max_depth(2);
/// assert!(Document::parse_with("[[1]]", &shallow).is_ok());
/// let err = Document::parse_with("[[[1]]]", &shallow).unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::Depth);
///
/// let comments_only = ParseOptions::default().with_comments(true);
/// assert!(Document::parse_with("[1] // one", &comments_only).is_ok());
/// assert!(Document::parse_with("[1,]", &comments_only).is_err());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ParseOptions {
    /// The deepest nesting of arrays and objects (default 512).
    pub max_depth: usize,
    /// Allow `//` and `/* */` comments wherever whitespace may be
    /// (default `false`).
    pub comments: bool,
    /// Allow a comma after the last item of an array or member of an
    /// object (default `false`).
    pub trailing_commas: bool,
    /// How many threads [`Lines::parse_with`](crate::Lines::parse_with)
    /// may use: 1 (the default) parses on the calling thread, 0 uses
    /// every core.
    pub threads: usize,
    /// Texts shorter than this are parsed on one thread.
    pub(crate) parallel_from: usize,
}

impl Default for ParseOptions {
    fn default() -> ParseOptions {
        ParseOptions {
            max_depth: 512,
            comments: false,
            trailing_commas: false,
            threads: 1,
            parallel_from: crate::lines::PARALLEL_FROM,
        }
    }
}

impl ParseOptions {
    /// JSONC, JSON with comments, as VS Code reads it (`settings.json`,
    /// `tsconfig.json`): `//` and `/* */` comments, and trailing commas.
    ///
    /// ```
    /// use forgo_lib_json::{Document, ParseOptions};
    ///
    /// let doc = Document::parse_with("{\n  // Strict mode.\n  \"strict\": true,\n}", &ParseOptions::jsonc())?;
    /// assert!(doc.get_as::<bool>("strict")?);
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    pub fn jsonc() -> ParseOptions {
        ParseOptions {
            comments: true,
            trailing_commas: true,
            ..ParseOptions::default()
        }
    }

    /// These options with `max_depth`.
    pub fn with_max_depth(mut self, max_depth: usize) -> ParseOptions {
        self.max_depth = max_depth;
        self
    }

    /// These options, allowing comments or not.
    pub fn with_comments(mut self, comments: bool) -> ParseOptions {
        self.comments = comments;
        self
    }

    /// These options, allowing trailing commas or not.
    pub fn with_trailing_commas(mut self, trailing_commas: bool) -> ParseOptions {
        self.trailing_commas = trailing_commas;
        self
    }

    /// These options with `threads`: [`Lines::parse_with`](crate::Lines::parse_with)
    /// parses a large text's lines on up to that many threads (0: every
    /// core). The result is the same as on one thread, errors included.
    ///
    /// ```
    /// use forgo_lib_json::{Lines, ParseOptions};
    ///
    /// let text = "{\"level\": \"info\", \"ms\": 12}\n".repeat(50_000);
    /// let lines = Lines::parse_with(&text, &ParseOptions::default().with_threads(0))?;
    /// assert_eq!(lines.len(), 50_000);
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    pub fn with_threads(mut self, threads: usize) -> ParseOptions {
        self.threads = threads;
        self
    }

    /// These options parsing texts of any length on several threads, for
    /// tests.
    #[doc(hidden)]
    pub fn parallel_from(mut self, bytes: usize) -> ParseOptions {
        self.parallel_from = bytes;
        self
    }
}

impl Document {
    /// Parse JSON text.
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let doc = Document::parse(r#"{"name": "demo", "keywords": ["json", "parser"]}"#)?;
    /// assert_eq!(doc.get_as::<&str>("keywords[1]")?, "parser");
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// When `text` isn't valid JSON: the [`Error`] says what is wrong and
    /// where (its line and column).
    pub fn parse(text: &str) -> Result<Document> {
        parse(text, &ParseOptions::default(), false)
    }

    /// Parse JSONC: JSON with `//` and `/* */` comments and trailing
    /// commas ([`ParseOptions::jsonc`]). The comments are kept in the
    /// text, through edits.
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let mut doc = Document::parse_jsonc(r#"{
    ///   "compilerOptions": {
    ///     "strict": true, // keep this on
    ///   },
    /// }"#)?;
    /// doc.set("compilerOptions.strict", false)?;
    /// assert!(doc.to_string().contains(r#""strict": false, // keep this on"#));
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::parse`].
    pub fn parse_jsonc(text: &str) -> Result<Document> {
        parse(text, &ParseOptions::jsonc(), false)
    }

    /// Parse with options (JSONC, the nesting limit).
    ///
    /// # Errors
    ///
    /// As [`Document::parse`].
    pub fn parse_with(text: &str, options: &ParseOptions) -> Result<Document> {
        parse(text, options, false)
    }

    /// Parse a text of JSON values one after another (concatenated JSON,
    /// as `jq` writes them): a document for each. Values are separated by
    /// whitespace, or by nothing where a bracket or quote divides them
    /// (`[1][2]`); a number, `true`, `false` or `null` needs whitespace,
    /// a bracket or a quote after it. A text of only whitespace holds no
    /// values.
    ///
    /// Each document's text runs from the end of the value before it, so
    /// the whitespace (and with JSONC, the comments) between two values
    /// is the second one's; the last runs to the end of the text. Errors
    /// give positions in the whole text.
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let docs = Document::parse_many("{\"a\": 1}\n[2, 3]\n\"four\" 5")?;
    /// assert_eq!(docs.len(), 4);
    /// assert_eq!(docs[1].get_as::<u8>("[1]")?, 3);
    /// assert_eq!(docs[3].root().as_u64(), Some(5));
    ///
    /// let err = Document::parse_many("1 2\n{\"a\": }").unwrap_err();
    /// assert_eq!((err.line(), err.column()), (Some(2), Some(7)));
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// When the text isn't JSON values one after another: the [`Error`]
    /// says what is wrong and where.
    pub fn parse_many(text: &str) -> Result<Vec<Document>> {
        parse_many(text, &ParseOptions::default())
    }

    /// [`Document::parse_many`] with options (JSONC, the nesting limit).
    ///
    /// # Errors
    ///
    /// As [`Document::parse_many`].
    pub fn parse_many_with(text: &str, options: &ParseOptions) -> Result<Vec<Document>> {
        parse_many(text, options)
    }

    /// Parse bytes: UTF-8, with or without a byte order mark (the parser
    /// skips one).
    ///
    /// # Errors
    ///
    /// As [`Document::parse`], and [`ErrorKind::Encoding`] for bytes that
    /// aren't UTF-8.
    pub fn from_slice(bytes: &[u8]) -> Result<Document> {
        Document::from_slice_with(bytes, &ParseOptions::default())
    }

    /// Parse bytes with options.
    ///
    /// # Errors
    ///
    /// As [`Document::from_slice`].
    pub fn from_slice_with(bytes: &[u8], options: &ParseOptions) -> Result<Document> {
        parse(utf8(bytes)?, options, false)
    }

    /// Read and parse a file. The document remembers the file: every error
    /// it returns later names it, as [`Error::file`].
    ///
    /// ```no_run
    /// use forgo_lib_json::Document;
    ///
    /// let package = Document::read("package.json")?;
    /// let name: &str = package.get_as("name")?;
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Io`] when the file can't be read (with the I/O error as
    /// its source), and as [`Document::from_slice`]; with the file.
    pub fn read(path: impl AsRef<std::path::Path>) -> Result<Document> {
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
    ) -> Result<Document> {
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
}

impl std::str::FromStr for Document {
    type Err = Error;

    /// [`Document::parse`].
    fn from_str(text: &str) -> Result<Document> {
        Document::parse(text)
    }
}

/// `bytes` as text: UTF-8, or an [`ErrorKind::Encoding`] error.
pub(crate) fn utf8(bytes: &[u8]) -> Result<&str> {
    // UTF-16 starts with a byte order mark, or has a zero byte beside
    // each ASCII one (which UTF-8 allows, and JSON doesn't).
    if bytes.starts_with(&[0xfe, 0xff])
        || bytes.starts_with(&[0xff, 0xfe])
        || (bytes.len() >= 2 && (bytes[0] == 0) != (bytes[1] == 0))
    {
        return Err(Error::at(
            "",
            0,
            ErrorKind::Encoding,
            "invalid UTF-8 (the text looks like UTF-16; JSON is UTF-8)",
        ));
    }
    std::str::from_utf8(bytes).map_err(|e| {
        let valid = std::str::from_utf8(&bytes[..e.valid_up_to()]).expect("the valid prefix");
        Error::at(valid, valid.len(), ErrorKind::Encoding, "invalid UTF-8")
    })
}

/// Parse `text` into a document; with `spans`, recording where each part
/// is written, for editing.
pub(crate) fn parse(text: &str, options: &ParseOptions, spans: bool) -> Result<Document> {
    if text.len() >= MAX_LEN {
        return Err(Error::at(
            text,
            0,
            ErrorKind::TooLarge,
            "a document must be smaller than 2 GiB",
        ));
    }
    // Plain JSON parses with every check for comments, trailing commas
    // and spans compiled out.
    if spans || options.comments || options.trailing_commas {
        run::<ANY>(text, options, spans)
    } else {
        run::<DOC>(text, options, false)
    }
}

/// The JSON values of `text`, one after another: a document for each.
pub(crate) fn parse_many(text: &str, options: &ParseOptions) -> Result<Vec<Document>> {
    if text.len() >= MAX_LEN {
        return Err(Error::at(
            text,
            0,
            ErrorKind::TooLarge,
            "a text must be smaller than 2 GiB",
        ));
    }
    if options.comments || options.trailing_commas {
        many::<ANY>(text, options)
    } else {
        many::<DOC>(text, options)
    }
}

/// The parser's modes: plain JSON documents, plain JSON Lines, or
/// anything (every option checked as it parses).
pub(crate) const DOC: u8 = 0;
pub(crate) const LINES: u8 = 1;
pub(crate) const ANY: u8 = 2;

fn run<const MODE: u8>(text: &str, options: &ParseOptions, spans: bool) -> Result<Document> {
    let mut p = Parser::<MODE>::new(text, options, text.len());
    if spans {
        p.spans = Some(Box::default());
    }
    let root = p.document()?;
    Ok(p.finish(Arc::from(text), root, options))
}

/// Each value of `text` as a document of its own (see
/// [`Document::parse_many`]).
fn many<const MODE: u8>(text: &str, options: &ParseOptions) -> Result<Vec<Document>> {
    let mut docs: Vec<Document> = Vec::new();
    // Where the next document's text starts, and the lines and the
    // characters of the last line before it.
    let (mut at, mut lines, mut columns) = (0, 0, 0);
    // The last value was a number or literal: what follows needs a gap.
    let mut bare = false;
    while at < text.len() {
        let rest = &text[at..];
        let base = (lines, at, columns);
        // Sized for a modest value, not the rest of the text: each
        // document's arrays grow to fit it.
        let mut p = Parser::<MODE>::new(rest, options, rest.len().min(4096));
        if at == 0 && rest.starts_with('\u{feff}') {
            p.i = 3;
        }
        if bare
            && !matches!(
                p.peek(),
                Some(b' ' | b'\t' | b'\r' | b'\n' | b'[' | b'{' | b'"')
            )
            && !(p.comments && p.peek() == Some(b'/'))
        {
            let found = p.found_here();
            return Err(p
                .error(
                    0,
                    ErrorKind::Syntax,
                    format!("expected a space between two values, found {found}"),
                )
                .shifted(base));
        }
        p.ws();
        if let Some(open) = p.unclosed_comment {
            return Err(p.error(open, ErrorKind::Syntax, "").shifted(base));
        }
        if p.i == p.b.len() {
            // Only whitespace (and comments) left: the last document's.
            if let Some(last) = docs.last_mut() {
                last.src = Arc::from(&text[last.base.1..]);
            }
            break;
        }
        let root = p.values().map_err(|e| e.shifted(base))?;
        bare = matches!(
            p.nodes[root as usize],
            Node::Number(_) | Node::Bool { .. } | Node::Null { .. }
        );
        let end = p.i;
        let doc_text = &rest[..end];
        let mut doc = p.finish(Arc::from(doc_text), root, options);
        doc.base = base;
        docs.push(doc);
        at += end;
        match doc_text.rfind('\n') {
            Some(nl) => {
                lines += doc_text.bytes().filter(|&b| b == b'\n').count();
                columns = doc_text[nl + 1..].chars().count();
            }
            None => columns += doc_text.chars().count(),
        }
    }
    Ok(docs)
}

/// The lines of `text[start..end]`, `start` at a line's start and `end`
/// after a line break or at the end, parsed into one arena that shares
/// `shared` (all of `text`): the document, the root of each line that
/// holds a value, and where each such line is (without its line break).
/// A byte order mark may start the text if it starts the stream
/// (`first`).
pub(crate) type LinesOf = (Document, Vec<u32>, Vec<(u32, u32)>);

pub(crate) fn parse_lines(
    text: &str,
    shared: &Arc<str>,
    (start, end): (usize, usize),
    first: bool,
    options: &ParseOptions,
) -> Result<LinesOf> {
    if options.comments || options.trailing_commas {
        lines_in::<ANY>(text, shared, (start, end), first, options)
    } else {
        lines_in::<LINES>(text, shared, (start, end), first, options)
    }
}

fn lines_in<const MODE: u8>(
    text: &str,
    shared: &Arc<str>,
    (start, end): (usize, usize),
    first: bool,
    options: &ParseOptions,
) -> Result<LinesOf> {
    let mut p = Parser::<MODE>::new(&text[..end], options, end - start);
    p.line_mode = true;
    p.i = start;
    p.from = start;
    if first && text[start..end].starts_with('\u{feff}') {
        p.i += 3;
    }
    let mut roots = Vec::new();
    let mut ranges = Vec::new();
    p.lines(&mut roots, &mut ranges)?;
    let root = roots.first().copied().unwrap_or(0);
    Ok((p.finish(shared.clone(), root, options), roots, ranges))
}

/// Make room in `v` for `extra` more. A full vector grows to what the
/// share of the text parsed so far (`progress`) suggests the whole needs,
/// and an eighth more: at least by half, at most fourfold.
#[inline(always)]
fn room<T>(v: &mut Vec<T>, extra: usize, progress: (usize, usize)) {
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

/// [`room`] for text.
#[inline(always)]
fn room_text(s: &mut String, extra: usize, progress: (usize, usize)) {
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

/// Whitespace: 1 for a space, tab or carriage return, 2 for a line
/// break, 0 for anything else.
pub(crate) const WS: [u8; 256] = {
    let mut t = [0u8; 256];
    t[b' ' as usize] = 1;
    t[b'\t' as usize] = 1;
    t[b'\r' as usize] = 1;
    t[b'\n' as usize] = 2;
    t
};

/// An array or object being parsed.
#[derive(Clone, Copy)]
struct Frame {
    /// Its id in `arrays` or `objects`.
    id: u32,
    /// Its node.
    node: u32,
    /// Where its items or members start in `open_items` or
    /// `open_members`.
    base: u32,
    object: bool,
}

/// A parser in mode `MODE` ([`DOC`], [`LINES`] or [`ANY`]).
struct Parser<'s, const MODE: u8> {
    src: &'s str,
    b: &'s [u8],
    i: usize,
    /// Each value is on one line: whitespace doesn't take line breaks.
    line_mode: bool,
    max_depth: usize,
    comments: bool,
    trailing_commas: bool,
    /// Where a `/*` comment without its `*/` starts (the text ends in it).
    unclosed_comment: Option<usize>,
    side: String,
    nodes: Vec<Node>,
    arrays: Vec<ArrayData>,
    items: Vec<u32>,
    objects: Vec<ObjectData>,
    members: Vec<Member>,
    /// The items of the open arrays, outer arrays' first. An array's
    /// items move to `items` when it closes, so each array's are
    /// contiguous there.
    open_items: Vec<u32>,
    /// The members of the open objects, as `open_items`. The last one's
    /// value is filled in when it has been parsed.
    open_members: Vec<Member>,
    /// The open arrays and objects, innermost last.
    stack: Vec<Frame>,
    /// Where the text being parsed starts, and how long it is: the
    /// arrays grow to what the share parsed so far suggests they need.
    from: usize,
    size: usize,
    /// Where things are, when parsing for an edit.
    spans: Option<Box<Spans>>,
    /// With `spans`: where the keys of `open_members` start.
    open_keys: Vec<u32>,
}

/// A member whose value isn't parsed yet.
const PENDING: u32 = u32::MAX;

impl<'s, const MODE: u8> Parser<'s, MODE> {
    /// A parser of `size` bytes of `src`.
    fn new(src: &'s str, options: &ParseOptions, size: usize) -> Parser<'s, MODE> {
        // A modest start: JSON has a value every 10 to 50 bytes, and the
        // arrays grow by what the text parsed so far suggests (`room`).
        Parser {
            src,
            b: src.as_bytes(),
            i: 0,
            line_mode: MODE == LINES,
            max_depth: options.max_depth,
            comments: options.comments,
            trailing_commas: options.trailing_commas,
            unclosed_comment: None,
            side: String::new(),
            nodes: Vec::with_capacity(size / 40 + 32),
            arrays: Vec::with_capacity(size / 1024 + 8),
            items: Vec::with_capacity(size / 192 + 16),
            objects: Vec::with_capacity(size / 1024 + 8),
            members: Vec::with_capacity(size / 96 + 16),
            open_items: Vec::with_capacity(32),
            open_members: Vec::with_capacity(16),
            stack: Vec::with_capacity(8),
            from: 0,
            size,
            spans: None,
            open_keys: Vec::new(),
        }
    }

    /// How much of the text has been parsed, of how much.
    #[inline(always)]
    fn progress(&self) -> (usize, usize) {
        (self.i - self.from, self.size)
    }

    #[inline(always)]
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    /// Add a node written from `at` to the current position.
    #[inline(always)]
    fn push(&mut self, node: Node, at: usize) -> u32 {
        let n = self.nodes.len() as u32;
        let progress = self.progress();
        room(&mut self.nodes, 1, progress);
        self.nodes.push(node);
        if MODE == ANY
            && let Some(spans) = &mut self.spans
        {
            spans.node.push((at as u32, self.i as u32));
        }
        n
    }

    /// Record that node `n` (an array or object) ends here.
    #[inline(always)]
    fn end(&mut self, n: u32) {
        if MODE == ANY
            && let Some(spans) = &mut self.spans
        {
            spans.node[n as usize].1 = self.i as u32;
        }
    }

    /// Skip whitespace (spaces, tabs and line breaks), and comments when
    /// they are allowed.
    #[inline(always)]
    fn ws(&mut self) {
        if MODE == DOC {
            while let Some(&c) = self.b.get(self.i) {
                match WS[usize::from(c)] {
                    0 => return,
                    1 => self.i += 1,
                    // A line break: indentation follows.
                    _ => {
                        self.i += 1;
                        self.spaces();
                    }
                }
            }
            return;
        }
        if MODE == LINES {
            while let Some(b' ' | b'\r' | b'\t') = self.peek() {
                self.i += 1;
            }
            return;
        }
        while let Some(c) = self.peek() {
            match c {
                b' ' | b'\r' | b'\t' => self.i += 1,
                b'\n' if !self.line_mode => {
                    self.i += 1;
                    self.spaces();
                }
                b'/' if self.comments && self.comment() => {}
                _ => return,
            }
        }
    }

    /// Indentation: past runs of eight spaces, one comparison each (the
    /// rest a byte at a time, in `ws`).
    #[inline(always)]
    fn spaces(&mut self) {
        while swar::word(self.b, self.i) == Some(swar::SPACES) {
            self.i += 8;
        }
    }

    /// Skip the comment at `/`, if there is one.
    #[inline(never)]
    fn comment(&mut self) -> bool {
        let rest = &self.b[self.i..];
        match rest.get(1) {
            Some(b'/') => {
                let len = rest
                    .iter()
                    .position(|&c| c == b'\n' || c == b'\r')
                    .unwrap_or(rest.len());
                self.i += len;
                true
            }
            Some(b'*') => {
                // On one line, when each value is.
                let body = match self.line_mode {
                    true => {
                        let len = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
                        &rest[2..len.max(2)]
                    }
                    false => &rest[2..],
                };
                match body.windows(2).position(|w| w == b"*/") {
                    Some(at) => self.i += 2 + at + 2,
                    None => {
                        self.unclosed_comment = Some(self.i);
                        self.i += 2 + body.len();
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// The document: the arena, with `root` and `src` (the text it
    /// indexes).
    fn finish(self, src: Arc<str>, root: u32, options: &ParseOptions) -> Document {
        Document {
            src,
            side: self.side,
            nodes: self.nodes,
            arrays: self.arrays,
            items: self.items,
            objects: self.objects,
            members: self.members,
            root,
            index: OnceLock::new(),
            file: None,
            options: *options,
            spans: self.spans,
            base: (0, 0, 0),
        }
    }

    /// Every line from the current position to the end of the text: the
    /// root of each line that holds a value, and where that line is
    /// (without its line break). Blank lines are skipped.
    fn lines(&mut self, roots: &mut Vec<u32>, ranges: &mut Vec<(u32, u32)>) -> Result<()> {
        while self.i < self.b.len() {
            let start = self.i;
            self.ws();
            if !matches!(self.peek(), None | Some(b'\n')) {
                let root = self.values()?;
                self.ws();
                if let Some(at) = self.unclosed_comment {
                    return Err(self.error(at, ErrorKind::Syntax, ""));
                }
                if !matches!(self.peek(), None | Some(b'\n')) {
                    let found = self.found_here();
                    return Err(self.error(
                        self.i,
                        ErrorKind::Syntax,
                        format!(
                            "expected the end of the line, found {found} (JSON Lines has one value per line)"
                        ),
                    ));
                }
                let end = if self.i > start && self.b[self.i - 1] == b'\r' {
                    self.i - 1
                } else {
                    self.i
                };
                roots.push(root);
                ranges.push((start as u32, end as u32));
            }
            if let Some(at) = self.unclosed_comment {
                return Err(self.error(at, ErrorKind::Syntax, ""));
            }
            // Past the line break.
            self.i += 1;
        }
        Ok(())
    }

    fn document(&mut self) -> Result<u32> {
        if self.src.starts_with('\u{feff}') {
            self.i = 3;
        }
        self.ws();
        let root = self.values()?;
        self.ws();
        if let Some(at) = self.unclosed_comment {
            return Err(self.error(at, ErrorKind::Syntax, ""));
        }
        if self.i < self.b.len() {
            let found = self.found_here();
            return Err(self.error(
                self.i,
                ErrorKind::Syntax,
                format!("expected the end of the text, found {found}"),
            ));
        }
        Ok(root)
    }

    /// The value at the current position, with everything in it.
    fn values(&mut self) -> Result<u32> {
        'value: loop {
            let at = self.i;
            let mut node = match self.peek() {
                Some(b'"') => {
                    let t = self.string()?;
                    self.push(Node::String(t), at)
                }
                Some(b'-' | b'0'..=b'9') => {
                    let t = self.number()?;
                    self.push(Node::Number(t), at)
                }
                Some(b'{') => {
                    self.open(at)?;
                    self.i += 1;
                    self.ws();
                    let id = self.objects.len() as u32;
                    let progress = self.progress();
                    room(&mut self.objects, 1, progress);
                    self.objects.push(ObjectData {
                        start: 0,
                        len: 0,
                        at: at as u32,
                    });
                    let node = self.push(Node::Object(id), at);
                    if self.peek() == Some(b'}') {
                        self.i += 1;
                        self.end(node);
                        node
                    } else {
                        self.stack.push(Frame {
                            id,
                            node,
                            base: self.open_members.len() as u32,
                            object: true,
                        });
                        self.key()?;
                        continue 'value;
                    }
                }
                Some(b'[') => {
                    self.open(at)?;
                    self.i += 1;
                    self.ws();
                    let id = self.arrays.len() as u32;
                    let progress = self.progress();
                    room(&mut self.arrays, 1, progress);
                    self.arrays.push(ArrayData {
                        start: 0,
                        len: 0,
                        at: at as u32,
                    });
                    let node = self.push(Node::Array(id), at);
                    if self.peek() == Some(b']') {
                        self.i += 1;
                        self.end(node);
                        node
                    } else {
                        self.stack.push(Frame {
                            id,
                            node,
                            base: self.open_items.len() as u32,
                            object: false,
                        });
                        continue 'value;
                    }
                }
                Some(b't') if self.literal(b"true") => self.push(
                    Node::Bool {
                        value: true,
                        at: at as u32,
                    },
                    at,
                ),
                Some(b'f') if self.literal(b"false") => self.push(
                    Node::Bool {
                        value: false,
                        at: at as u32,
                    },
                    at,
                ),
                Some(b'n') if self.literal(b"null") => self.push(Node::Null { at: at as u32 }, at),
                _ => return Err(self.no_value()),
            };
            // `node` is complete: add it to the array or object it is in,
            // and close those it ends.
            loop {
                let Some(&frame) = self.stack.last() else {
                    return Ok(node);
                };
                if frame.object {
                    let last = self.open_members.len() - 1;
                    self.open_members[last].node = node;
                } else {
                    self.open_items.push(node);
                }
                self.ws();
                match (self.peek(), frame.object) {
                    (Some(b','), object) => {
                        self.i += 1;
                        self.ws();
                        if MODE == ANY && self.trailing_commas {
                            match (self.peek(), object) {
                                (Some(b']'), false) => {
                                    self.i += 1;
                                    self.stack.pop();
                                    node = self.close_array(frame);
                                    continue;
                                }
                                (Some(b'}'), true) => {
                                    self.i += 1;
                                    self.stack.pop();
                                    node = self.close_object(frame);
                                    continue;
                                }
                                _ => {}
                            }
                        }
                        if object {
                            self.key()?;
                        }
                        continue 'value;
                    }
                    (Some(b']'), false) => {
                        self.i += 1;
                        self.stack.pop();
                        node = self.close_array(frame);
                    }
                    (Some(b'}'), true) => {
                        self.i += 1;
                        self.stack.pop();
                        node = self.close_object(frame);
                    }
                    _ => return Err(self.not_closed(frame)),
                }
            }
        }
    }

    /// Check the depth before opening an array or object at `at`.
    #[inline(always)]
    fn open(&self, at: usize) -> Result<()> {
        if self.stack.len() >= self.max_depth {
            return Err(self.error(
                at,
                ErrorKind::Depth,
                format!(
                    "arrays and objects nested deeper than {} levels",
                    self.max_depth
                ),
            ));
        }
        Ok(())
    }

    /// The array's node, with its items moved into place.
    fn close_array(&mut self, frame: Frame) -> u32 {
        let base = frame.base as usize;
        let start = self.items.len() as u32;
        let (n, progress) = (self.open_items.len() - base, self.progress());
        room(&mut self.items, n, progress);
        self.items.extend_from_slice(&self.open_items[base..]);
        let a = &mut self.arrays[frame.id as usize];
        a.start = start;
        a.len = (self.open_items.len() - base) as u32;
        self.open_items.truncate(base);
        self.end(frame.node);
        frame.node
    }

    /// The object's node, with its members moved into place.
    fn close_object(&mut self, frame: Frame) -> u32 {
        let base = frame.base as usize;
        let start = self.members.len() as u32;
        let (n, progress) = (self.open_members.len() - base, self.progress());
        room(&mut self.members, n, progress);
        self.members.extend_from_slice(&self.open_members[base..]);
        let o = &mut self.objects[frame.id as usize];
        o.start = start;
        o.len = (self.open_members.len() - base) as u32;
        self.open_members.truncate(base);
        if MODE == ANY
            && let Some(spans) = &mut self.spans
        {
            spans.key.extend_from_slice(&self.open_keys[base..]);
            self.open_keys.truncate(base);
        }
        self.end(frame.node);
        frame.node
    }

    /// Whether the text continues with the word `lit` (and it ends
    /// there).
    #[inline(always)]
    fn literal(&mut self, lit: &[u8]) -> bool {
        let end = self.i + lit.len();
        if self.b.get(self.i..end) == Some(lit)
            && !matches!(self.b.get(end), Some(c) if c.is_ascii_alphanumeric() || *c == b'_')
        {
            self.i = end;
            true
        } else {
            false
        }
    }

    /// A key and its colon (with the whitespace after it), as a pending
    /// member of the innermost object.
    #[inline]
    fn key(&mut self) -> Result<()> {
        if self.peek() != Some(b'"') {
            return Err(self.no_key());
        }
        if MODE == ANY && self.spans.is_some() {
            self.open_keys.push(self.i as u32);
        }
        let key = self.string()?;
        self.ws();
        if self.peek() != Some(b':') {
            let found = self.found_here();
            return Err(self.error(
                self.i,
                ErrorKind::Syntax,
                format!("expected `:` after the key, found {found}"),
            ));
        }
        self.i += 1;
        self.ws();
        self.open_members.push(Member { key, node: PENDING });
        Ok(())
    }

    /// A string at its opening quote: its contents.
    #[inline]
    fn string(&mut self) -> Result<Text> {
        let start = self.i + 1;
        let end = scan(self.b, start);
        if self.b.get(end) == Some(&b'"') {
            self.i = end + 1;
            return Ok(Text::new(start as u32, end as u32, false));
        }
        self.escaped_string(end)
    }

    /// The rest of a string from `at`, a backslash or an error: decoded
    /// into the side buffer.
    #[cold]
    fn escaped_string(&mut self, mut at: usize) -> Result<Text> {
        let open = self.i;
        let start = self.side.len();
        // Room for the string's text so far, and more of the same.
        let progress = self.progress();
        room_text(&mut self.side, at - open + 64, progress);
        self.side.push_str(&self.src[open + 1..at]);
        loop {
            match self.b.get(at) {
                Some(b'"') => {
                    self.i = at + 1;
                    return Ok(Text::new(start as u32, self.side.len() as u32, true));
                }
                Some(b'\\') => at = self.escape(at)?,
                Some(&c) => return Err(self.control_in_string(at, c)),
                None => {
                    return Err(self.error(open, ErrorKind::String, "unterminated string"));
                }
            }
            let end = scan(self.b, at);
            let progress = self.progress();
            room_text(&mut self.side, end - at + 4, progress);
            self.side.push_str(&self.src[at..end]);
            at = end;
        }
    }

    /// The escape at `at` (a backslash), decoded into the side buffer:
    /// where the text after it starts.
    fn escape(&mut self, at: usize) -> Result<usize> {
        let c = match self.b.get(at + 1) {
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b'/') => '/',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'u') => return self.unicode_escape(at),
            Some(_) => {
                let c = self.src[at + 1..].chars().next().unwrap_or_default();
                let shown = if c.is_control() {
                    format!("U+{:04X}", c as u32)
                } else {
                    format!("`\\{c}`")
                };
                return Err(self.error(
                    at,
                    ErrorKind::String,
                    format!(
                        "invalid escape {shown} (JSON's are `\\\"`, `\\\\`, `\\/`, `\\b`, `\\f`, `\\n`, `\\r`, `\\t` and `\\uXXXX`)"
                    ),
                ));
            }
            None => {
                return Err(self.error(self.i, ErrorKind::String, "unterminated string"));
            }
        };
        self.side.push(c);
        Ok(at + 2)
    }

    /// A `\uXXXX` escape at `at`, or a surrogate pair of them.
    fn unicode_escape(&mut self, at: usize) -> Result<usize> {
        let Some(unit) = hex4(self.b, at + 2) else {
            return Err(self.error(at, ErrorKind::String, "`\\u` needs four hex digits"));
        };
        let (c, end) = match unit {
            0xd800..=0xdbff => {
                let low = match self.b.get(at + 6..at + 8) {
                    Some(b"\\u") => hex4(self.b, at + 8).filter(|u| (0xdc00..=0xdfff).contains(u)),
                    _ => None,
                };
                let Some(low) = low else {
                    return Err(self.error(
                        at,
                        ErrorKind::String,
                        format!(
                            "lone surrogate `{}`: a high surrogate must be followed by a low one (`\\uDC00` to `\\uDFFF`)",
                            &self.src[at..at + 6]
                        ),
                    ));
                };
                let c = 0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00);
                (c, at + 12)
            }
            0xdc00..=0xdfff => {
                return Err(self.error(
                    at,
                    ErrorKind::String,
                    format!(
                        "lone surrogate `{}`: a low surrogate must follow a high one (`\\uD800` to `\\uDBFF`)",
                        &self.src[at..at + 6]
                    ),
                ));
            }
            c => (c, at + 6),
        };
        self.side
            .push(char::from_u32(c).expect("surrogates are handled above"));
        Ok(end)
    }

    /// A number at the current position: its text.
    #[inline]
    fn number(&mut self) -> Result<Text> {
        let b = self.b;
        let start = self.i;
        let mut i = start;
        if b[i] == b'-' {
            i += 1;
        }
        match b.get(i) {
            Some(b'0') => {
                i += 1;
                if let Some(b'0'..=b'9') = b.get(i) {
                    return Err(self.error(
                        start,
                        ErrorKind::Number,
                        "a number can't start with a zero followed by digits",
                    ));
                }
            }
            Some(b'1'..=b'9') => i = digits(b, i + 1),
            _ => return Err(self.no_digit(i, "after `-`")),
        }
        if b.get(i) == Some(&b'.') {
            i += 1;
            if !matches!(b.get(i), Some(b'0'..=b'9')) {
                return Err(self.no_digit(i, "after the decimal point"));
            }
            i = digits(b, i + 1);
        }
        if let Some(b'e' | b'E') = b.get(i) {
            i += 1;
            if let Some(b'+' | b'-') = b.get(i) {
                i += 1;
            }
            if !matches!(b.get(i), Some(b'0'..=b'9')) {
                return Err(self.no_digit(i, "in the exponent"));
            }
            i = digits(b, i + 1);
        }
        self.i = i;
        Ok(Text::new(start as u32, i as u32, false))
    }

    // -----------------------------------------------------------------
    // Errors
    // -----------------------------------------------------------------

    #[cold]
    #[inline(never)]
    fn error(&self, at: usize, kind: ErrorKind, message: impl Into<String>) -> Error {
        // A comment without its end swallowed the rest of the text: that
        // is what's wrong.
        if let Some(open) = self.unclosed_comment {
            return Error::at(
                self.src,
                open,
                ErrorKind::Syntax,
                "a comment without its closing `*/`",
            );
        }
        Error::at(self.src, at, kind, message)
    }

    /// What is at the current position, for errors.
    #[cold]
    #[inline(never)]
    fn found_here(&self) -> String {
        self.describe(self.i)
    }

    /// What is at `at`, for errors: `x`, a tab, the end of the line or
    /// the end of the text.
    #[cold]
    #[inline(never)]
    fn describe(&self, at: usize) -> String {
        let rest = &self.src[at..];
        match rest.chars().next() {
            None if self.line_mode => "the end of the line".into(),
            None => "the end of the text".into(),
            Some('\n' | '\r') => "the end of the line".into(),
            Some('/') if rest.starts_with("//") || rest.starts_with("/*") => {
                "`/` (JSON has no comments: for JSONC, use `Document::parse_jsonc`)".into()
            }
            Some('\t') => "a tab".into(),
            Some(c) if c.is_control() => format!("a control character (U+{:04X})", c as u32),
            Some(c) => format!("`{c}`"),
        }
    }

    /// The word at the current position: letters, digits and `_`.
    #[cold]
    fn word_here(&self) -> &str {
        let rest = &self.src[self.i..];
        &rest[..rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len())]
    }

    /// Whether the last thing before the current position (past
    /// whitespace) is a comma.
    #[cold]
    fn after_comma(&self) -> bool {
        self.b[..self.i]
            .iter()
            .rev()
            .find(|c| !matches!(c, b' ' | b'\n' | b'\r' | b'\t'))
            == Some(&b',')
    }

    /// The error where a value was expected and isn't.
    #[cold]
    #[inline(never)]
    fn no_value(&self) -> Error {
        let word = self.word_here();
        let message = if word.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            let lower = word.to_ascii_lowercase();
            let literal = ["true", "false", "null"]
                .into_iter()
                .find(|l| l.starts_with(&lower));
            let hint = match lower.as_str() {
                "true" | "false" | "null" => format!("JSON writes it `{lower}`"),
                "none" | "nil" | "undefined" => "JSON's is `null`".into(),
                "nan" | "infinity" | "inf" => "JSON numbers are finite".into(),
                _ => match literal {
                    Some(l) => format!("did you mean `{l}`?"),
                    None => format!("a string is quoted: `\"{word}\"`"),
                },
            };
            format!("expected a value, found `{word}` ({hint})")
        } else {
            let found = self.found_here();
            match self.peek() {
                Some(b']') if self.after_comma() => {
                    format!("expected a value, found {found} (a trailing comma isn't allowed)")
                }
                Some(b'\'') => {
                    format!("expected a value, found {found} (JSON strings are in double quotes)")
                }
                Some(b'+' | b'.') => {
                    format!("expected a value, found {found} (a number starts with a digit or `-`)")
                }
                _ => format!("expected a value, found {found}"),
            }
        };
        self.error(self.i, ErrorKind::Syntax, message)
    }

    /// The error where a key was expected and isn't.
    #[cold]
    #[inline(never)]
    fn no_key(&self) -> Error {
        let word = self.word_here();
        let found = self.found_here();
        let message = match self.peek() {
            _ if !word.is_empty() => {
                format!("expected a key (a string), found `{word}` (keys are quoted: `\"{word}\"`)")
            }
            Some(b'}') if self.after_comma() => {
                format!("expected a key (a string), found {found} (a trailing comma isn't allowed)")
            }
            Some(b'\'') => format!(
                "expected a key (a string), found {found} (JSON strings are in double quotes)"
            ),
            _ => format!("expected a key (a string), found {found}"),
        };
        self.error(self.i, ErrorKind::Syntax, message)
    }

    /// The error after a value in `frame`, which isn't followed by a comma
    /// or its closing bracket.
    #[cold]
    #[inline(never)]
    fn not_closed(&self, frame: Frame) -> Error {
        let (close, kind, at) = if frame.object {
            ('}', "object", self.objects[frame.id as usize].at)
        } else {
            (']', "array", self.arrays[frame.id as usize].at)
        };
        let found = self.found_here();
        let at_end = self.i == self.b.len() || (self.line_mode && self.b[self.i] == b'\n');
        let message = if at_end {
            let open = Error::at(self.src, at as usize, ErrorKind::Syntax, "");
            let (line, column) = (open.line().unwrap_or(1), open.column().unwrap_or(1));
            if self.line_mode {
                // On the same line: and a line read alone doesn't know
                // its number.
                format!(
                    "expected `,` or `{close}`, found {found} (the {kind} at column {column} isn't closed)"
                )
            } else {
                format!(
                    "expected `,` or `{close}`, found {found} (the {kind} at line {line}, column {column} isn't closed)"
                )
            }
        } else {
            format!("expected `,` or `{close}`, found {found}")
        };
        self.error(self.i, ErrorKind::Syntax, message)
    }

    /// The error for a number without a digit at `at` (`what`: where
    /// one was expected).
    #[cold]
    #[inline(never)]
    fn no_digit(&self, at: usize, what: &str) -> Error {
        let found = self.describe(at);
        self.error(
            at,
            ErrorKind::Number,
            format!("expected a digit {what}, found {found}"),
        )
    }

    /// The error for the control character `c` at `at` in a string.
    #[cold]
    #[inline(never)]
    fn control_in_string(&self, at: usize, c: u8) -> Error {
        let message = match c {
            b'\n' | b'\r' => "a line break in a string must be escaped (as `\\n`); is the string missing its closing quote?".to_string(),
            b'\t' => "a tab in a string must be escaped (as `\\t`)".to_string(),
            c => format!("a control character in a string must be escaped (as `\\u{c:04X}`)"),
        };
        self.error(at, ErrorKind::String, message)
    }
}

/// From `i`, the first byte that ends a run of plain string text: a
/// quote, a backslash or a control character (or the end).
#[inline(always)]
pub(crate) fn scan(b: &[u8], mut i: usize) -> usize {
    while let Some(x) = swar::word(b, i) {
        let m = swar::eq(x, b'"') | swar::eq(x, b'\\') | swar::less_than(x, 0x20);
        if m != 0 {
            return i + swar::first(m);
        }
        i += 8;
    }
    while let Some(&c) = b.get(i) {
        if c == b'"' || c == b'\\' || c < 0x20 {
            break;
        }
        i += 1;
    }
    i
}

/// The length of the JSON number at the start of `b`, if one starts
/// there.
pub(crate) fn number_len(b: &[u8]) -> Option<usize> {
    let mut i = usize::from(b.first() == Some(&b'-'));
    match b.get(i)? {
        b'0' => i += 1,
        b'1'..=b'9' => i = digits(b, i + 1),
        _ => return None,
    }
    if b.get(i) == Some(&b'.') {
        if !matches!(b.get(i + 1), Some(b'0'..=b'9')) {
            return None;
        }
        i = digits(b, i + 1);
    }
    if let Some(b'e' | b'E') = b.get(i) {
        i += 1;
        if let Some(b'+' | b'-') = b.get(i) {
            i += 1;
        }
        if !matches!(b.get(i), Some(b'0'..=b'9')) {
            return None;
        }
        i = digits(b, i + 1);
    }
    Some(i)
}

/// The end of the digits from `i`: eight at a time, then one at a time.
#[inline(always)]
fn digits(b: &[u8], mut i: usize) -> usize {
    while let Some(v) = swar::word(b, i) {
        if !crate::num::is_8digits(v) {
            break;
        }
        i += 8;
    }
    while let Some(b'0'..=b'9') = b.get(i) {
        i += 1;
    }
    i
}

/// The four hex digits at `at`, as a number.
#[inline]
pub(crate) fn hex4(b: &[u8], at: usize) -> Option<u32> {
    let mut v = 0;
    for &c in b.get(at..at + 4)? {
        v = v * 16 + (c as char).to_digit(16)?;
    }
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indentation_of_every_length() {
        // Runs of spaces around the eight-byte steps, with tabs and
        // carriage returns among them, before values and at the end.
        for n in 0..40 {
            let pad = " ".repeat(n);
            for text in [
                format!("{{\n{pad}\"a\": [\n{pad}1,\n{pad}\t{pad}2\r\n{pad}]\n{pad}}}\n{pad}"),
                format!("[\n{pad}12345678901234567890,{pad}\n{pad}-0.123456789012345678e+12\n]"),
            ] {
                let doc = Document::parse(&text).unwrap_or_else(|e| panic!("{n}: {e}"));
                let jsonc = Document::parse_jsonc(&text).unwrap();
                assert_eq!(doc.root().to_string(), jsonc.root().to_string());
                assert!(doc.root().to_string().len() < 60, "{n}");
            }
        }
        // Digits eight at a time, up to the end of the text.
        for n in 1..30 {
            let digits = "1234567890".repeat(3)[..n].to_string();
            let doc = Document::parse(&digits).unwrap();
            assert_eq!(doc.root().as_number().unwrap().as_str(), digits);
            assert!(Document::parse(&format!("{digits}x")).is_err());
        }
    }

    #[test]
    fn scans_to_the_first_quote_backslash_or_control() {
        assert_eq!(scan(b"abcdefghij\"", 0), 10);
        assert_eq!(scan(b"abc\\\"", 0), 3);
        assert_eq!(scan(b"abcdefgh\x01", 0), 8);
        assert_eq!(scan(b"abc\x7f\"", 0), 4);
        assert_eq!(scan(b"abc", 0), 3);
        assert_eq!(scan("é\"".as_bytes(), 0), 2);
    }
}

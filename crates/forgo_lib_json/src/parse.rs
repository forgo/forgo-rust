//! The parser: JSON text (RFC 8259), or JSONC, to a [`Document`], in one
//! pass, without recursion (nesting costs heap, not stack).

use crate::doc::{ArrayData, Document, MAX_LEN, Member, Node, ObjectData, Spans, Text};
use crate::error::{Error, ErrorKind, Result};
use crate::swar;
use std::sync::OnceLock;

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
}

impl Default for ParseOptions {
    fn default() -> ParseOptions {
        ParseOptions {
            max_depth: 512,
            comments: false,
            trailing_commas: false,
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
        match std::str::from_utf8(bytes) {
            Ok(text) => parse(text, options, false),
            Err(e) => {
                let valid =
                    std::str::from_utf8(&bytes[..e.valid_up_to()]).expect("the valid prefix");
                Err(Error::at(
                    valid,
                    valid.len(),
                    ErrorKind::Encoding,
                    "invalid UTF-8",
                ))
            }
        }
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
        run::<false>(text, options, spans)
    } else {
        run::<true>(text, options, false)
    }
}

fn run<const PLAIN: bool>(text: &str, options: &ParseOptions, spans: bool) -> Result<Document> {
    let mut p = Parser::<PLAIN>::new(text, options);
    if spans {
        p.spans = Some(Box::default());
    }
    let root = p.document()?;
    Ok(Document {
        src: text.into(),
        side: p.side,
        nodes: p.nodes,
        arrays: p.arrays,
        items: p.items,
        objects: p.objects,
        members: p.members,
        root,
        index: OnceLock::new(),
        file: None,
        options: *options,
        spans: p.spans,
    })
}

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

/// With `PLAIN`, a parser of plain JSON: no comments, no trailing commas,
/// no spans.
struct Parser<'s, const PLAIN: bool> {
    src: &'s str,
    b: &'s [u8],
    i: usize,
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
    /// Where things are, when parsing for an edit.
    spans: Option<Box<Spans>>,
    /// With `spans`: where the keys of `open_members` start.
    open_keys: Vec<u32>,
}

/// A member whose value isn't parsed yet.
const PENDING: u32 = u32::MAX;

impl<'s, const PLAIN: bool> Parser<'s, PLAIN> {
    fn new(src: &'s str, options: &ParseOptions) -> Parser<'s, PLAIN> {
        // Typical JSON has a value every 8 to 20 bytes.
        let values = src.len() / 16 + 1;
        Parser {
            src,
            b: src.as_bytes(),
            i: 0,
            max_depth: options.max_depth,
            comments: options.comments,
            trailing_commas: options.trailing_commas,
            unclosed_comment: None,
            side: String::new(),
            nodes: Vec::with_capacity(values),
            arrays: Vec::new(),
            items: Vec::with_capacity(values / 2),
            objects: Vec::new(),
            members: Vec::with_capacity(values / 2),
            open_items: Vec::new(),
            open_members: Vec::new(),
            stack: Vec::new(),
            spans: None,
            open_keys: Vec::new(),
        }
    }

    #[inline(always)]
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    /// Add a node written from `at` to the current position.
    #[inline(always)]
    fn push(&mut self, node: Node, at: usize) -> u32 {
        let n = self.nodes.len() as u32;
        self.nodes.push(node);
        if !PLAIN && let Some(spans) = &mut self.spans {
            spans.node.push((at as u32, self.i as u32));
        }
        n
    }

    /// Record that node `n` (an array or object) ends here.
    #[inline(always)]
    fn end(&mut self, n: u32) {
        if !PLAIN && let Some(spans) = &mut self.spans {
            spans.node[n as usize].1 = self.i as u32;
        }
    }

    /// Skip whitespace (spaces, tabs and line breaks), and comments when
    /// they are allowed.
    #[inline(always)]
    fn ws(&mut self) {
        if PLAIN {
            while let Some(b' ' | b'\n' | b'\r' | b'\t') = self.peek() {
                self.i += 1;
            }
            return;
        }
        while let Some(c) = self.peek() {
            match c {
                b' ' | b'\n' | b'\r' | b'\t' => self.i += 1,
                b'/' if self.comments && self.comment() => {}
                _ => return,
            }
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
                match rest[2..].windows(2).position(|w| w == b"*/") {
                    Some(at) => self.i += 2 + at + 2,
                    None => {
                        self.unclosed_comment = Some(self.i);
                        self.i = self.b.len();
                    }
                }
                true
            }
            _ => false,
        }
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
                        if !PLAIN && self.trailing_commas {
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
        self.members.extend_from_slice(&self.open_members[base..]);
        let o = &mut self.objects[frame.id as usize];
        o.start = start;
        o.len = (self.open_members.len() - base) as u32;
        self.open_members.truncate(base);
        if !PLAIN && let Some(spans) = &mut self.spans {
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
        if !PLAIN && self.spans.is_some() {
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
        let rest = &self.src[self.i..];
        match rest.chars().next() {
            None => "the end of the text".into(),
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
        let message = if self.i == self.b.len() {
            let open = Error::at(self.src, at as usize, ErrorKind::Syntax, "");
            format!(
                "expected `,` or `{close}`, found {found} (the {kind} at line {}, column {} isn't closed)",
                open.line().unwrap_or(1),
                open.column().unwrap_or(1)
            )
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
        let found = match self.src[at..].chars().next() {
            None => "the end of the text".into(),
            Some(c) if c.is_control() => format!("a control character (U+{:04X})", c as u32),
            Some(c) => format!("`{c}`"),
        };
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
fn scan(b: &[u8], mut i: usize) -> usize {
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

/// The end of the digits from `i`.
#[inline(always)]
fn digits(b: &[u8], mut i: usize) -> usize {
    while let Some(b'0'..=b'9') = b.get(i) {
        i += 1;
    }
    i
}

/// The four hex digits at `at`, as a number.
#[inline]
fn hex4(b: &[u8], at: usize) -> Option<u32> {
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
    fn scans_to_the_first_quote_backslash_or_control() {
        assert_eq!(scan(b"abcdefghij\"", 0), 10);
        assert_eq!(scan(b"abc\\\"", 0), 3);
        assert_eq!(scan(b"abcdefgh\x01", 0), 8);
        assert_eq!(scan(b"abc\x7f\"", 0), 4);
        assert_eq!(scan(b"abc", 0), 3);
        assert_eq!(scan("é\"".as_bytes(), 0), 2);
    }
}

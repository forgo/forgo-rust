//! [`Error`]: what went wrong, and where: in the text, at a path, in a file.

use crate::path::Path;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

/// `Result` with this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What went wrong: text that isn't valid YAML, a path that leads nowhere,
/// a value of the wrong type, an edit that can't be made, or a file that
/// can't be read or written.
///
/// Every error has a [kind](Error::kind) and a [message](Error::message).
/// Errors in a document's text have a position ([`Error::line`],
/// [`Error::column`], [`Error::offset`]). Errors about a value have its
/// [path](Error::path), and the position where it is written. Errors from
/// files have the [file](Error::file), and an I/O error as their
/// [source](std::error::Error::source).
///
/// ```
/// use forgo_lib_yaml::{Document, ErrorKind};
///
/// let err = Document::parse("a: 1\nb: [2\n").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::Syntax);
/// assert_eq!((err.line(), err.column()), (Some(2), Some(4)));
/// assert_eq!(err.to_string(), "this `[` is never closed (no `]` after it) at line 2, column 4");
///
/// let err = err.with_file("ci.yaml");
/// assert_eq!(err.to_string(), "ci.yaml:2:4: this `[` is never closed (no `]` after it)");
///
/// let doc = Document::parse("replicas: three\n")?;
/// let err = doc.get_as::<u32>("replicas").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::Type);
/// assert_eq!(err.to_string(), "`replicas`: expected an integer, found a string at line 1, column 11");
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
#[derive(Clone)]
pub struct Error(Box<Inner>);

// Boxed, so results stay small on the parser's hot paths.
#[derive(Clone)]
struct Inner {
    kind: ErrorKind,
    message: String,
    position: Option<Position>,
    path: Option<Path<'static>>,
    file: Option<PathBuf>,
    source: Option<Arc<std::io::Error>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Position {
    offset: Option<usize>,
    line: usize,
    column: usize,
}

/// The kind of problem; see [`Error`].
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// Text that isn't valid YAML.
    Syntax,
    /// Bytes that aren't UTF-8, UTF-16 or UTF-32.
    Encoding,
    /// Collections nested deeper than the limit
    /// ([`ParseOptions::with_max_depth`](crate::ParseOptions::with_max_depth)),
    /// or too deep to write.
    Depth,
    /// A mapping key defined twice
    /// ([`Document::check_unique_keys`](crate::Document::check_unique_keys)).
    Duplicate,
    /// An alias without its anchor, or aliases that expand past the
    /// limit.
    Alias,
    /// More than one document where one was expected
    /// ([`Document::parse`](crate::Document::parse); use
    /// [`Stream`](crate::Stream)).
    MultipleDocuments,
    /// Text that isn't a [path](crate::Path).
    Path,
    /// Nothing at a path that must lead somewhere.
    NotFound,
    /// A value of another type than asked for, at a path or on the way to
    /// it.
    Type,
    /// An edit that can't keep the document's layout, where it must
    /// ([`edit_file_in_place`](crate::edit_file_in_place)).
    Unsupported,
    /// The edited text didn't read back as the edit intended. This is a
    /// bug in the editor; nothing was changed.
    Verify,
    /// Reading or writing a file failed.
    Io,
    /// Made with [`Error::custom`].
    Custom,
}

impl Error {
    /// An error without a position.
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Error {
        Error(Box::new(Inner {
            kind,
            message: message.into(),
            position: None,
            path: None,
            file: None,
            source: None,
        }))
    }

    /// An error at a 1-based line and column (in characters), without a
    /// byte offset.
    pub(crate) fn at_line(
        kind: ErrorKind,
        line: usize,
        column: usize,
        message: impl Into<String>,
    ) -> Error {
        let mut e = Error::new(kind, message);
        e.0.position = Some(Position {
            offset: None,
            line,
            column,
        });
        e
    }

    /// An error at byte `offset` of `src`.
    pub(crate) fn at_offset(
        kind: ErrorKind,
        src: &str,
        offset: usize,
        message: impl Into<String>,
    ) -> Error {
        Error::new(kind, message).at_offset_of(src, offset)
    }

    /// The same error at byte `offset` of `src`.
    pub(crate) fn at_offset_of(mut self, src: &str, offset: usize) -> Error {
        let mut offset = offset.min(src.len());
        while !src.is_char_boundary(offset) {
            offset -= 1;
        }
        let before = &src.as_bytes()[..offset];
        let line = 1 + before.iter().filter(|&&b| b == b'\n').count();
        let line_start = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        let column = 1 + src[line_start..offset].chars().count();
        self.0.position = Some(Position {
            offset: Some(offset),
            line,
            column,
        });
        self
    }

    /// An error at a parser position (0-based line and column).
    pub(crate) fn at_mark(
        kind: ErrorKind,
        mark: crate::syntax::Mark,
        message: impl Into<String>,
    ) -> Error {
        let mut e = Error::new(kind, message);
        e.0.position = Some(Position {
            offset: Some(mark.index),
            line: mark.line + 1,
            column: mark.col + 1,
        });
        e
    }

    /// An error about the value at `path`.
    pub(crate) fn at_path(kind: ErrorKind, path: &Path<'_>, message: impl Into<String>) -> Error {
        let mut e = Error::new(kind, message);
        e.0.path = Some(path.clone().into_owned());
        e
    }

    /// The same error at byte `offset` of `src`, unless it already says
    /// where it is.
    pub(crate) fn or_at(self, src: &str, offset: usize) -> Error {
        if self.0.position.is_some() {
            self
        } else {
            self.at_offset_of(src, offset)
        }
    }

    /// The same error under `base`: its path, if it has one, is relative
    /// to `base`; without one, it's about `base` itself.
    pub(crate) fn within(mut self, base: &Path<'_>) -> Error {
        let mut full = base.clone().into_owned();
        if let Some(rel) = self.0.path.take() {
            for seg in rel {
                full.push(seg);
            }
        }
        self.0.path = Some(full);
        self
    }

    /// An error with any message, of kind [`ErrorKind::Custom`].
    pub fn custom(message: impl fmt::Display) -> Error {
        Error::new(ErrorKind::Custom, message.to_string())
    }

    /// The same error, from `file` (shown before the message).
    pub fn with_file(mut self, file: impl Into<PathBuf>) -> Error {
        self.0.file = Some(file.into());
        self
    }

    /// The same error, for a document whose text is part of a bigger
    /// text (the front matter of a Markdown file, say) and starts there
    /// at `line` and `column` (from 1) and byte `at`: with its position
    /// counted in the bigger text.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let err = Document::parse("a: \"b").unwrap_err();
    /// assert_eq!((err.line(), err.column()), (Some(1), Some(4)));
    /// let err = err.embedded_at(3, 5, 40);
    /// assert_eq!((err.line(), err.column()), (Some(3), Some(8)));
    /// ```
    pub fn embedded_at(mut self, line: usize, column: usize, at: usize) -> Error {
        if let Some(p) = &mut self.0.position {
            if p.line == 1 {
                p.column += column.saturating_sub(1);
            }
            p.line += line.saturating_sub(1);
            if let Some(offset) = &mut p.offset {
                *offset += at;
            }
        }
        self
    }

    /// The kind of problem.
    pub fn kind(&self) -> ErrorKind {
        self.0.kind
    }

    /// What is wrong, without where (the position, path or file).
    pub fn message(&self) -> &str {
        &self.0.message
    }

    /// The line in the document's text (from 1), for errors in the text.
    pub fn line(&self) -> Option<usize> {
        self.0.position.map(|p| p.line)
    }

    /// The column (from 1, in characters), for errors in the text.
    pub fn column(&self) -> Option<usize> {
        self.0.position.map(|p| p.column)
    }

    /// The byte offset, for errors in the text (where it's known).
    pub fn offset(&self) -> Option<usize> {
        self.0.position.and_then(|p| p.offset)
    }

    /// The path of the value the error is about.
    pub fn path(&self) -> Option<&Path<'static>> {
        self.0.path.as_ref()
    }

    /// The file, for errors from reading or editing one.
    pub fn file(&self) -> Option<&std::path::Path> {
        self.0.file.as_deref()
    }
}

/// An I/O error, as an [`ErrorKind::Io`] error with it as its
/// [source](std::error::Error::source).
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        let mut err = Error::new(ErrorKind::Io, e.to_string());
        err.0.source = Some(Arc::new(e));
        err
    }
}

impl PartialEq for Error {
    /// Equal kind, message, position, path and file (an I/O source isn't
    /// compared).
    fn eq(&self, other: &Error) -> bool {
        let (a, b) = (&self.0, &other.0);
        a.kind == b.kind
            && a.message == b.message
            && a.position == b.position
            && a.path == b.path
            && a.file == b.file
    }
}

impl Eq for Error {}

impl fmt::Display for Error {
    /// The message, with where. In a document's text: `message at line
    /// L, column C`. About a value: the path in backquotes, then the
    /// message. From a file: `file:L:C: message`, or `file: message`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let e = &self.0;
        match (&e.file, e.position) {
            (Some(file), Some(p)) => write!(f, "{}:{}:{}: ", file.display(), p.line, p.column)?,
            (Some(file), None) => write!(f, "{}: ", file.display())?,
            _ => {}
        }
        match &e.path {
            Some(path) if path.is_empty() => f.write_str("the root: ")?,
            Some(path) => write!(f, "`{path}`: ")?,
            None => {}
        }
        f.write_str(&e.message)?;
        if let (None, Some(p)) = (&e.file, e.position) {
            write!(f, " at line {}, column {}", p.line, p.column)?;
        }
        Ok(())
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let e = &self.0;
        let mut d = f.debug_struct("Error");
        d.field("kind", &e.kind).field("message", &e.message);
        if let Some(p) = e.position {
            d.field("line", &p.line).field("column", &p.column);
            if let Some(o) = p.offset {
                d.field("offset", &o);
            }
        }
        if let Some(path) = &e.path {
            d.field("path", path);
        }
        if let Some(file) = &e.file {
            d.field("file", file);
        }
        if let Some(s) = &e.source {
            d.field("source", s);
        }
        d.finish()
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0
            .source
            .as_deref()
            .map(|e| e as &(dyn std::error::Error + 'static))
    }
}

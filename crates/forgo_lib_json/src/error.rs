//! [`Error`]: what went wrong, and where: in the text, at a path, in a file.

use crate::path::Path;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

/// `Result` with this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What went wrong: a document that isn't valid JSON, a path that leads
/// nowhere, a value of the wrong type, or a file that can't be read.
///
/// Every error has a [kind](Error::kind) and a [message](Error::message).
/// Errors in a document's text have a position ([`Error::line`],
/// [`Error::column`], [`Error::offset`]). Errors about a value have its
/// [path](Error::path), and the position where it is written. Errors from
/// files have the [file](Error::file), and an I/O error as their
/// [source](std::error::Error::source).
///
/// ```
/// use forgo_lib_json::{Document, ErrorKind};
///
/// let err = Document::parse("{\"a\": 1,}").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::Syntax);
/// assert_eq!((err.line(), err.column()), (Some(1), Some(9)));
/// assert_eq!(err.message(), "expected a key (a string), found `}` (a trailing comma isn't allowed)");
/// assert_eq!(
///     err.to_string(),
///     "expected a key (a string), found `}` (a trailing comma isn't allowed) at line 1, column 9"
/// );
///
/// let err = err.with_file("config.json");
/// assert!(err.to_string().starts_with("config.json:1:9: expected a key"));
///
/// let doc = Document::parse("{\"port\": \"80\"}")?;
/// let err = doc.get_as::<u16>("port").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::Type);
/// assert_eq!(err.path().map(|p| p.to_string()).as_deref(), Some("port"));
/// assert_eq!(err.to_string(), "`port`: expected an integer, found a string at line 1, column 10");
/// # Ok::<(), forgo_lib_json::Error>(())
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
    offset: usize,
    line: usize,
    column: usize,
}

/// The kind of problem; see [`Error`].
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// Unexpected text or end of input.
    Syntax,
    /// A string with a bad escape, an unescaped control character, a lone
    /// surrogate, or no end.
    String,
    /// A malformed number.
    Number,
    /// Arrays and objects nested deeper than the limit.
    Depth,
    /// A document of 2 GiB or more (positions are 31-bit).
    TooLarge,
    /// Input that isn't UTF-8.
    Encoding,
    /// Text that isn't a [path](crate::Path).
    Path,
    /// Nothing at a path that must lead somewhere.
    NotFound,
    /// A value of another type than asked for, at a path or on the way to
    /// it.
    Type,
    /// An edit whose text didn't read back as intended: a bug in this
    /// crate (the document is unchanged).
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

    /// An error at byte `offset` of `src`.
    #[cold]
    pub(crate) fn at(
        src: &str,
        offset: usize,
        kind: ErrorKind,
        message: impl Into<String>,
    ) -> Error {
        Error::new(kind, message).or_at(src, offset)
    }

    /// The same error at byte `offset` of `src`, unless it has a position.
    #[cold]
    pub(crate) fn or_at(mut self, src: &str, offset: usize) -> Error {
        if self.0.position.is_some() {
            return self;
        }
        let offset = offset.min(src.len());
        let before = &src.as_bytes()[..offset];
        let line = 1 + before.iter().filter(|&&b| b == b'\n').count();
        let line_start = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        let column = 1 + src[line_start..offset].chars().count();
        self.0.position = Some(Position {
            offset,
            line,
            column,
        });
        self
    }

    /// The same error in a text that starts `lines` lines and `bytes`
    /// bytes into a larger one, `columns` characters into a line of it:
    /// its position in that one.
    pub(crate) fn shifted(mut self, (lines, bytes, columns): (usize, usize, usize)) -> Error {
        if let Some(p) = &mut self.0.position {
            if p.line == 1 {
                p.column += columns;
            }
            p.line += lines;
            p.offset += bytes;
        }
        self
    }

    /// An error about the value at `path`.
    pub(crate) fn at_path(kind: ErrorKind, path: &Path<'_>, message: impl Into<String>) -> Error {
        let mut e = Error::new(kind, message);
        e.0.path = Some(path.clone().into_owned());
        e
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

    /// The same error without its path.
    #[cfg(feature = "serde")]
    pub(crate) fn without_path(mut self) -> Error {
        self.0.path = None;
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

    /// The byte offset, for errors in the text.
    pub fn offset(&self) -> Option<usize> {
        self.0.position.map(|p| p.offset)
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
            d.field("line", &p.line)
                .field("column", &p.column)
                .field("offset", &p.offset);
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

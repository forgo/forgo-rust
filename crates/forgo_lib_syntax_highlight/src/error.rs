//! [`Error`]: what went wrong loading a theme, and where.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// `Result` with this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What went wrong loading a theme or a grammar: JSON that doesn't parse, a
/// theme in a shape VS Code wouldn't load either, a grammar that doesn't
/// read, or a file that can't be read.
///
/// Highlighting itself never fails: every text highlights.
///
/// ```
/// use forgo_lib_syntax_highlight::{ErrorKind, Theme};
///
/// let err = Theme::from_vscode_json("{\"tokenColors\": [}").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::Json);
/// assert_eq!((err.line(), err.column()), (Some(1), Some(18)));
///
/// let err = Theme::from_vscode_json("[]").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::Theme);
/// assert_eq!(err.to_string(), "a theme is a JSON object, not an array");
/// ```
#[derive(Clone)]
pub struct Error(Box<Inner>);

#[derive(Clone)]
struct Inner {
    kind: ErrorKind,
    message: String,
    position: Option<(usize, usize)>,
    file: Option<PathBuf>,
    source: Option<Arc<dyn std::error::Error + Send + Sync>>,
}

/// The kind of problem; see [`Error`].
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// Text that isn't JSON (comments and trailing commas are allowed).
    Json,
    /// JSON that isn't a theme VS Code would load.
    Theme,
    /// A TextMate grammar that doesn't read.
    Grammar,
    /// A file that can't be read, or an `include` that can't be found.
    Io,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Error {
        Error(Box::new(Inner {
            kind,
            message: message.into(),
            position: None,
            file: None,
            source: None,
        }))
    }

    pub(crate) fn json(e: forgo_lib_json::Error) -> Error {
        let mut err = Error::new(ErrorKind::Json, e.message());
        if let (Some(line), Some(column)) = (e.line(), e.column()) {
            err.0.position = Some((line, column));
        }
        err.0.source = Some(Arc::new(e));
        err
    }

    pub(crate) fn languages(e: forgo_lib_languages::Error) -> Error {
        let mut err = Error::new(ErrorKind::Json, e.message());
        if let (Some(line), Some(column)) = (e.line(), e.column()) {
            err.0.position = Some((line, column));
        }
        err.0.source = Some(Arc::new(e));
        err
    }

    pub(crate) fn io(e: std::io::Error, file: &Path) -> Error {
        let mut err = Error::new(ErrorKind::Io, e.to_string());
        err.0.source = Some(Arc::new(e));
        err.with_file(file)
    }

    /// This error, from `file`. Errors from [`Theme::read`](crate::Theme::read)
    /// have it already.
    pub fn with_file(mut self, file: impl Into<PathBuf>) -> Error {
        if self.0.file.is_none() {
            self.0.file = Some(file.into());
        }
        self
    }

    /// The kind of problem.
    pub fn kind(&self) -> ErrorKind {
        self.0.kind
    }

    /// What went wrong, without where.
    pub fn message(&self) -> &str {
        &self.0.message
    }

    /// The line (from 1) of a JSON error.
    pub fn line(&self) -> Option<usize> {
        self.0.position.map(|p| p.0)
    }

    /// The column (from 1, in characters) of a JSON error.
    pub fn column(&self) -> Option<usize> {
        self.0.position.map(|p| p.1)
    }

    /// The file the error is in, if known.
    pub fn file(&self) -> Option<&Path> {
        self.0.file.as_deref()
    }
}

/// A language configuration that isn't JSON
/// ([`Configuration::from_json`](crate::Configuration::from_json)).
impl From<forgo_lib_languages::Error> for Error {
    fn from(e: forgo_lib_languages::Error) -> Error {
        Error::languages(e)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.0.file, self.0.position) {
            (Some(file), Some((line, column))) => {
                write!(f, "{}:{line}:{column}: {}", file.display(), self.0.message)
            }
            (Some(file), None) => write!(f, "{}: {}", file.display(), self.0.message),
            (None, Some((line, column))) => {
                write!(f, "{} at line {line}, column {column}", self.0.message)
            }
            (None, None) => f.write_str(&self.0.message),
        }
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut d = f.debug_struct("Error");
        d.field("kind", &self.0.kind)
            .field("message", &self.0.message);
        if let Some((line, column)) = self.0.position {
            d.field("line", &line).field("column", &column);
        }
        if let Some(file) = &self.0.file {
            d.field("file", file);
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

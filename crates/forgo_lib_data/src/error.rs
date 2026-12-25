//! [`Error`]: what went wrong reading or editing a document, and where:
//! the line and column, the path to the value, and the file.

use crate::path::{Path, PathError};
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

/// A format's kinds of error. The kinds every format has are named here,
/// so the shared code can make them.
pub trait Kind: Copy + fmt::Debug + PartialEq + Eq + Send + Sync + 'static {
    /// A string that isn't a [`Path`].
    const PATH: Self;
    /// A file that can't be read or written.
    const IO: Self;
    /// An error made by [`Error::custom`] (serde's, or a caller's).
    const CUSTOM: Self;
    /// A value of the wrong type (serde's `invalid_type` and kin).
    const TYPE: Self;
    /// A value that isn't there (serde's `missing_field`).
    const NOT_FOUND: Self;
    /// A key given twice (serde's `duplicate_field`).
    const DUPLICATE: Self;
}

/// What went wrong, and where: the message, its kind (`K`, each format's
/// own `ErrorKind`), and when known the line and column, the path to the
/// value, and the file.
///
/// Each format names its own: `forgo_lib_json::Error` is
/// `Error<forgo_lib_json::ErrorKind>`.
#[derive(Clone)]
pub struct Error<K: Kind>(Box<Inner<K>>);

// Boxed, so results stay small on the parsers' hot paths.
#[derive(Clone)]
struct Inner<K> {
    kind: K,
    message: String,
    position: Option<Position>,
    path: Option<Path<'static>>,
    file: Option<PathBuf>,
    source: Option<Arc<std::io::Error>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Position {
    /// Not every reader knows it (some count lines and columns only).
    offset: Option<usize>,
    line: usize,
    column: usize,
}

/// The line and column (both from 1, the column in characters) of byte
/// `offset` in `src`. An offset past the end is the end; one inside a
/// character is that character's start.
///
/// ```
/// use forgo_lib_data::line_column;
///
/// assert_eq!(line_column("a\nbé c", 5), (2, 3));
/// assert_eq!(line_column("é", 1), (1, 1));
/// assert_eq!(line_column("ab", 9), (1, 3));
/// ```
pub fn line_column(src: &str, offset: usize) -> (usize, usize) {
    let offset = boundary(src, offset);
    let before = &src.as_bytes()[..offset];
    let line = 1 + before.iter().filter(|&&b| b == b'\n').count();
    let line_start = before
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    (line, 1 + src[line_start..offset].chars().count())
}

/// `offset` within `src`, at a character's start.
fn boundary(src: &str, offset: usize) -> usize {
    let mut offset = offset.min(src.len());
    while !src.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

impl<K: Kind> Error<K> {
    /// An error with no position, path or file.
    pub fn new(kind: K, message: impl Into<String>) -> Error<K> {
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
    pub fn at(src: &str, offset: usize, kind: K, message: impl Into<String>) -> Error<K> {
        Error::new(kind, message).at_offset_of(src, offset)
    }

    /// The same error at byte `offset` of `src` (see [`line_column`]).
    #[cold]
    pub fn at_offset_of(mut self, src: &str, offset: usize) -> Error<K> {
        let offset = boundary(src, offset);
        let (line, column) = line_column(src, offset);
        self.0.position = Some(Position {
            offset: Some(offset),
            line,
            column,
        });
        self
    }

    /// The same error at byte `offset` of `src`, unless it already has a
    /// position.
    #[cold]
    pub fn or_at(self, src: &str, offset: usize) -> Error<K> {
        if self.0.position.is_some() {
            self
        } else {
            self.at_offset_of(src, offset)
        }
    }

    /// An error at `line` and `column` (from 1), where the byte offset
    /// isn't known.
    #[cold]
    pub fn at_line(kind: K, line: usize, column: usize, message: impl Into<String>) -> Error<K> {
        let mut e = Error::new(kind, message);
        e.0.position = Some(Position {
            offset: None,
            line,
            column,
        });
        e
    }

    /// An error at `line` and `column` (from 1) and byte `offset`, all
    /// known already.
    #[cold]
    pub fn at_position(
        kind: K,
        offset: usize,
        line: usize,
        column: usize,
        message: impl Into<String>,
    ) -> Error<K> {
        let mut e = Error::at_line(kind, line, column, message);
        if let Some(p) = &mut e.0.position {
            p.offset = Some(offset);
        }
        e
    }

    /// The same error in a text that starts `lines` lines and `bytes`
    /// bytes into a larger one, `columns` characters into a line of it:
    /// its position in that one.
    pub fn shifted(mut self, (lines, bytes, columns): (usize, usize, usize)) -> Error<K> {
        if let Some(p) = &mut self.0.position {
            if p.line == 1 {
                p.column += columns;
            }
            p.line += lines;
            if let Some(o) = &mut p.offset {
                *o += bytes;
            }
        }
        self
    }

    /// The same error, for a document whose text is part of a bigger
    /// text (the front matter of a Markdown file, say) and starts there
    /// at `line` and `column` (from 1) and byte `at`: with its position
    /// counted in the bigger text.
    ///
    /// ```
    /// use forgo_lib_data::{Error, Kind};
    /// # #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    /// # enum K { P }
    /// # impl Kind for K {
    /// #     const PATH: K = K::P; const IO: K = K::P; const CUSTOM: K = K::P;
    /// #     const TYPE: K = K::P; const NOT_FOUND: K = K::P; const DUPLICATE: K = K::P;
    /// # }
    ///
    /// let err = Error::at("a = [", 4, K::P, "an array with no end");
    /// assert_eq!((err.line(), err.column()), (Some(1), Some(5)));
    /// let err = err.embedded_at(3, 5, 40);
    /// assert_eq!((err.line(), err.column(), err.offset()), (Some(3), Some(9), Some(44)));
    /// ```
    pub fn embedded_at(self, line: usize, column: usize, at: usize) -> Error<K> {
        self.shifted((line.saturating_sub(1), at, column.saturating_sub(1)))
    }

    /// An error about the value at `path`.
    pub fn at_path(kind: K, path: &Path<'_>, message: impl Into<String>) -> Error<K> {
        let mut e = Error::new(kind, message);
        e.0.path = Some(path.clone().into_owned());
        e
    }

    /// The same error, its path (if any) taken as relative to `base`.
    pub fn within(mut self, base: &Path<'_>) -> Error<K> {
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
    pub fn without_path(mut self) -> Error<K> {
        self.0.path = None;
        self
    }

    /// An error with this message: for serde, and for callers checking a
    /// document's values themselves.
    pub fn custom(message: impl fmt::Display) -> Error<K> {
        Error::new(K::CUSTOM, message.to_string())
    }

    /// The same error, naming the file it was found in. Its position is
    /// then written as `file:line:column:`, as compilers write theirs.
    pub fn with_file(mut self, file: impl Into<PathBuf>) -> Error<K> {
        self.0.file = Some(file.into());
        self
    }

    /// What kind of error.
    pub fn kind(&self) -> K {
        self.0.kind
    }

    /// What went wrong, without where.
    pub fn message(&self) -> &str {
        &self.0.message
    }

    /// The line (from 1), when the error has a position.
    pub fn line(&self) -> Option<usize> {
        self.0.position.map(|p| p.line)
    }

    /// The column (from 1, in characters), when the error has a position.
    pub fn column(&self) -> Option<usize> {
        self.0.position.map(|p| p.column)
    }

    /// The byte offset, when the error has a position that knows it.
    pub fn offset(&self) -> Option<usize> {
        self.0.position.and_then(|p| p.offset)
    }

    /// The path to the value it's about, if any.
    pub fn path(&self) -> Option<&Path<'static>> {
        self.0.path.as_ref()
    }

    /// The file, if [`with_file`](Error::with_file) named one.
    pub fn file(&self) -> Option<&std::path::Path> {
        self.0.file.as_deref()
    }
}

impl<K: Kind> From<std::io::Error> for Error<K> {
    fn from(e: std::io::Error) -> Error<K> {
        let mut err = Error::new(K::IO, e.to_string());
        err.0.source = Some(Arc::new(e));
        err
    }
}

impl<K: Kind> From<PathError> for Error<K> {
    fn from(e: PathError) -> Error<K> {
        Error::new(K::PATH, e.message())
    }
}

impl<K: Kind> PartialEq for Error<K> {
    fn eq(&self, other: &Error<K>) -> bool {
        let (a, b) = (&self.0, &other.0);
        a.kind == b.kind
            && a.message == b.message
            && a.position == b.position
            && a.path == b.path
            && a.file == b.file
    }
}

impl<K: Kind> Eq for Error<K> {}

impl<K: Kind> fmt::Display for Error<K> {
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

impl<K: Kind> fmt::Debug for Error<K> {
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

impl<K: Kind> std::error::Error for Error<K> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0
            .source
            .as_deref()
            .map(|e| e as &(dyn std::error::Error + 'static))
    }
}

#[cfg(feature = "serde")]
mod serde_errors {
    use super::{Error, Kind};
    use serde_core::{de, ser};
    use std::fmt;

    impl<K: Kind> de::Error for Error<K> {
        fn custom<T: fmt::Display>(msg: T) -> Self {
            Error::custom(msg)
        }

        fn invalid_type(unexp: de::Unexpected<'_>, exp: &dyn de::Expected) -> Self {
            Error::new(K::TYPE, format!("invalid type: {unexp}, expected {exp}"))
        }

        fn invalid_value(unexp: de::Unexpected<'_>, exp: &dyn de::Expected) -> Self {
            Error::new(K::TYPE, format!("invalid value: {unexp}, expected {exp}"))
        }

        fn invalid_length(len: usize, exp: &dyn de::Expected) -> Self {
            Error::new(K::TYPE, format!("invalid length {len}, expected {exp}"))
        }

        fn missing_field(field: &'static str) -> Self {
            Error::new(K::NOT_FOUND, format!("missing field `{field}`"))
        }

        fn duplicate_field(field: &'static str) -> Self {
            Error::new(K::DUPLICATE, format!("duplicate field `{field}`"))
        }

        fn unknown_field(field: &str, expected: &'static [&'static str]) -> Self {
            Error::new(
                K::TYPE,
                match expected {
                    [] => format!("unknown field `{field}`, there are no fields"),
                    names => format!("unknown field `{field}`, expected {}", one_of(names)),
                },
            )
        }

        fn unknown_variant(variant: &str, expected: &'static [&'static str]) -> Self {
            Error::new(
                K::TYPE,
                match expected {
                    [] => format!("unknown variant `{variant}`, there are no variants"),
                    names => format!("unknown variant `{variant}`, expected {}", one_of(names)),
                },
            )
        }
    }

    impl<K: Kind> ser::Error for Error<K> {
        fn custom<T: fmt::Display>(msg: T) -> Self {
            Error::custom(msg)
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
}

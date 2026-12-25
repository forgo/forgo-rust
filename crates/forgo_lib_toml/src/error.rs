//! [`Error`]: what went wrong, and where: in the text, at a path, in a file.
//! The type is [forgo_lib_data]'s, shared by forgo's formats; the kinds
//! are this crate's.

/// `Result` with this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What went wrong: a document that isn't valid TOML, a path that leads
/// nowhere, a value of the wrong type, an edit that can't be made, or a
/// file that can't be read or written.
///
/// Every error has a [kind](Error::kind) and a [message](Error::message).
/// Errors in a document's text have a position ([`Error::line`],
/// [`Error::column`], [`Error::offset`]). Errors about a value have its
/// [path](Error::path), and the position where it is written. Errors from
/// files have the [file](Error::file), and an I/O error as their
/// [source](std::error::Error::source).
///
/// ```
/// use forgo_lib_toml::{Document, ErrorKind};
///
/// let err = Document::parse("a = 1\na = 2\n").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::Duplicate);
/// assert_eq!((err.line(), err.column()), (Some(2), Some(1)));
/// assert_eq!(err.to_string(), "the key `a` is defined twice (first on line 1) at line 2, column 1");
///
/// let err = err.with_file("Cargo.toml");
/// assert_eq!(err.to_string(), "Cargo.toml:2:1: the key `a` is defined twice (first on line 1)");
///
/// let doc = Document::parse("[package]\nversion = 1\n")?;
/// let err = doc.get_as::<&str>("package.version").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::Type);
/// assert_eq!(err.path().map(|p| p.to_string()).as_deref(), Some("package.version"));
/// assert_eq!(err.message(), "expected a string, found an integer");
/// assert_eq!(err.to_string(), "`package.version`: expected a string, found an integer at line 2, column 11");
/// # Ok::<(), forgo_lib_toml::Error>(())
/// ```
pub type Error = forgo_lib_data::Error<ErrorKind>;

/// The kind of problem; see [`Error`].
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// Unexpected text or end of input.
    Syntax,
    /// A string with a bad escape, a control character, or no end.
    String,
    /// A malformed number, or one out of range.
    Number,
    /// A malformed or impossible date or time.
    Datetime,
    /// A key defined twice.
    Duplicate,
    /// A table defined twice, or extended where TOML doesn't allow it.
    Table,
    /// Arrays and inline tables nested deeper than the limit.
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
    /// An edit that can't be made without rewriting the document's
    /// layout: replacing a table written as a `[section]` with a value,
    /// or reordering a list whose items share lines.
    Unsupported,
    /// The edited text didn't read back as the edit intended. This is a
    /// bug in the editor; nothing was changed.
    Verify,
    /// Reading or writing a file failed.
    Io,
    /// Made with [`Error::custom`].
    Custom,
}

impl forgo_lib_data::Kind for ErrorKind {
    const PATH: ErrorKind = ErrorKind::Path;
    const IO: ErrorKind = ErrorKind::Io;
    const CUSTOM: ErrorKind = ErrorKind::Custom;
    const TYPE: ErrorKind = ErrorKind::Type;
    const NOT_FOUND: ErrorKind = ErrorKind::NotFound;
    const DUPLICATE: ErrorKind = ErrorKind::Duplicate;
}

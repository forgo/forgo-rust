//! [`Error`]: what went wrong, and where: in the text, at a path, in a file.
//! The type is [forgo_lib_data]'s, shared by forgo's formats; the kinds
//! are this crate's.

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
pub type Error = forgo_lib_data::Error<ErrorKind>;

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

impl forgo_lib_data::Kind for ErrorKind {
    const PATH: ErrorKind = ErrorKind::Path;
    const IO: ErrorKind = ErrorKind::Io;
    const CUSTOM: ErrorKind = ErrorKind::Custom;
    const TYPE: ErrorKind = ErrorKind::Type;
    const NOT_FOUND: ErrorKind = ErrorKind::NotFound;
    const DUPLICATE: ErrorKind = ErrorKind::Type;
}

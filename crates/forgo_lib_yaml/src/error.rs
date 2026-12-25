//! [`Error`]: what went wrong, and where: in the text, at a path, in a file.
//! The type is [forgo_lib_data]'s, shared by forgo's formats; the kinds
//! are this crate's.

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
pub type Error = forgo_lib_data::Error<ErrorKind>;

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

impl forgo_lib_data::Kind for ErrorKind {
    const PATH: ErrorKind = ErrorKind::Path;
    const IO: ErrorKind = ErrorKind::Io;
    const CUSTOM: ErrorKind = ErrorKind::Custom;
    const TYPE: ErrorKind = ErrorKind::Type;
    const NOT_FOUND: ErrorKind = ErrorKind::NotFound;
    const DUPLICATE: ErrorKind = ErrorKind::Duplicate;
}

/// An error at the scanner's `mark`.
#[cold]
pub(crate) fn at_mark(
    kind: ErrorKind,
    mark: crate::syntax::Mark,
    message: impl Into<String>,
) -> Error {
    Error::at_position(kind, mark.index, mark.line + 1, mark.col + 1, message)
}

/// An error at byte `offset` of `src`.
#[cold]
pub(crate) fn at_offset(
    kind: ErrorKind,
    src: &str,
    offset: usize,
    message: impl Into<String>,
) -> Error {
    Error::at(src, offset, kind, message)
}

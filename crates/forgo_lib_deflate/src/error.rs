//! Errors from decompression.

use core::fmt;

/// Why a stream could not be decompressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input ended inside the stream.
    UnexpectedEnd,
    /// A block header names block type 3, which is reserved.
    InvalidBlockType,
    /// A stored block's length and its one's complement disagree.
    StoredLengthMismatch,
    /// A block's code lengths don't make a valid prefix code: too many
    /// codes for their lengths, too few (an incomplete code), a repeat
    /// with nothing to repeat, more lengths than declared, or no code for
    /// the end of the block.
    InvalidCodeLengths,
    /// The bits read match no code of the block's prefix code.
    InvalidCode,
    /// A code decodes to a symbol the format reserves: length symbols 286
    /// and 287, or distance symbols 30 and 31.
    InvalidSymbol,
    /// A match refers back further than the output written so far.
    DistanceTooFar,
    /// The output would exceed the limit set with [`Limits`](crate::Limits).
    OutputLimit,
    /// A zlib or gzip header is malformed or names an unsupported method.
    InvalidHeader,
    /// A zlib stream needs a preset dictionary, which isn't supported.
    PresetDictionary,
    /// The checksum stored after the data (Adler-32 for zlib, CRC-32 for
    /// gzip) doesn't match the data.
    ChecksumMismatch,
    /// A gzip member's stored length doesn't match its data.
    LengthMismatch,
    /// Bytes follow the end of the stream.
    TrailingData,
}

impl ErrorKind {
    fn message(self) -> &'static str {
        match self {
            ErrorKind::UnexpectedEnd => "the input ends inside the stream",
            ErrorKind::InvalidBlockType => "a block has the reserved type 3",
            ErrorKind::StoredLengthMismatch => {
                "a stored block's length doesn't match its complement"
            }
            ErrorKind::InvalidCodeLengths => "a block's code lengths are invalid",
            ErrorKind::InvalidCode => "the bits match no code of the block",
            ErrorKind::InvalidSymbol => "a code decodes to a reserved symbol",
            ErrorKind::DistanceTooFar => "a match refers back before the start of the output",
            ErrorKind::OutputLimit => "the output exceeds the limit",
            ErrorKind::InvalidHeader => "the header is invalid or unsupported",
            ErrorKind::PresetDictionary => "the stream needs a preset dictionary",
            ErrorKind::ChecksumMismatch => "the checksum doesn't match the data",
            ErrorKind::LengthMismatch => "the stored length doesn't match the data",
            ErrorKind::TrailingData => "bytes follow the end of the stream",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

/// A decompression error: what went wrong, and about where in the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Error {
    kind: ErrorKind,
    offset: usize,
}

impl Error {
    pub(crate) const fn new(kind: ErrorKind, offset: usize) -> Error {
        Error { kind, offset }
    }

    /// What went wrong.
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The byte offset in the input at which it was found. Within a
    /// compressed block this is where reading had got to, which can be a
    /// few bytes past the faulty bits.
    pub const fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.kind, self.offset)
    }
}

impl core::error::Error for Error {}

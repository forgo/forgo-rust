//! Why a PNG can't be read or written.

use core::fmt;

/// What went wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The file doesn't start with PNG's eight-byte signature.
    Signature,
    /// The file ends inside a chunk, or before IEND.
    Truncated,
    /// A chunk's length is over 2³¹ − 1.
    ChunkLength,
    /// A chunk's type isn't four ASCII letters.
    ChunkType,
    /// A chunk's CRC doesn't match its type and data.
    ChunkCrc,
    /// A chunk is where the specification doesn't allow it: IHDR not
    /// first, PLTE or tRNS after IDAT, a second IHDR or PLTE, IDAT chunks
    /// not in a row.
    ChunkOrder,
    /// A critical chunk (its type's first letter uppercase) this decoder
    /// doesn't know: it can't be ignored.
    UnknownCriticalChunk,
    /// IHDR's width, height, bit depth, color type, or methods aren't
    /// allowed.
    InvalidHeader,
    /// No IDAT chunk.
    MissingData,
    /// A palette image without PLTE.
    MissingPalette,
    /// PLTE of a length that isn't a whole number of entries, with more
    /// entries than the bit depth can index, or in a gray image.
    InvalidPalette,
    /// tRNS of the wrong length for the color type, or in an image with
    /// alpha.
    InvalidTransparency,
    /// The image data (IDAT's zlib stream) is damaged.
    Compressed(forgo_lib_deflate::ErrorKind),
    /// The image data is shorter or longer than the header says.
    DataLength,
    /// A row's filter type isn't 0 to 4.
    InvalidFilter,
    /// A palette index past the palette's end.
    InvalidIndex,
    /// The image is larger than the limits allow.
    TooLarge,
}

/// An error, and where in the file it was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    /// The byte offset in the file of the chunk (or signature) where it
    /// was found.
    pub const fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            ErrorKind::Signature => "not a PNG file (no PNG signature)",
            ErrorKind::Truncated => "the file ends too soon",
            ErrorKind::ChunkLength => "a chunk's length is too large",
            ErrorKind::ChunkType => "a chunk's type isn't four letters",
            ErrorKind::ChunkCrc => "a chunk's CRC doesn't match",
            ErrorKind::ChunkOrder => "chunks are out of order",
            ErrorKind::UnknownCriticalChunk => "an unknown critical chunk",
            ErrorKind::InvalidHeader => "the header (IHDR) is invalid",
            ErrorKind::MissingData => "there is no image data (IDAT)",
            ErrorKind::MissingPalette => "a palette image has no palette (PLTE)",
            ErrorKind::InvalidPalette => "the palette (PLTE) is invalid",
            ErrorKind::InvalidTransparency => "the transparency (tRNS) is invalid",
            ErrorKind::Compressed(e) => return write!(f, "the image data is damaged: {e}"),
            ErrorKind::DataLength => "the image data is the wrong length",
            ErrorKind::InvalidFilter => "a row's filter type is invalid",
            ErrorKind::InvalidIndex => "a palette index is past the palette's end",
            ErrorKind::TooLarge => "the image is larger than the limits allow",
        };
        f.write_str(s)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.kind, self.offset)
    }
}

impl core::error::Error for Error {}

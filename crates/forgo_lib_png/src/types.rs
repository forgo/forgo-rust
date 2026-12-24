//! What a PNG holds besides its pixels.

use alloc::vec::Vec;

/// How the file stores its pixels (IHDR's color type).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorType {
    /// Luminance (type 0), at 1, 2, 4, 8 or 16 bits.
    Gray,
    /// Red, green, blue (type 2), at 8 or 16 bits.
    Rgb,
    /// Indexes into a palette (type 3), at 1, 2, 4 or 8 bits.
    Palette,
    /// Luminance and alpha (type 4), at 8 or 16 bits.
    GrayAlpha,
    /// Red, green, blue and alpha (type 6), at 8 or 16 bits.
    Rgba,
}

impl ColorType {
    /// The type's number in IHDR.
    pub const fn code(self) -> u8 {
        match self {
            ColorType::Gray => 0,
            ColorType::Rgb => 2,
            ColorType::Palette => 3,
            ColorType::GrayAlpha => 4,
            ColorType::Rgba => 6,
        }
    }

    pub(crate) const fn from_code(code: u8) -> Option<ColorType> {
        match code {
            0 => Some(ColorType::Gray),
            2 => Some(ColorType::Rgb),
            3 => Some(ColorType::Palette),
            4 => Some(ColorType::GrayAlpha),
            6 => Some(ColorType::Rgba),
            _ => None,
        }
    }

    /// Samples per pixel in the file (a palette index is one).
    pub const fn samples(self) -> usize {
        match self {
            ColorType::Gray | ColorType::Palette => 1,
            ColorType::GrayAlpha => 2,
            ColorType::Rgb => 3,
            ColorType::Rgba => 4,
        }
    }

    /// Whether `depth` bits per sample is allowed for this type.
    pub const fn allows(self, depth: u8) -> bool {
        match self {
            ColorType::Gray => matches!(depth, 1 | 2 | 4 | 8 | 16),
            ColorType::Palette => matches!(depth, 1 | 2 | 4 | 8),
            _ => matches!(depth, 8 | 16),
        }
    }
}

/// The image header (IHDR).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Header {
    /// Pixels per row: 1 to 2³¹ − 1.
    pub width: u32,
    /// Rows: 1 to 2³¹ − 1.
    pub height: u32,
    /// Bits per sample (per index, for palette images).
    pub bit_depth: u8,
    /// How pixels are stored.
    pub color_type: ColorType,
    /// Whether the rows are stored in Adam7's seven passes.
    pub interlaced: bool,
}

impl Header {
    /// Bits per pixel in the file.
    pub(crate) const fn pixel_bits(&self) -> usize {
        self.color_type.samples() * self.bit_depth as usize
    }

    /// Bytes per row of `width` pixels in the file, its filter byte aside.
    pub(crate) const fn row_bytes(&self, width: usize) -> usize {
        (width * self.pixel_bits()).div_ceil(8)
    }
}

/// Where an ancillary chunk was, relative to the critical ones: the
/// specification fixes some chunks' places (gAMA before PLTE, bKGD after
/// it, both before IDAT), and an encoder writes each back where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// After IHDR, before PLTE (or, without PLTE, before IDAT).
    BeforePalette,
    /// After PLTE, before IDAT.
    BeforeData,
    /// After the IDAT chunks, before IEND.
    AfterData,
}

/// An ancillary chunk, kept as it was.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chunk {
    /// Its four-letter type (`b"tEXt"`, `b"iCCP"`, …).
    pub kind: [u8; 4],
    /// Its data.
    pub data: Vec<u8>,
    /// Where it was.
    pub place: Place,
}

/// The tRNS chunk: which pixels are transparent.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Transparency {
    /// A gray image's one fully transparent value.
    Gray(u16),
    /// An RGB image's one fully transparent color.
    Rgb(u16, u16, u16),
    /// A palette image's alpha for each entry, from the first (entries
    /// past the end are opaque).
    Palette(Vec<u8>),
}

/// Limits on what the decoder makes room for, for files from others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub(crate) max_bytes: usize,
}

impl Limits {
    /// The default: at most 1 GiB of decoded image data.
    pub const fn new() -> Limits {
        Limits { max_bytes: 1 << 30 }
    }

    /// At most `bytes` of decoded image data (and of the pixels made
    /// from it): a larger image is [`ErrorKind::TooLarge`](crate::ErrorKind::TooLarge).
    pub const fn max_bytes(self, bytes: usize) -> Limits {
        Limits { max_bytes: bytes }
    }
}

impl Default for Limits {
    fn default() -> Limits {
        Limits::new()
    }
}

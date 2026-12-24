//! Images in memory: a width, a height, and pixels of gray, gray and
//! alpha, RGB or RGBA samples at 8 or 16 bits, with conversions between
//! them.
//!
//! ```
//! use forgo_lib_image::{Format, Image};
//!
//! let mut img = Image::new(2, 1, Format::RGB8)?;
//! img.set_pixel(1, 0, &[255, 128, 0]);
//! let gray = img.convert(Format::GRAY8);
//! assert_eq!(gray.pixel(1, 0), [151]);
//! let deep = img.convert(Format::RGBA16);
//! assert_eq!(deep.pixel(1, 0), [65535, 32896, 0, 65535]);
//! # Ok::<(), forgo_lib_image::Error>(())
//! ```
//!
//! This crate holds pixels; formats (PNG and others) read and write them
//! elsewhere. No dependencies, no `unsafe`, `no_std` (with `alloc`).

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

/// The samples of each pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channels {
    /// One sample: luminance.
    Gray,
    /// Luminance, then alpha.
    GrayAlpha,
    /// Red, green, blue.
    Rgb,
    /// Red, green, blue, then alpha.
    Rgba,
}

impl Channels {
    /// Samples per pixel.
    pub const fn count(self) -> usize {
        match self {
            Channels::Gray => 1,
            Channels::GrayAlpha => 2,
            Channels::Rgb => 3,
            Channels::Rgba => 4,
        }
    }

    /// Whether the last sample is alpha.
    pub const fn has_alpha(self) -> bool {
        matches!(self, Channels::GrayAlpha | Channels::Rgba)
    }

    /// Whether there are red, green and blue samples (not luminance).
    pub const fn is_color(self) -> bool {
        matches!(self, Channels::Rgb | Channels::Rgba)
    }
}

/// Bits per sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Depth {
    /// 8 bits: samples 0 to 255.
    Eight,
    /// 16 bits: samples 0 to 65535.
    Sixteen,
}

impl Depth {
    /// The number of bits.
    pub const fn bits(self) -> u32 {
        match self {
            Depth::Eight => 8,
            Depth::Sixteen => 16,
        }
    }

    /// The largest sample: 255 or 65535.
    pub const fn max(self) -> u16 {
        match self {
            Depth::Eight => 255,
            Depth::Sixteen => 65535,
        }
    }
}

/// Channels and depth together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Format {
    /// The samples of each pixel.
    pub channels: Channels,
    /// Bits per sample.
    pub depth: Depth,
}

impl Format {
    /// 8-bit gray.
    pub const GRAY8: Format = Format::new(Channels::Gray, Depth::Eight);
    /// 8-bit gray and alpha.
    pub const GRAY_ALPHA8: Format = Format::new(Channels::GrayAlpha, Depth::Eight);
    /// 8-bit RGB.
    pub const RGB8: Format = Format::new(Channels::Rgb, Depth::Eight);
    /// 8-bit RGBA.
    pub const RGBA8: Format = Format::new(Channels::Rgba, Depth::Eight);
    /// 16-bit gray.
    pub const GRAY16: Format = Format::new(Channels::Gray, Depth::Sixteen);
    /// 16-bit gray and alpha.
    pub const GRAY_ALPHA16: Format = Format::new(Channels::GrayAlpha, Depth::Sixteen);
    /// 16-bit RGB.
    pub const RGB16: Format = Format::new(Channels::Rgb, Depth::Sixteen);
    /// 16-bit RGBA.
    pub const RGBA16: Format = Format::new(Channels::Rgba, Depth::Sixteen);

    /// The format with these channels and depth.
    pub const fn new(channels: Channels, depth: Depth) -> Format {
        Format { channels, depth }
    }
}

/// The samples of an image, row by row, each pixel's samples together.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Samples {
    /// 8-bit samples.
    Eight(Vec<u8>),
    /// 16-bit samples.
    Sixteen(Vec<u16>),
}

impl Samples {
    /// How many samples there are.
    pub fn len(&self) -> usize {
        match self {
            Samples::Eight(s) => s.len(),
            Samples::Sixteen(s) => s.len(),
        }
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The `i`th sample.
    ///
    /// # Panics
    ///
    /// If `i` is out of range.
    pub fn get(&self, i: usize) -> u16 {
        match self {
            Samples::Eight(s) => s[i] as u16,
            Samples::Sixteen(s) => s[i],
        }
    }

    /// Sets the `i`th sample.
    ///
    /// # Panics
    ///
    /// If `i` is out of range, or `value` is above an 8-bit sample's 255.
    pub fn set(&mut self, i: usize, value: u16) {
        match self {
            Samples::Eight(s) => {
                assert!(value <= 255, "8-bit sample {value} is over 255");
                s[i] = value as u8;
            }
            Samples::Sixteen(s) => s[i] = value,
        }
    }
}

/// Why an image can't be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Its samples wouldn't fit in memory's address space.
    TooLarge,
    /// The samples given aren't width × height × channels many.
    WrongLength {
        /// How many there should be.
        expected: usize,
        /// How many there are.
        found: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TooLarge => f.write_str("image too large for this machine"),
            Error::WrongLength { expected, found } => {
                write!(f, "expected {expected} samples, found {found}")
            }
        }
    }
}

impl core::error::Error for Error {}

/// An image: pixels in rows, top to bottom, each left to right.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Image {
    width: u32,
    height: u32,
    channels: Channels,
    samples: Samples,
}

/// Samples for an image of this size and channels.
fn sample_count(width: u32, height: u32, channels: Channels) -> Result<usize, Error> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(channels.count()))
        .filter(|&n| n <= isize::MAX as usize / 2)
        .ok_or(Error::TooLarge)
}

impl Image {
    /// A black, and where there's alpha transparent, image.
    pub fn new(width: u32, height: u32, format: Format) -> Result<Image, Error> {
        let n = sample_count(width, height, format.channels)?;
        let samples = match format.depth {
            Depth::Eight => Samples::Eight(vec![0; n]),
            Depth::Sixteen => Samples::Sixteen(vec![0; n]),
        };
        Ok(Image {
            width,
            height,
            channels: format.channels,
            samples,
        })
    }

    /// An image of these samples, which must be `width × height ×
    /// channels` many.
    pub fn from_samples(
        width: u32,
        height: u32,
        channels: Channels,
        samples: Samples,
    ) -> Result<Image, Error> {
        let expected = sample_count(width, height, channels)?;
        if samples.len() != expected {
            return Err(Error::WrongLength {
                expected,
                found: samples.len(),
            });
        }
        Ok(Image {
            width,
            height,
            channels,
            samples,
        })
    }

    /// Pixels per row.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Rows.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Channels and depth.
    pub fn format(&self) -> Format {
        Format::new(self.channels, self.depth())
    }

    /// The samples of each pixel.
    pub fn channels(&self) -> Channels {
        self.channels
    }

    /// Bits per sample.
    pub fn depth(&self) -> Depth {
        match self.samples {
            Samples::Eight(_) => Depth::Eight,
            Samples::Sixteen(_) => Depth::Sixteen,
        }
    }

    /// All the samples.
    pub fn samples(&self) -> &Samples {
        &self.samples
    }

    /// All the samples, to change.
    pub fn samples_mut(&mut self) -> &mut Samples {
        &mut self.samples
    }

    /// The samples, giving up the image.
    pub fn into_samples(self) -> Samples {
        self.samples
    }

    /// Where pixel (`x`, `y`)'s samples start.
    fn index(&self, x: u32, y: u32) -> usize {
        assert!(
            x < self.width && y < self.height,
            "pixel ({x}, {y}) is outside the {}×{} image",
            self.width,
            self.height
        );
        (y as usize * self.width as usize + x as usize) * self.channels.count()
    }

    /// The samples of pixel (`x`, `y`), as many as it has channels (the
    /// rest of the array 0).
    ///
    /// # Panics
    ///
    /// If the pixel is outside the image.
    pub fn pixel(&self, x: u32, y: u32) -> PixelValue {
        let i = self.index(x, y);
        let mut v = [0; 4];
        for (c, s) in v.iter_mut().take(self.channels.count()).enumerate() {
            *s = self.samples.get(i + c);
        }
        PixelValue {
            samples: v,
            len: self.channels.count() as u8,
        }
    }

    /// Sets pixel (`x`, `y`)'s samples.
    ///
    /// # Panics
    ///
    /// If the pixel is outside the image, `samples` isn't as many as the
    /// image has channels, or one is above the depth's largest.
    pub fn set_pixel(&mut self, x: u32, y: u32, samples: &[u16]) {
        assert_eq!(samples.len(), self.channels.count(), "samples per pixel");
        let i = self.index(x, y);
        for (c, &s) in samples.iter().enumerate() {
            self.samples.set(i + c, s);
        }
    }

    /// This image in another format.
    ///
    /// Depth: 8-bit samples become 16-bit ones times 257 (0 → 0, 255 →
    /// 65535), and 16-bit ones become 8-bit ones rounded to the nearest
    /// (the PNG specification's scaling, both ways). Channels: color
    /// becomes gray as its BT.601 luma (0.299 R + 0.587 G + 0.114 B,
    /// rounded); gray becomes color with all three samples the same;
    /// alpha is dropped, or added as opaque.
    pub fn convert(&self, format: Format) -> Image {
        let to = format.channels;
        let from = self.channels;
        let (n_from, n_to) = (from.count(), to.count());
        let pixels = self.width as usize * self.height as usize;
        let (from_max, to_max) = (self.depth().max() as u32, format.depth.max() as u32);
        let scale = |v: u16| -> u16 {
            if from_max == to_max {
                v
            } else if to_max > from_max {
                v * 257
            } else {
                ((v as u32 * 255 + 32767) / 65535) as u16
            }
        };
        let mut samples = match format.depth {
            Depth::Eight => Samples::Eight(vec![0; pixels * n_to]),
            Depth::Sixteen => Samples::Sixteen(vec![0; pixels * n_to]),
        };
        for p in 0..pixels {
            let s = |c: usize| self.samples.get(p * n_from + c);
            let gray = if from.is_color() {
                // BT.601 luma, in integers: weights out of 1000.
                let l = 299 * s(0) as u32 + 587 * s(1) as u32 + 114 * s(2) as u32;
                ((l + 500) / 1000) as u16
            } else {
                s(0)
            };
            let alpha = if from.has_alpha() {
                s(n_from - 1)
            } else {
                from_max as u16
            };
            let mut out = [0u16; 4];
            match to {
                Channels::Gray | Channels::GrayAlpha => out[0] = gray,
                Channels::Rgb | Channels::Rgba => {
                    if from.is_color() {
                        out[..3].copy_from_slice(&[s(0), s(1), s(2)]);
                    } else {
                        out[..3].fill(s(0));
                    }
                }
            }
            if to.has_alpha() {
                out[n_to - 1] = alpha;
            }
            for (c, &v) in out.iter().take(n_to).enumerate() {
                samples.set(p * n_to + c, scale(v));
            }
        }
        Image {
            width: self.width,
            height: self.height,
            channels: to,
            samples,
        }
    }
}

/// A pixel's samples: as many as its image has channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PixelValue {
    samples: [u16; 4],
    len: u8,
}

impl core::ops::Deref for PixelValue {
    type Target = [u16];
    fn deref(&self) -> &[u16] {
        &self.samples[..self.len as usize]
    }
}

impl<const N: usize> PartialEq<[u16; N]> for PixelValue {
    fn eq(&self, other: &[u16; N]) -> bool {
        **self == other[..]
    }
}

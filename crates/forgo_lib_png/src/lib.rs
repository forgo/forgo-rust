//! PNG images: decoding every kind the specification allows, and
//! encoding, keeping the chunks a file carries.
//!
//! ```
//! use forgo_lib_image::{Format, Image};
//!
//! let mut img = Image::new(2, 2, Format::RGB8)?;
//! img.set_pixel(1, 1, &[200, 100, 50]);
//! let file = forgo_lib_png::encode(&img, &forgo_lib_png::Options::new())?;
//! let png = forgo_lib_png::decode(&file)?;
//! assert_eq!(png.image, img);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! - [`decode`]: the header, the pixels as an [`Image`] at the file's own
//!   depth and channels (palettes and depths under 8 expanded), and every
//!   ancillary chunk with where it was.
//! - [`encode`]: an [`Image`] and the chunks to write with it.
//!
//! No dependencies outside this repository, no `unsafe`, `no_std` (with
//! `alloc`).

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod decode;
mod encode;
mod error;
mod filter;
mod interlace;
mod types;

use alloc::vec::Vec;

pub use decode::{decode, decode_with};
pub use encode::{Options, encode};
pub use error::{Error, ErrorKind};
pub use forgo_lib_image::Image;
pub use types::{Chunk, ColorType, Header, Limits, Place, Transparency};

/// Every PNG file's first eight bytes.
pub const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];

/// A decoded PNG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Png {
    /// The header, as the file has it.
    pub header: Header,
    /// The pixels. Gray, gray and alpha, RGB and RGBA images keep their
    /// channels and (at 8 or 16 bits) their depth; gray at 1, 2 or 4 bits
    /// is scaled to 8; palette images become RGB, or RGBA when tRNS gives
    /// entries alpha. A tRNS color (in gray and RGB images) isn't applied:
    /// see [`transparency`](Png::transparency).
    pub image: Image,
    /// PLTE's entries: a palette image's colors, or a suggested palette.
    pub palette: Option<Vec<[u8; 3]>>,
    /// tRNS, when the image has one that means something.
    pub transparency: Option<Transparency>,
    /// Every ancillary chunk, in the file's order, but tRNS.
    pub chunks: Vec<Chunk>,
}

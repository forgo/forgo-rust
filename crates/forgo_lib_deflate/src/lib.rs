//! DEFLATE compression (RFC 1951) and its zlib (RFC 1950) and gzip
//! (RFC 1952) formats, with the CRC-32 and Adler-32 checksums they use.
//!
//! ```
//! use forgo_lib_deflate::{Level, compress, decompress};
//!
//! let text = b"a rose is a rose is a rose";
//! let packed = compress(text, Level::BEST);
//! assert!(packed.len() < text.len());
//! assert_eq!(decompress(&packed)?, text);
//! # Ok::<(), forgo_lib_deflate::Error>(())
//! ```
//!
//! - [`compress`] and [`decompress`]: raw DEFLATE streams, as PNG's and
//!   ZIP's containers hold them.
//! - [`zlib`] and [`gzip`]: the two common wrappers.
//! - [`Limits`]: a cap on output, for input from others.
//! - [`crc32`], [`adler32`] and their running forms.
//!
//! No dependencies, no `unsafe`, `no_std` (with `alloc`).

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod checksum;
mod deflate;
mod error;
pub mod gzip;
mod huffman;
mod inflate;
mod tables;
pub mod zlib;

use alloc::vec::Vec;

pub use checksum::{Adler32, Crc32, adler32, crc32};
pub use deflate::Level;
pub use error::{Error, ErrorKind};
pub use inflate::{Decompressed, Limits};

/// Compresses `data` into a raw DEFLATE stream.
pub fn compress(data: &[u8], level: Level) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2 + 8);
    deflate::deflate(data, level, &mut out);
    out
}

/// Decompresses a raw DEFLATE stream, which must be all of `input`.
pub fn decompress(input: &[u8]) -> Result<Vec<u8>, Error> {
    let d = decompress_with(input, Limits::new())?;
    if d.consumed != input.len() {
        return Err(Error::new(ErrorKind::TrailingData, d.consumed));
    }
    Ok(d.data)
}

/// Decompresses the raw DEFLATE stream at the start of `input`, within
/// `limits`. Bytes after its final block are left unread.
pub fn decompress_with(input: &[u8], limits: Limits) -> Result<Decompressed, Error> {
    let mut data = Vec::new();
    let consumed = inflate::inflate(input, limits, &mut data)?;
    Ok(Decompressed { data, consumed })
}

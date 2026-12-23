//! The zlib format (RFC 1950): a DEFLATE stream with a two-byte header
//! and an Adler-32 of the data.
//!
//! ```
//! use forgo_lib_deflate::{Level, zlib};
//!
//! let packed = zlib::compress(b"hello, hello, hello", Level::BEST);
//! assert_eq!(zlib::decompress(&packed)?, b"hello, hello, hello");
//! # Ok::<(), forgo_lib_deflate::Error>(())
//! ```

use alloc::vec::Vec;

use crate::checksum::adler32;
use crate::deflate::{Level, deflate};
use crate::error::{Error, ErrorKind};
use crate::inflate::{Decompressed, Limits, inflate};

/// Compresses `data` into a zlib stream.
pub fn compress(data: &[u8], level: Level) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2 + 16);
    // CMF: method 8 (DEFLATE), a 32 KiB window. FLG: the level, then the
    // check bits that make the header a multiple of 31.
    let cmf: u8 = 0x78;
    let flevel: u8 = match level.get() {
        0 | 1 => 0,
        2..=5 => 1,
        6 => 2,
        _ => 3,
    };
    let mut flg = flevel << 6;
    let rem = ((cmf as u16) << 8 | flg as u16) % 31;
    if rem != 0 {
        flg += (31 - rem) as u8;
    }
    out.push(cmf);
    out.push(flg);
    deflate(data, level, &mut out);
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// Decompresses a zlib stream, which must be all of `input`.
pub fn decompress(input: &[u8]) -> Result<Vec<u8>, Error> {
    let d = decompress_with(input, Limits::new())?;
    if d.consumed != input.len() {
        return Err(Error::new(ErrorKind::TrailingData, d.consumed));
    }
    Ok(d.data)
}

/// Decompresses the zlib stream at the start of `input`, within `limits`.
/// Bytes after it are left unread.
pub fn decompress_with(input: &[u8], limits: Limits) -> Result<Decompressed, Error> {
    let [cmf, flg, ..] = *input else {
        return Err(Error::new(ErrorKind::UnexpectedEnd, input.len()));
    };
    if cmf & 0x0F != 8 || cmf >> 4 > 7 || !((cmf as u16) << 8 | flg as u16).is_multiple_of(31) {
        return Err(Error::new(ErrorKind::InvalidHeader, 0));
    }
    if flg & 0x20 != 0 {
        return Err(Error::new(ErrorKind::PresetDictionary, 1));
    }
    let mut data = Vec::new();
    let used = inflate(&input[2..], limits, &mut data).map_err(|e| shift(e, 2))?;
    let end = 2 + used;
    let trailer = input
        .get(end..end + 4)
        .ok_or(Error::new(ErrorKind::UnexpectedEnd, input.len()))?;
    let stored = u32::from_be_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
    if stored != adler32(&data) {
        return Err(Error::new(ErrorKind::ChecksumMismatch, end));
    }
    Ok(Decompressed {
        data,
        consumed: end + 4,
    })
}

/// An error from a stream that starts `by` bytes into the input.
pub(crate) fn shift(e: Error, by: usize) -> Error {
    Error::new(e.kind(), e.offset() + by)
}

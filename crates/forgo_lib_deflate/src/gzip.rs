//! The gzip format (RFC 1952): DEFLATE streams in members, each with a
//! header and a CRC-32 and length of its data.
//!
//! ```
//! use forgo_lib_deflate::{Level, gzip};
//!
//! let packed = gzip::compress(b"hello, hello, hello", Level::DEFAULT);
//! assert_eq!(&packed[..2], &[0x1F, 0x8B]);
//! assert_eq!(gzip::decompress(&packed)?, b"hello, hello, hello");
//! # Ok::<(), forgo_lib_deflate::Error>(())
//! ```

use alloc::vec::Vec;

use crate::checksum::{Crc32, crc32};
use crate::deflate::{Level, deflate};
use crate::error::{Error, ErrorKind};
use crate::inflate::{Decompressed, Limits, inflate};
use crate::zlib::shift;

const MAGIC: [u8; 2] = [0x1F, 0x8B];
const FHCRC: u8 = 0x02;
const FEXTRA: u8 = 0x04;
const FNAME: u8 = 0x08;
const FCOMMENT: u8 = 0x10;
/// The operating system "unknown": the output doesn't depend on where it
/// was made.
const OS_UNKNOWN: u8 = 0xFF;

/// Compresses `data` into one gzip member, with no name and a modification
/// time of 0, so that the same data always gives the same bytes.
pub fn compress(data: &[u8], level: Level) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2 + 32);
    let xfl = match level.get() {
        9 => 2,
        1 => 4,
        _ => 0,
    };
    out.extend_from_slice(&[MAGIC[0], MAGIC[1], 8, 0, 0, 0, 0, 0, xfl, OS_UNKNOWN]);
    deflate(data, level, &mut out);
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

/// Decompresses gzip data, which must be all of `input`: one member or
/// several in a row, their data joined (as `gzip -d` does).
pub fn decompress(input: &[u8]) -> Result<Vec<u8>, Error> {
    let d = decompress_with(input, Limits::new())?;
    if d.consumed != input.len() {
        return Err(Error::new(ErrorKind::TrailingData, d.consumed));
    }
    Ok(d.data)
}

/// Decompresses the gzip members at the start of `input`, within
/// `limits`, stopping at the end of the input or at bytes that don't start
/// another member.
pub fn decompress_with(input: &[u8], limits: Limits) -> Result<Decompressed, Error> {
    let mut data = Vec::new();
    let mut at = 0;
    loop {
        at = member(input, at, limits, &mut data)?;
        if !input[at..].starts_with(&MAGIC) {
            return Ok(Decompressed { data, consumed: at });
        }
    }
}

/// Decompresses the member at `at` onto `data`: where the member ends.
fn member(input: &[u8], at: usize, limits: Limits, data: &mut Vec<u8>) -> Result<usize, Error> {
    let end = |p: usize| Error::new(ErrorKind::UnexpectedEnd, p);
    let header = input.get(at..at + 10).ok_or(end(input.len()))?;
    if header[..2] != MAGIC || header[2] != 8 || header[3] & 0xE0 != 0 {
        return Err(Error::new(ErrorKind::InvalidHeader, at));
    }
    let flags = header[3];
    let mut p = at + 10;
    if flags & FEXTRA != 0 {
        let xlen = input.get(p..p + 2).ok_or(end(input.len()))?;
        p += 2 + u16::from_le_bytes([xlen[0], xlen[1]]) as usize;
    }
    for flag in [FNAME, FCOMMENT] {
        if flags & flag != 0 {
            let rest = input.get(p..).ok_or(end(input.len()))?;
            let nul = rest.iter().position(|&b| b == 0).ok_or(end(input.len()))?;
            p += nul + 1;
        }
    }
    if flags & FHCRC != 0 {
        let stored = input.get(p..p + 2).ok_or(end(input.len()))?;
        let header_bytes = input.get(at..p).ok_or(end(input.len()))?;
        let mut crc = Crc32::new();
        crc.update(header_bytes);
        if u16::from_le_bytes([stored[0], stored[1]]) != crc.finish() as u16 {
            return Err(Error::new(ErrorKind::ChecksumMismatch, p));
        }
        p += 2;
    }
    let body = input.get(p..).ok_or(end(input.len()))?;
    let start = data.len();
    // The limit is on the output of all members: `data` holds the earlier
    // ones'.
    let p = p + inflate(body, limits, data).map_err(|e| shift(e, p))?;
    let trailer = input.get(p..p + 8).ok_or(end(input.len()))?;
    let crc = u32::from_le_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
    let size = u32::from_le_bytes([trailer[4], trailer[5], trailer[6], trailer[7]]);
    if crc32(&data[start..]) != crc {
        return Err(Error::new(ErrorKind::ChecksumMismatch, p));
    }
    if (data.len() - start) as u32 != size {
        return Err(Error::new(ErrorKind::LengthMismatch, p + 4));
    }
    Ok(p + 8)
}

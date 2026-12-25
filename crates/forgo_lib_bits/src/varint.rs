//! Unsigned LEB128: seven bits a byte, lowest first, the high bit set on
//! every byte but the last. 0 to 127 take one byte, and a `u64` at most
//! ten.
//!
//! [`read`] rejects a number that runs past the input or past 64 bits; it
//! accepts the longer forms of a number (`0x80 0x00` for 0), which
//! [`push`] never writes.

use alloc::vec::Vec;

/// The most bytes a `u64` takes.
pub const MAX_LEN: usize = 10;

/// How many bytes `v` takes.
#[inline]
pub const fn len(v: u64) -> usize {
    let bits = 64 - (v | 1).leading_zeros() as usize;
    bits.div_ceil(7)
}

/// Appends `v`, in [`len`]`(v)` bytes.
#[inline]
pub fn push(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// The number at the start of `bytes`, and how many bytes it took; `None`
/// if it runs past `bytes` or doesn't fit in 64 bits.
#[inline]
pub fn read(bytes: &[u8]) -> Option<(u64, usize)> {
    // Most numbers are small: one byte, one test.
    let &first = bytes.first()?;
    if first < 0x80 {
        return Some((u64::from(first), 1));
    }
    let mut v = u64::from(first & 0x7f);
    for i in 1..MAX_LEN {
        let byte = *bytes.get(i)?;
        v |= u64::from(byte & 0x7f) << (7 * i);
        if byte < 0x80 {
            // The tenth byte holds only bit 63.
            return (i < MAX_LEN - 1 || byte <= 1).then_some((v, i + 1));
        }
    }
    None
}

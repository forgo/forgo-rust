//! Eight bytes at a time: finding the bytes that matter in runs of text
//! that don't, with plain `u64` arithmetic.
//!
//! A word is eight bytes read little-endian ([`word`]), so its first byte
//! is the lowest. Each test flags the matching bytes in their high bits.
//! In the fast tests ([`eq`], [`less_than`], [`control`]) only the lowest
//! flag is exact: a borrow can flag bytes above a match. So callers use
//! the lowest ([`first`]) or test for none. The exact tests
//! ([`zero_exact`], [`eq_exact`]) cost one more operation and flag every
//! byte exactly, so [`last`] can be used too.

const LO: u64 = 0x0101_0101_0101_0101;
const HI: u64 = 0x8080_8080_8080_8080;
const LOW7: u64 = 0x7f7f_7f7f_7f7f_7f7f;

/// Eight copies of byte `c`.
#[inline(always)]
pub const fn splat(c: u8) -> u64 {
    LO * c as u64
}

/// Eight spaces.
pub const SPACES: u64 = splat(b' ');

/// The eight bytes of `b` from `i`, little-endian (the first byte lowest),
/// if there are eight.
#[inline(always)]
pub fn word(b: &[u8], i: usize) -> Option<u64> {
    let chunk = b.get(i..i.checked_add(8)?)?;
    Some(u64::from_le_bytes(chunk.try_into().ok()?))
}

/// The bytes equal to `c` (the lowest flag exact).
#[inline(always)]
pub const fn eq(x: u64, c: u8) -> u64 {
    let y = x ^ splat(c);
    y.wrapping_sub(LO) & !y & HI
}

/// The bytes less than `n`, for `n` at most 0x80 (the lowest flag exact).
#[inline(always)]
pub const fn less_than(x: u64, n: u8) -> u64 {
    x.wrapping_sub(splat(n)) & !x & HI
}

/// Control characters (tab and line breaks included) and DEL (the lowest
/// flag exact).
#[inline(always)]
pub const fn control(x: u64) -> u64 {
    less_than(x, 0x20) | eq(x, 0x7f)
}

/// Bytes of non-ASCII characters, flagged exactly.
#[inline(always)]
pub const fn non_ascii(x: u64) -> u64 {
    x & HI
}

/// Bytes that continue a UTF-8 character (`10xxxxxx`), flagged exactly.
#[inline(always)]
pub const fn continuation(x: u64) -> u64 {
    x & !(x << 1) & HI
}

/// The zero bytes, every one flagged exactly (no borrows).
#[inline(always)]
pub const fn zero_exact(x: u64) -> u64 {
    !(((x & LOW7).wrapping_add(LOW7)) | x | LOW7)
}

/// The bytes equal to `c`, every one flagged exactly.
#[inline(always)]
pub const fn eq_exact(x: u64, c: u8) -> u64 {
    zero_exact(x ^ splat(c))
}

/// The first `k` bytes of `x` (all eight for `k` of 8 or more), the rest
/// zero.
#[inline(always)]
pub const fn below(x: u64, k: usize) -> u64 {
    if k >= 8 { x } else { x & ((1 << (8 * k)) - 1) }
}

/// The index in the word of the lowest flagged byte (`m` not zero).
#[inline(always)]
pub const fn first(m: u64) -> usize {
    (m.trailing_zeros() / 8) as usize
}

/// The index in the word of the highest flagged byte (`m` not zero, and
/// flagged exactly: see [`eq_exact`]).
#[inline(always)]
pub const fn last(m: u64) -> usize {
    ((63 - m.leading_zeros()) / 8) as usize
}

/// Where byte `c` first occurs in `text` from `from` on.
#[inline]
pub fn find(text: &[u8], from: usize, c: u8) -> Option<usize> {
    let mut i = from;
    while let Some(x) = word(text, i) {
        let m = eq(x, c);
        if m != 0 {
            return Some(i + first(m));
        }
        i += 8;
    }
    let rest = text.get(i..)?;
    rest.iter().position(|&x| x == c).map(|k| i + k)
}

/// Where byte `c` last occurs in `text`.
#[inline]
pub fn rfind(text: &[u8], c: u8) -> Option<usize> {
    let mut end = text.len();
    while end >= 8 {
        let x = word(text, end - 8).expect("eight bytes");
        let m = eq_exact(x, c);
        if m != 0 {
            return Some(end - 8 + last(m));
        }
        end -= 8;
    }
    text[..end].iter().rposition(|&x| x == c)
}

//! Eight bytes at a time: finding the bytes that matter in runs of text
//! that don't, with plain `u64` arithmetic.
//!
//! Each function flags matching bytes in their high bits. Only the lowest
//! flag is exact (a borrow can flag bytes above a match), so callers use
//! the lowest one ([`first`]), or test for none.
//!
//! Each library has its own copy (they build on their own); a test keeps
//! the copies identical. Not every library uses every function.

#![allow(dead_code)]

const LO: u64 = 0x0101_0101_0101_0101;
const HI: u64 = 0x8080_8080_8080_8080;

/// Eight spaces.
pub(crate) const SPACES: u64 = LO * b' ' as u64;

/// The eight bytes of `b` from `i`, little-endian (the first byte lowest),
/// if there are eight.
#[inline(always)]
pub(crate) fn word(b: &[u8], i: usize) -> Option<u64> {
    let chunk = b.get(i..i.checked_add(8)?)?;
    Some(u64::from_le_bytes(chunk.try_into().ok()?))
}

/// The bytes equal to `c`.
#[inline(always)]
pub(crate) const fn eq(x: u64, c: u8) -> u64 {
    let y = x ^ (LO * c as u64);
    y.wrapping_sub(LO) & !y & HI
}

/// The bytes less than `n` (`n` at most 0x80).
#[inline(always)]
pub(crate) const fn less_than(x: u64, n: u8) -> u64 {
    x.wrapping_sub(LO * n as u64) & !x & HI
}

/// Control characters (tab and line breaks included) and DEL.
#[inline(always)]
pub(crate) const fn control(x: u64) -> u64 {
    less_than(x, 0x20) | eq(x, 0x7f)
}

/// Bytes of non-ASCII characters.
#[inline(always)]
pub(crate) const fn non_ascii(x: u64) -> u64 {
    x & HI
}

/// Bytes that continue a UTF-8 character (`10xxxxxx`), flagged exactly.
#[inline(always)]
pub(crate) const fn continuation(x: u64) -> u64 {
    x & !(x << 1) & HI
}

/// The first `k` bytes of `x` (all eight for `k` of 8 or more), the
/// rest zero.
#[inline(always)]
pub(crate) const fn below(x: u64, k: usize) -> u64 {
    if k >= 8 { x } else { x & ((1 << (8 * k)) - 1) }
}

/// The index in the word of the lowest flagged byte (`m` not zero).
#[inline(always)]
pub(crate) const fn first(m: u64) -> usize {
    (m.trailing_zeros() / 8) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_the_first_match() {
        let x = word(b"ab:c#\x01\xc3\xa9", 0).unwrap();
        assert_eq!(first(eq(x, b':')), 2);
        assert_eq!(first(eq(x, b'#')), 4);
        assert_eq!(first(control(x)), 5);
        assert_eq!(first(non_ascii(x)), 6);
        assert_eq!(eq(x, b'z'), 0);
        assert_eq!(control(word(b"plain te", 0).unwrap()), 0);
        assert_eq!(first(control(word(b"\x7fxxxxxxx", 0).unwrap())), 0);
        assert_eq!(less_than(word(b"\x7fxxxxxxx", 0).unwrap(), 0x20), 0);
        assert_eq!(first(less_than(x, 0x20)), 5);
        assert_eq!(continuation(x).count_ones(), 1);
        assert_eq!(
            continuation(word("ééé!!".as_bytes(), 0).unwrap()).count_ones(),
            3
        );
        assert_eq!(below(x, 2), u64::from_le_bytes(*b"ab\0\0\0\0\0\0"));
        assert_eq!(below(x, 8), x);
        assert!(word(b"short", 0).is_none());
        assert!(word(b"eight by", 1).is_none());
    }

    /// The copies in the other libraries match this one.
    #[test]
    fn copies_are_identical() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mine = include_str!("swar.rs");
        for lib in [
            "forgo_lib_json",
            "forgo_lib_markdown",
            "forgo_lib_regex",
            "forgo_lib_syntax_highlight",
            "forgo_lib_yaml",
        ] {
            // Outside the workspace (a published crate), there is nothing
            // to compare.
            if let Ok(theirs) = std::fs::read_to_string(crates.join(lib).join("src/swar.rs")) {
                assert!(
                    theirs == mine,
                    "{lib}'s swar.rs differs: keep the copies identical"
                );
            }
        }
    }
}

//! The fixed tables of RFC 1951 §3.2.5–3.2.7.

/// The shortest match.
pub(crate) const MIN_MATCH: usize = 3;
/// The longest match.
pub(crate) const MAX_MATCH: usize = 258;
/// The window: how far back a match can reach.
pub(crate) const WINDOW: usize = 32768;

/// The end-of-block symbol.
pub(crate) const END_OF_BLOCK: usize = 256;
/// Literal/length symbols that can appear (286 and 287 are reserved).
pub(crate) const LIT_SYMBOLS: usize = 286;
/// Distance symbols that can appear (30 and 31 are reserved).
pub(crate) const DIST_SYMBOLS: usize = 30;
/// Code-length symbols.
pub(crate) const CL_SYMBOLS: usize = 19;

/// The base length of length symbols 257..=285.
pub(crate) const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
/// The extra bits of length symbols 257..=285.
pub(crate) const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
/// The base distance of distance symbols 0..=29.
pub(crate) const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
/// The extra bits of distance symbols 0..=29.
pub(crate) const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
/// The order in which a dynamic block lists the code-length code's lengths.
pub(crate) const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// For each match length 0..=258, its length symbol minus 257.
pub(crate) static LEN_CODE: [u8; 259] = len_codes();

const fn len_codes() -> [u8; 259] {
    let mut t = [0u8; 259];
    let mut code = 0;
    while code < 29 {
        let base = LEN_BASE[code] as usize;
        let mut l = base;
        while l < base + (1 << LEN_EXTRA[code]) && l <= MAX_MATCH {
            t[l] = code as u8;
            l += 1;
        }
        code += 1;
    }
    // Symbol 284 could also code 258 (227 + 31), but 285 is the code for it.
    t[MAX_MATCH] = 28;
    t
}

/// The distance symbol of a distance 1..=32768.
#[inline]
pub(crate) fn dist_code(dist: usize) -> usize {
    let x = dist - 1;
    if x < 4 {
        x
    } else {
        let bits = (usize::BITS - 1 - x.leading_zeros()) as usize;
        2 * bits + ((x >> (bits - 1)) & 1)
    }
}

/// The literal/length code lengths of a fixed-code block (all 288 symbols).
pub(crate) fn fixed_lit_lengths() -> [u8; 288] {
    let mut l = [0u8; 288];
    for (i, len) in l.iter_mut().enumerate() {
        *len = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    l
}

/// The distance code lengths of a fixed-code block (all 32 symbols).
pub(crate) const FIXED_DIST_LENGTHS: [u8; 32] = [5; 32];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_codes_cover_their_ranges() {
        for (len, &code) in LEN_CODE.iter().enumerate().skip(MIN_MATCH) {
            let c = code as usize;
            let base = LEN_BASE[c] as usize;
            assert!(
                len >= base && len - base < (1 << LEN_EXTRA[c]),
                "length {len}"
            );
        }
    }

    #[test]
    fn distance_codes_cover_their_ranges() {
        for dist in 1..=WINDOW {
            let c = dist_code(dist);
            let base = DIST_BASE[c] as usize;
            assert!(
                dist >= base && dist - base < (1 << DIST_EXTRA[c]),
                "distance {dist}"
            );
        }
    }
}

//! Reading numbers from their JSON text: integers in one pass, and floats
//! correctly rounded without std's parser for all but the hardest few.
//!
//! A float's digits and power of ten are read in one pass. Most are then
//! exact in one multiplication or division (Clinger's fast path); the
//! rest go through the Eisel-Lemire algorithm, as Rust's core does it
//! (`core::num::dec2flt::lemire`); the few it can't decide, and numbers of
//! more than 19 digits, go to std's parser.

use crate::pow5::{POW5, SMALLEST};

/// Whether all eight bytes of `v` are ASCII digits (for text that is
/// ASCII: no carries cross bytes).
#[inline(always)]
pub(crate) fn is_8digits(v: u64) -> bool {
    let a = v.wrapping_add(0x4646_4646_4646_4646);
    let b = v.wrapping_sub(0x3030_3030_3030_3030);
    (a | b) & 0x8080_8080_8080_8080 == 0
}

/// The value of eight ASCII digits (the first one lowest in `v`), with
/// three multiplications, as core's float parser reads them.
#[inline(always)]
fn parse_8digits(mut v: u64) -> u64 {
    const MASK: u64 = 0x0000_00ff_0000_00ff;
    const MUL1: u64 = 0x000f_4240_0000_0064;
    const MUL2: u64 = 0x0000_2710_0000_0001;
    v -= 0x3030_3030_3030_3030;
    v = (v * 10) + (v >> 8);
    let v1 = (v & MASK).wrapping_mul(MUL1);
    let v2 = ((v >> 16) & MASK).wrapping_mul(MUL2);
    u64::from((v1.wrapping_add(v2) >> 32) as u32)
}

/// The digits of `b` from `i` into `w` (wrapping past 19 digits): eight
/// at a time, then one at a time. Moves `i` past them.
#[inline(always)]
fn read_digits(b: &[u8], i: &mut usize, w: &mut u64) {
    while let Some(v) = crate::swar::word(b, *i) {
        if !is_8digits(v) {
            break;
        }
        *w = w.wrapping_mul(100_000_000).wrapping_add(parse_8digits(v));
        *i += 8;
    }
    while let Some(&c) = b.get(*i) {
        let d = c.wrapping_sub(b'0');
        if d > 9 {
            break;
        }
        *w = w.wrapping_mul(10).wrapping_add(u64::from(d));
        *i += 1;
    }
}

/// An integer written without a fraction or exponent (valid JSON): its
/// sign and magnitude, in one pass; `None` for anything else, or past
/// `u64`.
#[inline]
pub(crate) fn integer(b: &[u8]) -> Option<(bool, u64)> {
    let (negative, digits) = match b.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, b),
    };
    match digits.len() {
        // At most 19 digits can't overflow.
        0..=19 => {
            let (mut i, mut w) = (0, 0);
            read_digits(digits, &mut i, &mut w);
            (i == digits.len()).then_some((negative, w))
        }
        20 => {
            let mut n: u64 = 0;
            for &d in digits {
                let v = d.wrapping_sub(b'0');
                if v > 9 {
                    return None;
                }
                n = n.checked_mul(10)?.checked_add(u64::from(v))?;
            }
            Some((negative, n))
        }
        _ => None,
    }
}

/// The powers of ten an `f64` holds exactly.
const POW10: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// The nearest `f64` to the JSON number `text` (valid JSON).
#[inline]
pub(crate) fn parse_f64(text: &str) -> f64 {
    let b = text.as_bytes();
    let negative = b.first() == Some(&b'-');
    let start = usize::from(negative);
    let mut i = start;
    // The significant digits, as an integer `w`, and the power of ten.
    let mut w: u64 = 0;
    read_digits(b, &mut i, &mut w);
    let mut digits = i - start;
    let mut scale: i64 = 0;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let from = i;
        read_digits(b, &mut i, &mut w);
        scale = -((i - from) as i64);
        digits += i - from;
    }
    if too_many_digits(&b[start..i], digits) {
        return slow(text);
    }
    let mut e: i64 = 0;
    if let Some(b'e' | b'E') = b.get(i) {
        i += 1;
        let sign = match b.get(i) {
            Some(b'-') => {
                i += 1;
                -1
            }
            Some(b'+') => {
                i += 1;
                1
            }
            _ => 1,
        };
        while let Some(&c) = b.get(i) {
            // Past any power a float can have: saturate.
            e = (e * 10 + i64::from(c - b'0')).min(1 << 32);
            i += 1;
        }
        e *= sign;
    }
    finish(negative, w, e + scale).unwrap_or_else(|| slow(text))
}

/// Whether `digits` digits (in `b`, the number's digits and point) are
/// more than `w` holds: more than 19, not counting leading zeros (only
/// in `0.00…`).
#[inline]
fn too_many_digits(b: &[u8], digits: usize) -> bool {
    digits > 19
        && digits
            - b.iter()
                .take_while(|&&c| c == b'0' || c == b'.')
                .filter(|&&c| c == b'0')
                .count()
            > 19
}

/// `w` × 10^`q` (`w` exact), correctly rounded, with its sign; `None`
/// when the fast ways can't decide.
#[inline]
fn finish(negative: bool, w: u64, q: i64) -> Option<f64> {
    let magnitude = if w <= 1 << 53 && (-22..=22).contains(&q) {
        // Clinger: one operation on exact operands, correctly rounded.
        let x = w as f64;
        if q >= 0 {
            x * POW10[q as usize]
        } else {
            x / POW10[(-q) as usize]
        }
    } else {
        eisel_lemire(q, w)?
    };
    Some(if negative { -magnitude } else { magnitude })
}

/// A JSON number read in one pass: its grammar checked, its length found
/// and its value read together.
#[cfg(feature = "serde")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Read {
    /// A whole number of at most 19 digits: its sign and magnitude.
    Integer(bool, u64),
    /// A number with a fraction or exponent: the nearest `f64`.
    Float(f64),
    /// One the fast ways don't read (more digits than a `u64` holds, or
    /// a float they can't decide): read its text.
    Text,
}

/// The JSON number at the start of `b`, if one starts there: how long
/// it is, and what it is. One pass, where checking, measuring and reading
/// it apart would take three.
#[cfg(feature = "serde")]
#[inline(never)]
pub(crate) fn read_number(b: &[u8]) -> Option<(usize, Read)> {
    let negative = b.first() == Some(&b'-');
    let start = usize::from(negative);
    let mut i = start;
    let mut w: u64 = 0;
    match b.get(i)? {
        b'0' => i += 1,
        b'1'..=b'9' => read_digits(b, &mut i, &mut w),
        _ => return None,
    }
    let mut digits = i - start;
    let mut scale: i64 = 0;
    let mut float = false;
    if b.get(i) == Some(&b'.') {
        if !matches!(b.get(i + 1), Some(b'0'..=b'9')) {
            return None;
        }
        i += 1;
        let from = i;
        read_digits(b, &mut i, &mut w);
        scale = -((i - from) as i64);
        digits += i - from;
        float = true;
    }
    let mut e: i64 = 0;
    if let Some(b'e' | b'E') = b.get(i) {
        i += 1;
        let negative_e = match b.get(i) {
            Some(b'-') => {
                i += 1;
                true
            }
            Some(b'+') => {
                i += 1;
                false
            }
            _ => false,
        };
        if !matches!(b.get(i), Some(b'0'..=b'9')) {
            return None;
        }
        while let Some(&c) = b.get(i) {
            let d = c.wrapping_sub(b'0');
            if d > 9 {
                break;
            }
            // Past any power a float can have: saturate.
            e = (e * 10 + i64::from(d)).min(1 << 32);
            i += 1;
        }
        if negative_e {
            e = -e;
        }
        float = true;
    }
    if !float {
        return Some((
            i,
            if digits <= 19 {
                Read::Integer(negative, w)
            } else {
                Read::Text
            },
        ));
    }
    if too_many_digits(&b[start..i], digits) {
        return Some((i, Read::Text));
    }
    Some((
        i,
        finish(negative, w, e + scale).map_or(Read::Text, Read::Float),
    ))
}

/// std's parser, for what the fast ways can't decide.
#[cold]
#[inline(never)]
fn slow(text: &str) -> f64 {
    text.parse().unwrap_or(f64::NAN)
}

// The algorithm, for f64: 52 explicit mantissa bits.
const MANTISSA_BITS: i32 = 52;
const MINIMUM_EXPONENT: i32 = -1023;
const INFINITE_POWER: i32 = 0x7ff;
const SMALLEST_POWER_OF_TEN: i64 = -342;
const LARGEST_POWER_OF_TEN: i64 = 308;
const MIN_EXPONENT_ROUND_TO_EVEN: i64 = -4;
const MAX_EXPONENT_ROUND_TO_EVEN: i64 = 23;

/// `w` × 10^`q` (`w` at most 19 digits), correctly rounded, by the
/// Eisel-Lemire algorithm; `None` when it can't be sure (then std's
/// slower parser decides).
#[inline]
fn eisel_lemire(q: i64, mut w: u64) -> Option<f64> {
    if w == 0 || q < SMALLEST_POWER_OF_TEN {
        return Some(0.0);
    }
    if q > LARGEST_POWER_OF_TEN {
        return Some(f64::INFINITY);
    }
    // Normalize the significand, so its top bit is set.
    let lz = w.leading_zeros();
    w <<= lz;
    let (lo, hi) = product(q, w);
    if lo == u64::MAX && !(-27..=55).contains(&q) {
        // The 128-bit product may be one short of the true value, and
        // that could round the other way.
        return None;
    }
    let upperbit = (hi >> 63) as i32;
    let shift = upperbit + 64 - MANTISSA_BITS - 3;
    let mut mantissa = hi >> shift;
    let mut power2 = power(q as i32) + upperbit - lz as i32 - MINIMUM_EXPONENT;
    if power2 <= 0 {
        // Subnormal, or zero.
        if -power2 + 1 >= 64 {
            return Some(0.0);
        }
        mantissa >>= -power2 + 1;
        mantissa += mantissa & 1;
        mantissa >>= 1;
        power2 = i32::from(mantissa >= 1 << MANTISSA_BITS);
        return Some(f64::from_bits(
            mantissa | ((power2 as u64) << MANTISSA_BITS),
        ));
    }
    // Exactly halfway between two floats: round to even, down.
    if lo <= 1
        && (MIN_EXPONENT_ROUND_TO_EVEN..=MAX_EXPONENT_ROUND_TO_EVEN).contains(&q)
        && mantissa & 3 == 1
        && (mantissa << shift) == hi
    {
        mantissa &= !1;
    }
    mantissa += mantissa & 1;
    mantissa >>= 1;
    if mantissa >= 2 << MANTISSA_BITS {
        // Rounding up carried into the next power of two.
        mantissa = 1 << MANTISSA_BITS;
        power2 += 1;
    }
    mantissa &= !(1 << MANTISSA_BITS);
    if power2 >= INFINITE_POWER {
        return Some(f64::INFINITY);
    }
    Some(f64::from_bits(
        mantissa | ((power2 as u64) << MANTISSA_BITS),
    ))
}

/// About log2(10^q), as the algorithm needs it: floor(q × log2(10)) + 63.
#[inline]
fn power(q: i32) -> i32 {
    (q.wrapping_mul(152_170 + 65536) >> 16) + 63
}

/// The top 128 bits of `w` × 5^`q`, as (low, high): one multiplication,
/// and a second when the first leaves the bits that decide the rounding
/// unclear.
#[inline]
fn product(q: i64, w: u64) -> (u64, u64) {
    // The mantissa bits, the hidden bit, a rounding bit and a spare.
    let mask = u64::MAX >> (MANTISSA_BITS + 3);
    let (hi5, lo5) = POW5[(q - i64::from(SMALLEST)) as usize];
    let full = u128::from(w) * u128::from(hi5);
    let (mut lo, mut hi) = (full as u64, (full >> 64) as u64);
    if hi & mask == mask {
        let second = ((u128::from(w) * u128::from(lo5)) >> 64) as u64;
        lo = lo.wrapping_add(second);
        if second > lo {
            hi += 1;
        }
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `read_number` against checking, measuring and reading apart.
    #[cfg(feature = "serde")]
    fn agrees(text: &str) {
        for after in ["", ",", "]", "}", " ", "\n", "x"] {
            let with = format!("{text}{after}");
            let b = with.as_bytes();
            let read = read_number(b);
            let len = crate::parse::number_len(b);
            assert_eq!(read.map(|(n, _)| n), len, "{with:?}");
            let Some((n, read)) = read else { continue };
            let number = &with[..n];
            match read {
                Read::Integer(negative, w) => {
                    assert_eq!(integer(number.as_bytes()), Some((negative, w)), "{number}");
                    assert!(number.len() - usize::from(negative) <= 19, "{number}");
                }
                Read::Float(x) => {
                    assert_eq!(x.to_bits(), parse_f64(number).to_bits(), "{number}");
                    assert!(number.contains(['.', 'e', 'E']), "{number}");
                }
                Read::Text => {}
            }
        }
    }

    #[test]
    #[cfg(feature = "serde")]
    fn reads_numbers_in_one_pass_as_apart() {
        for text in [
            "0",
            "-0",
            "7",
            "-7",
            "10",
            "1e5",
            "1E+5",
            "1e-5",
            "-1.5e-3",
            "0.5",
            "0.000001",
            "123456789",
            "1234567890123456789",
            "12345678901234567890",
            "18446744073709551615",
            "18446744073709551616",
            "-9223372036854775808",
            "-9223372036854775809",
            "123456789012345678901234567890",
            "0.1",
            "2.5",
            "1.7976931348623157e308",
            "4.9e-324",
            "5e-324",
            "2.2250738585072014e-308",
            "1e400",
            "-1e-400",
            "1e-400",
            "0.00000000000000000000000000000000001",
            "1.00000000000000000000000001",
            "9007199254740993",
            "9007199254740993.0",
            "-65.613616999999977",
            "47.927882999999997",
            "1e0",
            "0e0",
            "0.0e-0",
            "-",
            "01",
            "1.",
            ".5",
            "1e",
            "1e+",
            "1e-",
            "--1",
            "+1",
            "-.5",
            "0x10",
            "1.e5",
            "1E",
            "00",
            "-01",
            "",
        ] {
            agrees(text);
        }
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..50_000 {
            let x = f64::from_bits(next());
            if x.is_finite() {
                agrees(&format!("{x:?}"));
                agrees(&format!("{x:e}"));
                agrees(&format!("{x:.3}"));
            }
            let n = next();
            agrees(&n.to_string());
            agrees(&(n >> (n % 64)).to_string());
            agrees(&format!("-{}", n >> 3));
        }
    }

    /// A small, fixed sequence of pseudo-random numbers.
    fn rng(mut state: u64) -> impl FnMut() -> u64 {
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        }
    }

    fn check(text: &str) {
        assert_eq!(
            crate::parse::number_len(text.as_bytes()),
            Some(text.len()),
            "{text}"
        );
        let want: f64 = text.parse().unwrap();
        assert_eq!(parse_f64(text).to_bits(), want.to_bits(), "{text}");
    }

    #[test]
    fn hard_cases_are_exact() {
        for t in [
            "0",
            "-0",
            "0.0",
            "-0.0",
            "1",
            "9007199254740992",
            "9007199254740993",
            "9007199254740994",
            "9007199254740995",
            "9007199254740993e-22",
            "1e23",
            "8.98846567431158e307",
            "1.7976931348623157e308",
            "1.7976931348623158e308",
            "1.7976931348623159e308",
            "1e308",
            "1e309",
            "2.2250738585072011e-308",
            "2.2250738585072012e-308",
            "2.2250738585072014e-308",
            "4.9406564584124654e-324",
            "2.4703282292062327e-324",
            "2.4703282292062328e-324",
            "5e-324",
            "1e-400",
            "123456789012345678e-5",
            "0.1",
            "0.2",
            "0.3",
            "-65.613616999999977",
            "43.420273000000009",
            "7.2057594037927933e16",
            "1.0000000000000002",
            "0.000000000000000000001",
            "1.000000000000000000000",
            "12345678901234567890",
            "123456789012345678901234567890",
        ] {
            check(t);
        }
    }

    #[test]
    fn every_float_reads_back_exactly() {
        // Every shortest text of random floats, in every magnitude, and
        // with one more digit (near the halfway points).
        let mut next = rng(0x2545_f491_4f6c_dd1d);
        for _ in 0..300_000 {
            let x = f64::from_bits(next());
            if !x.is_finite() {
                continue;
            }
            check(&format!("{x:e}"));
            check(&format!("{x:.17e}"));
            check(&format!("{x:.15e}"));
        }
    }

    #[test]
    fn random_decimals_are_exact() {
        let mut next = rng(0x9e37_79b9_7f4a_7c15);
        for _ in 0..300_000 {
            let digits = 1 + next() % 19;
            let mantissa = next() % 10u64.pow(digits as u32);
            let point = next() % (digits + 1);
            let exp = (next() % 700) as i64 - 350;
            let m = format!("{mantissa:0width$}", width = digits as usize);
            let (int, frac) = m.split_at((digits - point) as usize);
            let int = int.trim_start_matches('0');
            let int = if int.is_empty() { "0" } else { int };
            let sign = if next().is_multiple_of(2) { "-" } else { "" };
            let mut t = format!("{sign}{int}");
            if !frac.is_empty() {
                t.push('.');
                t.push_str(frac);
            }
            if !next().is_multiple_of(4) {
                t.push_str(&format!("e{exp}"));
            }
            check(&t);
        }
    }

    #[test]
    fn eight_digits_at_a_time() {
        let v = u64::from_le_bytes(*b"12345678");
        assert!(is_8digits(v));
        assert_eq!(parse_8digits(v), 12_345_678);
        assert!(!is_8digits(u64::from_le_bytes(*b"1234.678")));
        assert!(!is_8digits(u64::from_le_bytes(*b"1234567e")));
        for n in [0u64, 1, 9_999_999, 10_000_000, 99_999_999, 31_415_926] {
            let text = format!("{n:08}");
            let v = u64::from_le_bytes(text.as_bytes().try_into().unwrap());
            assert_eq!(parse_8digits(v), n);
        }
        // Integers of every length, through the eight-digit path.
        for len in 1..=20 {
            let text: String = "98765432109876543210"[..len].to_string();
            let want = text.parse::<u64>().ok();
            assert_eq!(integer(text.as_bytes()).map(|(_, n)| n), want, "{text}");
        }
    }

    #[test]
    fn integers_read_in_one_pass() {
        assert_eq!(integer(b"0"), Some((false, 0)));
        assert_eq!(integer(b"-0"), Some((true, 0)));
        assert_eq!(integer(b"18446744073709551615"), Some((false, u64::MAX)));
        assert_eq!(integer(b"18446744073709551616"), None);
        assert_eq!(integer(b"1.0"), None);
        assert_eq!(integer(b"1e2"), None);
    }
}

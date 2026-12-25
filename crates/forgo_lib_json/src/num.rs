//! Reading numbers from their JSON text. forgo_lib_num reads integers
//! and floats; [`read_number`] checks JSON's grammar, measures and reads
//! a number in one pass, for the serde deserializer.

#[cfg(feature = "serde")]
use forgo_lib_num::{from_parts, read_digits, too_many_digits};
pub(crate) use forgo_lib_num::{integer, is_8digits, parse_json_f64 as parse_f64};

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
        from_parts(negative, w, e + scale).map_or(Read::Text, Read::Float),
    ))
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use super::*;
    use forgo_lib_rand::{Rng, XorShift64};

    /// `read_number` against checking, measuring and reading apart.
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
        let mut rng = XorShift64(0x9e37_79b9_7f4a_7c15);
        let mut next = || rng.next_u64();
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
}

//! The shortest decimal that reads back as the same `f64`, written as
//! Rust's `{:?}` writes it: Raffaello Giulietti's Schubfach algorithm ("The
//! Schubfach way to render doubles", 2020), as Alexander Bolz arranges it
//! in drachennest, in safe Rust.

use crate::pow10::{POW10, SMALLEST};
use crate::write::PAIRS;

/// `x` (finite) as briefly as reads back the same, onto `out`: the same
/// text as `{:?}` (an exponent below 1e-4 and from 1e16, a `.0` on whole
/// numbers).
pub(crate) fn write(x: f64, out: &mut String) {
    let mut buf = Buf([0; 80]);
    let len = format(x, &mut buf.0);
    // The buffer is all ASCII. Checking a fixed, aligned 32 bytes of it
    // goes a word at a time; the text's own length, a byte at a time.
    if let Ok(text) = std::str::from_utf8(&buf.0[AT..AT + 32]) {
        out.push_str(&text[..len]);
    }
}

/// [`format`]'s buffer, aligned so the text starts on a word.
#[repr(align(16))]
struct Buf([u8; 80]);

/// Where the text starts in [`format`]'s buffer: room before it for the
/// 24 digits [`digits`] writes, leading zeros and all.
const AT: usize = 24;

/// `x` (finite) into `buf` from [`AT`], as [`write`] writes it (at most
/// 24 bytes); its length. Digits are written 24 at a time, ending where
/// they belong; the zeros before them make the zeros of `0.000ddd`.
fn format(x: f64, buf: &mut [u8; 80]) -> usize {
    let negative = x.is_sign_negative();
    let at = AT + usize::from(negative);
    let abs = x.abs();
    let end = if abs == 0.0 {
        buf[at..at + 3].copy_from_slice(b"0.0");
        at + 3
    } else {
        let (d, exponent) = shortest(abs.to_bits());
        let n = d.ilog10() as usize + 1;
        // Where the decimal point goes, counted in digits from the first.
        let point = exponent + n as i32;
        if abs < 1e-4 || abs >= 1e16 {
            // d.ddde-x: the first digit moves over the point.
            digits(d, buf, at + 1 + n);
            buf[at] = buf[at + 1];
            let mut end = at + 1;
            if n > 1 {
                buf[at + 1] = b'.';
                end += n;
            }
            buf[end] = b'e';
            end += 1;
            let mut e = point - 1;
            if e < 0 {
                buf[end] = b'-';
                end += 1;
                e = -e;
            }
            let e = e as usize;
            if e >= 100 {
                buf[end] = b'0' + (e / 100) as u8;
                end += 1;
            }
            if e >= 10 {
                buf[end..end + 2].copy_from_slice(&PAIRS[e % 100 * 2..e % 100 * 2 + 2]);
                end += 2;
            } else {
                buf[end] = b'0' + e as u8;
                end += 1;
            }
            end
        } else if point <= 0 {
            // 0.000ddd: the zeros are the leading zeros of the digits.
            let end = at + 2 + (-point) as usize + n;
            digits(d, buf, end);
            buf[at + 1] = b'.';
            end
        } else if (point as usize) < n {
            // ddd.ddd: the digits after the point move one along.
            let point = point as usize;
            digits(d, buf, at + n);
            let mut after = [0u8; 16];
            after.copy_from_slice(&buf[at + point..at + point + 16]);
            buf[at + point] = b'.';
            buf[at + point + 1..at + point + 17].copy_from_slice(&after);
            at + n + 1
        } else {
            // ddd000.0
            let point = point as usize;
            digits(d, buf, at + n);
            buf[at + n..at + n + 16].copy_from_slice(&[b'0'; 16]);
            buf[at + point..at + point + 2].copy_from_slice(b".0");
            at + point + 2
        }
    };
    if negative {
        buf[AT] = b'-';
    }
    end - AT
}

/// `d` (below 10^24) as 24 digits, leading zeros and all, ending at
/// `end` in `buf`.
#[inline(always)]
fn digits(d: u64, buf: &mut [u8; 80], end: usize) {
    let low = d % 100_000_000;
    let rest = d / 100_000_000;
    buf[end - 24..end - 16].copy_from_slice(&eight(rest / 100_000_000).to_le_bytes());
    buf[end - 16..end - 8].copy_from_slice(&eight(rest % 100_000_000).to_le_bytes());
    buf[end - 8..end].copy_from_slice(&eight(low).to_le_bytes());
}

/// `n` (below 10^8) as eight ASCII digits, leading zeros and all, the
/// first in the lowest byte: halves, then quarters, then digits, each
/// split in every lane at once.
#[inline(always)]
fn eight(n: u64) -> u64 {
    // abcdefgh: abcd and efgh in 32-bit lanes.
    let x = (n / 10_000) | ((n % 10_000) << 32);
    // ab and cd in 16-bit lanes (x * 10486 >> 20 is x / 100 below 10^4).
    let hundreds = ((x * 10_486) >> 20) & 0x0000_007f_0000_007f;
    let y = hundreds | ((x - hundreds * 100) << 16);
    // a and b in bytes (y * 103 >> 10 is y / 10 below 100).
    let tens = ((y * 103) >> 10) & 0x000f_000f_000f_000f;
    let z = tens | ((y - tens * 10) << 8);
    z | 0x3030_3030_3030_3030
}

/// The positive, finite, nonzero `f64` with these bits as `digits` ×
/// 10^`exponent`, with the fewest digits that read back as it (the
/// nearest of those, and the larger of two as near), with no trailing
/// zeros.
fn shortest(bits: u64) -> (u64, i32) {
    let fraction = bits & ((1 << 52) - 1);
    let biased = (bits >> 52) as i32;
    // The number is c × 2^q.
    let (c, q) = if biased == 0 {
        (fraction, -1074)
    } else {
        let c = fraction | (1 << 52);
        let q = biased - 1075;
        // A whole number below 2^53 is its own shortest decimal.
        if (-52..=0).contains(&q) && c.trailing_zeros() >= (-q) as u32 {
            return trim(c >> -q, 0);
        }
        (c, q)
    };
    let even = c & 1 == 0;
    // At a power of two, the next number down is half as far as the
    // next up.
    let closer = fraction == 0 && biased > 1;
    // The bounds of the numbers that read back as this one, and the
    // number itself, in quarters of the gap between numbers.
    let cbl = 4 * c - 2 + u64::from(closer);
    let cb = 4 * c;
    let cbr = 4 * c + 2;
    // k = floor(log10(2^q)), or floor(log10(3/4 × 2^q)) when `closer`.
    let k = (q * 1_262_611 - if closer { 524_031 } else { 0 }) >> 22;
    let h = q + floor_log2_pow10(-k) + 1;
    debug_assert!((1..=4).contains(&h));
    let g = POW10[(-k - SMALLEST) as usize];
    let vbl = round_to_odd(g, cbl << h);
    let vb = round_to_odd(g, cb << h);
    let vbr = round_to_odd(g, cbr << h);
    let lower = vbl + u64::from(!even);
    let upper = vbr - u64::from(!even);
    let s = vb / 4;
    // One digit fewer, if exactly one of its two neighbours reads back
    // (at most one can); else the nearer of these, or of two as near, the
    // larger, as `{:?}` chooses (Ryu and serde_json choose the even one).
    // Selected without branches: which it is, is as good as random.
    let sp = s / 10;
    let up_inside = lower <= 40 * sp;
    let wp_inside = 40 * sp + 40 <= upper;
    let fewer = s >= 10 && up_inside != wp_inside;
    let u_inside = lower <= 4 * s;
    let w_inside = 4 * s + 4 <= upper;
    let up = if u_inside != w_inside {
        w_inside
    } else {
        vb >= 4 * s + 2
    };
    let (d, k) = if fewer {
        (sp + u64::from(wp_inside), k + 1)
    } else {
        (s + u64::from(up), k)
    };
    trim(d, k)
}

/// `digits` × 10^`exponent` without trailing zeros.
#[inline]
fn trim(mut digits: u64, mut exponent: i32) -> (u64, i32) {
    while digits.is_multiple_of(10) && digits != 0 {
        digits /= 10;
        exponent += 1;
    }
    (digits, exponent)
}

/// The top 64 bits of `g` × `cp` / 2^64 (of 192), with the lowest bit
/// set if the rest isn't (nearly) zero.
#[inline(always)]
fn round_to_odd((hi, lo): (u64, u64), cp: u64) -> u64 {
    let y = u128::from(hi) * u128::from(cp) + ((u128::from(lo) * u128::from(cp)) >> 64);
    (y >> 64) as u64 | u64::from(y as u64 > 1)
}

/// floor(log2(10^e)), for e in -1233..=1233.
#[inline(always)]
fn floor_log2_pow10(e: i32) -> i32 {
    (e * 1_741_647) >> 19
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(x: f64) {
        for x in [x, -x] {
            let mut out = String::new();
            write(x, &mut out);
            assert_eq!(out, format!("{x:?}"), "bits {:#018x}", x.to_bits());
        }
    }

    /// xorshift64*: the same values every run.
    fn random(state: &mut u64) -> u64 {
        *state ^= *state >> 12;
        *state ^= *state << 25;
        *state ^= *state >> 27;
        state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    #[test]
    fn every_exponent() {
        let mut state = 0x9e37_79b9_7f4a_7c15;
        for biased in 0..0x7ffu64 {
            let fractions = [
                0,
                1,
                2,
                3,
                (1 << 51) - 1,
                1 << 51,
                (1 << 52) - 2,
                (1 << 52) - 1,
                random(&mut state) >> 12,
                random(&mut state) >> 12,
                random(&mut state) >> 12,
                random(&mut state) >> 12,
            ];
            for fraction in fractions {
                check(f64::from_bits(biased << 52 | fraction));
            }
        }
    }

    #[test]
    fn powers_of_ten_and_their_neighbours() {
        for e in -325..=309 {
            let x: f64 = format!("1e{e}").parse().unwrap();
            for bits in [x.to_bits().saturating_sub(1), x.to_bits(), x.to_bits() + 1] {
                let x = f64::from_bits(bits);
                if x.is_finite() {
                    check(x);
                }
            }
        }
        for x in [1e-4, 1e16, 9.999999999999999e-5, 9999999999999998.0] {
            check(x);
            check(f64::from_bits(x.to_bits() - 1));
            check(f64::from_bits(x.to_bits() + 1));
        }
    }

    #[test]
    fn whole_numbers_and_short_decimals() {
        for n in 0..20_000u64 {
            check(n as f64);
            check(n as f64 / 1000.0);
            check(n as f64 * 1e10);
        }
        for n in (1u64 << 53) - 100..(1 << 53) + 100 {
            check(n as f64);
        }
        for x in [
            0.1,
            0.2,
            0.3,
            1.0 / 3.0,
            2.0 / 3.0,
            core::f64::consts::PI,
            f64::MAX,
            f64::MIN_POSITIVE,
            f64::EPSILON,
            5e-324,
            1.7976931348623157e308,
            2.2250738585072014e-308,
            2.225073858507201e-308,
            123456789012345680.0,
        ] {
            check(x);
        }
        // As canada.json writes them: 17 digits, more than reads back.
        for text in ["-65.613616999999977", "47.927882999999997"] {
            check(text.parse().unwrap());
        }
    }

    #[test]
    fn random_bits() {
        let mut state = 0x2545_f491_4f6c_dd1d;
        for _ in 0..200_000 {
            let x = f64::from_bits(random(&mut state));
            if x.is_finite() {
                check(x);
            }
        }
    }

    /// Many more: `cargo test --release -p forgo_lib_json -- --ignored`.
    #[test]
    #[ignore]
    fn random_bits_many() {
        let mut state = 0x1234_5678_9abc_def1;
        let mut out = String::new();
        for _ in 0..100_000_000u64 {
            let x = f64::from_bits(random(&mut state));
            if x.is_finite() {
                out.clear();
                write(x, &mut out);
                assert_eq!(out, format!("{x:?}"), "bits {:#018x}", x.to_bits());
            }
        }
    }

    #[test]
    fn logarithms() {
        // floor(log2(10^e)), exactly: from the bit length of 10^|e|.
        let mut ten = vec![1u32];
        for e in 0..=1233i32 {
            let bits =
                (ten.len() as i32 - 1) * 32 + (32 - ten.last().unwrap().leading_zeros() as i32);
            assert_eq!(floor_log2_pow10(e), bits - 1, "10^{e}");
            if e > 0 {
                // 10^e isn't a power of two, so log2(10^-e) rounds down
                // to minus its bit length.
                assert_eq!(floor_log2_pow10(-e), -bits, "10^-{e}");
            }
            let mut carry = 0u64;
            for limb in &mut ten {
                let product = u64::from(*limb) * 10 + carry;
                *limb = product as u32;
                carry = product >> 32;
            }
            if carry > 0 {
                ten.push(carry as u32);
            }
        }
    }

    #[test]
    fn table_agrees_with_the_powers_of_five() {
        use crate::pow5::{POW5, SMALLEST as SMALLEST5};
        // 10^e is 5^e times a power of two, so both tables hold the same
        // bits, truncated or rounded up.
        for e in SMALLEST..=308 {
            let (hi, lo) = POW10[(e - SMALLEST) as usize];
            let (hi5, lo5) = POW5[(e - SMALLEST5) as usize];
            let g = u128::from(hi) << 64 | u128::from(lo);
            let g5 = u128::from(hi5) << 64 | u128::from(lo5);
            assert!(g == g5 || g == g5 + 1 || g + 1 == g5, "10^{e}");
            if (0..=55).contains(&e) {
                let exact = 5u128.pow(e as u32);
                assert_eq!(g, exact << exact.leading_zeros(), "10^{e} is exact");
            }
        }
    }
}

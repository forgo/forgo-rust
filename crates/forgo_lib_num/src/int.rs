//! Writing integers in decimal: two digits at a time from a table, or
//! eight at a time in a word.

use alloc::string::String;
use alloc::vec::Vec;

/// The two digits of every number below 100.
pub const PAIRS: &[u8; 200] = b"0001020304050607080910111213141516171819\
2021222324252627282930313233343536373839\
4041424344454647484950515253545556575859\
6061626364656667686970717273747576777879\
8081828384858687888990919293949596979899";

macro_rules! decimal {
    ($name:ident, $t:ty) => {
        /// `n` in decimal, onto `out`, two digits at a time.
        #[inline]
        fn $name(mut n: $t, out: &mut String) {
            let mut buf = [0u8; 40];
            let mut at = buf.len();
            while n >= 100 {
                let pair = (n % 100) as usize * 2;
                n /= 100;
                at -= 2;
                buf[at..at + 2].copy_from_slice(&PAIRS[pair..pair + 2]);
            }
            if n >= 10 {
                let pair = n as usize * 2;
                at -= 2;
                buf[at..at + 2].copy_from_slice(&PAIRS[pair..pair + 2]);
            } else {
                at -= 1;
                buf[at] = b'0' + n as u8;
            }
            // ASCII digits: pushed as they are, with no UTF-8 check.
            out.extend(buf[at..].iter().map(|&d| char::from(d)));
        }
    };
}

decimal!(decimal64, u64);
decimal!(decimal128, u128);

/// `n` in decimal, onto `out`: eight digits at a time, each eight
/// pushed whole and the leading zeros cut off (no copy of a length known
/// only when running).
#[inline]
pub fn write_u64_bytes(n: u64, out: &mut Vec<u8>) {
    if n < 10 {
        out.push(b'0' + n as u8);
        return;
    }
    let digits = n.ilog10() as usize + 1;
    let len = out.len();
    if digits <= 8 {
        out.extend_from_slice(&(eight(n) >> (8 * (8 - digits))).to_le_bytes());
    } else if digits <= 16 {
        out.extend_from_slice(&(eight(n / 100_000_000) >> (8 * (16 - digits))).to_le_bytes());
        out.truncate(len + digits - 8);
        out.extend_from_slice(&eight(n % 100_000_000).to_le_bytes());
    } else {
        let rest = n / 100_000_000;
        out.extend_from_slice(&(eight(rest / 100_000_000) >> (8 * (24 - digits))).to_le_bytes());
        out.truncate(len + digits - 16);
        out.extend_from_slice(&eight(rest % 100_000_000).to_le_bytes());
        out.extend_from_slice(&eight(n % 100_000_000).to_le_bytes());
    }
    out.truncate(len + digits);
}

/// `n` (below 10^8) as eight ASCII digits, leading zeros and all, the
/// first in the lowest byte: halves, then quarters, then digits, each
/// split in every lane at once.
#[inline(always)]
pub fn eight(n: u64) -> u64 {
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

/// `n` in decimal, onto `out`.
///
/// ```
/// let mut out = String::new();
/// forgo_lib_num::write_u128(1234567, &mut out);
/// forgo_lib_num::write_i128(-42, &mut out);
/// assert_eq!(out, "1234567-42");
/// ```
#[inline]
pub fn write_u128(n: u128, out: &mut String) {
    match u64::try_from(n) {
        Ok(n) => decimal64(n, out),
        Err(_) => decimal128(n, out),
    }
}

/// `n` in decimal, onto `out`.
#[inline]
pub fn write_i128(n: i128, out: &mut String) {
    if n < 0 {
        out.push('-');
    }
    write_u128(n.unsigned_abs(), out);
}

/// `n` in decimal, onto `out`.
#[inline]
pub fn write_u64(n: u64, out: &mut String) {
    decimal64(n, out);
}

/// `n` in decimal, onto `out`.
#[inline]
pub fn write_i64(n: i64, out: &mut String) {
    if n < 0 {
        out.push('-');
    }
    decimal64(n.unsigned_abs(), out);
}

//! Each SWAR test against the byte loop it stands for: on every byte value
//! at every place in a word, and on random words made of the bytes near
//! the ones searched for, where borrows happen.

use forgo_lib_bits::swar;
use forgo_lib_rand::{Rng, Xoshiro256};

/// The flags a byte test should give: the high bit of each byte for which
/// `f` is true.
fn exact(x: u64, f: impl Fn(u8) -> bool) -> u64 {
    x.to_le_bytes()
        .iter()
        .enumerate()
        .filter(|&(_, &b)| f(b))
        .fold(0, |m, (i, _)| m | 0x80 << (8 * i))
}

/// The lowest flag of `m` is that of `want`, or both are none.
fn same_first(m: u64, want: u64) -> bool {
    (m == 0) == (want == 0) && (m == 0 || swar::first(m) == swar::first(want))
}

/// Words to try: each byte value at each place among `fill` bytes, then
/// random words of bytes near the interesting ones.
fn words(near: &[u8]) -> Vec<u64> {
    let mut out = Vec::new();
    for fill in [0x00, 0x20, 0x41, 0x7f, 0x80, 0xff] {
        for b in 0..=255u8 {
            for at in 0..8 {
                let mut w = [fill; 8];
                w[at] = b;
                out.push(u64::from_le_bytes(w));
            }
        }
    }
    let mut rng = Xoshiro256::seed(1);
    let mut pool: Vec<u8> = vec![0x00, 0x01, 0x7e, 0x7f, 0x80, 0x81, 0xbf, 0xc0, 0xfe, 0xff];
    for &c in near {
        pool.extend([c.wrapping_sub(1), c, c.wrapping_add(1), c ^ 0x80]);
    }
    for _ in 0..200_000 {
        let mut w = [0u8; 8];
        for b in &mut w {
            *b = if rng.chance(0.8) {
                *rng.choose(&pool).unwrap()
            } else {
                rng.byte()
            };
        }
        out.push(u64::from_le_bytes(w));
    }
    out
}

#[test]
fn eq_finds_the_first_equal_byte() {
    for c in [0u8, b'"', b'\\', b'\n', 0x7f, 0x80, 0xff] {
        for x in words(&[c]) {
            let want = exact(x, |b| b == c);
            assert!(same_first(swar::eq(x, c), want), "{x:#018x} {c:#x}");
            assert_eq!(swar::eq_exact(x, c), want, "{x:#018x} {c:#x}");
        }
    }
}

#[test]
fn zero_exact_flags_every_zero() {
    for x in words(&[0]) {
        assert_eq!(swar::zero_exact(x), exact(x, |b| b == 0), "{x:#018x}");
    }
}

#[test]
fn less_than_and_control_find_the_first() {
    for n in [1u8, 0x20, 0x41, 0x80] {
        for x in words(&[n]) {
            assert!(
                same_first(swar::less_than(x, n), exact(x, |b| b < n)),
                "{x:#018x} {n:#x}"
            );
        }
    }
    for x in words(&[0x20, 0x7f]) {
        let want = exact(x, |b| b < 0x20 || b == 0x7f);
        assert!(same_first(swar::control(x), want), "{x:#018x}");
    }
}

#[test]
fn non_ascii_and_continuation_are_exact() {
    for x in words(&[0x80, 0xc0]) {
        assert_eq!(swar::non_ascii(x), exact(x, |b| b >= 0x80));
        assert_eq!(swar::continuation(x), exact(x, |b| b & 0xc0 == 0x80));
    }
}

#[test]
fn first_last_below_and_word() {
    for i in 0..8 {
        let m = 0x80u64 << (8 * i);
        assert_eq!(swar::first(m), i);
        assert_eq!(swar::last(m), i);
        assert_eq!(swar::last(m | 0x80), i);
    }
    let x = u64::from_le_bytes(*b"abcdefgh");
    for k in 0..=9 {
        let mut want = *b"abcdefgh";
        want[k.min(8)..].fill(0);
        assert_eq!(swar::below(x, k), u64::from_le_bytes(want), "{k}");
    }
    assert_eq!(
        swar::word(b"abcdefghi", 1),
        Some(u64::from_le_bytes(*b"bcdefghi"))
    );
    assert_eq!(swar::word(b"abcdefgh", 1), None);
    assert_eq!(swar::word(b"abc", usize::MAX), None);
    assert_eq!(swar::SPACES, u64::from_le_bytes(*b"        "));
    assert_eq!(swar::splat(0xab), 0xabab_abab_abab_abab);
}

#[test]
fn find_and_rfind_match_the_byte_loops() {
    let mut rng = Xoshiro256::seed(2);
    for len in 0..100 {
        for _ in 0..50 {
            let text: Vec<u8> = (0..len)
                .map(|_| {
                    if rng.chance(0.05) {
                        b'x'
                    } else {
                        rng.byte() | 1
                    }
                })
                .collect();
            for c in [b'x', 0, 0xff] {
                assert_eq!(
                    swar::rfind(&text, c),
                    text.iter().rposition(|&b| b == c),
                    "{text:?}"
                );
                for from in [0, 1, 7, 8, 9, len / 2, len, len + 1] {
                    let want = text
                        .get(from..)
                        .and_then(|t| t.iter().position(|&b| b == c))
                        .map(|k| from + k);
                    assert_eq!(swar::find(&text, from, c), want, "{text:?} from {from}");
                }
            }
        }
    }
}

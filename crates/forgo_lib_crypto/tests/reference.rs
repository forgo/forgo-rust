//! The facade against reference implementations written here, literally,
//! from RFC 8439 (ChaCha20, Poly1305, the AEAD) and draft-irtf-cfrg-xchacha
//! (HChaCha20, XChaCha20-Poly1305): slow and plain, with Poly1305's
//! arithmetic done on whole numbers, so they share nothing with the
//! optimized code they check. Nothing here ships; the crate still writes
//! no cryptography of its own.
//!
//! Compared on random keys, nonces, associated data and messages of every
//! length up to 300 bytes (each block boundary of both ChaCha20 and
//! Poly1305), and on the edge cases where implementations go wrong:
//! Poly1305 keys with every clamped bit set, s at its maximum, and
//! messages of all-ones blocks that push the accumulator past 2¹³⁰ − 5.

use forgo_lib_crypto::{Key, Nonce, Stream, open, seal};

// --- RFC 8439 §2.1–2.4: ChaCha20 -----------------------------------------

fn quarter_round(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

fn words(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    bytes
        .chunks(4)
        .map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

/// The state before the rounds: constants, key, then `rest` (four words:
/// a counter and a 96-bit nonce, or HChaCha20's 128-bit input).
fn initial(key: &[u8; 32], rest: [u32; 4]) -> [u32; 16] {
    let mut s = [0u32; 16];
    s[..4].copy_from_slice(&[0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574]);
    for (i, w) in words(key).enumerate() {
        s[4 + i] = w;
    }
    s[12..].copy_from_slice(&rest);
    s
}

fn rounds(s: &mut [u32; 16]) {
    for _ in 0..10 {
        quarter_round(s, 0, 4, 8, 12);
        quarter_round(s, 1, 5, 9, 13);
        quarter_round(s, 2, 6, 10, 14);
        quarter_round(s, 3, 7, 11, 15);
        quarter_round(s, 0, 5, 10, 15);
        quarter_round(s, 1, 6, 11, 12);
        quarter_round(s, 2, 7, 8, 13);
        quarter_round(s, 3, 4, 9, 14);
    }
}

/// §2.3: one 64-byte block.
fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let n: Vec<u32> = words(nonce).collect();
    let start = initial(key, [counter, n[0], n[1], n[2]]);
    let mut s = start;
    rounds(&mut s);
    let mut out = [0u8; 64];
    for i in 0..16 {
        out[i * 4..i * 4 + 4].copy_from_slice(&s[i].wrapping_add(start[i]).to_le_bytes());
    }
    out
}

/// §2.4: the keystream from block `counter`, XORed into `data`.
fn chacha20(key: &[u8; 32], counter: u32, nonce: &[u8; 12], data: &[u8]) -> Vec<u8> {
    data.chunks(64)
        .enumerate()
        .flat_map(|(j, chunk)| {
            let block = chacha20_block(key, counter + j as u32, nonce);
            chunk
                .iter()
                .zip(block)
                .map(|(d, k)| d ^ k)
                .collect::<Vec<u8>>()
        })
        .collect()
}

/// draft-irtf-cfrg-xchacha §2.2: the rounds without the final addition,
/// and words 0–3 and 12–15.
fn hchacha20(key: &[u8; 32], input: &[u8; 16]) -> [u8; 32] {
    let n: Vec<u32> = words(input).collect();
    let mut s = initial(key, [n[0], n[1], n[2], n[3]]);
    rounds(&mut s);
    let mut out = [0u8; 32];
    for (i, &w) in s[..4].iter().chain(&s[12..]).enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

// --- RFC 8439 §2.5: Poly1305, on whole numbers ---------------------------

/// A whole number below 2³²⁰, as ten 32-bit limbs, least significant first.
type Num = [u32; 10];

fn num(bytes: &[u8]) -> Num {
    let mut n = [0u32; 10];
    for (i, &b) in bytes.iter().enumerate() {
        n[i / 4] |= u32::from(b) << (8 * (i % 4));
    }
    n
}

fn add(a: &Num, b: &Num) -> Num {
    let mut out = [0u32; 10];
    let mut carry = 0u64;
    for i in 0..10 {
        let t = u64::from(a[i]) + u64::from(b[i]) + carry;
        out[i] = t as u32;
        carry = t >> 32;
    }
    out
}

fn sub(a: &Num, b: &Num) -> Num {
    let mut out = [0u32; 10];
    let mut borrow = 0i64;
    for i in 0..10 {
        let t = i64::from(a[i]) - i64::from(b[i]) - borrow;
        out[i] = t.rem_euclid(1 << 32) as u32;
        borrow = i64::from(t < 0);
    }
    out
}

fn mul(a: &Num, b: &Num) -> Num {
    let mut wide = [0u64; 20];
    for i in 0..10 {
        let mut carry = 0u64;
        for j in 0..10 - i {
            let t = wide[i + j] + u64::from(a[i]) * u64::from(b[j]) + carry;
            wide[i + j] = t & 0xFFFF_FFFF;
            carry = t >> 32;
        }
    }
    let mut out = [0u32; 10];
    for i in 0..10 {
        out[i] = wide[i] as u32;
    }
    out
}

fn at_least(a: &Num, b: &Num) -> bool {
    for i in (0..10).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

/// 2¹³⁰ − 5.
fn p() -> Num {
    let mut n = [0u32; 10];
    n[..4].copy_from_slice(&[0xFFFF_FFFB, 0xFFFF_FFFF, 0xFFFF_FFFF, 0xFFFF_FFFF]);
    n[4] = 3;
    n
}

/// `a` mod 2¹³⁰ − 5, by repeated subtraction of shifted copies of p.
fn reduce(mut a: Num) -> Num {
    let p = p();
    for shift in (0..=180).rev() {
        let mut shifted = [0u32; 10];
        // p · 2^shift, if it fits.
        let (words, bits) = (shift / 32, shift % 32);
        let mut fits = true;
        for i in 0..10 {
            let lo = u64::from(p[i]) << bits;
            if i + words < 10 {
                shifted[i + words] |= lo as u32;
                if i + words + 1 < 10 {
                    shifted[i + words + 1] |= (lo >> 32) as u32;
                } else if lo >> 32 != 0 {
                    fits = false;
                }
            } else if p[i] != 0 {
                fits = false;
            }
        }
        if fits && at_least(&a, &shifted) {
            a = sub(&a, &shifted);
        }
    }
    debug_assert!(!at_least(&a, &p));
    a
}

fn poly1305(key: &[u8; 32], message: &[u8]) -> [u8; 16] {
    let mut r = key[..16].to_vec();
    // §2.5.1's clamping.
    for i in [3, 7, 11, 15] {
        r[i] &= 15;
    }
    for i in [4, 8, 12] {
        r[i] &= 252;
    }
    let (r, s) = (num(&r), num(&key[16..]));
    let mut acc = [0u32; 10];
    for block in message.chunks(16) {
        let mut b = block.to_vec();
        b.push(1);
        acc = reduce(mul(&add(&acc, &num(&b)), &r));
    }
    let tag = add(&acc, &s);
    let mut out = [0u8; 16];
    for i in 0..16 {
        out[i] = (tag[i / 4] >> (8 * (i % 4))) as u8;
    }
    out
}

// --- RFC 8439 §2.8 and the draft's §2.3: the AEADs -----------------------

fn pad16(v: &mut Vec<u8>) {
    while !v.len().is_multiple_of(16) {
        v.push(0);
    }
}

fn chacha20_poly1305_seal(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], message: &[u8]) -> Vec<u8> {
    let otk: [u8; 32] = chacha20_block(key, 0, nonce)[..32].try_into().unwrap();
    let ct = chacha20(key, 1, nonce, message);
    let mut mac = aad.to_vec();
    pad16(&mut mac);
    mac.extend_from_slice(&ct);
    pad16(&mut mac);
    mac.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    mac.extend_from_slice(&(ct.len() as u64).to_le_bytes());
    let mut out = ct;
    out.extend_from_slice(&poly1305(&otk, &mac));
    out
}

fn xchacha20_poly1305_seal(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    message: &[u8],
) -> Vec<u8> {
    let subkey = hchacha20(key, nonce[..16].try_into().unwrap());
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&nonce[16..]);
    chacha20_poly1305_seal(&subkey, &n, aad, message)
}

// --- The comparisons ------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        std::array::from_fn(|_| self.next() as u8)
    }

    fn vec(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

#[test]
fn the_reference_is_the_rfcs() {
    // RFC 8439 §2.5.2: Poly1305 of "Cryptographic Forum Research Group".
    let key: [u8; 32] = hex("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b");
    assert_eq!(
        poly1305(&key, b"Cryptographic Forum Research Group").to_vec(),
        hex::<16>("a8061dc1305136c6c22b8baf0c0127a9").to_vec()
    );
    // §2.3.2: the block function.
    let key: [u8; 32] = hex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f");
    let nonce: [u8; 12] = hex("000000090000004a00000000");
    assert_eq!(
        chacha20_block(&key, 1, &nonce)[..16].to_vec(),
        hex::<16>("10f1e7e4d13b5915500fdd1fa32071c4").to_vec()
    );
}

fn hex<const N: usize>(s: &str) -> [u8; N] {
    std::array::from_fn(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
}

#[test]
fn seal_and_open_match_the_reference_at_every_length() {
    let mut rng = Rng(0x0123_4567_89ab_cdef);
    for len in 0..=300 {
        let (k, n) = (rng.bytes::<32>(), rng.bytes::<24>());
        let aad_len = rng.next() as usize % 70;
        let aad = rng.vec(aad_len);
        let msg = rng.vec(len);
        let want = xchacha20_poly1305_seal(&k, &n, &aad, &msg);
        let (key, nonce) = (Key::from_bytes(k), Nonce(n));
        assert_eq!(
            seal(&key, &nonce, &aad, &msg),
            want,
            "{len} bytes, {} of aad",
            aad.len()
        );
        assert_eq!(open(&key, &nonce, &aad, &want).unwrap(), msg);
    }
}

#[test]
fn extreme_messages_match() {
    // All-ones and all-zero keys, data and associated data: the AEAD's
    // padding and lengths at every block boundary, and Poly1305 blocks at
    // their largest value.
    let mut rng = Rng(42);
    for len in [0, 1, 15, 16, 17, 31, 32, 33, 63, 64, 65, 255, 256, 257] {
        for fill in [0u8, 0xFF] {
            let msg = vec![fill; len];
            for k in [[0xFFu8; 32], [0u8; 32]] {
                let n = rng.bytes::<24>();
                let want = xchacha20_poly1305_seal(&k, &n, &msg, &msg);
                let key = Key::from_bytes(k);
                assert_eq!(
                    seal(&key, &Nonce(n), &msg, &msg),
                    want,
                    "{len} bytes of {fill:#x}"
                );
            }
        }
    }
}

/// The reference's Poly1305 on RFC 8439 §A.3's edge vectors, which are
/// built to hit its rare carries; the facade's Poly1305 is reached only
/// through the AEAD, where the one-time key can't be chosen.
#[test]
fn the_reference_poly1305_survives_its_edge_vectors() {
    let mut tag3 = [0u8; 16];
    tag3[0] = 3;
    // Vector 5: r = 2, s = 0, message 2¹²⁸ − 1.
    let mut k = [0u8; 32];
    k[0] = 2;
    assert_eq!(poly1305(&k, &[0xFF; 16]), tag3);
    // Vector 6: r = 2, s = 2¹²⁸ − 1, message 2.
    k[16..].fill(0xFF);
    let mut m = [0u8; 16];
    m[0] = 2;
    assert_eq!(poly1305(&k, &m), tag3);
    // Vector 7: r = 1, s = 0; the sum is 2¹³⁰ + 2¹²⁸, which reduces to 5.
    let mut k = [0u8; 32];
    k[0] = 1;
    let m: [u8; 48] = hex(concat!(
        "ffffffffffffffffffffffffffffffff",
        "f0ffffffffffffffffffffffffffffff",
        "11000000000000000000000000000000",
    ));
    let mut tag5 = [0u8; 16];
    tag5[0] = 5;
    assert_eq!(poly1305(&k, &m), tag5);
}

#[test]
fn subkeys_match_hchacha20() {
    let mut rng = Rng(7);
    for _ in 0..200 {
        let (k, d) = (rng.bytes::<32>(), rng.bytes::<16>());
        assert_eq!(Key::from_bytes(k).subkey(&d).as_bytes(), &hchacha20(&k, &d));
    }
}

#[test]
fn streams_match_chacha20s_keystream() {
    let mut rng = Rng(9);
    for _ in 0..20 {
        let k = rng.bytes::<32>();
        let want = chacha20(&k, 0, &[0; 12], &[0u8; 1000]);
        let mut s = Stream::new(&Key::from_bytes(k));
        let mut got = vec![0u8; 1000];
        // In pieces that cross every block boundary at a different place.
        let mut at = 0;
        while at < 1000 {
            let n = (rng.next() as usize % 130).min(1000 - at);
            s.fill(&mut got[at..at + n]);
            at += n;
        }
        assert_eq!(got, want);
    }
}

#[test]
fn anything_changed_fails_to_open() {
    let mut rng = Rng(11);
    let (k, n) = (rng.bytes::<32>(), rng.bytes::<24>());
    let sealed = xchacha20_poly1305_seal(&k, &n, b"aad", b"some message");
    let key = Key::from_bytes(k);
    for i in 0..sealed.len() {
        let mut bad = sealed.clone();
        bad[i] ^= 0x80;
        assert!(open(&key, &Nonce(n), b"aad", &bad).is_err(), "byte {i}");
    }
}

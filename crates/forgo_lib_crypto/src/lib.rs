//! Encryption for forgo's tools, from audited implementations: this crate
//! writes no cryptography of its own. It wraps three crates bowline already
//! vets: RustCrypto's `chacha20poly1305` (and its `chacha20`), `getrandom`
//! and `zeroize`.
//!
//! ```
//! use forgo_lib_crypto::{Key, Nonce, open, seal};
//!
//! let key = Key::generate()?;
//! let nonce = Nonce::generate()?;
//! let sealed = seal(&key, &nonce, b"header", b"attack at dawn");
//! assert_eq!(open(&key, &nonce, b"header", &sealed)?, b"attack at dawn");
//!
//! // Anything changed, or the wrong key, and nothing opens.
//! let other = Key::generate()?;
//! assert!(open(&other, &nonce, b"header", &sealed).is_err());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! - [`seal`] and [`open`]: XChaCha20-Poly1305 (draft-irtf-cfrg-xchacha),
//!   whose 192-bit nonces are safe to choose at random.
//! - [`Key::subkey`]: independent keys for separate purposes, from one key,
//!   by HChaCha20.
//! - [`Stream`]: a keyed, reproducible stream of random numbers (ChaCha20,
//!   RFC 8439), for choices both sides must make alike.
//! - [`fill_random`]: the operating system's secure random numbers.
//!
//! Keys clear their memory when dropped. `no_std` (with `alloc`); no
//! `unsafe` here.

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

use alloc::vec::Vec;
use core::fmt;

use chacha20::cipher::{KeyIvInit, StreamCipher};
use chacha20poly1305::aead::inout::InOutBuf;
use chacha20poly1305::{AeadInOut, KeyInit, XChaCha20Poly1305};
use zeroize::Zeroize;

/// A key's length in bytes.
pub const KEY_LEN: usize = 32;
/// A nonce's length in bytes.
pub const NONCE_LEN: usize = 24;
/// A tag's length in bytes: what [`seal`] adds.
pub const TAG_LEN: usize = 16;

/// The operating system's random number generator failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RandomError(getrandom::Error);

impl fmt::Display for RandomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the system's random number generator failed: {}", self.0)
    }
}

impl core::error::Error for RandomError {}

/// A sealed message didn't open: the key, nonce or associated data is
/// wrong, or the message was changed or cut short. Which, it doesn't say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenError;

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the message does not open with this key")
    }
}

impl core::error::Error for OpenError {}

/// A key in hex isn't 64 hex digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyError;

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a key is 64 hex digits (32 bytes)")
    }
}

impl core::error::Error for KeyError {}

/// Fills `out` with secure random bytes from the operating system.
///
/// # Errors
///
/// [`RandomError`] if the system's generator fails, which on the systems
/// this is built for doesn't happen in practice.
pub fn fill_random(out: &mut [u8]) -> Result<(), RandomError> {
    getrandom::fill(out).map_err(RandomError)
}

/// A 256-bit secret key. Its bytes are cleared when it is dropped, and
/// `Debug` doesn't show them.
#[derive(Clone)]
pub struct Key([u8; KEY_LEN]);

impl Key {
    /// A key of these bytes.
    pub const fn from_bytes(bytes: [u8; KEY_LEN]) -> Key {
        Key(bytes)
    }

    /// A new random key.
    ///
    /// # Errors
    ///
    /// [`RandomError`] if the system's generator fails.
    pub fn generate() -> Result<Key, RandomError> {
        let mut key = Key([0; KEY_LEN]);
        fill_random(&mut key.0)?;
        Ok(key)
    }

    /// A key written as 64 hex digits, either case; whitespace around them
    /// is ignored.
    ///
    /// # Errors
    ///
    /// [`KeyError`] if it isn't 64 hex digits.
    pub fn from_hex(hex: &str) -> Result<Key, KeyError> {
        let hex = hex.trim().as_bytes();
        if hex.len() != KEY_LEN * 2 {
            return Err(KeyError);
        }
        let digit = |c: u8| match c {
            b'0'..=b'9' => Ok(c - b'0'),
            b'a'..=b'f' => Ok(c - b'a' + 10),
            b'A'..=b'F' => Ok(c - b'A' + 10),
            _ => Err(KeyError),
        };
        let mut key = Key([0; KEY_LEN]);
        for (byte, pair) in key.0.iter_mut().zip(hex.as_chunks::<2>().0) {
            *byte = digit(pair[0])? << 4 | digit(pair[1])?;
        }
        Ok(key)
    }

    /// The key as 64 lowercase hex digits.
    pub fn to_hex(&self) -> alloc::string::String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut hex = alloc::string::String::with_capacity(KEY_LEN * 2);
        for &b in &self.0 {
            hex.push(DIGITS[usize::from(b >> 4)] as char);
            hex.push(DIGITS[usize::from(b & 15)] as char);
        }
        hex
    }

    /// The key's bytes.
    pub const fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// A key for one purpose, named by `domain`, independent of the key for
    /// any other: HChaCha20 of this key and `domain`, as XChaCha20 derives
    /// its keys. Without this key, a subkey says nothing about it or about
    /// any other subkey.
    pub fn subkey(&self, domain: &[u8; 16]) -> Key {
        let key = chacha20::Key::from(self.0);
        let mut out = chacha20::hchacha::<chacha20::R20>(&key, &(*domain).into());
        let subkey = Key(out.into());
        out.zeroize();
        subkey
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(..)")
    }
}

/// A 192-bit nonce: never use one twice with the same key. Random nonces
/// are safe at this size (the chance of a repeat after 2³² messages is
/// about 2⁻¹²⁹).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Nonce(pub [u8; NONCE_LEN]);

impl Nonce {
    /// A new random nonce.
    ///
    /// # Errors
    ///
    /// [`RandomError`] if the system's generator fails.
    pub fn generate() -> Result<Nonce, RandomError> {
        let mut nonce = [0; NONCE_LEN];
        fill_random(&mut nonce)?;
        Ok(Nonce(nonce))
    }

    /// The nonce in `bytes`, if they are [`NONCE_LEN`] long.
    pub fn from_slice(bytes: &[u8]) -> Option<Nonce> {
        bytes.try_into().ok().map(Nonce)
    }
}

fn cipher(key: &Key) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(&chacha20poly1305::Key::from(key.0))
}

/// Encrypts `buf` in place under `key` and `nonce`, and returns the tag,
/// which authenticates it and `aad` (associated data: authenticated, not
/// encrypted).
///
/// # Panics
///
/// If `buf` is longer than XChaCha20 can encrypt under one nonce (256 GiB).
pub fn seal_in_place(key: &Key, nonce: &Nonce, aad: &[u8], buf: &mut [u8]) -> [u8; TAG_LEN] {
    cipher(key)
        .encrypt_inout_detached(&nonce.0.into(), aad, InOutBuf::from(buf))
        .expect("at most 256 GiB under one nonce")
        .into()
}

/// Checks `tag` against `buf` and `aad`, then decrypts `buf` in place.
///
/// # Errors
///
/// [`OpenError`] if they don't authenticate. `buf` is then left as it
/// was: nothing is decrypted before the tag is checked.
pub fn open_in_place(
    key: &Key,
    nonce: &Nonce,
    aad: &[u8],
    buf: &mut [u8],
    tag: &[u8; TAG_LEN],
) -> Result<(), OpenError> {
    cipher(key)
        .decrypt_inout_detached(&nonce.0.into(), aad, InOutBuf::from(buf), &(*tag).into())
        .map_err(|_| OpenError)
}

/// `message` encrypted under `key` and `nonce`, with the tag that
/// authenticates it and `aad` after it: [`TAG_LEN`] bytes longer.
///
/// # Panics
///
/// If `message` is longer than XChaCha20 can encrypt under one nonce
/// (256 GiB).
pub fn seal(key: &Key, nonce: &Nonce, aad: &[u8], message: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(message.len() + TAG_LEN);
    out.extend_from_slice(message);
    let tag = seal_in_place(key, nonce, aad, &mut out);
    out.extend_from_slice(&tag);
    out
}

/// The message [`seal`] sealed into `sealed`.
///
/// # Errors
///
/// [`OpenError`] if it doesn't authenticate with `key`, `nonce` and `aad`,
/// or is shorter than a tag.
pub fn open(key: &Key, nonce: &Nonce, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, OpenError> {
    let split = sealed.len().checked_sub(TAG_LEN).ok_or(OpenError)?;
    let (body, tag) = sealed.split_at(split);
    let mut out = body.to_vec();
    open_in_place(key, nonce, aad, &mut out, tag.try_into().unwrap())?;
    Ok(out)
}

/// A reproducible stream of random numbers from a key: ChaCha20's keystream
/// (RFC 8439, nonce zero, from block 0). Anyone with the key draws the same
/// numbers; without it they can't be told from random. Give each purpose
/// its own key ([`Key::subkey`]).
///
/// At most 256 GiB can be drawn; past that, it panics.
pub struct Stream {
    cipher: chacha20::ChaCha20,
    block: [u8; 64],
    used: usize,
}

impl Stream {
    /// The stream of `key`.
    pub fn new(key: &Key) -> Stream {
        Stream {
            cipher: chacha20::ChaCha20::new(&chacha20::Key::from(key.0), &[0; 12].into()),
            block: [0; 64],
            used: 64,
        }
    }

    /// Fills `out` with the stream's next bytes.
    pub fn fill(&mut self, out: &mut [u8]) {
        let mut out = out;
        while !out.is_empty() {
            if self.used == 64 {
                self.block = [0; 64];
                self.cipher.apply_keystream(&mut self.block);
                self.used = 0;
            }
            let n = out.len().min(64 - self.used);
            out[..n].copy_from_slice(&self.block[self.used..self.used + n]);
            self.used += n;
            out = &mut out[n..];
        }
    }

    /// The next 32 bits, little-endian.
    pub fn u32(&mut self) -> u32 {
        let mut b = [0; 4];
        self.fill(&mut b);
        u32::from_le_bytes(b)
    }

    /// The next 64 bits, little-endian.
    pub fn u64(&mut self) -> u64 {
        let mut b = [0; 8];
        self.fill(&mut b);
        u64::from_le_bytes(b)
    }

    /// A number in `0..n`, every one equally likely (Lemire's method, with
    /// rejection).
    ///
    /// # Panics
    ///
    /// If `n` is 0.
    pub fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0, "below(0)");
        let threshold = n.wrapping_neg() % n;
        loop {
            let m = u128::from(self.u64()) * u128::from(n);
            if (m as u64) >= threshold {
                return (m >> 64) as u64;
            }
        }
    }

    /// The next bit, as a coin flip.
    pub fn bit(&mut self) -> bool {
        let mut b = [0; 1];
        self.fill(&mut b);
        b[0] & 1 == 1
    }
}

/// A `Stream` is a source of random numbers for anything that takes
/// `forgo_lib_rand::Rng`: `next_u64` is [`Stream::u64`].
impl forgo_lib_rand::Rng for Stream {
    fn next_u64(&mut self) -> u64 {
        self.u64()
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.block.zeroize();
    }
}

impl fmt::Debug for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Stream(..)")
    }
}

//! Steganography in image samples, made hard to detect: a message hidden
//! in the least significant bits of an image's pixels, scattered by a key,
//! changing as few samples as it can, and each by ±1.
//!
//! ```
//! use forgo_lib_image::{Format, Image};
//! use forgo_lib_stego::{Capacity, Source, embed, extract};
//!
//! // Any keyed random stream: forgo_lib_crypto's `Stream` in real use.
//! struct Toy(u64);
//! impl Source for Toy {
//!     fn next_u64(&mut self) -> u64 {
//!         self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
//!         self.0 ^ (self.0 >> 29)
//!     }
//! }
//!
//! let mut image = Image::new(64, 64, Format::RGB8)?;
//! let message = b"meet at noon";
//! let k = Capacity::of(&image).code_for(message.len()).unwrap();
//! embed(&mut image, &mut Toy(7), &mut Toy(99), k, message)?;
//! assert_eq!(extract(&image, &mut Toy(7), k, message.len())?, message);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! - **±1 embedding** (LSB matching): a sample whose bit must change moves
//!   up or down by one at random, never by overwriting its LSB, which
//!   leaves the pairs-of-values pattern that chi-square, RS and sample
//!   pair analysis detect.
//! - **Matrix embedding**: Hamming codes carry `k` bits in `2^k − 1`
//!   samples with at most one change. [`Capacity::code_for`] picks the
//!   largest `k` the message fits, which changes the fewest samples.
//! - **Scattering**: samples are taken in an order a key chooses, over the
//!   whole image.
//! - **Alpha is left alone**: alpha samples, and every sample of a fully
//!   transparent pixel, never change.
//!
//! The crate doesn't depend on cryptography: the caller supplies the keyed
//! order and the random choice of direction as [`Source`]s. Encrypt the
//! message first, so the bits embedded are indistinguishable from random.
//! No dependencies outside this repository, no `unsafe`, `no_std` (with
//! `alloc`).

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod order;

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use forgo_lib_image::{Channels, Image};
use order::Order;

/// The largest Hamming code used: 2²⁴ − 1 samples a block.
pub const MAX_K: u8 = 24;

/// A stream of random numbers. For the order, it must be keyed and the
/// same for embedding and extracting; for the direction of changes, any
/// random source will do.
pub trait Source {
    /// The next 64 random bits.
    fn next_u64(&mut self) -> u64;

    /// A random bit.
    fn bit(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }
}

/// Why a message can't be embedded or extracted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The message needs more samples than the image has at this `k`.
    TooLarge {
        /// Bits the message needs.
        needed: u64,
        /// Bits the image holds at this `k`.
        available: u64,
    },
    /// `k` isn't 1 to [`MAX_K`].
    InvalidCode,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TooLarge { needed, available } => write!(
                f,
                "the message needs {needed} bits; the image holds {available} at this code"
            ),
            Error::InvalidCode => write!(f, "the code size must be 1 to {MAX_K}"),
        }
    }
}

impl core::error::Error for Error {}

/// What an image can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity {
    /// Pixels in the image.
    pub pixels: u64,
    /// Samples a message may change: every sample of every pixel that
    /// isn't fully transparent, alpha excepted.
    pub samples: u64,
}

impl Capacity {
    /// What `image` can hold.
    pub fn of(image: &Image) -> Capacity {
        let pixels = u64::from(image.width()) * u64::from(image.height());
        let Some(alpha) = alpha_channel(image) else {
            return Capacity {
                pixels,
                samples: pixels * image.channels().count() as u64,
            };
        };
        let channels = image.channels().count();
        let s = image.samples();
        let visible = (0..pixels as usize)
            .filter(|&p| s.get(p * channels + alpha) != 0)
            .count() as u64;
        Capacity {
            pixels,
            samples: visible * (channels as u64 - 1),
        }
    }

    /// Bits the image holds with Hamming code `k`: `k` bits in each block
    /// of `2^k − 1` samples.
    pub fn bits(&self, k: u8) -> u64 {
        if !(1..=MAX_K).contains(&k) {
            return 0;
        }
        self.samples / ((1u64 << k) - 1) * u64::from(k)
    }

    /// The largest `k` that holds a message of `bytes`: the one that
    /// changes the fewest samples. `None` if even `k = 1` can't (one bit
    /// in every sample).
    pub fn code_for(&self, bytes: usize) -> Option<u8> {
        let needed = bytes as u64 * 8;
        (1..=MAX_K).rev().find(|&k| self.bits(k) >= needed)
    }

    /// The expected number of samples changed for a message of `bytes` at
    /// code `k`: each block of random bits needs a change with probability
    /// `1 − 2^−k`.
    pub fn expected_changes(&self, bytes: usize, k: u8) -> f64 {
        let blocks = (bytes as u64 * 8).div_ceil(u64::from(k));
        blocks as f64 * (1.0 - 1.0 / f64::from(1u32 << k.min(31)))
    }
}

/// What embedding did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Embedded {
    /// Samples the blocks covered.
    pub covered: u64,
    /// Samples changed (each by one).
    pub changed: u64,
}

fn alpha_channel(image: &Image) -> Option<usize> {
    match image.channels() {
        Channels::GrayAlpha => Some(1),
        Channels::Rgba => Some(3),
        _ => None,
    }
}

/// The image's changeable samples, in the order a key chooses: the
/// position in `samples` of each.
struct Walk<'a> {
    image: &'a Image,
    order: Order,
    /// Color samples a pixel has: those that may change.
    colors: u64,
    channels: u64,
    alpha: Option<usize>,
    next: u64,
}

impl<'a> Walk<'a> {
    fn new(image: &'a Image, source: &mut impl Source) -> Walk<'a> {
        let pixels = u64::from(image.width()) * u64::from(image.height());
        let channels = image.channels().count() as u64;
        let alpha = alpha_channel(image);
        let colors = channels - u64::from(alpha.is_some());
        Walk {
            image,
            order: Order::new(pixels * colors, source),
            colors,
            channels,
            alpha,
            next: 0,
        }
    }
}

impl Iterator for Walk<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        let len = self.order.len();
        while self.next < len {
            let i = self.order.at(self.next);
            self.next += 1;
            let (pixel, c) = (i / self.colors, i % self.colors);
            let base = (pixel * self.channels) as usize;
            if let Some(a) = self.alpha
                && self.image.samples().get(base + a) == 0
            {
                continue;
            }
            return Some(base + c as usize);
        }
        None
    }
}

/// The message's bits, most significant first.
fn bit_of(message: &[u8], i: u64) -> u32 {
    u32::from(message[(i / 8) as usize] >> (7 - i % 8) & 1)
}

/// Hides `message` in `image`'s samples with Hamming code `k`.
///
/// The samples are visited in the order `order` chooses (it must be keyed:
/// [`extract`] needs the same draws), in blocks of `2^k − 1`; each block
/// carries `k` bits and changes at most one sample, by +1 or −1 as
/// `changes` chooses (or as the sample's range allows).
///
/// # Errors
///
/// [`Error::InvalidCode`] if `k` isn't 1 to [`MAX_K`];
/// [`Error::TooLarge`] if the message doesn't fit at this `k`.
pub fn embed(
    image: &mut Image,
    order: &mut impl Source,
    changes: &mut impl Source,
    k: u8,
    message: &[u8],
) -> Result<Embedded, Error> {
    let (n, needed) = check(image, k, message.len())?;
    let max = image.depth().max();
    let blocks = needed.div_ceil(u64::from(k));
    let mut walk = Walk::new(image, order);
    let mut positions = vec![0usize; n];
    // The changes to make, gathered first: the walk reads the image.
    let mut edits: Vec<(usize, u16)> = Vec::new();
    for b in 0..blocks {
        let mut syndrome = 0u32;
        for (j, p) in positions.iter_mut().enumerate() {
            *p = walk.next().expect("capacity was checked");
            if image.samples().get(*p) & 1 == 1 {
                syndrome ^= j as u32 + 1;
            }
        }
        let mut want = 0u32;
        for i in 0..u64::from(k) {
            let bit = b * u64::from(k) + i;
            // Past the message's end, the last block is padded with zeros.
            let v = if bit < needed {
                bit_of(message, bit)
            } else {
                0
            };
            want = want << 1 | v;
        }
        let flip = syndrome ^ want;
        if flip != 0 {
            let p = positions[flip as usize - 1];
            let v = image.samples().get(p);
            let up = match v {
                0 => true,
                v if v == max => false,
                _ => changes.bit(),
            };
            edits.push((p, if up { v + 1 } else { v - 1 }));
        }
    }
    let samples = image.samples_mut();
    for &(p, v) in &edits {
        samples.set(p, v);
    }
    Ok(Embedded {
        covered: blocks * n as u64,
        changed: edits.len() as u64,
    })
}

/// Reads `len` bytes hidden by [`embed`] with code `k`, given `order` keyed
/// as it was. Reading fewer bytes than were embedded gives their start, so
/// a header can be read before the length it holds is known.
///
/// # Errors
///
/// As [`embed`], for a `len` the image can't hold at this `k`.
pub fn extract(
    image: &Image,
    order: &mut impl Source,
    k: u8,
    len: usize,
) -> Result<Vec<u8>, Error> {
    let (n, needed) = check(image, k, len)?;
    let mut walk = Walk::new(image, order);
    let mut out = vec![0u8; len];
    let mut bit = 0u64;
    while bit < needed {
        let mut syndrome = 0u32;
        for j in 0..n {
            let p = walk.next().expect("capacity was checked");
            if image.samples().get(p) & 1 == 1 {
                syndrome ^= j as u32 + 1;
            }
        }
        for i in (0..u32::from(k)).rev() {
            if bit < needed {
                let v = (syndrome >> i & 1) as u8;
                out[(bit / 8) as usize] |= v << (7 - bit % 8);
            }
            bit += 1;
        }
    }
    Ok(out)
}

/// The block size, and the bits a message of `len` bytes needs, if it fits.
fn check(image: &Image, k: u8, len: usize) -> Result<(usize, u64), Error> {
    if !(1..=MAX_K).contains(&k) {
        return Err(Error::InvalidCode);
    }
    let needed = len as u64 * 8;
    let available = Capacity::of(image).bits(k);
    if needed > available {
        return Err(Error::TooLarge { needed, available });
    }
    Ok(((1usize << k) - 1, needed))
}

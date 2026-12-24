//! Fast, reproducible pseudo-random numbers: the same seed gives the same
//! numbers on every machine, forever. For tests, simulations, sampling and
//! shuffling, not for secrets (use `forgo_lib_crypto` for those).
//!
//! ```
//! use forgo_lib_rand::{Rng, Xoshiro256};
//!
//! let mut rng = Xoshiro256::seed(42);
//! let die = rng.below(6) + 1;
//! assert!((1..=6).contains(&die));
//!
//! let mut cards: Vec<u32> = (0..52).collect();
//! rng.shuffle(&mut cards);
//! assert_eq!(cards.len(), 52);
//! ```
//!
//! - [`Rng`]: what every generator can do, from one required method,
//!   `next_u64`: unbiased ranges ([`Rng::below`]), floats, bytes, shuffles.
//!   Implement it for any source of 64 random bits.
//! - The generators: [`Xoshiro256`] (xoshiro256**, the default choice),
//!   [`SplitMix64`], and the classic small ones [`XorShift64`],
//!   [`XorShift64Star`] and [`Mmix`], kept exact so that anything seeded
//!   with them reproduces.
//! - [`Permutation`]: a keyed permutation of `0..n` computed one index at
//!   a time in O(1) memory, for visiting a huge range in random order.
//!
//! No dependencies, no `unsafe`, `no_std` (the `std` feature, on by
//! default, adds [`Rng::normal`]).

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "std")]
extern crate std;

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod generators;
mod permutation;

pub use generators::{Mmix, SplitMix64, XorShift64, XorShift64Star, Xoshiro256};
pub use permutation::Permutation;

/// A source of random 64-bit numbers, and everything made from them.
///
/// Only [`next_u64`](Rng::next_u64) is required; the rest are built on it
/// and use as few of its numbers as they can. Ranges are unbiased:
/// [`below`](Rng::below) is Lemire's method, which rejects the few draws
/// that would favour some values.
pub trait Rng {
    /// The next 64 random bits.
    fn next_u64(&mut self) -> u64;

    /// The next 32 random bits: the high half of the next 64.
    #[inline]
    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// A number in `0..n`, each equally likely.
    ///
    /// # Panics
    ///
    /// If `n` is 0.
    #[inline]
    fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0, "below(0): the range is empty");
        let mut m = u128::from(self.next_u64()) * u128::from(n);
        if (m as u64) < n {
            // Values of the low half under this would make some results
            // one draw likelier than the rest.
            let threshold = n.wrapping_neg() % n;
            while (m as u64) < threshold {
                m = u128::from(self.next_u64()) * u128::from(n);
            }
        }
        (m >> 64) as u64
    }

    /// An index in `0..n`, each equally likely.
    ///
    /// # Panics
    ///
    /// If `n` is 0.
    #[inline]
    fn index(&mut self, n: usize) -> usize {
        self.below(n as u64) as usize
    }

    /// A number in `range`, each equally likely.
    ///
    /// # Panics
    ///
    /// If the range is empty.
    #[inline]
    fn range(&mut self, range: core::ops::Range<u64>) -> u64 {
        assert!(range.start < range.end, "range: the range is empty");
        range.start + self.below(range.end - range.start)
    }

    /// True or false, each equally likely.
    #[inline]
    fn bit(&mut self) -> bool {
        self.next_u64() >> 63 == 1
    }

    /// True with probability `p` (0 never, 1 always).
    #[inline]
    fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    /// A random byte: the top 8 bits of the next 64.
    #[inline]
    fn byte(&mut self) -> u8 {
        (self.next_u64() >> 56) as u8
    }

    /// A float in `[0, 1)`, from 53 random bits: every value it can take
    /// is a multiple of 2⁻⁵³, each equally likely.
    #[inline]
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// A float from the standard normal distribution (mean 0, standard
    /// deviation 1), by the Box–Muller transform. Uses two draws.
    #[cfg(feature = "std")]
    #[cfg_attr(docsrs, doc(cfg(feature = "std")))]
    #[inline]
    fn normal(&mut self) -> f64 {
        // 1 − unit is in (0, 1], so the logarithm is finite.
        let u = 1.0 - self.unit();
        let v = self.unit();
        (-2.0 * u.ln()).sqrt() * (core::f64::consts::TAU * v).cos()
    }

    /// Fills `out` with random bytes, 8 to a draw (little-endian).
    fn fill(&mut self, out: &mut [u8]) {
        let (chunks, rest) = out.as_chunks_mut::<8>();
        for chunk in chunks {
            *chunk = self.next_u64().to_le_bytes();
        }
        if !rest.is_empty() {
            let bytes = self.next_u64().to_le_bytes();
            let n = rest.len();
            rest.copy_from_slice(&bytes[..n]);
        }
    }

    /// Puts `items` in a random order, each order equally likely
    /// (Fisher–Yates).
    fn shuffle<T>(&mut self, items: &mut [T])
    where
        Self: Sized,
    {
        for i in (1..items.len()).rev() {
            items.swap(i, self.index(i + 1));
        }
    }

    /// One of `items`, each equally likely; `None` if there are none.
    fn choose<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T>
    where
        Self: Sized,
    {
        if items.is_empty() {
            None
        } else {
            Some(&items[self.index(items.len())])
        }
    }
}

impl<R: Rng + ?Sized> Rng for &mut R {
    #[inline]
    fn next_u64(&mut self) -> u64 {
        (**self).next_u64()
    }
}

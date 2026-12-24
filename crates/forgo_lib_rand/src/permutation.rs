//! A keyed permutation of `0..n`, computed one index at a time: a balanced
//! Feistel network on the smallest even number of bits that holds `n`,
//! with cycle walking for the values past it.

use crate::{Rng, SplitMix64};

const ROUNDS: usize = 8;

/// A random order of `0..len`, computed one index at a time in O(1)
/// memory: `at(0)`, `at(1)`, … visit every number below `len` exactly
/// once. For scattering over a range too large to shuffle, or one that
/// shouldn't be held in memory.
///
/// ```
/// use forgo_lib_rand::{Permutation, Xoshiro256};
///
/// let order = Permutation::new(10, &mut Xoshiro256::seed(7));
/// let mut seen: Vec<u64> = order.iter().collect();
/// seen.sort();
/// assert_eq!(seen, (0..10).collect::<Vec<_>>());
/// ```
///
/// It takes its 8 round keys from `rng`, so a keyed `rng` gives a keyed
/// order. Each index costs 8 rounds of a 64-bit mix, and under 4 of those
/// passes on average (the network's domain is under 4× `len`). The order
/// is pseudorandom, not a secret: with a keyed cryptographic `rng` it
/// can't be predicted without the key, but it hasn't been analysed as a
/// cipher.
#[derive(Clone, Debug)]
pub struct Permutation {
    len: u64,
    half: u32,
    mask: u64,
    keys: [u64; ROUNDS],
}

impl Permutation {
    /// The permutation of `0..len` that `rng`'s next 8 numbers choose.
    pub fn new(len: u64, rng: &mut impl Rng) -> Permutation {
        let bits = (64 - len.saturating_sub(1).leading_zeros()).max(2);
        let half = bits.div_ceil(2);
        let mut keys = [0; ROUNDS];
        for k in &mut keys {
            *k = rng.next_u64();
        }
        Permutation {
            len,
            half,
            mask: (1 << half) - 1,
            keys,
        }
    }

    /// How many numbers it orders.
    pub fn len(&self) -> u64 {
        self.len
    }

    /// Whether it orders none.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The `i`th number of the order.
    ///
    /// # Panics
    ///
    /// In debug builds, if `i` isn't below `len`.
    #[inline]
    pub fn at(&self, i: u64) -> u64 {
        debug_assert!(
            i < self.len,
            "index {i} past the permutation's {}",
            self.len
        );
        let mut x = i;
        loop {
            x = self.permute(x);
            if x < self.len {
                return x;
            }
        }
    }

    /// The order, from `at(0)` to `at(len - 1)`.
    pub fn iter(&self) -> impl Iterator<Item = u64> + '_ {
        (0..self.len).map(|i| self.at(i))
    }

    #[inline]
    fn permute(&self, x: u64) -> u64 {
        let (mut l, mut r) = (x >> self.half, x & self.mask);
        for &k in &self.keys {
            let f = SplitMix64::mix((r ^ k).wrapping_add(0x9e37_79b9_7f4a_7c15)) & self.mask;
            (l, r) = (r, l ^ f);
        }
        (l << self.half) | r
    }
}

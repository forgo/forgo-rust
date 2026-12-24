//! A keyed permutation of `0..n`, computed one index at a time: a balanced
//! Feistel network on the smallest even number of bits that holds `n`,
//! with cycle walking for the values past it. O(1) memory, so images of
//! any size can be scattered over.

use crate::Source;

const ROUNDS: usize = 8;

/// A permutation of `0..len`.
#[derive(Clone, Debug)]
pub(crate) struct Order {
    len: u64,
    half: u32,
    mask: u64,
    keys: [u64; ROUNDS],
}

impl Order {
    /// The permutation of `0..len` that `source`'s next draws choose.
    pub(crate) fn new(len: u64, source: &mut impl Source) -> Order {
        let bits = (64 - len.saturating_sub(1).leading_zeros()).max(2);
        let half = bits.div_ceil(2);
        let mut keys = [0; ROUNDS];
        for k in &mut keys {
            *k = source.next_u64();
        }
        Order {
            len,
            half,
            mask: (1 << half) - 1,
            keys,
        }
    }

    /// How many indices there are.
    pub(crate) fn len(&self) -> u64 {
        self.len
    }

    /// The `i`th index (`i < len`).
    pub(crate) fn at(&self, i: u64) -> u64 {
        debug_assert!(i < self.len);
        // The domain is at most 4× `len`, so this takes under 4 tries on
        // average.
        let mut x = i;
        loop {
            x = self.permute(x);
            if x < self.len {
                return x;
            }
        }
    }

    fn permute(&self, x: u64) -> u64 {
        let (mut l, mut r) = (x >> self.half, x & self.mask);
        for &k in &self.keys {
            let f = mix(r ^ k) & self.mask;
            (l, r) = (r, l ^ f);
        }
        (l << self.half) | r
    }
}

/// A 64-bit mixing function (SplitMix64's finalizer): every input bit
/// affects every output bit.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    struct Counter(u64);

    impl Source for Counter {
        fn next_u64(&mut self) -> u64 {
            self.0 = mix(self.0);
            self.0
        }
    }

    #[test]
    fn is_a_permutation() {
        for len in [1u64, 2, 3, 4, 5, 17, 100, 1000, 4096, 5000] {
            let order = Order::new(len, &mut Counter(len));
            let mut seen = vec![false; len as usize];
            for i in 0..len {
                let j = order.at(i) as usize;
                assert!(!seen[j], "{len}: {j} twice");
                seen[j] = true;
            }
        }
    }

    #[test]
    fn different_keys_differ() {
        let a = Order::new(1000, &mut Counter(1));
        let b = Order::new(1000, &mut Counter(2));
        let same = (0..1000).filter(|&i| a.at(i) == b.at(i)).count();
        assert!(same < 10, "{same}");
    }
}

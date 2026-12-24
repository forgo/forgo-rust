//! The generators. Each is a few lines, and each is exactly its
//! published definition, so a seed means the same numbers here as in any
//! other implementation of it.

use crate::Rng;

/// xoshiro256** (Blackman and Vigna, 2018): 256 bits of state, a period of
/// 2²⁵⁶ − 1, fast, and passing every statistical test suite. The one to
/// use unless something needs another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Xoshiro256 {
    s: [u64; 4],
}

impl Xoshiro256 {
    /// The generator for `seed`: its state is four outputs of
    /// [`SplitMix64`] from it, as the authors recommend.
    pub const fn seed(seed: u64) -> Xoshiro256 {
        let mut sm = SplitMix64(seed);
        Xoshiro256 {
            s: [sm.step(), sm.step(), sm.step(), sm.step()],
        }
    }

    /// The generator with this exact state, which mustn't be all zeros.
    ///
    /// # Panics
    ///
    /// If it is.
    pub const fn from_state(s: [u64; 4]) -> Xoshiro256 {
        assert!(
            s[0] | s[1] | s[2] | s[3] != 0,
            "xoshiro256**'s state can't be all zeros"
        );
        Xoshiro256 { s }
    }

    /// Advances the state by 2¹²⁸ draws: calls to `jump` from one seed
    /// give 2¹²⁸ non-overlapping streams, one for each thread.
    pub fn jump(&mut self) {
        const JUMP: [u64; 4] = [
            0x180e_c6d3_3cfd_0aba,
            0xd5a6_1266_f0c9_392c,
            0xa958_2618_e03f_c9aa,
            0x39ab_dc45_29b1_661c,
        ];
        let mut t = [0u64; 4];
        for j in JUMP {
            for b in 0..64 {
                if j & (1 << b) != 0 {
                    for (t, s) in t.iter_mut().zip(self.s) {
                        *t ^= s;
                    }
                }
                self.next_u64();
            }
        }
        self.s = t;
    }
}

impl Rng for Xoshiro256 {
    #[inline]
    fn next_u64(&mut self) -> u64 {
        let s = &mut self.s;
        let out = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        out
    }
}

/// SplitMix64 (Steele, Lea and Flood, 2014): 64 bits of state, any seed
/// (zero included), and every output a full mix of the state. Good for
/// seeding other generators; [`SplitMix64::mix`] is its mixing function
/// alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitMix64(pub u64);

impl SplitMix64 {
    /// SplitMix64's output function: a bijection on `u64` in which every
    /// input bit affects every output bit. Useful as a hash of an integer.
    #[inline]
    pub const fn mix(mut z: u64) -> u64 {
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    const fn step(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        SplitMix64::mix(self.0)
    }
}

impl Rng for SplitMix64 {
    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.step()
    }
}

/// Marsaglia's xorshift64 (2003), shifts 13, 7, 17: the output is the new
/// state. Small and fast, with weak low bits; kept for the sequences that
/// were seeded with it. The state mustn't be zero (it would stay zero).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XorShift64(pub u64);

impl Rng for XorShift64 {
    #[inline]
    fn next_u64(&mut self) -> u64 {
        let x = &mut self.0;
        *x ^= *x << 13;
        *x ^= *x >> 7;
        *x ^= *x << 17;
        *x
    }
}

/// xorshift64* (Vigna, 2016): xorshift with shifts 12, 25, 27, and the
/// output multiplied by 0x2545F4914F6CDD1D, which fixes the low bits. The
/// state mustn't be zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XorShift64Star(pub u64);

impl Rng for XorShift64Star {
    #[inline]
    fn next_u64(&mut self) -> u64 {
        let x = &mut self.0;
        *x ^= *x >> 12;
        *x ^= *x << 25;
        *x ^= *x >> 27;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

/// The 64-bit linear congruential generator with Knuth's MMIX constants:
/// the output is the new state. Its low bits cycle quickly (bit `k` has
/// period 2ᵏ⁺¹), so take numbers from the high bits; kept for the
/// sequences that were made with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mmix(pub u64);

impl Rng for Mmix {
    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }
}

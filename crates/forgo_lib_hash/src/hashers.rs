//! Hashers for keys that this program makes (ids, pointers, interned
//! names, sets of states): fast, unkeyed. For keys from input, see
//! [`Seed`](crate::Seed).

use core::hash::{BuildHasherDefault, Hasher};

/// The multiplier of rustc's Fx hash.
const FX: u64 = 0x517c_c1b7_2722_0a95;
/// 2^64 / φ, odd: spreads consecutive numbers across the whole word.
const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

/// rustc's Fx hash, eight bytes a step: rotate, xor, multiply. The
/// fastest good hash for keys of the program's own: integers, pointers,
/// slices of them. Not for keys from input: anyone can make keys that
/// collide. Not for strings in a `HashMap` either: it ends on a plain
/// multiply, so its low bits, which pick a `HashMap`'s bucket, are weak for
/// text; use [`Seed`](crate::Seed).
///
/// ```
/// use forgo_lib_hash::FxBuild;
/// use std::collections::HashMap;
///
/// let mut sizes: HashMap<u32, usize, FxBuild> = HashMap::default();
/// sizes.insert(7, 70);
/// assert_eq!(sizes[&7], 70);
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct Fx(u64);

impl Fx {
    /// A hasher that starts from `state`.
    #[inline]
    pub const fn with_state(state: u64) -> Fx {
        Fx(state)
    }

    #[inline(always)]
    fn mix(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(FX);
    }
}

impl Hasher for Fx {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for w in words {
            self.mix(u64::from_le_bytes(*w));
        }
        if !rest.is_empty() {
            self.mix(crate::tail(rest));
        }
    }
    #[inline]
    fn write_u8(&mut self, n: u8) {
        self.mix(u64::from(n));
    }
    #[inline]
    fn write_u16(&mut self, n: u16) {
        self.mix(u64::from(n));
    }
    #[inline]
    fn write_u32(&mut self, n: u32) {
        self.mix(u64::from(n));
    }
    #[inline]
    fn write_u64(&mut self, n: u64) {
        self.mix(n);
    }
    #[inline]
    fn write_usize(&mut self, n: usize) {
        self.mix(n as u64);
    }
}

/// Builds [`Fx`] hashers.
pub type FxBuild = BuildHasherDefault<Fx>;
/// A `HashMap` hashed with [`Fx`].
#[cfg(feature = "std")]
pub type FxHashMap<K, V> = std::collections::HashMap<K, V, FxBuild>;
/// A `HashSet` hashed with [`Fx`].
#[cfg(feature = "std")]
pub type FxHashSet<T> = std::collections::HashSet<T, FxBuild>;

/// A number as its own hash: for keys that are already well spread
/// (other hashes, random ids). Bytes are folded in eight bits a step.
///
/// With `HashMap`, which takes its buckets from the hash's top bits, keys
/// that are small counters all land together: use [`Spread`] for those.
#[derive(Clone, Copy, Debug, Default)]
pub struct Identity(u64);

impl Hasher for Identity {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(b);
        }
    }
    #[inline]
    fn write_u32(&mut self, n: u32) {
        self.0 = u64::from(n);
    }
    #[inline]
    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
    #[inline]
    fn write_usize(&mut self, n: usize) {
        self.0 = n as u64;
    }
}

/// Builds [`Identity`] hashers.
pub type IdentityBuild = BuildHasherDefault<Identity>;

/// A number times 2^64/φ: one multiply, for counters and ids. It moves
/// every bit of the number into the top bits, where `HashMap` looks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spread(u64);

impl Hasher for Spread {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(GOLDEN);
        }
    }
    #[inline]
    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }
    #[inline]
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0 ^ n).wrapping_mul(GOLDEN);
    }
    #[inline]
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

/// Builds [`Spread`] hashers.
pub type SpreadBuild = BuildHasherDefault<Spread>;

/// FNV-1a, 64-bit: a byte a step. Simple, and the same everywhere, so it
/// suits hashes that are stored or shared (file formats, fingerprints).
/// [`Fx`] is faster for keys in memory.
///
/// ```
/// // The FNV-1a test vector for "a".
/// assert_eq!(forgo_lib_hash::fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
/// ```
#[inline]
pub const fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        h = (h ^ bytes[i] as u64).wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    h
}

/// [`fnv1a`] as a `Hasher`.
#[derive(Clone, Copy, Debug)]
pub struct Fnv1a(u64);

impl Default for Fnv1a {
    #[inline]
    fn default() -> Fnv1a {
        Fnv1a(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for Fnv1a {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Builds [`Fnv1a`] hashers.
pub type Fnv1aBuild = BuildHasherDefault<Fnv1a>;

/// SplitMix64's finalizer: every bit of `x` affects every bit of the
/// result, and no two inputs give the same output. For turning a weak
/// hash, or a counter, into a well-mixed one.
///
/// ```
/// use forgo_lib_hash::splitmix64;
///
/// assert_ne!(splitmix64(1), splitmix64(2));
/// assert_eq!(splitmix64(0), 0);
/// ```
#[inline]
pub const fn splitmix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

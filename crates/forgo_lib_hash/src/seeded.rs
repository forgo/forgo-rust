//! A keyed hash for keys from input: documents' keys, labels, names.

use core::hash::{BuildHasher, Hasher};

/// 2^64/φ and the fractions of √2 and √3: odd constants with their
/// bits evenly mixed.
const K1: u64 = 0x9e37_79b9_7f4a_7c15;
const K2: u64 = 0x6a09_e667_f3bc_c909;
const K3: u64 = 0xbb67_ae85_84ca_a73b;

/// `x` × `k` as 128 bits, its halves xored: every bit of either reaches
/// every bit of the result (a plain multiply leaves the low bits
/// depending only on the low bits).
#[inline(always)]
fn fold(x: u64, k: u64) -> u64 {
    let p = u128::from(x) * u128::from(k);
    (p as u64) ^ ((p >> 64) as u64)
}

#[inline(always)]
fn word(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes([
        b[i],
        b[i + 1],
        b[i + 2],
        b[i + 3],
        b[i + 4],
        b[i + 5],
        b[i + 6],
        b[i + 7],
    ])
}

/// `bytes` hashed from `state`: sixteen bytes a folded multiply, a key of
/// up to sixteen in one (read as two words that may overlap), then the
/// length in a last one. The state is in both factors of every fold of
/// key bytes: with a constant in one, a key could zero it for every seed,
/// and all such keys would collide.
#[inline]
fn hash_from(state: u64, bytes: &[u8]) -> u64 {
    let n = bytes.len();
    let (a, b, h) = if n <= 16 {
        let (a, b) = if n >= 8 {
            (word(bytes, 0), word(bytes, n - 8))
        } else {
            (crate::tail(bytes), 0)
        };
        (a, b, state)
    } else {
        let mut h = state;
        let mut i = 0;
        while n - i > 16 {
            h = fold(word(bytes, i) ^ h, word(bytes, i + 8) ^ second(h));
            i += 16;
        }
        // The last sixteen, overlapping what came before.
        (word(bytes, n - 16), word(bytes, n - 8), h)
    };
    fold(fold(a ^ h, b ^ second(h)) ^ n as u64, K3)
}

/// The second factor's key, from the first.
#[inline(always)]
fn second(state: u64) -> u64 {
    state.rotate_left(32) ^ K2
}

/// A hash key. Keys from input are hashed with a key the input can't
/// see, chosen at random once per process ([`Seed::random`]), so no
/// document can be written to make its keys collide everywhere.
///
/// The hash takes sixteen bytes at a time into a 128-bit multiply whose
/// halves are xored (a key of up to sixteen bytes in one), and the length
/// in a last one, so every bit of the key reaches every bit of the hash,
/// the low bits a table takes its slot from included. It resists collision floods from
/// input that never sees a hash; it is not a cryptographic hash or a MAC.
/// Where speed doesn't matter, std's `RandomState` (SipHash) is stronger.
///
/// ```
/// use forgo_lib_hash::Seed;
///
/// let seed = Seed::new(42);
/// assert_eq!(seed.hash(b"name"), seed.hash(b"name"));
/// assert_ne!(seed.hash(b"name"), Seed::new(44).hash(b"name"));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Seed(u64);

impl Seed {
    /// The seed `key`, made odd (an even one would lose a bit): `key`
    /// and `key | 1` are the same seed.
    #[inline]
    pub const fn new(key: u64) -> Seed {
        Seed(key | 1)
    }

    /// This process's random seed: drawn from the system once (through
    /// std's `RandomState`), then the same for every call.
    #[cfg(feature = "std")]
    pub fn random() -> Seed {
        static SEED: std::sync::OnceLock<Seed> = std::sync::OnceLock::new();
        *SEED.get_or_init(|| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(0x5eed);
            Seed::new(h.finish())
        })
    }

    /// The seed's key.
    #[inline]
    pub const fn key(self) -> u64 {
        self.0
    }

    /// `bytes` hashed with this seed, in one call.
    #[inline]
    pub fn hash(self, bytes: &[u8]) -> u64 {
        hash_from(self.0, bytes)
    }
}

/// [`Seed`]'s hash as a `Hasher`, for `HashMap`s of keys from input:
/// each write of bytes is [`Seed::hash`] from the state so far, and each
/// integer one folded multiply.
#[derive(Clone, Copy, Debug)]
pub struct Keyed(u64);

impl Hasher for Keyed {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        self.0 = hash_from(self.0, bytes);
    }
    #[inline]
    fn write_u64(&mut self, n: u64) {
        self.0 = fold(self.0 ^ n, K1);
    }
    #[inline]
    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }
    #[inline]
    fn write_u8(&mut self, n: u8) {
        self.write_u64(u64::from(n));
    }
    #[inline]
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

impl BuildHasher for Seed {
    type Hasher = Keyed;
    #[inline]
    fn build_hasher(&self) -> Keyed {
        Keyed(self.0)
    }
}

#[cfg(feature = "std")]
impl Default for Seed {
    /// [`Seed::random`].
    fn default() -> Seed {
        Seed::random()
    }
}

/// A `HashMap` of keys from input, hashed with this process's
/// [`Seed`].
///
/// ```
/// let mut counts: forgo_lib_hash::SeededHashMap<String, u32> = Default::default();
/// *counts.entry("key".to_string()).or_default() += 1;
/// assert_eq!(counts["key"], 1);
/// ```
#[cfg(feature = "std")]
pub type SeededHashMap<K, V> = std::collections::HashMap<K, V, Seed>;
/// A `HashSet` of keys from input, hashed with this process's [`Seed`].
#[cfg(feature = "std")]
pub type SeededHashSet<T> = std::collections::HashSet<T, Seed>;

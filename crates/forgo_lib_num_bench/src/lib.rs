//! The inputs both the agreement tests and `quick` use: floats of every
//! kind, as bits and as text, and integers of every length.

use forgo_lib_rand::{Rng, Xoshiro256};

/// `n` finite floats: random bits (every exponent), short decimals (the
/// numbers data files hold) and whole numbers, in turn.
pub fn floats(n: usize, seed: u64) -> Vec<f64> {
    let mut rng = Xoshiro256::seed(seed);
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let x = match out.len() % 3 {
            0 => f64::from_bits(rng.next_u64()),
            1 => rng.below(1_000_000) as f64 / [10.0, 100.0, 1e3, 1e4][rng.index(4)],
            _ => rng.below(1 << 40) as f64,
        };
        if x.is_finite() {
            out.push(x);
        }
    }
    out
}

/// Integers of every length, from 1 digit to 20, evenly.
pub fn integers(n: usize, seed: u64) -> Vec<u64> {
    let mut rng = Xoshiro256::seed(seed);
    (0..n).map(|_| rng.next_u64() >> rng.below(64)).collect()
}

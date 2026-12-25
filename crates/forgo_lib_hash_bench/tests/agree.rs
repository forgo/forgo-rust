//! forgo_lib_hash's hashers against the crates they are: Fx against
//! rustc-hash 1.1's FxHasher, FNV-1a against fnv's.

use forgo_lib_hash::{Fnv1a, Fx, fnv1a};
use forgo_lib_rand::{Rng, Xoshiro256};
use std::hash::Hasher;

#[test]
fn fnv1a_is_fnvs() {
    let mut rng = Xoshiro256::seed(1);
    for _ in 0..50_000 {
        let bytes: Vec<u8> = (0..rng.below(64)).map(|_| rng.byte()).collect();
        let mut theirs = fnv::FnvHasher::default();
        theirs.write(&bytes);
        let mut ours = Fnv1a::default();
        ours.write(&bytes);
        assert_eq!(ours.finish(), theirs.finish());
        assert_eq!(fnv1a(&bytes), theirs.finish());
    }
}

#[test]
fn fx_is_rustc_hash_1s_fx() {
    // The same word step; rustc-hash 1.1 takes a tail of under eight
    // bytes in 4-, 2- and 1-byte pieces where forgo_lib_hash pads it into
    // one word, so whole words and integers hash the same.
    let mut rng = Xoshiro256::seed(2);
    for _ in 0..50_000 {
        let words = rng.below(8) as usize;
        let bytes: Vec<u8> = (0..8 * words).map(|_| rng.byte()).collect();
        let n = rng.next_u64();
        let mut theirs = rustc_hash_1::FxHasher::default();
        let mut ours = Fx::default();
        theirs.write(&bytes);
        ours.write(&bytes);
        theirs.write_u64(n);
        ours.write_u64(n);
        theirs.write_u32(n as u32);
        ours.write_u32(n as u32);
        theirs.write_usize(n as usize);
        ours.write_usize(n as usize);
        assert_eq!(ours.finish(), theirs.finish());
    }
}

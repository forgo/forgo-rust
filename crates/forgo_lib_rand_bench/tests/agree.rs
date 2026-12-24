//! forgo_lib_rand's generators against rand_xoshiro's: the same state
//! gives the same numbers, from a seed, from a raw state and after a jump.

use forgo_lib_rand::{Rng as _, SplitMix64, Xoshiro256};
use rand::{Rng as _, SeedableRng};
use rand_xoshiro::{SplitMix64 as TheirSplitMix, Xoshiro256StarStar};

const DRAWS: usize = 10_000;

fn seeds() -> impl Iterator<Item = u64> {
    [0, 1, 2, 7, 42, 0xdead_beef, u64::MAX / 3, u64::MAX].into_iter()
}

#[test]
fn seeded_xoshiro_agrees() {
    for seed in seeds() {
        let mut ours = Xoshiro256::seed(seed);
        let mut theirs = Xoshiro256StarStar::seed_from_u64(seed);
        for i in 0..DRAWS {
            assert_eq!(ours.next_u64(), theirs.next_u64(), "seed {seed}, draw {i}");
        }
    }
}

#[test]
fn xoshiro_from_a_state_agrees() {
    let state = [1u64, 2, 3, 4];
    let mut bytes = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        bytes[i * 8..i * 8 + 8].copy_from_slice(&word.to_le_bytes());
    }
    let mut ours = Xoshiro256::from_state(state);
    let mut theirs = Xoshiro256StarStar::from_seed(bytes);
    for i in 0..DRAWS {
        assert_eq!(ours.next_u64(), theirs.next_u64(), "draw {i}");
    }
}

#[test]
fn xoshiro_jumps_agree() {
    for seed in seeds() {
        let mut ours = Xoshiro256::seed(seed);
        let mut theirs = Xoshiro256StarStar::seed_from_u64(seed);
        for _ in 0..3 {
            ours.jump();
            theirs.jump();
            for i in 0..100 {
                assert_eq!(ours.next_u64(), theirs.next_u64(), "seed {seed}, draw {i}");
            }
        }
    }
}

#[test]
fn splitmix_agrees() {
    for seed in seeds() {
        let mut ours = SplitMix64(seed);
        let mut theirs = TheirSplitMix::seed_from_u64(seed);
        for i in 0..DRAWS {
            assert_eq!(ours.next_u64(), theirs.next_u64(), "seed {seed}, draw {i}");
        }
    }
}

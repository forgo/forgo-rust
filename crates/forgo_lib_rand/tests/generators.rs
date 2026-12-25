//! Each generator against its published definition, and the streams this
//! crate promises never to change.

use forgo_lib_rand::{Mmix, Rng, SplitMix64, XorShift64, XorShift64Star, Xoshiro256};

#[test]
fn xoshiro256_matches_its_reference() {
    // The reference implementation's first outputs from the state
    // {1, 2, 3, 4} (xoshiro256starstar.c).
    let mut rng = Xoshiro256::from_state([1, 2, 3, 4]);
    let first: Vec<u64> = (0..4).map(|_| rng.next_u64()).collect();
    assert_eq!(first, [11_520, 0, 1_509_978_240, 1_215_971_899_390_074_240]);
}

#[test]
fn splitmix64_matches_its_reference() {
    // splitmix64.c from seed 0.
    let mut rng = SplitMix64(0);
    assert_eq!(rng.next_u64(), 0xe220_a839_7b1d_cdaf);
    // Seeding xoshiro256** is four of these.
    let mut sm = SplitMix64(42);
    let state = [sm.next_u64(), sm.next_u64(), sm.next_u64(), sm.next_u64()];
    assert_eq!(Xoshiro256::seed(42), Xoshiro256::from_state(state));
}

#[test]
fn the_small_generators_are_their_definitions() {
    // Each written out here from its paper, one step from state 1.
    let x = 1u64;
    let x = x ^ (x << 13);
    let x = x ^ (x >> 7);
    let x = x ^ (x << 17);
    assert_eq!(XorShift64(1).next_u64(), x);
    assert_eq!(x, 1_082_269_761);

    let x = 1u64;
    let x = x ^ (x >> 12);
    let x = x ^ (x << 25);
    let x = x ^ (x >> 27);
    assert_eq!(
        XorShift64Star(1).next_u64(),
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    );
    assert_eq!(XorShift64Star(1).next_u64(), 5_180_492_295_206_395_165);

    assert_eq!(Mmix(0).next_u64(), 1_442_695_040_888_963_407);
    let mut m = Mmix(0);
    m.next_u64();
    assert_eq!(
        m.next_u64(),
        1_442_695_040_888_963_407u64
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407)
    );
}

#[test]
fn jumps_give_separate_streams() {
    let mut a = Xoshiro256::seed(1);
    let mut b = a.clone();
    b.jump();
    assert_ne!(a, b);
    let xs: Vec<u64> = (0..1000).map(|_| a.next_u64()).collect();
    let ys: Vec<u64> = (0..1000).map(|_| b.next_u64()).collect();
    assert!(xs.iter().all(|x| !ys.contains(x)));
    // Jumping is deterministic.
    let mut c = Xoshiro256::seed(1);
    c.jump();
    assert_eq!(c.next_u64(), ys[0]);
}

/// The numbers each method draws from `Xoshiro256::seed(2026)`. These are
/// promises: a change to any of them breaks every sequence seeded with
/// this crate, so it would need a new major version.
#[test]
fn streams_never_change() {
    let mut rng = Xoshiro256::seed(2026);
    let draws: Vec<u64> = (0..3).map(|_| rng.next_u64()).collect();
    let belows: Vec<u64> = (0..5).map(|_| rng.below(10)).collect();
    let unit = rng.unit();
    let mut items = [1, 2, 3, 4, 5, 6];
    rng.shuffle(&mut items);
    let mut bytes = [0u8; 5];
    rng.fill(&mut bytes);
    let got = format!("{draws:?} {belows:?} {unit} {items:?} {bytes:?}");
    assert_eq!(got, include_str!("streams.txt").trim(), "{got}");
}

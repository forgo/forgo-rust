//! Ranges, floats, shuffles and permutations: unbiased, in range, and
//! each outcome as likely as the others.

use forgo_lib_rand::{Permutation, Rng, SplitMix64, Xoshiro256};

/// Hands out the numbers given, then panics.
struct Sequence<'a>(&'a [u64]);

impl Rng for Sequence<'_> {
    fn next_u64(&mut self) -> u64 {
        let (first, rest) = self.0.split_first().expect("drew too many");
        self.0 = rest;
        *first
    }
}

#[test]
fn below_rejects_exactly_the_biased_draws() {
    // For n = 3, 2⁶⁴ mod 3 = 1: the one draw whose product's low half is
    // under 1 is 0, and it's rejected.
    assert_eq!(Sequence(&[0, u64::MAX]).below(3), 2);
    assert_eq!(Sequence(&[1]).below(3), 0);
    // For n a power of two nothing is rejected: the top bits.
    assert_eq!(Sequence(&[0]).below(8), 0);
    assert_eq!(Sequence(&[u64::MAX]).below(8), 7);
    // n = 2⁶³ + 1 rejects nearly half of all draws (2⁶⁴ mod n = 2⁶³ − 1):
    // for even x the product's low half is x itself, so 2 is rejected; 5
    // is odd, its low half 2⁶³ + 5, and 5·n / 2⁶⁴ = 2.
    let n = (1u64 << 63) + 1;
    assert_eq!(Sequence(&[2, 5]).below(n), 2);
    // n = 1 is always 0, n = u64::MAX in range.
    let mut rng = Xoshiro256::seed(3);
    for _ in 0..1000 {
        assert_eq!(rng.below(1), 0);
        assert!(rng.below(u64::MAX) < u64::MAX);
    }
}

#[test]
#[should_panic(expected = "empty")]
fn below_zero_panics() {
    Xoshiro256::seed(1).below(0);
}

/// Pearson's χ² of `counts` against equal expectations.
fn chi_square(counts: &[u64]) -> f64 {
    let total: u64 = counts.iter().sum();
    let expected = total as f64 / counts.len() as f64;
    counts
        .iter()
        .map(|&c| (c as f64 - expected).powi(2) / expected)
        .sum()
}

#[test]
fn ranges_are_uniform() {
    let mut rng = Xoshiro256::seed(11);
    for n in [2u64, 3, 6, 7, 10, 37, 100] {
        let mut counts = vec![0u64; n as usize];
        for _ in 0..200_000 {
            counts[rng.below(n) as usize] += 1;
        }
        // Far beyond the 99.99th percentile of χ² with n − 1 degrees of
        // freedom would mean bias; a fixed seed makes this exact anyway.
        let limit = (n - 1) as f64 + 6.0 * (2.0 * (n - 1) as f64).sqrt() + 10.0;
        assert!(chi_square(&counts) < limit, "below({n}): {counts:?}");
    }
    for _ in 0..10_000 {
        let r = rng.range(1000..1010);
        assert!((1000..1010).contains(&r));
    }
}

#[test]
fn floats_are_in_range_and_uniform() {
    let mut rng = SplitMix64(5);
    let mut counts = [0u64; 16];
    for _ in 0..160_000 {
        let u = rng.unit();
        assert!((0.0..1.0).contains(&u));
        counts[(u * 16.0) as usize] += 1;
    }
    assert!(chi_square(&counts) < 50.0, "{counts:?}");
    // The extremes: 0 is reachable, 1 isn't.
    assert_eq!(Sequence(&[0]).unit(), 0.0);
    assert!(Sequence(&[u64::MAX]).unit() < 1.0);
    let heads = (0..100_000).filter(|_| rng.chance(0.25)).count();
    assert!((24_000..26_000).contains(&heads), "{heads}");
}

#[cfg(feature = "std")]
#[test]
fn normals_have_mean_0_and_deviation_1() {
    let mut rng = Xoshiro256::seed(8);
    let n = 200_000;
    let xs: Vec<f64> = (0..n).map(|_| rng.normal()).collect();
    let mean = xs.iter().sum::<f64>() / n as f64;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
    assert!(mean.abs() < 0.01, "{mean}");
    assert!((var - 1.0).abs() < 0.02, "{var}");
    assert!(xs.iter().all(|x| x.is_finite()));
    // About 68.3% within one deviation.
    let within = xs.iter().filter(|x| x.abs() < 1.0).count() as f64 / n as f64;
    assert!((within - 0.6827).abs() < 0.005, "{within}");
    // The largest uniform draw gives a finite value.
    assert!(Sequence(&[0, 0]).normal().is_finite());
}

#[test]
fn shuffles_make_every_order_equally_likely() {
    let mut rng = Xoshiro256::seed(4);
    // All 24 orders of 4 items.
    let mut counts = std::collections::HashMap::new();
    for _ in 0..240_000 {
        let mut items = [0, 1, 2, 3];
        rng.shuffle(&mut items);
        *counts.entry(items).or_insert(0u64) += 1;
    }
    assert_eq!(counts.len(), 24);
    let counts: Vec<u64> = counts.into_values().collect();
    assert!(chi_square(&counts) < 60.0, "{counts:?}");
    // Empty and single slices are fine.
    rng.shuffle::<u8>(&mut []);
    rng.shuffle(&mut [1]);
    assert_eq!(rng.choose::<u8>(&[]), None);
    assert_eq!(rng.choose(&[9]), Some(&9));
}

#[test]
fn fill_uses_every_draw_fully() {
    let mut a = SplitMix64(1);
    let mut b = SplitMix64(1);
    for len in 0..40 {
        let mut out = vec![0u8; len];
        a.fill(&mut out);
        let mut want = Vec::new();
        for _ in 0..len.div_ceil(8) {
            want.extend_from_slice(&b.next_u64().to_le_bytes());
        }
        assert_eq!(out, want[..len], "{len}");
    }
}

#[test]
fn permutations_visit_every_index_once() {
    let mut rng = SplitMix64(9);
    for len in (0u64..=300).chain([1000, 4096, 4097, 5000]) {
        let order = Permutation::new(len, &mut rng);
        assert_eq!(order.len(), len);
        let mut seen = vec![false; len as usize];
        for j in order.iter() {
            assert!(!seen[j as usize], "{len}: {j} twice");
            seen[j as usize] = true;
        }
        assert!(seen.iter().all(|&s| s), "{len}");
    }
}

#[test]
fn different_keys_give_different_orders() {
    let a = Permutation::new(1000, &mut SplitMix64(1));
    let b = Permutation::new(1000, &mut SplitMix64(2));
    let same = (0..1000).filter(|&i| a.at(i) == b.at(i)).count();
    assert!(same < 10, "{same}");
    // And the order is scattered: neighbours land far apart.
    let near = (0..999)
        .filter(|&i| a.at(i).abs_diff(a.at(i + 1)) < 10)
        .count();
    assert!(near < 40, "{near}");
}

#[test]
fn rng_works_through_a_reference() {
    fn draw(mut rng: impl Rng) -> u64 {
        rng.next_u64()
    }
    let mut rng = Xoshiro256::seed(1);
    let first = draw(&mut rng);
    assert_ne!(draw(&mut rng), first);
    let dynamic: &mut dyn Rng = &mut rng;
    dynamic.next_u64();
}

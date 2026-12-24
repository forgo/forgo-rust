//! A quick look, in one process: how fast forgo_lib_rand draws compared
//! with rand, fastrand and oorandom. Each row is the best of a few timed
//! loops of a million draws; a first look, not a careful measurement.
//!
//! `cargo run --release --bin quick`

use forgo_lib_rand::{Rng as _, Xoshiro256};
use rand::rngs::{SmallRng, StdRng};
use rand::seq::SliceRandom;
use rand::{Rng as _, RngExt, SeedableRng};
use rand_xoshiro::Xoshiro256StarStar;
use std::hint::black_box;
use std::time::Instant;

const DRAWS: usize = 1_000_000;

/// Millions of draws per second: the best of a few loops of `DRAWS`.
fn speed(mut f: impl FnMut() -> u64) -> f64 {
    let mut best = f64::MAX;
    let start = Instant::now();
    let mut loops = 0;
    while loops < 3 || (start.elapsed().as_secs_f64() < 0.3 && loops < 30) {
        let t = Instant::now();
        let mut sum = 0u64;
        for _ in 0..DRAWS {
            sum = sum.wrapping_add(f());
        }
        black_box(sum);
        best = best.min(t.elapsed().as_secs_f64());
        loops += 1;
    }
    DRAWS as f64 / best / 1e6
}

/// Millions of draws per second for a task that does `per` draws per call.
fn batch(per: usize, mut f: impl FnMut()) -> f64 {
    let calls = (DRAWS / per).max(1);
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        for _ in 0..calls {
            f();
        }
        best = best.min(t.elapsed().as_secs_f64());
    }
    (calls * per) as f64 / best / 1e6
}

fn row(task: &str, cells: &[Option<f64>]) {
    let cells: Vec<String> = cells
        .iter()
        .map(|c| c.map_or("—".to_string(), |v| format!("{v:.0}")))
        .collect();
    println!("| {task} | {} |", cells.join(" | "));
}

fn main() {
    println!("Millions of draws per second (higher is better).\n");
    println!(
        "| Task | forgo xoshiro256** | rand_xoshiro xoshiro256** | rand SmallRng | rand StdRng | fastrand | oorandom Rand64 |"
    );
    println!("|---|--:|--:|--:|--:|--:|--:|");

    let mut ours = Xoshiro256::seed(1);
    let mut xo = Xoshiro256StarStar::seed_from_u64(1);
    let mut small = SmallRng::seed_from_u64(1);
    let mut std = StdRng::seed_from_u64(1);
    let mut fast = fastrand::Rng::with_seed(1);
    let mut oo = oorandom::Rand64::new(1);
    row(
        "next_u64",
        &[
            Some(speed(|| ours.next_u64())),
            Some(speed(|| xo.next_u64())),
            Some(speed(|| small.next_u64())),
            Some(speed(|| std.next_u64())),
            Some(speed(|| fast.u64(..))),
            Some(speed(|| oo.rand_u64())),
        ],
    );

    // A range of 1000: rejection almost never happens.
    row(
        "below 1000",
        &[
            Some(speed(|| ours.below(1000))),
            None,
            Some(speed(|| small.random_range(0..1000u64))),
            Some(speed(|| std.random_range(0..1000u64))),
            Some(speed(|| fast.u64(0..1000))),
            Some(speed(|| oo.rand_range(0..1000))),
        ],
    );

    // Just over 2^63: about half of all draws are rejected.
    let wide = (1u64 << 63) + 1;
    row(
        "below 2^63+1",
        &[
            Some(speed(|| ours.below(wide))),
            None,
            Some(speed(|| small.random_range(0..wide))),
            Some(speed(|| std.random_range(0..wide))),
            Some(speed(|| fast.u64(0..wide))),
            Some(speed(|| oo.rand_range(0..wide))),
        ],
    );

    row(
        "unit f64",
        &[
            Some(speed(|| ours.unit().to_bits())),
            None,
            Some(speed(|| small.random::<f64>().to_bits())),
            Some(speed(|| std.random::<f64>().to_bits())),
            Some(speed(|| fast.f64().to_bits())),
            Some(speed(|| oo.rand_float().to_bits())),
        ],
    );

    let mut deck: Vec<u32> = (0..1000).collect();
    row(
        "shuffle 1000",
        &[
            Some(batch(1000, || ours.shuffle(black_box(&mut deck)))),
            None,
            Some(batch(1000, || deck.shuffle(&mut small))),
            Some(batch(1000, || deck.shuffle(&mut std))),
            Some(batch(1000, || fast.shuffle(black_box(&mut deck)))),
            None,
        ],
    );

    // Counted in u64s' worth of bytes, so it compares with next_u64.
    let mut buf = vec![0u8; 64 * 1024];
    let words = buf.len() / 8;
    row(
        "fill 64 KiB",
        &[
            Some(batch(words, || ours.fill(black_box(&mut buf)))),
            None,
            Some(batch(words, || small.fill(black_box(&mut buf[..])))),
            Some(batch(words, || std.fill(black_box(&mut buf[..])))),
            Some(batch(words, || fast.fill(black_box(&mut buf)))),
            None,
        ],
    );
}

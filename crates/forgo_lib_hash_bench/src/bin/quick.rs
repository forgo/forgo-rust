//! A quick look, in one process: how fast forgo_lib_hash's hashers hash
//! and its maps find, against rustc-hash, foldhash, ahash, fnv and std's
//! SipHash. Each cell is the best of a few timed passes; a first look,
//! not a careful measurement.
//!
//! `cargo run --release --bin quick`

use forgo_lib_hash::{FxBuild, KeyIndex, Seed, SpreadBuild};
use forgo_lib_hash_bench::keys;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hash};
use std::hint::black_box;
use std::time::Instant;

/// Millions of operations per second: the best of a few passes of `ops`.
fn speed(ops: usize, mut pass: impl FnMut() -> u64) -> f64 {
    let mut best = f64::MAX;
    let start = Instant::now();
    let mut loops = 0;
    while loops < 3 || (start.elapsed().as_secs_f64() < 0.3 && loops < 30) {
        let t = Instant::now();
        black_box(pass());
        best = best.min(t.elapsed().as_secs_f64());
        loops += 1;
    }
    ops as f64 / best / 1e6
}

fn row(task: &str, cells: &[Option<f64>]) {
    let cells: Vec<String> = cells
        .iter()
        .map(|c| c.map_or("—".to_string(), |v| format!("{v:.0}")))
        .collect();
    println!("| {task} | {} |", cells.join(" | "));
}

fn hash_all<T: Hash + ?Sized, B: BuildHasher>(b: &B, items: &[&T]) -> u64 {
    items.iter().fold(0, |acc, x| acc ^ b.hash_one(x))
}

/// Builds a `HashMap` of `keys` with `b`, then times finding each.
fn lookups<B: BuildHasher + Clone>(b: B, keys: &[String]) -> f64 {
    let mut map: HashMap<&str, u32, B> = HashMap::with_hasher(b);
    for (n, k) in keys.iter().enumerate() {
        map.insert(k, n as u32);
    }
    speed(keys.len(), || {
        keys.iter().map(|k| u64::from(map[k.as_str()])).sum()
    })
}

fn main() {
    let keys = keys(100_000, 1);
    let strs: Vec<&str> = keys.iter().map(String::as_str).collect();
    let ints: Vec<u64> = (0..100_000u64).map(|n| n * 7 + 3).collect();
    let int_refs: Vec<&u64> = ints.iter().collect();
    let std_hash = std::hash::RandomState::new();
    let fold = foldhash::fast::RandomState::default();
    let ahash = ahash::RandomState::new();

    println!("Millions per second (higher is better).\n");
    println!(
        "| Task | forgo Seed | forgo Fx | rustc-hash | foldhash | ahash | fnv | std SipHash |"
    );
    println!("|---|--:|--:|--:|--:|--:|--:|--:|");

    let n = strs.len();
    row(
        "hash a key (3–40 bytes)",
        &[
            Some(speed(n, || {
                let s = Seed::random();
                strs.iter().fold(0, |a, k| a ^ s.hash(k.as_bytes()))
            })),
            Some(speed(n, || hash_all(&FxBuild::default(), &strs))),
            Some(speed(n, || hash_all(&rustc_hash::FxBuildHasher, &strs))),
            Some(speed(n, || hash_all(&fold, &strs))),
            Some(speed(n, || hash_all(&ahash, &strs))),
            Some(speed(n, || {
                hash_all(&fnv::FnvBuildHasher::default(), &strs)
            })),
            Some(speed(n, || hash_all(&std_hash, &strs))),
        ],
    );
    row(
        "hash a u64",
        &[
            Some(speed(n, || hash_all(&Seed::random(), &int_refs))),
            Some(speed(n, || hash_all(&FxBuild::default(), &int_refs))),
            Some(speed(n, || hash_all(&rustc_hash::FxBuildHasher, &int_refs))),
            Some(speed(n, || hash_all(&fold, &int_refs))),
            Some(speed(n, || hash_all(&ahash, &int_refs))),
            Some(speed(n, || {
                hash_all(&fnv::FnvBuildHasher::default(), &int_refs)
            })),
            Some(speed(n, || hash_all(&std_hash, &int_refs))),
        ],
    );
    row(
        "HashMap: find a key",
        &[
            Some(lookups(Seed::random(), &keys)),
            Some(lookups(FxBuild::default(), &keys)),
            Some(lookups(rustc_hash::FxBuildHasher, &keys)),
            Some(lookups(fold.clone(), &keys)),
            Some(lookups(ahash.clone(), &keys)),
            Some(lookups(fnv::FnvBuildHasher::default(), &keys)),
            Some(lookups(std_hash.clone(), &keys)),
        ],
    );

    // The formats' index: entry numbers in a table, keys kept elsewhere.
    let seed = Seed::random();
    let mut index = KeyIndex::new();
    for (n, k) in keys.iter().enumerate() {
        index.insert(seed.hash(k.as_bytes()), n as u32, |e| {
            seed.hash(keys[e as usize].as_bytes())
        });
    }
    let found = speed(n, || {
        keys.iter()
            .map(|k| {
                u64::from(
                    index
                        .find(seed.hash(k.as_bytes()), |e| keys[e as usize] == *k)
                        .unwrap(),
                )
            })
            .sum()
    });
    row(
        "KeyIndex: find a key",
        &[Some(found), None, None, None, None, None, None],
    );

    // Counters as keys, as the highlighter's and regex's maps have them.
    let counters: Vec<u64> = (0..100_000).collect();
    let mut spread: HashMap<u64, u64, SpreadBuild> = HashMap::default();
    let mut fx: HashMap<u64, u64, FxBuild> = HashMap::default();
    let mut rh: HashMap<u64, u64, rustc_hash::FxBuildHasher> = HashMap::default();
    let mut fh: HashMap<u64, u64, _> = HashMap::with_hasher(fold.clone());
    for &c in &counters {
        spread.insert(c, c);
        fx.insert(c, c);
        rh.insert(c, c);
        fh.insert(c, c);
    }
    let find = |m: &dyn Fn(u64) -> u64| speed(n, || counters.iter().map(|&c| m(c)).sum());
    row(
        "HashMap: find a counter",
        &[
            None,
            Some(find(&|c| fx[&c])),
            Some(find(&|c| rh[&c])),
            Some(find(&|c| fh[&c])),
            None,
            None,
            None,
        ],
    );
    println!(
        "\nforgo Spread finds a counter at {:.0} million per second.",
        find(&|c| spread[&c])
    );
}

//! The keys both the agreement tests and `quick` use.

use forgo_lib_rand::{Rng, Xoshiro256};

/// Keys like a document's: words, names with counters, dotted paths,
/// from 3 to 40 bytes.
pub fn keys(n: usize, seed: u64) -> Vec<String> {
    const WORDS: &[&str] = &[
        "name",
        "version",
        "dependencies",
        "features",
        "edition",
        "license",
        "default",
        "workspace",
        "members",
        "authors",
        "description",
        "repository",
        "serde",
        "tokio",
    ];
    let mut rng = Xoshiro256::seed(seed);
    let mut out: Vec<String> = Vec::with_capacity(n);
    while out.len() < n {
        let word = WORDS[rng.index(WORDS.len())];
        let key = match rng.below(3) {
            0 => format!("{word}-{}", rng.below(100_000)),
            1 => format!(
                "{word}.{}.{}",
                WORDS[rng.index(WORDS.len())],
                rng.below(1000)
            ),
            _ => format!("{word}{}", rng.below(10_000_000)),
        };
        out.push(key);
    }
    out.sort();
    out.dedup();
    let mut rng = Xoshiro256::seed(seed ^ 1);
    rng.shuffle(&mut out);
    out
}

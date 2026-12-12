//! A quick parse-and-read throughput check: each crate on each input
//! (after checking that it accepts it), best of five runs.
//!
//! `cargo run --release --bin quick`
use forgo_lib_json_bench::{CONTENDERS, INPUTS, input_text};
use std::hint::black_box;
use std::time::Instant;

/// MB/s for `f` over `input`, or `None` when `f` rejects it.
fn mbps(input: &str, f: fn(&str) -> Option<u64>) -> Option<f64> {
    f(input)?;
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let mut n = 0;
        while t.elapsed().as_millis() < 200 {
            black_box(f(black_box(input)));
            n += 1;
        }
        best = best.min(t.elapsed().as_secs_f64() / n as f64);
    }
    Some(input.len() as f64 / best / 1e6)
}

fn main() {
    let texts: Vec<(&str, String)> = INPUTS
        .iter()
        .filter_map(|(name, _)| Some((*name, input_text(name).ok()?)))
        .collect();
    print!("| Crate |");
    for (name, _) in &texts {
        print!(" {name} |");
    }
    println!();
    println!("|---|{}", "--:|".repeat(texts.len()));
    for c in CONTENDERS {
        print!("| {} |", c.name);
        for (_, text) in &texts {
            match mbps(text, c.load) {
                Some(v) => print!(" {v:.0} |"),
                None => print!(" — |"),
            }
        }
        println!();
    }
}

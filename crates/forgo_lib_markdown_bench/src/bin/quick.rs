//! A quick throughput check: each crate on each input, Markdown to HTML
//! (CommonMark), best of five runs.
//!
//! `cargo run --release --bin quick`
use forgo_lib_markdown_bench::{CONTENDERS, INPUTS, input_text};
use std::hint::black_box;
use std::time::Instant;

/// MB/s for `f` over `input`.
fn mbps(input: &str, f: fn(&str) -> String) -> f64 {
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
    input.len() as f64 / best / 1e6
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
            print!(" {:.0} |", mbps(text, c.html));
        }
        println!();
    }
}

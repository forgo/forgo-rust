//! A quick throughput check: each highlighter on each input, to HTML, best
//! of five runs (MB/s; "—" where it doesn't have the language).
//!
//! `cargo run --release --bin quick`
use forgo_lib_syntax_highlight_bench::{CONTENDERS, INPUTS, input_text};
use std::hint::black_box;
use std::time::Instant;

/// MB/s for `f` over `input`, or nothing if it doesn't have the language.
fn mbps(language: &str, input: &str, f: fn(&str, &str) -> Option<String>) -> Option<f64> {
    f(language, input)?;
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let mut n = 0;
        while t.elapsed().as_millis() < 200 {
            black_box(f(language, black_box(input)));
            n += 1;
        }
        best = best.min(t.elapsed().as_secs_f64() / n as f64);
    }
    Some(input.len() as f64 / best / 1e6)
}

fn main() {
    let texts: Vec<(&str, &str, String)> = INPUTS
        .iter()
        .filter_map(|(name, language, _)| Some((*name, *language, input_text(name).ok()?)))
        .collect();
    print!("| Highlighter |");
    for (name, _, _) in &texts {
        print!(" {name} |");
    }
    println!();
    println!("|---|{}", "--:|".repeat(texts.len()));
    for c in CONTENDERS {
        print!("| {} |", c.name);
        for (_, language, text) in &texts {
            match mbps(language, text, c.html) {
                Some(v) => print!(" {v:.1} |"),
                None => print!(" — |"),
            }
        }
        println!();
    }
}

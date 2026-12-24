//! A quick look, in one process: for each input, every crate's compressed
//! size and speed at each level, and its decompression speed. Not the
//! report's careful measurement (see `report`), just a first look.
//!
//! `cargo run --release --bin quick [input...]`

use forgo_bench_harness::format::{bytes, sig};
use forgo_lib_deflate_bench::measure::{check_stream, reference_stream};
use forgo_lib_deflate_bench::{CONTENDERS, INPUTS, LEVELS, input};
use std::hint::black_box;
use std::time::Instant;

/// MB/s of `n` bytes per call: the best of a few calls.
fn speed(n: usize, mut f: impl FnMut()) -> f64 {
    let mut best = f64::MAX;
    let start = Instant::now();
    let mut calls = 0;
    while calls < 3 || (start.elapsed().as_secs_f64() < 0.5 && calls < 50) {
        let t = Instant::now();
        f();
        best = best.min(t.elapsed().as_secs_f64());
        calls += 1;
    }
    n as f64 / best / 1e6
}

fn main() {
    let only: Vec<String> = std::env::args().skip(1).collect();
    for (name, _) in INPUTS {
        if !only.is_empty() && !only.iter().any(|o| o == name) {
            continue;
        }
        let data = match input(name) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("{name}: {e}");
                continue;
            }
        };
        println!("\n## {name} ({})\n", bytes(data.len() as f64));
        println!("| Crate | level 1 | level 6 | level 9 | decompress |");
        println!("|---|--:|--:|--:|--:|");
        let reference = reference_stream(&data).expect("zlib");
        for c in CONTENDERS {
            let mut cells = Vec::new();
            for &level in LEVELS {
                let Some(packed) = (c.compress)(&data, level) else {
                    cells.push("—".to_string());
                    continue;
                };
                if let Err(e) = check_stream(&packed, &data) {
                    cells.push(e);
                    continue;
                }
                let mbs = speed(data.len(), || {
                    black_box((c.compress)(black_box(&data), level));
                });
                cells.push(format!(
                    "{:.2}% at {} MB/s",
                    packed.len() as f64 * 100.0 / data.len() as f64,
                    sig(mbs)
                ));
            }
            let out = (c.decompress)(&reference, data.len());
            let d = if out.as_deref() == Ok(&data[..]) {
                format!(
                    "{} MB/s",
                    sig(speed(data.len(), || {
                        black_box((c.decompress)(black_box(&reference), data.len()).ok());
                    }))
                )
            } else {
                "wrong".into()
            };
            println!(
                "| {} | {} | {} | {} | {d} |",
                c.name, cells[0], cells[1], cells[2]
            );
        }
    }
}

//! A quick look, in one process: nanoseconds per event for each library
//! on each machine (a million events, the best of a few runs). A first
//! look, not a careful measurement.
//!
//! `cargo run --release --bin quick`

use forgo_lib_state_bench::{blinky, conn, stream};
use std::hint::black_box;
use std::time::Instant;

const EVENTS: usize = 1_000_000;

/// Nanoseconds per event: the best of a few runs.
fn ns<T>(n: usize, mut f: impl FnMut() -> T) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..7 {
        let t = Instant::now();
        black_box(f());
        best = best.min(t.elapsed().as_secs_f64());
    }
    best / n as f64 * 1e9
}

fn main() {
    let c = conn::events(&stream(EVENTS, 6, 1));
    let c_fsm = conn::rust_fsm::events(&c);
    println!("Nanoseconds per event (lower is better), {EVENTS} events.\n");
    println!(
        "| Machine | by hand | forgo_lib_state | forgo_lib_state `table!` | statig | rust-fsm |"
    );
    println!("|---|--:|--:|--:|--:|--:|");
    println!(
        "| connection (flat) | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} |",
        ns(EVENTS, || conn::hand(black_box(&c))),
        ns(EVENTS, || conn::ours_trait(black_box(&c))),
        ns(EVENTS, || conn::ours_table(black_box(&c))),
        ns(EVENTS, || conn::statig::run(black_box(&c))),
        ns(EVENTS, || conn::rust_fsm::run(black_box(&c_fsm))),
    );
    let b = blinky::events(&stream(EVENTS, 8, 2));
    println!(
        "| blinky (hierarchical) | {:.2} | {:.2} | — | {:.2} | — |",
        ns(EVENTS, || blinky::hand(black_box(&b))),
        ns(EVENTS, || blinky::ours(black_box(&b))),
        ns(EVENTS, || blinky::statig::run(black_box(&b))),
    );
}

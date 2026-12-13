//! What the `measure` and `measure-mem` binaries do: one measurement of one
//! crate on one input, in a fresh process, replied on stdout (see
//! `forgo_bench_harness::child`).
//!
//! `measure <section> <crate> <input> [threads] [--quick]`

use crate::{Contender, FORGO, contender};
use forgo_bench_harness::{alloc, child, sample};
use std::hint::black_box;
use std::time::Duration;

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(v) => child::reply_ok(&v),
        Err(e) => child::reply_err(&e),
    }
}

pub struct Timing {
    pub warm: Duration,
    pub window: Duration,
}

pub fn timing(quick: bool) -> Timing {
    if quick {
        Timing {
            warm: Duration::from_millis(50),
            window: Duration::from_millis(100),
        }
    } else {
        Timing {
            warm: Duration::from_millis(100),
            window: Duration::from_millis(250),
        }
    }
}

/// Thread runs are longer: every thread must warm up, and the window must
/// cover many calls of a large input on each.
pub fn thread_timing(quick: bool) -> Timing {
    if quick {
        Timing {
            warm: Duration::from_millis(100),
            window: Duration::from_millis(300),
        }
    } else {
        Timing {
            warm: Duration::from_millis(300),
            window: Duration::from_millis(1000),
        }
    }
}

/// The forgo crate timed a second time, to check the measurement itself.
pub const AGAIN: &str = "forgo_lib_markdown (again)";

fn find(name: &str) -> Result<&'static Contender, String> {
    let name = if name == AGAIN { FORGO } else { name };
    contender(name).ok_or_else(|| format!("no crate {name}"))
}

/// MB/s of `f` on `text`.
fn mbps(text: &str, t: &Timing, f: impl Fn(&str) -> usize) -> f64 {
    let secs = sample::per_call(
        || {
            black_box(f(black_box(text)));
        },
        t.warm,
        t.window,
    );
    text.len() as f64 / secs / 1e6
}

fn run(args: &[String]) -> Result<Vec<f64>, String> {
    let [section, krate, input, ..] = args else {
        return Err("usage: measure <section> <crate> <input> [threads] [--quick]".into());
    };
    let quick = args.iter().any(|a| a == "--quick");
    let t = timing(quick);
    let text: &'static str = Box::leak(crate::input_text(input)?.into_boxed_str());
    let c = find(krate)?;
    match section.as_str() {
        "html" => Ok(vec![mbps(text, &t, |s| (c.html)(s).len())]),
        "gfm" => Ok(vec![mbps(text, &t, |s| (c.gfm)(s).len())]),
        "walk" => Ok(vec![mbps(text, &t, |s| (c.walk)(s) as usize)]),
        "latency" => {
            let n = if quick { 20_000 } else { 200_000 };
            let l = sample::latency(n, || {
                black_box((c.html)(black_box(text)));
            });
            Ok([l.cold, l.p50, l.p90, l.p99, l.p999]
                .iter()
                .map(|s| s * 1e6)
                .collect())
        }
        "memory" => {
            if !alloc::installed() {
                return Err("memory needs the measure-mem binary".into());
            }
            let (html, m) = alloc::measure(|| (c.html)(text));
            drop(html);
            let ((), tree) = alloc::measure(|| (c.hold)(text));
            if !tree.checkpointed {
                return Err("its adapter doesn't record what the result keeps (hold)".into());
            }
            Ok(vec![
                m.allocations as f64,
                m.peak as f64,
                m.peak_rounded as f64,
                tree.kept as f64,
            ])
        }
        "threads" => {
            let threads: usize = args.get(3).and_then(|a| a.parse().ok()).ok_or("threads?")?;
            let tt = thread_timing(quick);
            let calls = sample::aggregate(
                threads,
                &text.to_string(),
                |s: &String| (c.html)(s).len() as u64,
                tt.warm,
                tt.window,
            );
            Ok(vec![calls * text.len() as f64 / 1e6])
        }
        other => Err(format!("no section {other}")),
    }
}

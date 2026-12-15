//! What the `measure` and `measure-mem` binaries do: one measurement of one
//! highlighter on one input, in a fresh process, replied on stdout (see
//! `forgo_bench_harness::child`).
//!
//! `measure <section> <highlighter> <input> [threads] [--quick]`

use crate::{Contender, FORGO, contender, input_language};
use forgo_bench_harness::{alloc, child, sample};
use std::hint::black_box;
use std::time::{Duration, Instant};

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
/// cover many calls on each.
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

/// The forgo highlighter timed a second time, to check the measurement.
pub const AGAIN: &str = "forgo_lib_syntax_highlight (again)";

fn find(name: &str) -> Result<&'static Contender, String> {
    let name = if name == AGAIN { FORGO } else { name };
    contender(name).ok_or_else(|| format!("no highlighter {name}"))
}

/// The first 2 KB of an input (at a line's end): what the cold section
/// highlights.
pub fn head(text: &str) -> &str {
    let mut end = text.len().min(2048);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    match text[..end].rfind('\n') {
        Some(i) => &text[..=i],
        None => &text[..end],
    }
}

fn run(args: &[String]) -> Result<Vec<f64>, String> {
    let [section, name, input, ..] = args else {
        return Err("usage: measure <section> <highlighter> <input> [threads] [--quick]".into());
    };
    let quick = args.iter().any(|a| a == "--quick");
    let t = timing(quick);
    let c = find(name)?;
    let language = input_language(input).ok_or_else(|| format!("no input {input}"))?;
    let text: &'static str = Box::leak(crate::input_text(input)?.into_boxed_str());
    // Unsupported languages: an error ("—"), not a number.
    let html = |s: &str| (c.html)(language, s);
    match section.as_str() {
        // First, before anything is loaded: what a fresh program waits.
        "cold" => {
            let start = Instant::now();
            let out = html(head(text)).ok_or("doesn't have the language")?;
            let ms = start.elapsed().as_secs_f64() * 1e3;
            black_box(out);
            Ok(vec![ms])
        }
        "html" => {
            html(text).ok_or("doesn't have the language")?;
            let secs = sample::per_call(
                || {
                    black_box(html(black_box(text)));
                },
                t.warm,
                t.window,
            );
            Ok(vec![text.len() as f64 / secs / 1e6])
        }
        "latency" => {
            let n = if quick { 5_000 } else { 50_000 };
            let l = sample::latency(n, || {
                black_box(html(black_box(text)));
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
            // Warmed first: the grammars and tables loaded once aren't
            // counted against each call.
            html(text).ok_or("doesn't have the language")?;
            let (out, m) = alloc::measure(|| html(text));
            drop(out);
            Ok(vec![
                m.allocations as f64,
                m.peak as f64,
                m.peak_rounded as f64,
            ])
        }
        "threads" => {
            let threads: usize = args.get(3).and_then(|a| a.parse().ok()).ok_or("threads?")?;
            html(text).ok_or("doesn't have the language")?;
            let tt = thread_timing(quick);
            let calls = sample::aggregate(
                threads,
                &text.to_string(),
                |s: &String| html(s).map_or(0, |h| h.len()) as u64,
                tt.warm,
                tt.window,
            );
            Ok(vec![calls * text.len() as f64 / 1e6])
        }
        other => Err(format!("no section {other}")),
    }
}

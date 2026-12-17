//! What the `measure` and `measure-mem` binaries do: one measurement of one
//! highlighter on one input, in a fresh process, replied on stdout (see
//! `forgo_bench_harness::child`).
//!
//! `measure <section> <highlighter> <input> [threads] [--quick]`
//!
//! Sections: `html`, `cold`, `latency`, `memory`, `threads`, and the
//! editor's (see [`crate::editing`]): `edit`, `open`, `document`.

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
        // A keystroke: an edit, and the 60 lines around it brought up to
        // date and painted; the rest of the document between keystrokes.
        "edit" => {
            let mut s =
                crate::editing::open(c.name, language, text).ok_or("doesn't have the language")?;
            s.finish();
            let (most, window) = if quick {
                (2_000, Duration::from_secs(1))
            } else {
                (20_000, Duration::from_secs(5))
            };
            let mut keys = crate::editing::Keys::new();
            let mut times = Vec::new();
            let mut spent = Duration::ZERO;
            while times.len() < most && (spent < window || times.len() < 20) {
                let (line, column) = keys.place(&*s);
                let screen = crate::editing::screen(line, s.line_count());
                let start = Instant::now();
                s.type_at(line, column, "x");
                black_box(s.paint(screen));
                let t = start.elapsed();
                s.finish();
                spent += t;
                times.push(t.as_secs_f64() * 1e6);
            }
            let first = times[0];
            times.sort_by(f64::total_cmp);
            let at = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
            Ok(vec![first, at(0.5), at(0.9), at(0.99), at(0.999)])
        }
        // A large file opened and its first 60 lines painted, the grammar
        // already loaded.
        "open" => {
            let mut s =
                crate::editing::open(c.name, language, text).ok_or("doesn't have the language")?;
            s.finish();
            drop(s);
            let secs = sample::per_call(
                || {
                    if let Some(mut s) = crate::editing::open(c.name, language, black_box(text)) {
                        let lines = 0..s.line_count().min(60);
                        black_box(s.paint(lines));
                    }
                },
                t.warm,
                t.window,
            );
            Ok(vec![secs * 1e3])
        }
        // What an open document holds, all of it highlighted (the grammar
        // loaded before).
        "document" => {
            if !alloc::installed() {
                return Err("memory needs the measure-mem binary".into());
            }
            // Twice first: what a highlighter builds lazily and shares
            // between documents (forgo's automata, made at a context's
            // 256th scan) is then made, and not counted against one.
            for _ in 0..2 {
                let mut s = crate::editing::open(c.name, language, text)
                    .ok_or("doesn't have the language")?;
                s.finish();
            }
            let (s, m) = alloc::measure(|| {
                let mut s = crate::editing::open(c.name, language, text);
                if let Some(s) = &mut s {
                    s.finish();
                }
                s
            });
            drop(s);
            Ok(vec![m.kept as f64, m.peak as f64, m.allocations as f64])
        }
        other => Err(format!("no section {other}")),
    }
}

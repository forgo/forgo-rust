//! What the `measure` and `measure-mem` binaries do: one measurement of one
//! crate on one input, in a fresh process, replied on stdout (see
//! `forgo_bench_harness::child`).
//!
//! ```text
//! measure compress <crate> <input> <level> [--quick]     MB/s in, bytes out
//! measure decompress <crate> <input> [--quick]           MB/s out
//! measure-mem compress-memory <crate> <input> <level>    allocations, peak heap
//! measure-mem decompress-memory <crate> <input>          allocations, peak heap
//! ```
//!
//! Every result is checked before it's timed: a crate's stream must decode
//! to the input (with C zlib, the reference), and its decoding of C zlib's
//! stream must be the input.

use crate::{FORGO, contender};
use forgo_bench_harness::{alloc, child, sample};
use std::hint::black_box;
use std::time::Duration;

/// The forgo crate timed a second time, to check the measurement itself.
pub const AGAIN: &str = "forgo_lib_deflate (again)";

/// The stream every crate decompresses: C zlib's, at level 6.
pub const DECOMPRESS_LEVEL: u8 = 6;

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(v) => child::reply_ok(&v),
        Err(e) => child::reply_err(&e),
    }
}

struct Timing {
    warm: Duration,
    window: Duration,
}

fn timing(quick: bool) -> Timing {
    if quick {
        Timing {
            warm: Duration::from_millis(50),
            window: Duration::from_millis(150),
        }
    } else {
        Timing {
            warm: Duration::from_millis(150),
            window: Duration::from_millis(500),
        }
    }
}

/// C zlib's stream of `data`: what every crate decompresses.
pub fn reference_stream(data: &[u8]) -> Result<Vec<u8>, String> {
    let zlib = contender("zlib (C)").ok_or("no zlib")?;
    (zlib.compress)(data, DECOMPRESS_LEVEL).ok_or_else(|| "zlib failed".to_string())
}

/// Checks that `packed` is a zlib stream of `data`, as C zlib reads it.
pub fn check_stream(packed: &[u8], data: &[u8]) -> Result<(), String> {
    let decompress = contender("zlib (C)")
        .and_then(|c| c.decompress)
        .ok_or("no zlib")?;
    match decompress(packed, data.len()) {
        Ok(out) if out == data => Ok(()),
        Ok(_) => Err("wrong: its stream decodes to other data".into()),
        Err(e) => Err(format!("wrong: C zlib rejects its stream ({e})")),
    }
}

fn run(args: &[String]) -> Result<Vec<f64>, String> {
    let [section, krate, input, rest @ ..] = args else {
        return Err("usage: measure <section> <crate> <input> [level] [--quick]".into());
    };
    let quick = rest.iter().any(|a| a == "--quick");
    let level = rest.iter().find_map(|a| a.parse::<u8>().ok());
    let name = if krate == AGAIN { FORGO } else { krate };
    let c = contender(name).ok_or_else(|| format!("no crate {krate}"))?;
    let data = crate::input(input)?;
    let t = timing(quick);
    match section.as_str() {
        "compress" | "compress-memory" => {
            let level = level.ok_or("compress needs a level")?;
            let packed = (c.compress)(&data, level).ok_or("no such level")?;
            check_stream(&packed, &data)?;
            if section == "compress-memory" {
                return memory(|| (c.compress)(&data, level));
            }
            let secs = sample::per_call(
                || {
                    black_box((c.compress)(black_box(&data), level));
                },
                t.warm,
                t.window,
            );
            Ok(vec![data.len() as f64 / secs / 1e6, packed.len() as f64])
        }
        "decompress" | "decompress-memory" => {
            let packed = reference_stream(&data)?;
            let Some(decompress) = c.decompress else {
                return Err("no decoder".into());
            };
            match decompress(&packed, data.len()) {
                Ok(out) if out == data => {}
                Ok(_) => return Err("wrong: decodes C zlib's stream to other data".into()),
                Err(e) => return Err(format!("wrong: rejects C zlib's stream ({e})")),
            }
            if section == "decompress-memory" {
                return memory(|| decompress(&packed, data.len()));
            }
            let secs = sample::per_call(
                || {
                    black_box(decompress(black_box(&packed), data.len()).ok());
                },
                t.warm,
                t.window,
            );
            Ok(vec![data.len() as f64 / secs / 1e6])
        }
        other => Err(format!("no section {other}")),
    }
}

/// Allocations and peak heap of one call.
fn memory<T>(f: impl FnOnce() -> T) -> Result<Vec<f64>, String> {
    if !alloc::installed() {
        return Err("memory needs the measure-mem binary".into());
    }
    let (out, m) = alloc::measure(f);
    drop(out);
    Ok(vec![m.allocations as f64, m.peak as f64])
}

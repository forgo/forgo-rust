//! A quick look, in one process: how fast forgo_lib_num reads and writes
//! numbers compared with ryu, zmij, lexical-core, itoa and std. Each cell
//! is the best of a few timed passes over 100,000 numbers; a first look,
//! not a careful measurement. Every writer's text goes onto the same
//! `String`, as a serializer's would.
//!
//! `cargo run --release --bin quick`

use forgo_lib_num_bench::{floats, integers};
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

const N: usize = 100_000;

/// Millions of numbers per second: the best of a few passes over `N`.
fn speed(mut pass: impl FnMut() -> usize) -> f64 {
    let mut best = f64::MAX;
    let start = Instant::now();
    let mut loops = 0;
    while loops < 3 || (start.elapsed().as_secs_f64() < 0.3 && loops < 30) {
        let t = Instant::now();
        black_box(pass());
        best = best.min(t.elapsed().as_secs_f64());
        loops += 1;
    }
    N as f64 / best / 1e6
}

fn row(task: &str, cells: &[Option<f64>]) {
    let cells: Vec<String> = cells
        .iter()
        .map(|c| c.map_or("—".to_string(), |v| format!("{v:.0}")))
        .collect();
    println!("| {task} | {} |", cells.join(" | "));
}

fn main() {
    let xs = floats(N, 1);
    let texts: Vec<String> = xs.iter().map(|x| format!("{x:?}")).collect();
    let short: Vec<String> = texts.iter().filter(|t| t.len() <= 10).cloned().collect();
    let ns = integers(N, 2);
    let ints: Vec<String> = ns.iter().map(u64::to_string).collect();

    println!("Millions of numbers per second (higher is better).\n");
    println!("| Task | forgo_lib_num | ryu | zmij | lexical-core | itoa | std |");
    println!("|---|--:|--:|--:|--:|--:|--:|");

    let mut out = String::with_capacity(64);
    let mut lex = [0u8; lexical_core::BUFFER_SIZE];
    let mut ryu = ryu::Buffer::new();
    let mut zmij = zmij::Buffer::new();
    let mut itoa = itoa::Buffer::new();

    row(
        "write f64 onto String",
        &[
            Some(speed(|| {
                xs.iter().fold(0, |n, &x| {
                    out.clear();
                    forgo_lib_num::write_f64(x, &mut out);
                    n + out.len()
                })
            })),
            Some(speed(|| {
                xs.iter().fold(0, |n, &x| {
                    out.clear();
                    out.push_str(ryu.format_finite(x));
                    n + out.len()
                })
            })),
            Some(speed(|| {
                xs.iter().fold(0, |n, &x| {
                    out.clear();
                    out.push_str(zmij.format_finite(x));
                    n + out.len()
                })
            })),
            Some(speed(|| {
                xs.iter()
                    .fold(0, |n, &x| n + lexical_core::write(x, &mut lex).len())
            })),
            None,
            Some(speed(|| {
                xs.iter().fold(0, |n, &x| {
                    out.clear();
                    let _ = write!(out, "{x:?}");
                    n + out.len()
                })
            })),
        ],
    );

    let mut bytes: Vec<u8> = Vec::with_capacity(64);
    row(
        "write f64 onto Vec<u8>",
        &[
            Some(speed(|| {
                xs.iter().fold(0, |n, &x| {
                    bytes.clear();
                    forgo_lib_num::write_f64_bytes(x, &mut bytes);
                    n + bytes.len()
                })
            })),
            Some(speed(|| {
                xs.iter().fold(0, |n, &x| {
                    bytes.clear();
                    bytes.extend_from_slice(ryu.format_finite(x).as_bytes());
                    n + bytes.len()
                })
            })),
            Some(speed(|| {
                xs.iter().fold(0, |n, &x| {
                    bytes.clear();
                    bytes.extend_from_slice(zmij.format_finite(x).as_bytes());
                    n + bytes.len()
                })
            })),
            Some(speed(|| {
                xs.iter().fold(0, |n, &x| {
                    bytes.clear();
                    bytes.extend_from_slice(lexical_core::write(x, &mut lex));
                    n + bytes.len()
                })
            })),
            None,
            None,
        ],
    );

    for (task, texts) in [("parse f64", &texts), ("parse short f64", &short)] {
        let scale = N as f64 / texts.len() as f64;
        let per = |v: f64| Some(v / scale);
        row(
            task,
            &[
                per(speed(|| {
                    texts.iter().fold(0, |n, t| {
                        n ^ forgo_lib_num::parse_f64(t).unwrap().to_bits() as usize
                    })
                })),
                None,
                None,
                per(speed(|| {
                    texts.iter().fold(0, |n, t| {
                        n ^ lexical_core::parse::<f64>(t.as_bytes()).unwrap().to_bits() as usize
                    })
                })),
                None,
                per(speed(|| {
                    texts
                        .iter()
                        .fold(0, |n, t| n ^ t.parse::<f64>().unwrap().to_bits() as usize)
                })),
            ],
        );
    }

    row(
        "write u64 onto String",
        &[
            Some(speed(|| {
                ns.iter().fold(0, |n, &v| {
                    out.clear();
                    forgo_lib_num::write_u64(v, &mut out);
                    n + out.len()
                })
            })),
            None,
            None,
            Some(speed(|| {
                ns.iter()
                    .fold(0, |n, &v| n + lexical_core::write(v, &mut lex).len())
            })),
            Some(speed(|| {
                ns.iter().fold(0, |n, &v| {
                    out.clear();
                    out.push_str(itoa.format(v));
                    n + out.len()
                })
            })),
            Some(speed(|| {
                ns.iter().fold(0, |n, &v| {
                    out.clear();
                    let _ = write!(out, "{v}");
                    n + out.len()
                })
            })),
        ],
    );

    row(
        "write u64 onto Vec<u8>",
        &[
            Some(speed(|| {
                ns.iter().fold(0, |n, &v| {
                    bytes.clear();
                    forgo_lib_num::write_u64_bytes(v, &mut bytes);
                    n + bytes.len()
                })
            })),
            None,
            None,
            Some(speed(|| {
                ns.iter().fold(0, |n, &v| {
                    bytes.clear();
                    bytes.extend_from_slice(lexical_core::write(v, &mut lex));
                    n + bytes.len()
                })
            })),
            Some(speed(|| {
                ns.iter().fold(0, |n, &v| {
                    bytes.clear();
                    bytes.extend_from_slice(itoa.format(v).as_bytes());
                    n + bytes.len()
                })
            })),
            None,
        ],
    );

    row(
        "parse u64",
        &[
            Some(speed(|| {
                ints.iter().fold(0, |n, t| {
                    n ^ forgo_lib_num::integer(t.as_bytes()).unwrap().1 as usize
                })
            })),
            None,
            None,
            Some(speed(|| {
                ints.iter().fold(0, |n, t| {
                    n ^ lexical_core::parse::<u64>(t.as_bytes()).unwrap() as usize
                })
            })),
            None,
            Some(speed(|| {
                ints.iter()
                    .fold(0, |n, t| n ^ t.parse::<u64>().unwrap() as usize)
            })),
        ],
    );
}

//! Before and after: the same measurements with two builds of a `measure`
//! binary (a base commit's and a change's), interleaved so the machine's
//! state affects both alike.
//!
//! ```text
//! ab BEFORE AFTER [--rounds N] [--quick] 'speed|forgo_lib_toml|zed Cargo.lock' ...
//! ```
//!
//! Each measurement is `section|crate|input[|extra]`: the arguments of one
//! `measure` call. Every round runs each measurement once with each
//! binary, alternating which goes first. The report gives each side's
//! median and the change, and says whether it's within the noise (3%).

use crate::child::{self, Outcome, median};
use std::path::PathBuf;
use std::time::Duration;

/// Runs the comparison from the command line; returns the exit code.
pub fn main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut exes = Vec::new();
    let mut specs = Vec::new();
    let mut rounds = 7;
    let mut quick = false;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--rounds" => rounds = it.next().and_then(|n| n.parse().ok()).unwrap_or(rounds),
            "--quick" => quick = true,
            _ if exes.len() < 2 => exes.push(PathBuf::from(a)),
            _ => specs.push(a),
        }
    }
    if exes.len() < 2 || specs.is_empty() {
        eprintln!("usage: ab BEFORE AFTER [--rounds N] [--quick] 'section|crate|input[|extra]'...");
        return 2;
    }
    let timeout = Duration::from_secs(120);
    println!("| measurement | before | after | change |");
    println!("|---|--:|--:|--:|");
    for spec in &specs {
        let mut call: Vec<String> = spec.split('|').map(str::to_string).collect();
        if quick {
            call.push("--quick".into());
        }
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut failure = None;
        for round in 0..rounds {
            let order = if round % 2 == 0 { [0, 1] } else { [1, 0] };
            for side in order {
                match child::run(&exes[side], &call, timeout) {
                    Outcome::Ok(v) if !v.is_empty() => {
                        if side == 0 { &mut before } else { &mut after }.push(v[0]);
                    }
                    other => failure = Some(format!("{other:?}")),
                }
            }
        }
        if let Some(f) = failure {
            println!("| {spec} | — | — | {f} |");
            continue;
        }
        let (b, a) = (
            median(before.iter().copied()),
            median(after.iter().copied()),
        );
        let change = a / b - 1.0;
        let note = if change.abs() < crate::score::TIE {
            " (noise)"
        } else {
            ""
        };
        println!(
            "| {spec} | {} | {} | {:+.1}%{note} |",
            crate::format::sig(b),
            crate::format::sig(a),
            change * 100.0
        );
    }
    println!(
        "\nMedians of {rounds} samples each, alternating which binary goes first. Higher or lower is better depending on the section's unit; a change under {:.0}% is within the noise.",
        crate::score::TIE * 100.0
    );
    0
}

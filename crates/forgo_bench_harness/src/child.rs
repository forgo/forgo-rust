//! Measurements in child processes, and the order they run in.
//!
//! A child prints one line on stdout: `ok <numbers...>`, `wrong <why>`
//! (the crate's result was incorrect, so it isn't timed) or `err <why>`.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What one child measurement gave.
#[derive(Clone, Debug)]
pub enum Outcome {
    Ok(Vec<f64>),
    /// The crate's result was wrong (shown as "wrong").
    Wrong(String),
    /// The crate failed, or doesn't support this (shown as "error" or "—").
    Err(String),
    Timeout,
    Crash(String),
}

/// Child side: report numbers.
pub fn reply_ok(values: &[f64]) {
    let v: Vec<String> = values.iter().map(|x| format!("{x:e}")).collect();
    println!("ok {}", v.join(" "));
}

/// Child side: report a failure. `wrong: ` prefixes mark wrong results.
pub fn reply_err(message: &str) {
    let m = message.replace(['\n', '\r'], " ");
    match m.strip_prefix("wrong: ") {
        Some(w) => println!("wrong {w}"),
        None => println!("err {m}"),
    }
}

/// Runs one child to completion (or until `timeout`) and reads its line.
pub fn run(exe: &PathBuf, args: &[String], timeout: Duration) -> Outcome {
    let mut child = match Command::new(exe)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return Outcome::Crash(format!("spawn {}: {e}", exe.display())),
    };
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Outcome::Timeout;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return Outcome::Crash(e.to_string()),
        }
    };
    let mut out = String::new();
    if let Some(mut o) = child.stdout.take() {
        let _ = o.read_to_string(&mut out);
    }
    let line = out.lines().last().unwrap_or("").trim().to_string();
    if let Some(v) = line.strip_prefix("ok") {
        let nums: Result<Vec<f64>, _> = v.split_whitespace().map(str::parse).collect();
        return match nums {
            Ok(n) => Outcome::Ok(n),
            Err(_) => Outcome::Crash(format!("unreadable reply: {line}")),
        };
    }
    if let Some(w) = line.strip_prefix("wrong ") {
        return Outcome::Wrong(w.to_string());
    }
    if let Some(e) = line.strip_prefix("err ") {
        return Outcome::Err(e.to_string());
    }
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    let tail: String = err.lines().rev().take(3).collect::<Vec<_>>().join(" / ");
    Outcome::Crash(format!("{status}: {tail}"))
}

/// One measurement to repeat: which binary, its arguments, and the group
/// it rotates within (usually the input).
#[derive(Clone, Debug)]
pub struct Job {
    pub krate: String,
    pub input: String,
    pub exe: PathBuf,
    pub args: Vec<String>,
}

/// Every sample of one job.
#[derive(Clone, Debug)]
pub struct Samples {
    pub krate: String,
    pub input: String,
    /// The numbers of each successful sample.
    pub values: Vec<Vec<f64>>,
    /// Why there are no numbers, when there aren't.
    pub failure: Option<String>,
}

/// Runs every job `rounds` times, a fresh process per sample. Within each
/// input, the jobs' order rotates by one every round, so no crate always
/// runs first or last. A job that fails isn't repeated.
pub fn interleave(label: &str, jobs: &[Job], rounds: usize, timeout: Duration) -> Vec<Samples> {
    let mut out: Vec<Samples> = jobs
        .iter()
        .map(|j| Samples {
            krate: j.krate.clone(),
            input: j.input.clone(),
            values: Vec::new(),
            failure: None,
        })
        .collect();
    // Group job indexes by input, keeping first-seen order.
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, j) in jobs.iter().enumerate() {
        match groups.iter_mut().find(|(k, _)| *k == j.input) {
            Some((_, v)) => v.push(i),
            None => groups.push((j.input.clone(), vec![i])),
        }
    }
    for round in 0..rounds {
        eprintln!("  {label}: round {}/{rounds}", round + 1);
        for (_, idx) in &groups {
            let n = idx.len();
            for k in 0..n {
                let i = idx[(k + round) % n];
                if out[i].failure.is_some() {
                    continue;
                }
                match run(&jobs[i].exe, &jobs[i].args, timeout) {
                    Outcome::Ok(v) => out[i].values.push(v),
                    Outcome::Wrong(w) => out[i].failure = Some(format!("wrong: {w}")),
                    Outcome::Err(e) => out[i].failure = Some(e),
                    Outcome::Timeout => {
                        out[i].failure = Some(format!("over {} s", timeout.as_secs()));
                    }
                    Outcome::Crash(c) => out[i].failure = Some(format!("crashed: {c}")),
                }
            }
        }
    }
    out
}

/// The median of each position across samples.
pub fn medians(values: &[Vec<f64>]) -> Vec<f64> {
    let width = values.iter().map(Vec::len).min().unwrap_or(0);
    (0..width)
        .map(|i| median(values.iter().map(|v| v[i])))
        .collect()
}

pub fn median(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = values.into_iter().filter(|x| !x.is_nan()).collect();
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

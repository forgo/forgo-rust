//! The comparison report, as GitHub-flavored markdown.
//!
//! ```text
//! cargo run --release --bin report -- run         # measure, save target/runs/<time>.json
//! cargo run --release --bin report -- render results/*.json > RESULTS.md
//! cargo run --release --bin report -- --quick     # measure once (fewer rounds), print
//! ```
//!
//! `--only load,memory` runs some sections; `render --strict` fails when
//! the runs can't be published (see `forgo_bench_harness::score`);
//! `--no-compliance` skips the compliance half, `--verbose` lists failing
//! cases on stderr.
//!
//! Compliance runs every library in worker subprocesses, one case at a
//! time, so a crash (stack overflow, abort) or hang fails that case only.
//! Every performance number comes from the `measure` and `measure-mem`
//! binaries, a fresh process per sample; this binary schedules them and
//! renders the results.

use forgo_bench_harness::child::{self, Job, Samples};
use forgo_bench_harness::format::{bytes, int, seconds, sig};
use forgo_bench_harness::machine::{self, Machine};
use forgo_bench_harness::runs::{Run, across};
use forgo_bench_harness::score::{self, Better, Reason, Scored, every};
use forgo_bench_harness::table::Grid;
use forgo_bench_harness::{Args, Command as HarnessCommand, probes, sample, sibling};
use forgo_lib_yaml_bench::data::{Data, json_eq, parse_json_many};
use forgo_lib_yaml_bench::inputs::{INPUT_NAMES, input};
use forgo_lib_yaml_bench::libs::edits;
use forgo_lib_yaml_bench::measure::{AGAIN, SHARED};
use forgo_lib_yaml_bench::suite::{
    self, Case, exact_line, first_difference, normalize, parse_test_event,
};
use forgo_lib_yaml_bench::{EVENT_LIBS, LOAD_LIBS, version};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Options and environment
// ---------------------------------------------------------------------------

struct Opts {
    compliance: bool,
    verbose: bool,
}

fn cmd(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

// ---------------------------------------------------------------------------
// Isolation
// ---------------------------------------------------------------------------

enum Outcome<T> {
    Done(T),
    Panicked(String),
    TimedOut,
}

fn isolated<T: Send + 'static>(
    timeout: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Outcome<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
            let _ = tx.send(r);
        })
        .expect("spawn worker thread");
    match rx.recv_timeout(timeout) {
        Ok(Ok(v)) => Outcome::Done(v),
        Ok(Err(p)) => Outcome::Panicked(
            p.downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic".into()),
        ),
        Err(_) => Outcome::TimedOut,
    }
}

// ---------------------------------------------------------------------------
// Compliance: workers
// ---------------------------------------------------------------------------

const CASE_TIMEOUT: Duration = Duration::from_secs(5);

/// `1`, `0`, or `-` (not applicable).
fn flag(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "1",
        Some(false) => "0",
        None => "-",
    }
}

/// What one case produced, as one line: `case <i> <status> <accepted> <a> <b> | detail`.
/// For event parsers `a`/`b` are exact/data events; for loaders JSON/round trip.
fn event_case(lib: usize, case: &Case) -> (Option<bool>, Option<bool>, Option<bool>, String) {
    let l = &EVENT_LIBS[lib];
    let got = (l.events)(&case.yaml);
    let accepted = got.is_ok();
    if case.error {
        let detail = if accepted {
            "accepted invalid input".to_string()
        } else {
            String::new()
        };
        return (Some(accepted), None, None, detail);
    }
    let Some(expected_text) = &case.events else {
        return (Some(accepted), None, None, String::new());
    };
    let expected = parse_test_event(expected_text).expect("readable test.event");
    let got = match got {
        Ok(g) => g,
        Err(e) => {
            return (
                Some(false),
                l.exact.then_some(false),
                Some(false),
                format!("rejected: {e}"),
            );
        }
    };
    let mut detail = String::new();
    let exact = l.exact.then(|| {
        let want: Vec<String> = expected.iter().filter_map(exact_line).collect();
        let have: Vec<String> = got
            .iter()
            .map(|e| exact_line(e).unwrap_or_else(|| format!("{e:?}")))
            .collect();
        let ok = want == have;
        if !ok {
            detail = format!("exact: {}", first_difference(&want, &have));
        }
        ok
    });
    let (want, have) = (normalize(&expected), normalize(&got));
    let data = want == have;
    if !data {
        detail = format!("data: {}", first_difference(&want, &have));
    }
    (Some(true), exact, Some(data), detail)
}

fn load_case(lib: usize, case: &Case) -> (Option<bool>, Option<bool>, Option<bool>, String) {
    let l = &LOAD_LIBS[lib];
    let got = (l.load)(&case.yaml);
    if case.error {
        let detail = if got.is_ok() {
            "accepted invalid input".to_string()
        } else {
            String::new()
        };
        return (Some(got.is_ok()), None, None, detail);
    }
    let docs = match got {
        Ok(d) => d,
        Err(e) => {
            return (
                Some(false),
                case.json.as_ref().map(|_| false),
                l.emit.map(|_| false),
                format!("rejected: {e}"),
            );
        }
    };
    let mut detail = String::new();
    let json = case.json.as_ref().map(|text| {
        let expected = parse_json_many(text).expect("readable in.json");
        let got: Result<Vec<Data>, String> = docs.iter().map(Data::to_json).collect();
        match got {
            Ok(g)
                if g.len() == expected.len()
                    && g.iter().zip(&expected).all(|(a, b)| json_eq(a, b)) =>
            {
                true
            }
            Ok(g) => {
                let show = |v: &[Data]| {
                    v.iter()
                        .map(|d| d.to_string())
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                detail = format!("json: expected {}, got {}", show(&expected), show(&g));
                false
            }
            Err(e) => {
                detail = format!("json: {e}");
                false
            }
        }
    });
    let roundtrip = l.emit.map(|emit| match emit(&case.yaml) {
        Ok(text) => match (l.load)(&text) {
            Ok(again)
                if again.len() == docs.len() && again.iter().zip(&docs).all(|(a, b)| a.same(b)) =>
            {
                true
            }
            Ok(again) => {
                let show = |v: &[Data]| {
                    v.iter()
                        .map(|d| d.to_string())
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                detail = format!(
                    "roundtrip: {} became {} via {text:?}",
                    show(&docs),
                    show(&again)
                );
                false
            }
            Err(e) => {
                detail = format!("roundtrip: output doesn't load ({e}): {text:?}");
                false
            }
        },
        Err(e) => {
            detail = format!("roundtrip: emit failed: {e}");
            false
        }
    });
    (Some(true), json, roundtrip, detail)
}

fn worker(kind: &str, lib: usize, start: usize) {
    std::panic::set_hook(Box::new(|_| {}));
    let cases = suite::discover();
    let stdout = std::io::stdout();
    for (i, case) in cases.into_iter().enumerate().skip(start) {
        {
            let mut out = stdout.lock();
            let _ = writeln!(out, "start {i}");
            let _ = out.flush();
        }
        let id = case.id.clone();
        let kind_owned = kind.to_string();
        let outcome = isolated(CASE_TIMEOUT, move || {
            if kind_owned == "events" {
                event_case(lib, &case)
            } else {
                load_case(lib, &case)
            }
        });
        let line = match outcome {
            Outcome::Done((acc, a, b, detail)) => {
                format!(
                    "case {i} ok {} {} {} | {detail}",
                    flag(acc),
                    flag(a),
                    flag(b)
                )
            }
            Outcome::Panicked(msg) => {
                format!("case {i} panic - - - | panic: {}", msg.replace('\n', " "))
            }
            Outcome::TimedOut => {
                format!("case {i} timeout - - - | timed out after {CASE_TIMEOUT:?}")
            }
        };
        let timed_out = line.contains(" timeout ");
        {
            let mut out = stdout.lock();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
        }
        let _ = id;
        if timed_out {
            // The hung thread can't be stopped; start a fresh process.
            std::process::exit(3);
        }
    }
    std::process::exit(0);
}

// ---------------------------------------------------------------------------
// Compliance: aggregation
// ---------------------------------------------------------------------------

#[derive(Default, Clone)]
struct Score {
    valid_ok: usize,
    invalid_ok: usize,
    /// (passed, applicable)
    a: (usize, usize),
    b: (usize, usize),
    all: usize,
    panics: usize,
    timeouts: usize,
    crashes: usize,
    failures: Vec<(String, String)>,
}

/// Per case: status (`ok`, `panic`, `timeout`, `crash`), accepted, check a,
/// check b (`1`, `0` or `-`), and a detail for failures.
type CaseResult = (String, String, String, String, String);

fn failed(status: &str, detail: &str) -> CaseResult {
    (
        status.into(),
        "-".into(),
        "-".into(),
        "-".into(),
        detail.into(),
    )
}

/// Run a worker process from case `next` on until every case has a
/// result, starting a new process after a crash, or after `idle` without
/// output (a hang). Workers print `start <i>` before each case and
/// `case <i> ...` after it; `parse` reads the rest of that line.
fn collect(
    cases: &[Case],
    idle: Duration,
    spawn: &dyn Fn(usize) -> Command,
    parse: &dyn Fn(&str, &Case) -> Option<CaseResult>,
) -> Vec<Option<CaseResult>> {
    let mut results: Vec<Option<CaseResult>> = vec![None; cases.len()];
    let mut next = 0;
    while next < cases.len() {
        let mut child = spawn(next)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn worker");
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let (mut in_flight, mut hung, mut progressed) = (None, false, false);
        loop {
            match rx.recv_timeout(idle) {
                Ok(line) => {
                    if let Some(i) = line.strip_prefix("start ") {
                        in_flight = i.parse::<usize>().ok();
                        progressed = true;
                    } else if let Some(rest) = line.strip_prefix("case ") {
                        let (i, rest) = rest.split_once(' ').unwrap_or((rest, ""));
                        let i: usize = i.parse().expect("case index");
                        results[i] = Some(
                            parse(rest, &cases[i])
                                .unwrap_or_else(|| failed("crash", "unreadable result")),
                        );
                        in_flight = None;
                        next = i + 1;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    hung = true;
                    let _ = child.kill();
                    break;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let _ = child.wait();
        match in_flight {
            Some(i) => {
                results[i] = Some(if hung {
                    failed("timeout", "no output in time")
                } else {
                    failed("crash", "process crashed")
                });
                next = i + 1;
            }
            None if !progressed && next < cases.len() => {
                // The worker didn't start a case at all: give up on the rest.
                for r in results.iter_mut().skip(next) {
                    *r = Some(failed("crash", "worker failed to start"));
                }
                next = cases.len();
            }
            None => {}
        }
    }
    results
}

/// The fields of a Rust worker's line: `status accepted a b | detail`.
fn parse_worker_line(rest: &str, _: &Case) -> Option<CaseResult> {
    let (head, detail) = rest.split_once(" | ").unwrap_or((rest, ""));
    let f: Vec<&str> = head.split(' ').collect();
    Some((
        f.first()?.to_string(),
        f.get(1)?.to_string(),
        f.get(2)?.to_string(),
        f.get(3)?.to_string(),
        detail.into(),
    ))
}

/// Tally results. `dup` marks valid cases whose mappings repeat a key:
/// YAML 1.2.2 §3.2.1.1 makes that an error a loader may report, so a
/// loader rejecting them passes. For event parsers, `a` is exact events
/// (when `exact`) and `b` data events; for loaders `a` is JSON and `b`
/// the round trip (when `emits`).
fn score(
    events: bool,
    exact: bool,
    emits: bool,
    cases: &[Case],
    dup: &[bool],
    results: Vec<Option<CaseResult>>,
) -> Score {
    let mut s = Score::default();
    for (ci, (case, r)) in cases.iter().zip(results).enumerate() {
        let (status, acc, a, b, detail) = r.unwrap_or_else(|| failed("crash", "no result"));
        let ok = status == "ok";
        match status.as_str() {
            "panic" => s.panics += 1,
            "timeout" => s.timeouts += 1,
            "crash" => s.crashes += 1,
            _ => {}
        }
        let accepted = acc == "1";
        let excused = !events && dup[ci] && ok && !accepted;
        let error_ok = (ok && accepted != case.error) || excused;
        if error_ok {
            if case.error {
                s.invalid_ok += 1;
            } else {
                s.valid_ok += 1;
            }
        }
        // Applicability doesn't depend on the outcome: a crash fails every
        // check that applies to the case.
        let (a_applies, b_applies) = if events {
            (
                !case.error && case.events.is_some() && exact,
                !case.error && case.events.is_some(),
            )
        } else {
            (!case.error && case.json.is_some(), !case.error && emits)
        };
        if a_applies {
            s.a.1 += 1;
            s.a.0 += usize::from(excused || (ok && a == "1"));
        }
        if b_applies {
            s.b.1 += 1;
            s.b.0 += usize::from(excused || (ok && b == "1"));
        }
        // Overall: every applicable check; for event parsers the data-level
        // events stand in for exact events, which not every API can give.
        let all = excused
            || error_ok
                && (case.error
                    || if events {
                        !b_applies || b == "1"
                    } else {
                        (!a_applies || a == "1") && (!b_applies || b == "1")
                    });
        if all {
            s.all += 1;
            if !detail.is_empty() {
                s.failures.push((case.id.clone(), detail));
            }
        } else {
            let detail = if detail.is_empty() {
                format!("{status} accepted={acc}")
            } else {
                detail
            };
            s.failures.push((case.id.clone(), detail));
        }
    }
    s
}

fn run_library(kind: &'static str, lib: usize, cases: &[Case], dup: &[bool]) -> Score {
    let exe = std::env::current_exe().expect("current exe");
    let spawn = |next: usize| {
        let mut c = Command::new(&exe);
        c.args(["--worker", kind, &lib.to_string(), &next.to_string()]);
        c
    };
    // Workers enforce the per-case limit themselves; this only catches a
    // worker that stops responding altogether.
    let results = collect(cases, Duration::from_secs(60), &spawn, &parse_worker_line);
    if kind == "events" {
        score(true, EVENT_LIBS[lib].exact, false, cases, dup, results)
    } else {
        score(
            false,
            false,
            LOAD_LIBS[lib].emit.is_some(),
            cases,
            dup,
            results,
        )
    }
}

fn run_all(kind: &'static str, n: usize, cases: &[Case], dup: &[bool]) -> Vec<Score> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..n)
            .map(|i| scope.spawn(move || run_library(kind, i, cases, dup)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("library run"))
            .collect()
    })
}

// ---------------------------------------------------------------------------
// Compliance: other languages (stretch; installed by other/setup.sh)
// ---------------------------------------------------------------------------

struct OtherLib {
    name: &'static str,
    /// Program and leading arguments; `cases.txt` and the start index follow.
    argv: Vec<String>,
    env: Vec<(String, String)>,
}

fn other_libs() -> Vec<OtherLib> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let dest = root.join("target/other");
    let other = root.join("other");
    let p = |x: std::path::PathBuf| x.to_string_lossy().into_owned();
    let mut libs = Vec::new();
    let python = dest.join("venv/bin/python");
    if python.exists() {
        for (name, lib) in [
            ("PyYAML (Python)", "pyyaml"),
            ("ruamel.yaml (Python)", "ruamel"),
        ] {
            libs.push(OtherLib {
                name,
                argv: vec![
                    p(python.clone()),
                    "-I".into(),
                    p(other.join("py_driver.py")),
                    lib.into(),
                ],
                env: Vec::new(),
            });
        }
    }
    if dest.join("node/node_modules").exists() && cmd("node", &["--version"]).is_some() {
        for (name, lib) in [
            ("yaml (JavaScript)", "yaml"),
            ("js-yaml (JavaScript)", "js-yaml"),
        ] {
            libs.push(OtherLib {
                name,
                argv: vec!["node".into(), p(other.join("js_driver.mjs")), lib.into()],
                env: vec![("NODE_DEPS".into(), p(dest.join("node")))],
            });
        }
    }
    if dest.join("go-driver").exists() {
        libs.push(OtherLib {
            name: "go-yaml (Go)",
            argv: vec![p(dest.join("go-driver"))],
            env: Vec::new(),
        });
    }
    libs
}

fn other_command(l: &OtherLib, cases_file: &std::path::Path, start: usize) -> Command {
    let mut c = Command::new(&l.argv[0]);
    c.args(&l.argv[1..]).arg(cases_file).arg(start.to_string());
    for (k, v) in &l.env {
        c.env(k, v);
    }
    c
}

/// A driver's `{"ok", "docs", "rt", "err"}` line, checked against the case.
fn parse_driver_line(rest: &str, case: &Case) -> Option<CaseResult> {
    let Data::Map(fields) = parse_json_many(rest).ok()?.pop()? else {
        return None;
    };
    let get = |k: &str| {
        fields
            .iter()
            .find(|(kk, _)| matches!(kk, Data::Str(s) if s == k))
            .map(|(_, v)| v)
    };
    let ok = matches!(get("ok"), Some(Data::Bool(true)));
    let mut detail = match get("err") {
        Some(Data::Str(e)) => e.clone(),
        _ => String::new(),
    };
    if !ok {
        let detail = if case.error {
            String::new()
        } else {
            format!("rejected: {detail}")
        };
        return Some(("ok".into(), "0".into(), "-".into(), "-".into(), detail));
    }
    let json = match (&case.json, get("docs")) {
        (Some(text), Some(Data::Seq(docs))) => {
            let expected = parse_json_many(text).ok()?;
            let same = docs.len() == expected.len()
                && docs.iter().zip(&expected).all(|(a, b)| json_eq(a, b));
            if !same && detail.is_empty() {
                let show = |v: &[Data]| {
                    v.iter()
                        .map(|d| d.to_string())
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                detail = format!("json: expected {}, got {}", show(&expected), show(docs));
            }
            if same { "1" } else { "0" }
        }
        _ => "-",
    };
    let rt = match get("rt") {
        Some(Data::Bool(true)) => "1",
        Some(Data::Bool(false)) => "0",
        _ => "-",
    };
    Some(("ok".into(), "1".into(), json.into(), rt.into(), detail))
}

fn other_languages(o: &Opts, cases: &[Case], dup: &[bool]) {
    let libs = other_libs();
    println!("### Other languages\n");
    if libs.is_empty() {
        println!(
            "Not run: install the parsers with `crates/forgo_lib_yaml_bench/other/setup.sh`.\n"
        );
        return;
    }
    let dest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/other");
    let cases_file = dest.join("cases.txt");
    let list: String = cases
        .iter()
        .map(|c| format!("{}\n", c.path.display()))
        .collect();
    std::fs::write(&cases_file, list).expect("write cases.txt");
    let results: Vec<(String, Score)> = std::thread::scope(|scope| {
        let handles: Vec<_> = libs
            .iter()
            .map(|l| {
                let cases_file = &cases_file;
                scope.spawn(move || {
                    let version = other_command(l, cases_file, cases.len())
                        .output()
                        .ok()
                        .and_then(|out| String::from_utf8(out.stdout).ok())
                        .and_then(|t| {
                            t.lines()
                                .find_map(|x| x.strip_prefix("version ").map(str::to_string))
                        })
                        .unwrap_or_else(|| "?".into());
                    let spawn = |next: usize| other_command(l, cases_file, next);
                    let r = collect(cases, CASE_TIMEOUT * 2, &spawn, &parse_driver_line);
                    (version, score(false, false, true, cases, dup, r))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("driver run"))
            .collect()
    });
    let valid = cases.iter().filter(|c| !c.error).count();
    let invalid = cases.len() - valid;
    println!("| library | version | valid | invalid | JSON | round trip | overall |");
    println!("|---|---|--:|--:|--:|--:|--:|");
    let scores: Vec<&Score> = results.iter().map(|(_, s)| s).collect();
    let best = |f: &dyn Fn(&Score) -> usize| scores.iter().map(|s| f(s)).max().unwrap_or(0);
    let (bv, bi, ba, bb, ball) = (
        best(&|s| s.valid_ok),
        best(&|s| s.invalid_ok),
        best(&|s| s.a.0),
        best(&|s| s.b.0),
        best(&|s| s.all),
    );
    for (l, (version, s)) in libs.iter().zip(&results) {
        println!(
            "| {} | {version} | {} | {} | {} | {} | {} |",
            l.name,
            bold_if(frac(s.valid_ok, valid), s.valid_ok == bv),
            bold_if(frac(s.invalid_ok, invalid), s.invalid_ok == bi),
            bold_if(frac(s.a.0, s.a.1), s.a.0 == ba),
            bold_if(frac(s.b.0, s.b.1), s.b.0 == bb),
            bold_if(pct(s.all, cases.len()), s.all == ball),
        );
    }
    println!();
    println!(
        "- The same cases and checks as the Rust loaders, through each library's usual API: PyYAML `safe_load_all` and `safe_dump_all`; ruamel.yaml `YAML()` (round-trip mode); yaml `parseAllDocuments` and `stringify`; js-yaml `loadAll` and `dump`; go-yaml (`go.yaml.in/yaml/v3`) `Decoder` and `Encoder` into `any`."
    );
    println!(
        "- Installed by `other/setup.sh` into `target/other/`. Values typed beyond the YAML 1.2 core schema (timestamps, binary, sets, ordered maps, YAML 1.1 booleans) count as JSON mismatches."
    );
    let names: Vec<&str> = libs.iter().map(|l| l.name).collect();
    let owned: Vec<Score> = results.iter().map(|(_, s)| s.clone()).collect();
    if let Some(n) = robustness_note(&names, &owned) {
        println!(
            "- Errors outside the parser's normal error path, hangs (> {}s) and crashes count as failures: {n}.",
            (CASE_TIMEOUT * 2).as_secs()
        );
    }
    println!();
    if o.verbose {
        for (l, (_, s)) in libs.iter().zip(&results) {
            for (id, d) in &s.failures {
                eprintln!("other  {:<20} {id:<8} {d}", l.name);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Markdown helpers
// ---------------------------------------------------------------------------

fn pct(n: usize, d: usize) -> String {
    if d == 0 {
        "—".into()
    } else {
        format!("{:.1}%", 100.0 * n as f64 / d as f64)
    }
}

fn frac(n: usize, d: usize) -> String {
    if d == 0 {
        "—".into()
    } else {
        format!("{n}/{d}")
    }
}

fn bold_if(s: String, best: bool) -> String {
    if best && s != "—" {
        format!("**{s}**")
    } else {
        s
    }
}

fn robustness_note(names: &[&str], scores: &[Score]) -> Option<String> {
    let parts: Vec<String> = names
        .iter()
        .zip(scores)
        .filter(|(_, s)| s.panics + s.timeouts + s.crashes > 0)
        .map(|(n, s)| {
            let mut bits = Vec::new();
            if s.panics > 0 {
                bits.push(format!("{} panics", s.panics));
            }
            if s.timeouts > 0 {
                bits.push(format!("{} hangs", s.timeouts));
            }
            if s.crashes > 0 {
                bits.push(format!("{} crashes", s.crashes));
            }
            format!("{n} ({})", bits.join(", "))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

fn compliance(o: &Opts) {
    let cases = suite::discover();
    if cases.is_empty() {
        println!(
            "\n> The yaml-test-suite data is missing: run `crates/forgo_lib_yaml/scripts/fetch-yaml-test-suite.sh`.\n"
        );
        return;
    }
    let valid = cases.iter().filter(|c| !c.error).count();
    let invalid = cases.len() - valid;
    let with_json = cases
        .iter()
        .filter(|c| !c.error && c.json.is_some())
        .count();

    println!("## Compliance\n");
    println!(
        "Official [yaml-test-suite](https://github.com/yaml/yaml-test-suite) release `data-2022-01-17`: {} cases, {valid} valid and {invalid} invalid. Every library runs with its default options.\n",
        cases.len()
    );

    // Valid cases whose mappings repeat a key (compared by value, aliases
    // resolved).
    let dup: Vec<bool> = cases
        .iter()
        .map(|c| {
            !c.error
                && forgo_lib_yaml_bench::libs::forgo::load(&c.yaml)
                    .is_ok_and(|docs| docs.iter().any(Data::has_duplicate_keys))
        })
        .collect();
    let dup_ids: Vec<&str> = cases
        .iter()
        .zip(&dup)
        .filter(|(_, d)| **d)
        .map(|(c, _)| c.id.as_str())
        .collect();
    let ev = run_all("events", EVENT_LIBS.len(), &cases, &dup);
    let ld = run_all("load", LOAD_LIBS.len(), &cases, &dup);

    // Event parsers
    println!("### Event parsers\n");
    println!("| library | valid | invalid | events | data events | overall |");
    println!("|---|--:|--:|--:|--:|--:|");
    let best = |f: &dyn Fn(&Score) -> usize, v: &[Score]| v.iter().map(f).max().unwrap_or(0);
    let (bv, bi, ba, bb, ball) = (
        best(&|s| s.valid_ok, &ev),
        best(&|s| s.invalid_ok, &ev),
        best(&|s| s.a.0, &ev),
        best(&|s| s.b.0, &ev),
        best(&|s| s.all, &ev),
    );
    for (l, s) in EVENT_LIBS.iter().zip(&ev) {
        println!(
            "| {} | {} | {} | {} | {} | {} |",
            l.name,
            bold_if(frac(s.valid_ok, valid), s.valid_ok == bv),
            bold_if(frac(s.invalid_ok, invalid), s.invalid_ok == bi),
            bold_if(frac(s.a.0, s.a.1), s.a.0 == ba),
            bold_if(frac(s.b.0, s.b.1), s.b.0 == bb),
            bold_if(pct(s.all, cases.len()), s.all == ball),
        );
    }
    println!();
    println!(
        "- **valid**: valid inputs parsed without error. **invalid**: invalid inputs rejected."
    );
    println!(
        "- **events**: the event stream equals `test.event` exactly. **—**: the event API doesn't report anchor names, flow vs. block, or explicit `---`/`...`."
    );
    println!(
        "- **data events**: the same nodes, anchors, tags, scalar types and values; styles and document markers are ignored."
    );
    println!(
        "- **overall**: share of the {} cases where every applicable check (valid or invalid, then data events) passes.",
        cases.len()
    );
    println!(
        "- granit-parser runs with `emit_anchor_events` on, and its explicit `...` is read from the event's span."
    );
    let names: Vec<&str> = EVENT_LIBS.iter().map(|l| l.name).collect();
    if let Some(n) = robustness_note(&names, &ev) {
        println!(
            "- Panics, hangs (> {}s) and crashes count as failures: {n}.",
            CASE_TIMEOUT.as_secs()
        );
    }
    println!();

    // Loaders
    println!("### Loaders\n");
    println!("| library | valid | invalid | JSON | round trip | overall |");
    println!("|---|--:|--:|--:|--:|--:|");
    let (bv, bi, ba, bb, ball) = (
        best(&|s| s.valid_ok, &ld),
        best(&|s| s.invalid_ok, &ld),
        best(&|s| s.a.0, &ld),
        best(&|s| s.b.0, &ld),
        best(&|s| s.all, &ld),
    );
    for (l, s) in LOAD_LIBS.iter().zip(&ld) {
        println!(
            "| {} | {} | {} | {} | {} | {} |",
            l.name,
            bold_if(frac(s.valid_ok, valid), s.valid_ok == bv),
            bold_if(frac(s.invalid_ok, invalid), s.invalid_ok == bi),
            bold_if(frac(s.a.0, s.a.1), s.a.0 == ba),
            bold_if(frac(s.b.0, s.b.1), s.b.0 == bb),
            bold_if(pct(s.all, cases.len()), s.all == ball),
        );
    }
    println!();
    println!(
        "- **JSON**: the loaded documents equal `in.json` ({with_json} valid cases have one; tags are ignored, numbers compare by value)."
    );
    println!(
        "- **round trip**: load, write with the library's own emitter, load again: the data is unchanged."
    );
    println!(
        "- **overall**: share of the {} cases where every applicable check passes.",
        cases.len()
    );
    println!(
        "- {} repeat a mapping key, which YAML 1.2.2 §3.2.1.1 makes an error a loader may report: rejecting them counts as a pass.",
        dup_ids
            .iter()
            .map(|i| format!("`{i}`"))
            .collect::<Vec<_>>()
            .join(" and ")
    );
    println!(
        "- serde-saphyr skips null documents in multi-document streams (documented), and reads `y` as `true`; granit-parser and serde-saphyr accept three under-indented inputs unless `strict_indentation` is set."
    );
    println!(
        "- noyalib (CST) is noyalib's lossless, format-preserving tree (`noyalib::cst`); it returns a document for streams that hold none (comments only), which fails the JSON check."
    );
    let names: Vec<&str> = LOAD_LIBS.iter().map(|l| l.name).collect();
    if let Some(n) = robustness_note(&names, &ld) {
        println!(
            "- Panics, hangs (> {}s) and crashes count as failures: {n}.",
            CASE_TIMEOUT.as_secs()
        );
    }
    println!();

    other_languages(o, &cases, &dup);

    if o.verbose {
        for (l, s) in EVENT_LIBS.iter().zip(&ev) {
            for (id, d) in &s.failures {
                eprintln!("events {:<15} {id:<8} {d}", l.name);
            }
        }
        for (l, s) in LOAD_LIBS.iter().zip(&ld) {
            for (id, d) in &s.failures {
                eprintln!("load   {:<15} {id:<8} {d}", l.name);
            }
        }
    } else {
        for (kind, scores, names) in [
            (
                "events",
                &ev,
                EVENT_LIBS.iter().map(|l| l.name).collect::<Vec<_>>(),
            ),
            (
                "load",
                &ld,
                LOAD_LIBS.iter().map(|l| l.name).collect::<Vec<_>>(),
            ),
        ] {
            for (n, s) in names.iter().zip(scores.iter()) {
                if *n == "forgo_lib_yaml" {
                    for (id, d) in &s.failures {
                        eprintln!("forgo_lib_yaml {kind} failure {id}: {d}");
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Performance: measured by the `measure` and `measure-mem` binaries
// ---------------------------------------------------------------------------

const FORGO: &str = "forgo_lib_yaml";

fn crate_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn fail(message: impl std::fmt::Display) -> ! {
    eprintln!("report: {message}");
    std::process::exit(1)
}

/// The thread counts scored: all performance cores, and all cores.
fn at_p_and_all(m: &Machine, input: &str) -> bool {
    input.ends_with(&format!("× {}", m.p_cores))
        || input.ends_with(&format!("× {}", m.logical_cpus))
}

fn on_k8s(_: &Machine, input: &str) -> bool {
    input == "k8s"
}

const SCORED: &[Scored] = &[
    Scored {
        section: "events",
        index: 0,
        metric: "Parse to events, MB/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "load",
        index: 0,
        metric: "Load, MB/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "latency",
        index: 3,
        metric: "Latency, p99 µs",
        better: Better::Lower,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "memory",
        index: 0,
        metric: "Allocations",
        better: Better::Lower,
        forgo: FORGO,
        format: int,
        pick: every,
    },
    Scored {
        section: "memory",
        index: 1,
        metric: "Peak heap",
        better: Better::Lower,
        forgo: FORGO,
        format: bytes,
        pick: every,
    },
    Scored {
        section: "memory",
        index: 3,
        metric: "Heap kept by the tree",
        better: Better::Lower,
        forgo: FORGO,
        format: bytes,
        pick: every,
    },
    Scored {
        section: "emit",
        index: 0,
        metric: "Emit, MB/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: on_k8s,
    },
    Scored {
        section: "writeback",
        index: 0,
        metric: "Write back unchanged, MB/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: on_k8s,
    },
    Scored {
        section: "threads",
        index: 0,
        metric: "Threads, separate documents: MB/s in total",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: at_p_and_all,
    },
    Scored {
        section: "shared",
        index: 0,
        metric: "Threads, one shared tree: reads/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: at_p_and_all,
    },
    Scored {
        section: "edit",
        index: 0,
        metric: "Edit and write, µs",
        better: Better::Lower,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "typed",
        index: 0,
        metric: "Typed load (serde), MB/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "typed-memory",
        index: 1,
        metric: "Typed load, peak heap",
        better: Better::Lower,
        forgo: FORGO,
        format: bytes,
        pick: every,
    },
    Scored {
        section: "build",
        index: 0,
        metric: "Clean release build, s",
        better: Better::Lower,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "size",
        index: 0,
        metric: "Binary size (fat LTO, stripped)",
        better: Better::Lower,
        forgo: FORGO,
        format: bytes,
        pick: every,
    },
];

/// Why forgo_lib_yaml ties or loses, where it does. A reason with no input
/// covers every input of its metric.
const REASONS: &[Reason] = &[
    Reason {
        metric: "Parse to events, MB/s",
        input: "long",
        why: "nearly all of it is long runs of text, which both parsers scan eight bytes at a time in safe code",
    },
    Reason {
        metric: "Load, MB/s",
        input: "long",
        why: "as for events: serde-saphyr reads with granit-parser, which scans long runs of text eight bytes at a time as forgo_lib_yaml does",
    },
    Reason {
        metric: "Parse to events, MB/s",
        input: "flow",
        why: "every `{`, `,` and `:` is a token in each scanner; libyaml-safer, a port of libyaml's C, is as fast on dense flow collections",
    },
    Reason {
        metric: "Allocations",
        input: "",
        why: "besides each collection, the tree allocates comments and anchors (to edit and write back byte for byte), and strings that read otherwise than they are written (escapes, folded lines, block scalars); serde-saphyr keeps only data",
    },
    Reason {
        metric: "Peak heap",
        input: "",
        why: "the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values. Strings written as they read share the source, but block, folded and escaped scalars are kept decoded as well: long ones are kept twice. serde-saphyr keeps only the values",
    },
    Reason {
        metric: "Heap kept by the tree",
        input: "deep",
        why: "yaml-edit keeps only the source text, and decodes a value each time it is read; the tree also keeps a node for each of its nested collections (about 9,600), so that reads don't parse",
    },
    Reason {
        metric: "Heap kept by the tree",
        input: "long",
        why: "yaml-edit keeps only the source text, and decodes a value each time it is read; the tree also keeps block, folded and escaped scalars decoded, so that reads don't parse",
    },
    Reason {
        metric: "Heap kept by the tree",
        input: "",
        why: "the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values; serde-saphyr keeps only the values",
    },
    Reason {
        metric: "Typed load, peak heap",
        input: "",
        why: "the peak is mostly the values read (about 3.9 MB for k8s), which every library builds alike",
    },
    Reason {
        metric: "Clean release build, s",
        input: "",
        why: "a full YAML 1.2.2 parser with views, an editor, an emitter and paths; yaml-rust is a smaller parser and emitter",
    },
    Reason {
        metric: "Binary size (fat LTO, stripped)",
        input: "",
        why: "a full YAML 1.2.2 parser with views, an editor, an emitter and paths; yaml-peg is a smaller parser",
    },
];

fn job(
    exe: &Path,
    section: &str,
    lib: &str,
    input: &str,
    label: &str,
    extra: &[String],
    quick: bool,
) -> Job {
    let mut args: Vec<String> = vec![section.into(), lib.into(), input.into()];
    args.extend(extra.iter().cloned());
    if quick {
        args.push("--quick".into());
    }
    Job {
        krate: lib.into(),
        input: label.into(),
        exe: exe.to_path_buf(),
        args,
    }
}

/// Inputs of the thread section: a large stream and a small document.
const THREAD_INPUTS: &[&str] = &["k8s", "1 KB"];
/// Streams for one stream parsed on several threads.
const STREAM_INPUTS: &[&str] = &["k8s", "CI"];
const EDIT_INPUTS: &[&str] = &["1 KB", "k8s"];

fn measure(args: &Args) -> Run {
    let quick = args.quick;
    let mut run = Run::new(FORGO, quick);
    if args.no_wait {
        run.wait = Duration::ZERO;
    }
    machine::keep_awake();
    let (m, mm) = (sibling("measure"), sibling("measure-mem"));
    for exe in [&m, &mm] {
        if !exe.exists() {
            fail(format!(
                "{} is missing: build every binary first (cargo build --release)",
                exe.display()
            ));
        }
    }
    let rounds = if quick { 3 } else { 7 };
    let timeout = Duration::from_secs(120);
    let threads = sample::thread_counts(run.machine.p_cores, run.machine.logical_cpus);
    let loads: Vec<&str> = LOAD_LIBS.iter().map(|l| l.name).collect();
    let inputs: Vec<&str> = INPUT_NAMES.to_vec();

    if args.wants("events") {
        run.section("events", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs[..5] {
                for l in EVENT_LIBS {
                    jobs.push(job(&m, "events", l.name, input, input, &[], quick));
                }
            }
            child::interleave("events", &jobs, rounds, timeout)
        });
    }
    if args.wants("load") {
        run.section("load", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for l in &loads {
                    jobs.push(job(&m, "load", l, input, input, &[], quick));
                    if *l == FORGO {
                        jobs.push(job(&m, "load", AGAIN, input, input, &[], quick));
                    }
                }
            }
            child::interleave("load", &jobs, rounds, timeout)
        });
    }
    if args.wants("latency") {
        run.section("latency", 2.0, || {
            let jobs: Vec<Job> = loads
                .iter()
                .map(|l| job(&m, "latency", l, "1 KB", "1 KB", &[], quick))
                .collect();
            child::interleave("latency", &jobs, if quick { 1 } else { 2 }, timeout)
        });
    }
    if args.wants("memory") {
        run.section("memory", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for l in &loads {
                    jobs.push(job(&mm, "memory", l, input, input, &[], quick));
                }
            }
            child::interleave("memory", &jobs, if quick { 1 } else { 3 }, timeout)
        });
    }
    if args.wants("emit") {
        run.section("emit", 2.0, || {
            let jobs: Vec<Job> = LOAD_LIBS
                .iter()
                .filter(|l| !l.lossless && l.emitter.is_some())
                .map(|l| job(&m, "emit", l.name, "k8s", "k8s", &[], quick))
                .collect();
            child::interleave("emit", &jobs, rounds, timeout)
        });
        run.section("writeback", 2.0, || {
            let mut jobs = vec![job(&m, "writeback", FORGO, "k8s", "k8s", &[], quick)];
            for l in LOAD_LIBS.iter().filter(|l| l.lossless) {
                jobs.push(job(&m, "writeback", l.name, "k8s", "k8s", &[], quick));
            }
            child::interleave("writeback", &jobs, rounds, timeout)
        });
    }
    if args.wants("threads") {
        run.section("threads", 1.0, || {
            let mut jobs = Vec::new();
            for input in THREAD_INPUTS {
                for &t in &threads {
                    let label = format!("{input} × {t}");
                    for l in &loads {
                        jobs.push(job(
                            &m,
                            "threads",
                            l,
                            input,
                            &label,
                            &[t.to_string()],
                            quick,
                        ));
                    }
                }
            }
            child::interleave("threads", &jobs, if quick { 1 } else { 3 }, timeout)
        });
    }
    if args.wants("stream") {
        run.section("stream", 1.0, || {
            let mut jobs = Vec::new();
            for input in STREAM_INPUTS {
                for &t in &threads {
                    let label = format!("{input} × {t}");
                    jobs.push(job(
                        &m,
                        "stream",
                        FORGO,
                        input,
                        &label,
                        &[t.to_string()],
                        quick,
                    ));
                }
            }
            child::interleave("stream", &jobs, if quick { 1 } else { 3 }, timeout)
        });
    }
    if args.wants("shared") {
        run.section("shared", 1.0, || {
            let mut jobs = Vec::new();
            for &t in &threads {
                let label = format!("k8s × {t}");
                for l in SHARED {
                    jobs.push(job(&m, "shared", l, "k8s", &label, &[t.to_string()], quick));
                }
            }
            child::interleave("shared", &jobs, if quick { 1 } else { 3 }, timeout)
        });
    }
    if args.wants("edit") {
        run.section("edit", 2.0, || {
            let mut jobs = Vec::new();
            for input in EDIT_INPUTS {
                for e in edits::EDITORS {
                    jobs.push(job(&m, "edit", e, input, input, &[], quick));
                }
            }
            child::interleave("edit", &jobs, rounds, timeout)
        });
    }
    if args.wants("typed") {
        use forgo_lib_yaml_bench::typed;
        run.section("typed", 2.0, || {
            let mut jobs = Vec::new();
            for input in typed::INPUTS {
                for lib in typed::LOADERS {
                    jobs.push(job(&m, "typed", lib, input, input, &[], quick));
                }
            }
            child::interleave("typed", &jobs, rounds, timeout)
        });
        run.section("typed-memory", 2.0, || {
            let mut jobs = Vec::new();
            for input in typed::INPUTS {
                for lib in typed::LOADERS {
                    jobs.push(job(&mm, "typed-memory", lib, input, input, &[], quick));
                }
            }
            child::interleave("typed-memory", &jobs, 1, timeout)
        });
    }
    if (!quick && args.only.is_empty()) || args.only.iter().any(|s| s == "build") {
        let (times, sizes) = build(quick);
        run.section("build", 2.0, || times);
        run.section("size", 99.0, || sizes);
    }
    run
}

// ---------------------------------------------------------------------------
// Builds
// ---------------------------------------------------------------------------

fn probe(id: &str, dependencies: &str, body: &str) -> probes::Probe {
    probes::Probe {
        id: id.into(),
        name: id.into(),
        dependencies: dependencies.into(),
        main: format!(
            "fn main() {{\n    let path = std::env::args().nth(1).expect(\"a file\");\n    let text = std::fs::read_to_string(path).expect(\"readable\");\n{body}\n}}\n"
        ),
    }
}

/// Load, then print the length of the tree's `Debug` text (which reads
/// every value), with each crate's default features. Event-only parsers
/// aren't built.
fn probe_list() -> Vec<probes::Probe> {
    let forgo = crate_dir().join("../forgo_lib_yaml");
    let forgo = forgo.canonicalize().unwrap_or(forgo);
    let debug = |expr: &str| {
        format!("    let v = {expr};\n    println!(\"{{}}\", format!(\"{{v:?}}\").len());")
    };
    let serde_family = |krate: &str, version: &str, module: &str| {
        probe(
            krate,
            &format!("{krate} = \"={version}\""),
            &debug(&format!(
                "{module}::from_str::<{module}::Value>(&text).expect(\"valid\")"
            )),
        )
    };
    vec![
        probe(
            FORGO,
            &format!(
                "forgo_lib_yaml = {{ path = {:?} }}",
                forgo.display().to_string()
            ),
            &debug("forgo_lib_yaml::Stream::parse(&text).expect(\"valid\")"),
        ),
        serde_family("serde_yaml", "0.9.34", "serde_yaml"),
        serde_family("serde_yaml_ng", "0.10.0", "serde_yaml_ng"),
        serde_family("serde_norway", "0.9.42", "serde_norway"),
        serde_family("yaml_serde", "0.10.7", "yaml_serde"),
        probe(
            "serde-saphyr",
            "serde-saphyr = \"=2.2.0\"\nserde_json = \"1\"",
            &debug("serde_saphyr::from_str::<serde_json::Value>(&text).expect(\"valid\")"),
        ),
        probe(
            "noyalib",
            "noyalib = \"=0.0.63\"",
            &debug("noyalib::from_str::<noyalib::Value>(&text).expect(\"valid\")"),
        ),
        probe(
            "saphyr",
            "saphyr = \"=0.4.0\"",
            &format!(
                "    use saphyr::LoadableYamlNode as _;\n{}",
                debug("saphyr::Yaml::load_from_str(&text).expect(\"valid\")")
            ),
        ),
        probe(
            "yaml-rust2",
            "yaml-rust2 = \"=0.13.2\"",
            &debug("yaml_rust2::YamlLoader::load_from_str(&text).expect(\"valid\")"),
        ),
        probe(
            "yaml-rust",
            "yaml-rust = \"=0.4.5\"",
            &debug("yaml_rust::YamlLoader::load_from_str(&text).expect(\"valid\")"),
        ),
        probe(
            "yaml-edit",
            "yaml-edit = \"=0.3.6\"",
            &debug("text.parse::<yaml_edit::YamlFile>().expect(\"valid\")"),
        ),
        probe(
            "rust-yaml",
            "rust-yaml = \"=1.1.0\"",
            &debug("rust_yaml::Yaml::new().load_all_str(&text).expect(\"valid\")"),
        ),
        probe(
            "yaml-peg",
            "yaml-peg = \"=1.0.9\"",
            &debug("yaml_peg::parse::<yaml_peg::repr::RcRepr>(&text).expect(\"valid\")"),
        ),
    ]
}

fn build(quick: bool) -> (Vec<Samples>, Vec<Samples>) {
    eprintln!("build: probes");
    let root = crate_dir().join("target/probes");
    let lockfile = crate_dir().join("Cargo.lock");
    let repeats = if quick { 1 } else { 5 };
    let base = probes::baseline();
    let base_dir = probes::prepare(&root, &base, &lockfile).unwrap_or_else(|e| fail(e));
    let base_size = probes::size(&base_dir, &base.id, "size").unwrap_or_else(|e| fail(e));
    let base_size_z = probes::size(&base_dir, &base.id, "size-z").unwrap_or_else(|e| fail(e));
    let sample_of = |krate: &str, input: &str, r: Result<Vec<f64>, String>| match r {
        Ok(v) => Samples {
            krate: krate.into(),
            input: input.into(),
            values: vec![v],
            failure: None,
        },
        Err(e) => Samples {
            krate: krate.into(),
            input: input.into(),
            values: Vec::new(),
            failure: Some(e),
        },
    };
    let (mut times, mut sizes) = (Vec::new(), Vec::new());
    for p in probe_list() {
        eprintln!("  {}", p.name);
        let dir = match probes::prepare(&root, &p, &lockfile) {
            Ok(d) => d,
            Err(e) => {
                times.push(sample_of(&p.name, "clean build", Err(e.clone())));
                sizes.push(sample_of(&p.name, "binary", Err(e)));
                continue;
            }
        };
        times.push(sample_of(
            &p.name,
            "clean build",
            probes::build_times(&dir, &p.id, repeats),
        ));
        let size = probes::size(&dir, &p.id, "size").and_then(|s| {
            let z = probes::size(&dir, &p.id, "size-z")?;
            Ok(vec![s - base_size, z - base_size_z, s, z])
        });
        sizes.push(sample_of(&p.name, "binary", size));
    }
    (times, sizes)
}

// ---------------------------------------------------------------------------
// The report
// ---------------------------------------------------------------------------

fn render(runs: &[Run], strict: bool, o: &Opts) {
    let rows = score::rows(runs, SCORED, REASONS, FORGO);
    let problems = score::problems(runs, &rows, Some(("load", FORGO, AGAIN)));
    if strict && !problems.is_empty() {
        for p in &problems {
            eprintln!("- {p}");
        }
        fail(format!(
            "{} problem(s): these runs can't be published",
            problems.len()
        ));
    }
    let first = &runs[0];
    println!("# YAML libraries for Rust: compliance and performance\n");
    println!(
        "Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_yaml_bench` from {} saved run{} ([`results/`](results)), on {} ({} performance and {} efficiency cores, {:.0} GiB), {}, {} profile, commit `{}`.\n",
        runs.len(),
        if runs.len() == 1 { "" } else { "s" },
        if first.machine.model.is_empty() {
            &first.machine.cpu
        } else {
            &first.machine.model
        },
        first.machine.p_cores,
        first.machine.e_cores,
        first.machine.memory_gib,
        first.machine.rustc,
        first.profile,
        first.commit,
    );
    println!("## Scoreboard\n");
    println!(
        "forgo_lib_yaml against the best other library on each measurement: {}. A win is at least {:.0}% better in every run; a loss at least {:.0}% worse in the median run; anything between is a tie. Every tie and loss says why.\n",
        score::tally(&rows),
        score::TIE * 100.0,
        score::TIE * 100.0
    );
    print!("{}", score::render(&rows, FORGO));
    if !problems.is_empty() {
        println!("\n**Not yet publishable:**\n");
        for p in &problems {
            println!("- {p}");
        }
    }
    println!();
    libraries();
    if o.compliance {
        compliance(o);
    }
    events_and_loads(runs);
    latency(runs);
    memory(runs);
    emitting(runs);
    threads(runs);
    shared(runs);
    stream(runs);
    editing(runs);
    typed(runs);
    builds(runs);
    method(runs);
}

fn libraries() {
    println!("## Libraries\n");
    println!("| library | version | parser | events | tree |");
    println!("|---|---|---|:-:|---|");
    let mut seen = Vec::new();
    for l in LOAD_LIBS {
        let ev = EVENT_LIBS
            .iter()
            .any(|e| e.krate == l.krate || (l.krate == "saphyr" && e.krate == "saphyr-parser"));
        println!(
            "| {} | {} | {} | {} | {} |",
            l.name,
            version(l.krate),
            engine(l.krate),
            if ev { "✓" } else { "" },
            l.tree
        );
        seen.push(l.krate);
    }
    for e in EVENT_LIBS {
        if !seen.contains(&e.krate) && e.krate != "saphyr-parser" {
            println!(
                "| {} | {} | {} | ✓ | |",
                e.name,
                version(e.krate),
                engine(e.krate)
            );
        }
    }
    println!();
}

fn has(runs: &[Run], section: &str) -> bool {
    runs[0].sections.iter().any(|s| s.name == section)
}

fn not_measured(title: &str) {
    println!("## {title}\n\nNot measured in these runs.\n");
}

fn grid(
    runs: &[Run],
    section: &str,
    index: usize,
    inputs: Vec<String>,
    better: Better,
    format: fn(f64) -> String,
) -> String {
    Grid {
        section,
        index,
        crates: runs[0].crates(section),
        inputs,
        titles: None,
        better,
        format,
    }
    .render(runs)
}

fn events_and_loads(runs: &[Run]) {
    println!("## Speed\n");
    println!("The inputs:\n");
    println!("| input | size | content |");
    println!("|---|--:|---|");
    for name in INPUT_NAMES {
        if let Some(i) = input(name) {
            println!(
                "| {} | {} | {} |",
                i.name,
                bytes(i.text.len() as f64),
                i.about
            );
        }
    }
    println!();
    let five: Vec<String> = INPUT_NAMES[..5].iter().map(|s| s.to_string()).collect();
    let all: Vec<String> = INPUT_NAMES.iter().map(|s| s.to_string()).collect();
    if has(runs, "events") {
        println!("### Parse to events, MB/s (higher is better)\n");
        print!("{}", grid(runs, "events", 0, five, Better::Higher, sig));
        println!();
    }
    if has(runs, "load") {
        println!("### Load into the library's tree, MB/s (higher is better)\n");
        println!("forgo_lib_yaml is timed twice (\"again\"), as a check on the measurement.\n");
        print!("{}", grid(runs, "load", 0, all, Better::Higher, sig));
        println!(
            "\nserde-saphyr and noyalib stop at 1,024 and 1,000 documents by default (serde-saphyr also at depth 64); these runs lift those limits. Trees differ: forgo_lib_yaml's also keeps comments, styles and source spans; serde-saphyr has no tree type and loads into a minimal generic serde value.\n"
        );
    }
}

fn latency(runs: &[Run]) {
    if !has(runs, "latency") {
        return not_measured("Latency");
    }
    println!("## Latency\n");
    println!(
        "Single loads of the 1 KB document, each timed on its own: µs at each percentile of {} loads, and the first load in a fresh process (cold). Lower is better.\n",
        if runs[0].quick { "5,000" } else { "50,000" }
    );
    let titles = ["cold", "p50", "p90", "p99", "p99.9"];
    println!("| Library | {} |", titles.join(" | "));
    println!("|---|{}", "--:|".repeat(titles.len()));
    for c in runs[0].crates("latency") {
        let cells: Vec<String> = (0..titles.len())
            .map(|i| across(runs, "latency", &c, "1 KB", i).map_or("—".into(), sig))
            .collect();
        println!("| {c} | {} |", cells.join(" | "));
    }
    println!();
}

/// A memory table: title, value index, format, what it shows.
type MemoryTable = (&'static str, usize, fn(f64) -> String, &'static str);

fn memory(runs: &[Run]) {
    if !has(runs, "memory") {
        return not_measured("Memory");
    }
    println!("## Memory\n");
    println!(
        "Loading each input once and holding the tree, counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is). Lower is better.\n"
    );
    let all: Vec<String> = INPUT_NAMES.iter().map(|s| s.to_string()).collect();
    let tables: [MemoryTable; 5] = [
        ("Allocations", 0, int, "including reallocations"),
        (
            "Peak heap",
            1,
            bytes,
            "the most held at once, in bytes requested",
        ),
        (
            "Peak heap, as reserved",
            2,
            bytes,
            "the same in the system allocator's size classes",
        ),
        (
            "Heap kept by the tree",
            3,
            bytes,
            "what the loaded tree holds",
        ),
        (
            "Page faults per load",
            4,
            sig,
            "minor faults per load, in a steady state",
        ),
    ];
    for (title, index, format, about) in tables {
        println!("**{title}** ({about}):\n");
        print!(
            "{}",
            grid(runs, "memory", index, all.clone(), Better::Lower, format)
        );
        println!();
    }
}

fn emitting(runs: &[Run]) {
    if !has(runs, "emit") {
        return not_measured("Writing YAML");
    }
    println!("## Writing YAML\n");
    println!(
        "Rendering the loaded k8s tree as YAML with the library's own emitter, MB of output per second (higher is better). forgo_lib_yaml's documents are reformatted first, so it renders every node.\n"
    );
    print!(
        "{}",
        grid(runs, "emit", 0, vec!["k8s".into()], Better::Higher, sig)
    );
    println!(
        "\n**Write back** an untouched loaded tree as its source text: a lossless tree's only way of writing, so it is compared separately. MB/s, higher is better.\n"
    );
    print!(
        "{}",
        grid(
            runs,
            "writeback",
            0,
            vec!["k8s".into()],
            Better::Higher,
            sig
        )
    );
    println!();
}

/// Thread counts measured, from a section's input labels.
fn thread_columns(runs: &[Run], section: &str, input: &str) -> Vec<(String, usize)> {
    runs[0]
        .inputs(section)
        .into_iter()
        .filter_map(|label| {
            let (i, t) = label.rsplit_once(" × ")?;
            if i != input {
                return None;
            }
            Some((label.clone(), t.parse().ok()?))
        })
        .collect()
}

fn thread_titles(cols: &[(String, usize)]) -> Vec<String> {
    cols.iter()
        .map(|(_, t)| {
            if *t == 1 {
                "1 thread".into()
            } else {
                format!("{t} threads")
            }
        })
        .collect()
}

fn threads(runs: &[Run]) {
    if !has(runs, "threads") {
        return not_measured("Threads: separate documents");
    }
    let m = &runs[0].machine;
    println!("## Threads: separate documents\n");
    println!(
        "Each thread loads its own copy of the input in a loop; MB/s summed over the threads, higher is better. This machine has {} performance and {} efficiency cores. The last column is the speed-up from one thread to all of them.\n",
        m.p_cores, m.e_cores
    );
    for input in THREAD_INPUTS {
        let cols = thread_columns(runs, "threads", input);
        if cols.is_empty() {
            continue;
        }
        println!("**{input}:**\n");
        println!(
            "| Library | {} | Speed-up |",
            thread_titles(&cols).join(" | ")
        );
        println!("|---|{}--:|", "--:|".repeat(cols.len()));
        for c in runs[0].crates("threads") {
            let vals: Vec<Option<f64>> = cols
                .iter()
                .map(|(l, _)| across(runs, "threads", &c, l, 0))
                .collect();
            let cells: Vec<String> = vals.iter().map(|v| v.map_or("—".into(), sig)).collect();
            let speedup = match (
                vals.first().copied().flatten(),
                vals.last().copied().flatten(),
            ) {
                (Some(one), Some(all)) => format!("{:.1}×", all / one),
                _ => "—".into(),
            };
            println!("| {c} | {} | {speedup} |", cells.join(" | "));
        }
        println!();
    }
}

fn stream(runs: &[Run]) {
    if !has(runs, "stream") {
        return not_measured("Threads: one stream");
    }
    let m = &runs[0].machine;
    println!("## Threads: one stream\n");
    println!(
        "One multi-document stream parsed on several threads (`ParseOptions::with_threads`): forgo_lib_yaml cuts it before document markers and parses the pieces at once, with the same result as on one thread. No other library does this. MB/s of one stream's text, higher is better; dropping the documents (on one thread) is included. This machine has {} performance and {} efficiency cores.\n",
        m.p_cores, m.e_cores
    );
    println!(
        "| Input | {} | Speed-up |",
        thread_titles(&thread_columns(runs, "stream", STREAM_INPUTS[0])).join(" | ")
    );
    let cols = thread_columns(runs, "stream", STREAM_INPUTS[0]);
    println!("|---|{}--:|", "--:|".repeat(cols.len()));
    for input in STREAM_INPUTS {
        let cols = thread_columns(runs, "stream", input);
        let vals: Vec<Option<f64>> = cols
            .iter()
            .map(|(l, _)| across(runs, "stream", FORGO, l, 0))
            .collect();
        let cells: Vec<String> = vals.iter().map(|v| v.map_or("—".into(), sig)).collect();
        let speedup = match (
            vals.first().copied().flatten(),
            vals.iter().flatten().copied().reduce(f64::max),
        ) {
            (Some(one), Some(best)) => format!("{:.1}×", best / one),
            _ => "—".into(),
        };
        println!("| {input} | {} | {speedup} |", cells.join(" | "));
    }
    println!();
}

fn shared(runs: &[Run]) {
    if !has(runs, "shared") {
        return not_measured("Threads: one shared tree");
    }
    println!("## Threads: one shared tree\n");
    println!(
        "The k8s input is loaded once, then every thread reads every value of that one tree in a loop: reads per second summed over the threads, higher is better. Libraries whose tree is read value by value here: {}.\n",
        SHARED.join(", ")
    );
    let cols = thread_columns(runs, "shared", "k8s");
    print!(
        "{}",
        Grid {
            section: "shared",
            index: 0,
            crates: runs[0].crates("shared"),
            inputs: cols.iter().map(|(l, _)| l.clone()).collect(),
            titles: Some(thread_titles(&cols)),
            better: Better::Higher,
            format: sig,
        }
        .render(runs)
    );
    println!();
}

fn editing(runs: &[Run]) {
    if !has(runs, "edit") {
        return not_measured("Editing");
    }
    println!("## Editing\n");
    println!(
        "Parse, make five edits, and write the text back, keeping everything else as it was: set `spec.replicas`, add a label to a flow mapping, remove `metadata.annotations`, and append to a flow sequence and to a block sequence. On the 1 KB document, and on document 400 of the k8s stream (the other 799 must come out unchanged). µs, lower is better. Every library's output is checked before it is timed.\n"
    );
    let inputs: Vec<String> = EDIT_INPUTS.iter().map(|s| s.to_string()).collect();
    print!("{}", grid(runs, "edit", 0, inputs, Better::Lower, sig));
    println!();
}

fn typed(runs: &[Run]) {
    if !has(runs, "typed") {
        return not_measured("Typed loads");
    }
    use forgo_lib_yaml_bench::typed;
    println!("## Typed loads\n");
    println!(
        "Reading the k8s and CI streams into Rust types through serde (`src/typed.rs`: Kubernetes Deployments, and GitHub Actions workflows whose jobs share settings through a `<<` merge key). Every library's values are checked against forgo_lib_yaml's before it is timed; a library that can't read them correctly shows its error instead. MB/s, higher is better. forgo_lib_yaml reads straight from the parser's events (`from_str_all`); \"(document)\" parses a `Stream` first and reads each document (`from_document`).\n"
    );
    let inputs: Vec<String> = typed::INPUTS.iter().map(|s| s.to_string()).collect();
    print!(
        "{}",
        grid(runs, "typed", 0, inputs.clone(), Better::Higher, sig)
    );
    if has(runs, "typed-memory") {
        for (title, index, format) in [
            ("Allocations", 0, int as fn(f64) -> String),
            ("Peak heap", 1, bytes),
        ] {
            println!("\n**{title}** for one typed load:\n");
            print!(
                "{}",
                grid(
                    runs,
                    "typed-memory",
                    index,
                    inputs.clone(),
                    Better::Lower,
                    format
                )
            );
        }
    }
    println!();
}

fn builds(runs: &[Run]) {
    if !has(runs, "build") {
        return not_measured("Build time and binary size");
    }
    println!("## Build time and binary size\n");
    println!(
        "A small program per crate (read a file, load it, print the length of the tree's `Debug` text), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of {}), release with one job (`-j1`, close to the total work), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = \"z\"`, minus the same program with the standard library only. serde-saphyr loads into `serde_json::Value`, which is included.\n",
        if runs[0].quick { 1 } else { 5 }
    );
    println!(
        "| Crate | release | release, `-j1` | check | debug | size | size, `opt-level = \"z\"` |"
    );
    println!("|---|--:|--:|--:|--:|--:|--:|");
    for c in runs[0].crates("build") {
        let t = |i| across(runs, "build", &c, "clean build", i).map_or("—".into(), seconds);
        let s = |i| across(runs, "size", &c, "binary", i).map_or("—".into(), bytes);
        println!(
            "| {c} | {} | {} | {} | {} | {} | {} |",
            t(0),
            t(1),
            t(2),
            t(3),
            s(0),
            s(1)
        );
    }
    println!();
}

fn method(runs: &[Run]) {
    println!("## How this is measured\n");
    println!(
        "- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one library on one input. Within an input the libraries' order rotates every round; each cell is the median of its samples (7 rounds; 3 for memory and threads, 2 for latency; fewer with `--quick`)."
    );
    println!(
        "- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window."
    );
    println!(
        "- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for the thread sections), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`."
    );
    println!(
        "- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_yaml is also timed against itself: a spread over 3% makes the runs unpublishable."
    );
    println!(
        "- **The build.** A pinned toolchain (`rust-toolchain.toml`) and Cargo's release profile written out (`Cargo.toml`); `--profile release-lto` builds everything with fat LTO, to check the ranking doesn't depend on it."
    );
    println!("\nThe runs:\n");
    println!("| Started (UTC) | Commit | Profile | Seconds | Load at start of each section |");
    println!("|---|---|---|--:|---|");
    for r in runs {
        let loads: Vec<String> = r
            .sections
            .iter()
            .map(|s| format!("{} {:.1}", s.name, s.before.load[0]))
            .collect();
        println!(
            "| {} | `{}`{} | {}{} | {:.0} | {} |",
            r.started,
            r.commit,
            if r.dirty {
                " (uncommitted changes)"
            } else {
                ""
            },
            r.profile,
            if r.quick { ", quick" } else { "" },
            r.seconds,
            loads.join(", ")
        );
    }
    println!();
}

fn main() {
    let raw: Vec<String> = std::env::args().collect();
    if raw.get(1).map(String::as_str) == Some("--worker") {
        let lib: usize = raw[3].parse().expect("library index");
        let start: usize = raw[4].parse().expect("start case");
        worker(&raw[2], lib, start);
        return;
    }
    let args = Args::parse();
    let o = Opts {
        compliance: !args.extra.iter().any(|a| a == "--no-compliance"),
        verbose: args.extra.iter().any(|a| a == "--verbose"),
    };
    let runs_dir = crate_dir().join("target/runs");
    match args.command {
        HarnessCommand::Run => {
            let mut run = measure(&args);
            let path = run.save(&runs_dir).unwrap_or_else(|e| fail(e));
            eprintln!("saved {}", path.display());
        }
        HarnessCommand::Render => {
            if args.files.is_empty() {
                fail("render: name the saved runs (e.g. results/*.json)");
            }
            let runs: Vec<Run> = args
                .files
                .iter()
                .map(|f| Run::load(f).unwrap_or_else(|e| fail(e)))
                .collect();
            render(&runs, args.strict, &o);
        }
        HarnessCommand::RunAndRender => {
            let mut run = measure(&args);
            let path = run.save(&runs_dir).unwrap_or_else(|e| fail(e));
            eprintln!("saved {}", path.display());
            render(&[run], false, &o);
        }
    }
}

/// The parser a library is built on.
fn engine(krate: &str) -> &'static str {
    match krate {
        "serde_yaml" | "serde_yaml_ng" | "serde_norway" | "yaml_serde" | "unsafe-libyaml" => {
            "libyaml (C, transpiled)"
        }
        "libyaml-safer" => "libyaml, ported to safe Rust",
        "serde-saphyr" | "granit-parser" => "granit-parser (saphyr fork)",
        "saphyr" | "saphyr-parser" => "saphyr-parser (yaml-rust2 fork)",
        "yaml-rust2" => "own (yaml-rust fork)",
        _ => "own",
    }
}

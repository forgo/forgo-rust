//! The comparison report, as GitHub-flavored markdown.
//!
//! ```text
//! scripts/fetch-inputs.sh                         # the standard files, once
//! cargo run --release --bin report -- run         # measure, save target/runs/<time>.json
//! cargo run --release --bin report -- render results/*.json > RESULTS.md
//! cargo run --release --bin report -- --quick     # measure once (fewer rounds), print
//! ```
//!
//! `--only speed,memory` runs some sections; `render --strict` fails when
//! the runs can't be published (see `forgo_bench_harness::score`). The
//! compliance section needs JSONTestSuite, fetched by
//! crates/forgo_lib_json/scripts/fetch-json-test-suite.sh.
//!
//! Every number comes from the `measure` and `measure-mem` binaries, a fresh
//! process per sample; this binary schedules them and renders the results.

use forgo_bench_harness::child::{self, Job, Samples};
use forgo_bench_harness::format::{bytes, int, seconds, sig};
use forgo_bench_harness::machine::{self, Machine};
use forgo_bench_harness::runs::{Run, across};
use forgo_bench_harness::score::{self, Better, Reason, Scored, every};
use forgo_bench_harness::table::Grid;
use forgo_bench_harness::{Args, Command, probes, sample, sibling};
use forgo_lib_json_bench::measure::{AGAIN, EDITORS, JSONC, LINE_READERS, TREE_WRITERS, WRITERS};
use forgo_lib_json_bench::{CONTENDERS, INPUTS, item, typed};
use std::path::{Path, PathBuf};
use std::time::Duration;

const FORGO: &str = "forgo_lib_json";

fn crate_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn fail(message: impl std::fmt::Display) -> ! {
    eprintln!("report: {message}");
    std::process::exit(1)
}

fn count(n: usize) -> String {
    int(n as f64)
}

// ---------------------------------------------------------------------------
// What is scored
// ---------------------------------------------------------------------------

/// The thread counts scored: all performance cores, and all cores.
fn at_p_and_all(m: &Machine, input: &str) -> bool {
    input.ends_with(&format!("× {}", m.p_cores))
        || input.ends_with(&format!("× {}", m.logical_cpus))
}

const SCORED: &[Scored] = &[
    Scored {
        section: "speed",
        index: 0,
        metric: "Parse and read every value, MB/s",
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
        metric: "Heap kept by the result",
        better: Better::Lower,
        forgo: FORGO,
        format: bytes,
        pick: every,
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
        metric: "Threads, one shared document: reads/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: at_p_and_all,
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
        section: "write",
        index: 0,
        metric: "Write typed values (serde), MB/s",
        better: Better::Higher,
        forgo: "forgo_lib_json (serde)",
        format: sig,
        pick: every,
    },
    Scored {
        section: "write-tree",
        index: 0,
        metric: "Write a parsed tree, MB/s",
        better: Better::Higher,
        forgo: "forgo_lib_json (Document)",
        format: sig,
        pick: every,
    },
    Scored {
        section: "edit",
        index: 0,
        metric: "Edit keeping the layout, µs",
        better: Better::Lower,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "jsonc",
        index: 0,
        metric: "JSONC: parse and read every value, MB/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "lines",
        index: 0,
        metric: "JSON Lines on one thread, MB/s",
        better: Better::Higher,
        forgo: "forgo_lib_json (Lines)",
        format: sig,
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

/// Why forgo_lib_json ties or loses, where it does. A reason with no input
/// covers every input of its metric.
const REASONS: &[Reason] = &[
    Reason {
        metric: "Parse and read every value, MB/s",
        input: "",
        why: "sonic-rs uses `unsafe` and SIMD to find structure 16 bytes and more at a time, and parses numbers into binary once; forgo_lib_json is safe Rust, scans eight bytes at a time, copies the text into its document, and keeps numbers as text, parsed again whenever they are read (this walk reads every one)",
    },
    Reason {
        metric: "Latency, p99 µs",
        input: "",
        why: "a document is a copy of the text and several arrays allocated on their own (11 allocations for this 1 KB file, against sonic-rs's 5), and sonic-rs parses faster (see Speed)",
    },
    Reason {
        metric: "Allocations",
        input: "",
        why: "a document is a copy of the text and separate arrays (values, arrays, items, objects, members, decoded strings) plus the parser's working stacks, each grown to what the share of the text parsed so far suggests; sonic-rs builds its tree in a few large blocks",
    },
    Reason {
        metric: "Peak heap",
        input: "",
        why: "the document keeps its own copy of the text (for error positions, editing, and strings that borrow from it), which jiter and the `json` crate don't; on the generated inputs, whose values are many and short, its compact arena wins",
    },
    Reason {
        metric: "Heap kept by the result",
        input: "",
        why: "the document keeps its own copy of the text beside its arena (for error positions, editing, and writing strings and numbers as written); the trees of the others hold only their values",
    },
    Reason {
        metric: "Threads, separate documents: MB/s in total",
        input: "",
        why: "each thread parses its own document, so the parsing gap to sonic-rs holds thread for thread, and on small documents the document's separate allocations meet in the allocator",
    },
    Reason {
        metric: "Threads, one shared document: reads/s",
        input: "",
        why: "a read goes through a view of the arena (a node, then its text range), and every number is parsed from its text on every read; the other crates' trees hold values ready to read, numbers parsed",
    },
    Reason {
        metric: "Typed load (serde), MB/s",
        input: "",
        why: "simd-json finds the whole document's structure with SIMD first; forgo_lib_json reads the text in one pass in safe Rust, eight bytes at a time, each number checked and read together (canada.json holds 111,126 floats)",
    },
    Reason {
        metric: "Typed load, peak heap",
        input: "",
        why: "every crate builds the same values, straight from the text: nothing else is held (simd-json and the document path excepted)",
    },
    Reason {
        metric: "Write typed values (serde), MB/s",
        input: "",
        why: "serde_json and sonic-rs write numbers (itoa, Ryu) straight into bytes with `unsafe`, unchecked, and sonic-rs escapes strings with SIMD; forgo_lib_json is safe Rust, so what it gathers as bytes goes into its `String` through a UTF-8 check, once at the end where all of it is ASCII, piece by piece where strings aren't",
    },
    Reason {
        metric: "Write a parsed tree, MB/s",
        input: "",
        why: "sonic-rs writes its tree with SIMD; forgo_lib_json copies each string and number as written in the text (re-escaping only strings that had escapes), one `String` push at a time, in safe Rust",
    },
];

// ---------------------------------------------------------------------------
// Measuring
// ---------------------------------------------------------------------------

fn main() {
    let args = Args::parse();
    let runs_dir = crate_dir().join("target/runs");
    match args.command {
        Command::Run => {
            let mut run = measure(&args);
            let path = run.save(&runs_dir).unwrap_or_else(|e| fail(e));
            eprintln!("saved {}", path.display());
        }
        Command::Render => {
            if args.files.is_empty() {
                fail("render: name the saved runs (e.g. results/*.json)");
            }
            let runs: Vec<Run> = args
                .files
                .iter()
                .map(|f| Run::load(f).unwrap_or_else(|e| fail(e)))
                .collect();
            render(&runs, args.strict);
        }
        Command::RunAndRender => {
            let mut run = measure(&args);
            let path = run.save(&runs_dir).unwrap_or_else(|e| fail(e));
            eprintln!("saved {}", path.display());
            render(&[run], false);
        }
    }
}

fn job(
    exe: &Path,
    section: &str,
    krate: &str,
    input: &str,
    label: &str,
    extra: &[String],
    quick: bool,
) -> Job {
    let mut args: Vec<String> = vec![section.into(), krate.into(), input.into()];
    args.extend(extra.iter().cloned());
    if quick {
        args.push("--quick".into());
    }
    Job {
        krate: krate.into(),
        input: label.into(),
        exe: exe.to_path_buf(),
        args,
    }
}

/// Inputs of the thread sections.
const THREAD_INPUTS: &[&str] = &["twitter.json", "package.json 1 KB"];
/// Inputs of the writing sections.
const WRITE_INPUTS: &[&str] = &["twitter.json", "citm_catalog.json", "canada.json"];
/// Inputs of the editing section.
const EDIT_INPUTS: &[&str] = &["package.json", "tsconfig.json"];
/// Inputs of the JSONC section.
const JSONC_INPUTS: &[&str] = &["tsconfig.json", "settings 100 KB (JSONC)"];
/// The input of the JSON Lines section.
const LINES_INPUT: &str = "log 20 MB (JSONL)";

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
    let names: Vec<&str> = CONTENDERS.iter().map(|c| c.name).collect();
    let threads = sample::thread_counts(run.machine.p_cores, run.machine.logical_cpus);
    let grid = |section: &str, exe: &Path, crates: &[&str], inputs: &[&str]| -> Vec<Job> {
        let mut jobs = Vec::new();
        for input in inputs {
            for c in crates {
                jobs.push(job(exe, section, c, input, input, &[], quick));
            }
        }
        jobs
    };

    if args.wants("speed") {
        run.section("speed", 2.0, || {
            let mut jobs = Vec::new();
            for (input, _) in INPUTS {
                for name in &names {
                    jobs.push(job(&m, "speed", name, input, input, &[], quick));
                    if *name == FORGO {
                        jobs.push(job(&m, "speed", AGAIN, input, input, &[], quick));
                    }
                }
            }
            child::interleave("speed", &jobs, rounds, timeout)
        });
    }
    if args.wants("latency") {
        run.section("latency", 2.0, || {
            let jobs = grid("latency", &m, &names, &["package.json 1 KB"]);
            child::interleave("latency", &jobs, if quick { 1 } else { 2 }, timeout)
        });
    }
    if args.wants("memory") {
        run.section("memory", 2.0, || {
            let inputs: Vec<&str> = INPUTS.iter().map(|(n, _)| *n).collect();
            let jobs = grid("memory", &mm, &names, &inputs);
            child::interleave("memory", &jobs, if quick { 1 } else { 3 }, timeout)
        });
    }
    if args.wants("threads") {
        run.section("threads", 1.0, || {
            let mut jobs = Vec::new();
            for input in THREAD_INPUTS {
                for &t in &threads {
                    let label = format!("{input} × {t}");
                    for name in &names {
                        jobs.push(job(
                            &m,
                            "threads",
                            name,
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
    if args.wants("shared") {
        run.section("shared", 1.0, || {
            let input = "twitter.json";
            let mut jobs = Vec::new();
            for &t in &threads {
                let label = format!("{input} × {t}");
                for name in &names {
                    jobs.push(job(
                        &m,
                        "shared",
                        name,
                        input,
                        &label,
                        &[t.to_string()],
                        quick,
                    ));
                }
            }
            child::interleave("shared", &jobs, if quick { 1 } else { 3 }, timeout)
        });
    }
    if args.wants("typed") {
        run.section("typed", 2.0, || {
            let jobs = grid("typed", &m, typed::LOADERS, typed::INPUTS);
            child::interleave("typed", &jobs, rounds, timeout)
        });
        run.section("typed-memory", 2.0, || {
            let jobs = grid("typed-memory", &mm, typed::LOADERS, typed::INPUTS);
            child::interleave("typed-memory", &jobs, 1, timeout)
        });
    }
    if args.wants("write") {
        run.section("write", 2.0, || {
            let jobs = grid("write", &m, WRITERS, WRITE_INPUTS);
            child::interleave("write", &jobs, rounds, timeout)
        });
        run.section("write-tree", 2.0, || {
            let jobs = grid("write-tree", &m, TREE_WRITERS, WRITE_INPUTS);
            child::interleave("write-tree", &jobs, rounds, timeout)
        });
    }
    if args.wants("edit") {
        run.section("edit", 2.0, || {
            let jobs = grid("edit", &m, EDITORS, EDIT_INPUTS);
            child::interleave("edit", &jobs, rounds, timeout)
        });
    }
    if args.wants("jsonc") {
        run.section("jsonc", 2.0, || {
            let jobs = grid("jsonc", &m, JSONC, JSONC_INPUTS);
            child::interleave("jsonc", &jobs, rounds, timeout)
        });
    }
    if args.wants("lines") {
        run.section("lines", 2.0, || {
            let jobs = grid("lines", &m, LINE_READERS, &[LINES_INPUT]);
            child::interleave("lines", &jobs, if quick { 1 } else { 3 }, timeout)
        });
    }
    // Builds take minutes: in full runs, or when asked for.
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

/// Parse, then print the length of the result's `Debug` text (which reads
/// every value), with each crate's default features.
fn probe_list() -> Vec<probes::Probe> {
    let forgo = crate_dir().join("../forgo_lib_json");
    let forgo = forgo.canonicalize().unwrap_or(forgo);
    vec![
        probe(
            FORGO,
            &format!(
                "forgo_lib_json = {{ path = {:?} }}",
                forgo.display().to_string()
            ),
            "    let doc = forgo_lib_json::Document::parse(&text).expect(\"valid\");\n    println!(\"{}\", format!(\"{doc:?}\").len());",
        ),
        probe(
            "serde_json",
            "serde_json = \"=1.0.157\"",
            "    let v: serde_json::Value = serde_json::from_str(&text).expect(\"valid\");\n    println!(\"{}\", format!(\"{v:?}\").len());",
        ),
        probe(
            "simd-json",
            "simd-json = \"=0.19.0\"",
            "    let mut bytes = text.into_bytes();\n    let v = simd_json::to_owned_value(&mut bytes).expect(\"valid\");\n    println!(\"{}\", format!(\"{v:?}\").len());",
        ),
        probe(
            "sonic-rs",
            "sonic-rs = \"=0.5.12\"",
            "    let v: sonic_rs::Value = sonic_rs::from_str(&text).expect(\"valid\");\n    println!(\"{}\", format!(\"{v:?}\").len());",
        ),
        probe(
            "jiter",
            "jiter = \"=0.19.0\"",
            "    let v = jiter::JsonValue::parse(text.as_bytes(), false).expect(\"valid\");\n    println!(\"{}\", format!(\"{v:?}\").len());",
        ),
        probe(
            "json",
            "json = \"=0.12.4\"",
            "    let v = json::parse(&text).expect(\"valid\");\n    println!(\"{}\", format!(\"{v:?}\").len());",
        ),
        probe(
            "jsonc-parser",
            "jsonc-parser = \"=0.34.2\"",
            "    let v = jsonc_parser::parse_to_value(&text, &Default::default()).expect(\"valid\");\n    println!(\"{}\", format!(\"{v:?}\").len());",
        ),
    ]
}

/// Clean build times and binary sizes of every probe.
fn build(quick: bool) -> (Vec<Samples>, Vec<Samples>) {
    eprintln!("build: probes");
    let root = crate_dir().join("target/probes");
    let lockfile = crate_dir().join("Cargo.lock");
    let repeats = if quick { 1 } else { 5 };
    let base = probes::baseline();
    let base_dir = probes::prepare(&root, &base, &lockfile).unwrap_or_else(|e| fail(e));
    let base_size = probes::size(&base_dir, &base.id, "size").unwrap_or_else(|e| fail(e));
    let base_size_z = probes::size(&base_dir, &base.id, "size-z").unwrap_or_else(|e| fail(e));
    let (mut times, mut sizes) = (Vec::new(), Vec::new());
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

fn render(runs: &[Run], strict: bool) {
    let rows = score::rows(runs, SCORED, REASONS, FORGO);
    let problems = score::problems(runs, &rows, Some(("speed", FORGO, AGAIN)));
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
    println!("# forgo_lib_json: how it compares\n");
    println!(
        "Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_json_bench` from {} saved run{} ([`results/`](results)), on {} ({} performance and {} efficiency cores, {:.0} GiB), {}, {} profile, commit `{}`.\n",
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
    if runs.iter().any(|r| r.quick) {
        println!(
            "**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.\n"
        );
    }
    println!("## Scoreboard\n");
    println!(
        "forgo_lib_json against the best other crate on each measurement: {}. A win is at least {:.0}% better in every run; a loss at least {:.0}% worse in the median run; anything between is a tie. Every tie and loss says why.\n",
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
    compliance();
    agreement();
    speed(runs);
    latency(runs);
    memory(runs);
    threads(runs);
    shared(runs);
    typed_loads(runs);
    writing(runs);
    editing(runs);
    jsonc(runs);
    lines(runs);
    builds(runs);
    method(runs);
}

fn crates(runs: &[Run], section: &str) -> Vec<String> {
    runs[0].crates(section)
}

fn has(runs: &[Run], section: &str) -> bool {
    runs[0].sections.iter().any(|s| s.name == section)
}

fn not_measured(title: &str) {
    println!("## {title}\n\nNot measured in these runs.\n");
}

/// A table of one section: every crate on `inputs`.
fn grid(runs: &[Run], section: &str, inputs: &[&str], better: Better, format: fn(f64) -> String) {
    print!(
        "{}",
        Grid {
            section,
            index: 0,
            crates: crates(runs, section),
            inputs: inputs.iter().map(|s| s.to_string()).collect(),
            titles: None,
            better,
            format,
        }
        .render(runs)
    );
}

fn speed(runs: &[Run]) {
    if !has(runs, "speed") {
        return not_measured("Speed: parse and read every value");
    }
    println!("## Speed: parse and read every value\n");
    println!(
        "MB/s, higher is better: parse the text, then read every key and value the crate produced (numbers as an `i64`, or an `f64`), so no crate can defer work until values are read. forgo_lib_json is timed twice (\"again\"), as a check on the measurement.\n"
    );
    let inputs: Vec<&str> = INPUTS.iter().map(|(n, _)| *n).collect();
    grid(runs, "speed", &inputs, Better::Higher, sig);
    println!("\nThe inputs:\n");
    for (name, about) in INPUTS {
        let len = forgo_lib_json_bench::input_text(name).map_or(0, |t| t.len());
        println!("- **{name}** ({}): {about}", bytes(len as f64));
    }
    println!(
        "\nThe real files are the standard ones from nativejson-benchmark, fetched from serde-rs/json-benchmark at commit `17b13dd` by `scripts/fetch-inputs.sh` and checked by SHA-256. simd-json parses a mutable copy of the text (the copy is part of its time), as it must.\n"
    );
}

fn latency(runs: &[Run]) {
    if !has(runs, "latency") {
        return not_measured("Latency");
    }
    println!("## Latency\n");
    println!(
        "Single parses of the 1 KB package.json (parse and read every value), each timed on its own: µs at each percentile of {} calls, and the first call in a fresh process (cold). Lower is better.\n",
        if runs[0].quick { "20,000" } else { "200,000" }
    );
    let titles = ["cold", "p50", "p90", "p99", "p99.9"];
    let input = "package.json 1 KB";
    println!("| Crate | {} |", titles.join(" | "));
    println!("|---|{}", "--:|".repeat(titles.len()));
    for c in &crates(runs, "latency") {
        let cells: Vec<String> = (0..titles.len())
            .map(|i| across(runs, "latency", c, input, i).map_or("—".into(), sig))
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
        "Parsing each input once and holding the result, counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is). Lower is better.\n"
    );
    let inputs: Vec<String> = INPUTS.iter().map(|(n, _)| n.to_string()).collect();
    let names = crates(runs, "memory");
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
            "Heap kept by the result",
            3,
            bytes,
            "what the parsed result holds",
        ),
        (
            "Page faults per parse",
            4,
            sig,
            "minor faults per parse and read, in a steady state",
        ),
    ];
    for (title, index, format, about) in tables {
        println!("**{title}** ({about}):\n");
        print!(
            "{}",
            Grid {
                section: "memory",
                index,
                crates: names.clone(),
                inputs: inputs.clone(),
                titles: None,
                better: Better::Lower,
                format,
            }
            .render(runs)
        );
        println!();
    }
    println!(
        "forgo_lib_json keeps a copy of the text in the document (part of its peak and of what it keeps); its strings and numbers are ranges of it. simd-json's borrowed tree is counted with the copy of the text it parses.\n"
    );
}

/// Thread counts measured, from a section's input labels.
fn thread_columns(runs: &[Run], section: &str, input: &str) -> Vec<(String, usize)> {
    runs[0]
        .inputs(section)
        .into_iter()
        .filter_map(|label| {
            let (i, t) = label.rsplit_once(" × ")?;
            (i == input)
                .then(|| (label.clone(), t.parse().ok()))?
                .1
                .map(|t| (label.clone(), t))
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
        "Each thread parses and reads its own copy of the input in a loop; MB/s summed over the threads, higher is better. This machine has {} performance and {} efficiency cores.\n",
        m.p_cores, m.e_cores
    );
    for input in THREAD_INPUTS {
        let cols = thread_columns(runs, "threads", input);
        println!("**{input}:**\n");
        print!(
            "{}",
            Grid {
                section: "threads",
                index: 0,
                crates: crates(runs, "threads"),
                inputs: cols.iter().map(|(l, _)| l.clone()).collect(),
                titles: Some(thread_titles(&cols)),
                better: Better::Higher,
                format: sig,
            }
            .render(runs)
        );
        println!();
    }
}

fn shared(runs: &[Run]) {
    if !has(runs, "shared") {
        return not_measured("Threads: one shared document");
    }
    println!("## Threads: one shared document\n");
    println!(
        "twitter.json is parsed once, then every thread reads every value of that one document in a loop: reads per second summed over the threads, higher is better.\n"
    );
    let cols = thread_columns(runs, "shared", "twitter.json");
    print!(
        "{}",
        Grid {
            section: "shared",
            index: 0,
            crates: crates(runs, "shared"),
            inputs: cols.iter().map(|(l, _)| l.clone()).collect(),
            titles: Some(thread_titles(&cols)),
            better: Better::Higher,
            format: sig,
        }
        .render(runs)
    );
    println!();
}

fn typed_loads(runs: &[Run]) {
    if !has(runs, "typed") {
        return not_measured("Typed loads");
    }
    println!("## Typed loads\n");
    println!(
        "Reading the standard files into Rust types through serde (`src/typed.rs`: every field of canada.json, most of citm_catalog.json's and twitter.json's; the rest are skipped). Every crate's values are checked against the correctly rounded ones before it is timed. MB/s, higher is better. \"from a document\" parses a `Document` first and deserializes from it.\n"
    );
    grid(runs, "typed", typed::INPUTS, Better::Higher, sig);
    if has(runs, "typed-memory") {
        for (title, index, format) in [
            ("Allocations", 0, int as fn(f64) -> String),
            ("Peak heap", 1, bytes),
        ] {
            println!("\n**{title}** for one typed load:\n");
            print!(
                "{}",
                Grid {
                    section: "typed-memory",
                    index,
                    crates: crates(runs, "typed-memory"),
                    inputs: typed::INPUTS.iter().map(|s| s.to_string()).collect(),
                    titles: None,
                    better: Better::Lower,
                    format,
                }
                .render(runs)
            );
        }
    }
    println!(
        "\nserde_json's default float parse isn't correctly rounded (see [Agreement](#agreement)), so its canada.json load is marked wrong.\n"
    );
}

fn writing(runs: &[Run]) {
    if !has(runs, "write") {
        return not_measured("Writing JSON");
    }
    println!("## Writing JSON\n");
    println!(
        "MB/s of compact JSON written, higher is better; the value is built beforehand, and every output is checked to read back as the same values.\n"
    );
    println!("**Typed values, through serde:**\n");
    grid(runs, "write", WRITE_INPUTS, Better::Higher, sig);
    if has(runs, "write-tree") {
        println!("\n**Each crate's own parsed tree:**\n");
        grid(runs, "write-tree", WRITE_INPUTS, Better::Higher, sig);
    }
    println!();
}

fn editing(runs: &[Run]) {
    if !has(runs, "edit") {
        return not_measured("Editing");
    }
    println!("## Editing\n");
    println!(
        "Parse, edit, and write the text, keeping everything else as it was. µs per edit, lower is better. Every crate's output is checked: the same values as forgo_lib_json's, and every comment of the input.\n"
    );
    println!("- **package.json**: set `version`, add `dependencies.anyhow`.");
    println!(
        "- **tsconfig.json** (JSONC): set `compilerOptions.strict`, add `compilerOptions.noEmit`.\n"
    );
    grid(runs, "edit", EDIT_INPUTS, Better::Lower, sig);
    println!();
}

fn jsonc(runs: &[Run]) {
    if !has(runs, "jsonc") {
        return not_measured("JSONC");
    }
    println!("## JSONC\n");
    println!(
        "Parse JSON with comments and trailing commas, and read every value. MB/s, higher is better.\n"
    );
    grid(runs, "jsonc", JSONC_INPUTS, Better::Higher, sig);
    println!();
}

fn lines(runs: &[Run]) {
    if !has(runs, "lines") {
        return not_measured("JSON Lines");
    }
    println!("## JSON Lines\n");
    println!(
        "A 20 MB log of one JSON object per line: parse every line and read every value. MB/s, higher is better. \"every core\" parses on every core (reading stays on one); the other crates parse one line at a time on one thread.\n"
    );
    grid(runs, "lines", &[LINES_INPUT], Better::Higher, sig);
    println!();
}

fn builds(runs: &[Run]) {
    if !has(runs, "build") {
        return not_measured("Build time and binary size");
    }
    println!("## Build time and binary size\n");
    println!(
        "A small program per crate (read a file, parse it, print the length of the result's `Debug` text), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of {}), release with one job (`-j1`), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = \"z\"`, minus the same program with the standard library only.\n",
        if runs[0].quick { 1 } else { 5 }
    );
    println!(
        "| Crate | release | release, `-j1` | check | debug | size | size, `opt-level = \"z\"` |"
    );
    println!("|---|--:|--:|--:|--:|--:|--:|");
    for c in &crates(runs, "build") {
        let t = |i| across(runs, "build", c, "clean build", i).map_or("—".into(), seconds);
        let s = |i| across(runs, "size", c, "binary", i).map_or("—".into(), bytes);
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
        "- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one crate on one input. Within an input the crates' order rotates every round; each cell is the median of its samples (7 rounds; 3 for memory, latency, threads and JSON Lines; fewer with `--quick`)."
    );
    println!(
        "- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window."
    );
    println!(
        "- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for the thread sections), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`."
    );
    println!(
        "- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_json is also timed against itself: a spread over 3% makes the runs unpublishable."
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

// ---------------------------------------------------------------------------
// Compliance and agreement (no timing: computed when rendering)
// ---------------------------------------------------------------------------

/// JSONTestSuite's parsing cases: name and bytes, sorted.
fn suite() -> Vec<(String, Vec<u8>)> {
    let dir = crate_dir().join("../forgo_lib_json/tests/json-test-suite-data/test_parsing");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<(String, Vec<u8>)> = entries
        .filter_map(|e| {
            let p = e.ok()?.path();
            Some((
                p.file_name()?.to_string_lossy().into_owned(),
                std::fs::read(&p).ok()?,
            ))
        })
        .collect();
    out.sort();
    out
}

fn compliance() {
    let cases = suite();
    if cases.is_empty() {
        return not_measured("Compliance (JSONTestSuite)");
    }
    println!("## Compliance (JSONTestSuite)\n");
    println!(
        "Every case of [JSONTestSuite](https://github.com/nst/JSONTestSuite)'s `test_parsing`, fetched by `crates/forgo_lib_json/scripts/fetch-json-test-suite.sh`: `y_` documents must be accepted, `n_` documents rejected; `i_` documents may be either. A crate that takes text (`&str`) can't be given bytes that aren't UTF-8: those count as rejected.\n"
    );
    println!("| Crate | `y_` accepted | `n_` rejected | `i_` accepted |");
    println!("|---|--:|--:|--:|");
    let total = |p: &str| cases.iter().filter(|(n, _)| n.starts_with(p)).count();
    for c in CONTENDERS {
        let accepts = |bytes: &[u8]| std::str::from_utf8(bytes).is_ok_and(|s| (c.accepts)(s));
        let (mut y, mut n, mut i) = (0, 0, 0);
        let mut wrong = Vec::new();
        for (name, bytes) in &cases {
            let ok = accepts(bytes);
            match &name[..2] {
                "y_" if ok => y += 1,
                "y_" => wrong.push(name.as_str()),
                "n_" if !ok => n += 1,
                "n_" => wrong.push(name.as_str()),
                "i_" if ok => i += 1,
                _ => {}
            }
        }
        println!(
            "| {} | {} / {} | {} / {} | {} / {} |",
            c.name,
            count(y),
            count(total("y_")),
            count(n),
            count(total("n_")),
            count(i),
            count(total("i_"))
        );
        if !wrong.is_empty() && wrong.len() <= 12 {
            eprintln!("{}: {}", c.name, wrong.join(", "));
        }
    }
    println!();
}

fn agreement() {
    let cases = suite();
    println!("## Agreement\n");
    println!(
        "Each crate's values compared with forgo_lib_json's, as values (numbers by value, objects in any order), on every `y_` case of JSONTestSuite and every benchmark input (`tests/differential.rs` checks the same in CI):\n"
    );
    let mut inputs: Vec<(String, String)> = cases
        .iter()
        .filter(|(n, _)| n.starts_with("y_"))
        .filter_map(|(n, b)| Some((n.clone(), String::from_utf8(b.clone()).ok()?)))
        .collect();
    for (name, _) in INPUTS {
        if let Ok(text) = forgo_lib_json_bench::input_text(name) {
            inputs.push((name.to_string(), text));
        }
    }
    println!("| Crate | Same values | Differs on |");
    println!("|---|--:|---|");
    for c in CONTENDERS.iter().filter(|c| c.name != FORGO) {
        let mut same = 0;
        let mut differ = Vec::new();
        for (name, text) in &inputs {
            let want = item(FORGO, text);
            if want.is_some() && item(c.name, text) == want {
                same += 1;
            } else {
                differ.push(name.as_str());
            }
        }
        println!(
            "| {} | {} / {} | {} |",
            c.name,
            count(same),
            count(inputs.len()),
            if differ.is_empty() {
                "—".to_string()
            } else {
                differ.join(", ")
            }
        );
    }
    println!(
        "\nWhere a crate differs, it is in floats: serde_json's default parse and the `json` crate's conversion are fast but not correctly rounded (serde_json's `float_roundtrip` feature reads them exactly). forgo_lib_json, simd-json, sonic-rs and jiter read every float as the nearest `f64`.\n"
    );
}

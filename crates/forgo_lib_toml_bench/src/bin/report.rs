//! The comparison report, as GitHub-flavored markdown.
//!
//! ```text
//! scripts/fetch-inputs.sh                         # the real-world files, once
//! cargo run --release --bin report -- run         # measure, save target/runs/<time>.json
//! cargo run --release --bin report -- render results/*.json > RESULTS.md
//! cargo run --release --bin report -- --quick     # measure once (fewer rounds), print
//! ```
//!
//! `--only speed,memory` runs some sections; `render --strict` fails when
//! the runs can't be published (see `forgo_bench_harness::score`). Needs
//! the toml-test data fetched by crates/forgo_lib_toml/scripts/fetch-toml-test.sh.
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
use forgo_lib_toml::{Document, ParseOptions};
use forgo_lib_toml_bench::measure::AGAIN;
use forgo_lib_toml_bench::{CONTENDERS, INPUTS, readings, same};
use std::path::{Path, PathBuf};
use std::time::Duration;

const FORGO: &str = "forgo_lib_toml";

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

fn pct(n: usize, of: usize) -> String {
    if n == of {
        "100%".into()
    } else {
        format!("{:.1}%", 100.0 * n as f64 / of as f64)
    }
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
        section: "write",
        index: 0,
        metric: "Write TOML, µs",
        better: Better::Lower,
        forgo: "forgo_lib_toml (Item)",
        format: sig,
        pick: every,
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
        metric: "Typed load (serde, or the crate's own), MB/s",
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

/// Why forgo_lib_toml ties or loses, where it does. A reason with no input
/// covers every input of its metric.
const REASONS: &[Reason] = &[
    Reason {
        metric: "Parse and read every value, MB/s",
        input: "",
        why: "toml-spanner uses `unsafe` (a bump arena, unchecked indexing) and values that borrow the input; forgo_lib_toml stays safe, copies the text into the document and indexes it for editing (stable ids and spans)",
    },
    Reason {
        metric: "Latency, p99 µs",
        input: "",
        why: "as for parsing: a document also costs a copy of its text and the index an editable document keeps",
    },
    Reason {
        metric: "Allocations",
        input: "",
        why: "a document is a copy of its text and a few arrays (nodes, tables, entries, arrays, items), each allocated on its own, and a hash index for each large table; toml-spanner puts everything in one `unsafe` bump arena. In return, the document holds less at its peak than toml-spanner's on every input but ruff's pyproject.toml",
    },
    Reason {
        metric: "Peak heap",
        input: "",
        why: "the document holds a copy of its text beside its index, for editing; toml-spanner borrows the text",
    },
    Reason {
        metric: "Heap kept by the result",
        input: "",
        why: "the document holds a copy of its text beside its index, for editing; toml-spanner borrows the text",
    },
    Reason {
        metric: "Threads, separate documents: MB/s in total",
        input: "",
        why: "each thread parses its own document, so the parsing gap to toml-spanner holds thread for thread; nothing is shared, and both scale alike",
    },
    Reason {
        metric: "Threads, one shared document: reads/s",
        input: "",
        why: "a read walks the document's index (nodes, entry lists, text ranges) through checked, safe slicing; basic-toml and toml (Table) walk a plain tree of owned values",
    },
    Reason {
        metric: "Typed load (serde, or the crate's own), MB/s",
        input: "",
        why: "`from_str` parses a document first (a copy of the text and its index) and deserializes from it; toml-spanner deserializes from its borrowed, `unsafe` parse. Borrowed types read from a parsed document (`forgo_lib_toml (borrowed)`) are the fastest measured",
    },
    Reason {
        metric: "Typed load, peak heap",
        input: "",
        why: "the parsed document (text and index) is alive while the values are built; basic-toml and toml-spanner build them from a lighter tree or a borrowed parse",
    },
    Reason {
        metric: "Clean release build, s",
        input: "",
        why: "forgo_lib_toml has an editor, an encoder, paths and typed reads besides its parser; boml only parses",
    },
    Reason {
        metric: "Binary size (fat LTO, stripped)",
        input: "",
        why: "forgo_lib_toml has an editor, an encoder, paths and typed reads besides its parser; boml only parses",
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

const WRITERS: &[&str] = &[
    "forgo_lib_toml (Item)",
    "toml (Table)",
    "toml-spanner (Table)",
    "basic-toml (serde)",
    "toml_edit (as parsed)",
];

const EDITORS: &[&str] = &[
    "forgo_lib_toml",
    "forgo_lib_toml (parsed for editing)",
    "toml-spanner",
    "toml_edit",
];

/// Inputs of the thread sections.
const THREAD_INPUTS: &[&str] = &["zed Cargo.lock", "Cargo.toml 1 KB"];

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
            let input = "Cargo.toml 1 KB";
            let jobs: Vec<Job> = names
                .iter()
                .map(|n| job(&m, "latency", n, input, input, &[], quick))
                .collect();
            child::interleave("latency", &jobs, if quick { 1 } else { 2 }, timeout)
        });
    }
    if args.wants("memory") {
        run.section("memory", 2.0, || {
            let mut jobs = Vec::new();
            for (input, _) in INPUTS {
                for name in &names {
                    jobs.push(job(&mm, "memory", name, input, input, &[], quick));
                }
            }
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
            let input = "zed Cargo.lock";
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
    if args.wants("write") {
        run.section("write", 2.0, || {
            let mut jobs = Vec::new();
            for input in ["zed Cargo.lock", "zed Cargo.toml"] {
                for w in WRITERS {
                    jobs.push(job(&m, "write", w, input, input, &[], quick));
                }
            }
            child::interleave("write", &jobs, rounds, timeout)
        });
    }
    if args.wants("edit") {
        run.section("edit", 2.0, || {
            let mut jobs = Vec::new();
            for input in ["manifest", "lock file"] {
                for e in EDITORS {
                    jobs.push(job(&m, "edit", e, input, input, &[], quick));
                }
            }
            child::interleave("edit", &jobs, rounds, timeout)
        });
    }
    if args.wants("typed") {
        use forgo_lib_toml_bench::typed;
        run.section("typed", 2.0, || {
            let mut jobs = Vec::new();
            for input in typed::INPUTS {
                for krate in typed::LOADERS {
                    jobs.push(job(&m, "typed", krate, input, input, &[], quick));
                }
            }
            child::interleave("typed", &jobs, rounds, timeout)
        });
        run.section("typed-memory", 2.0, || {
            let mut jobs = Vec::new();
            for input in typed::INPUTS {
                for krate in typed::LOADERS {
                    jobs.push(job(&mm, "typed-memory", krate, input, input, &[], quick));
                }
            }
            child::interleave("typed-memory", &jobs, 1, timeout)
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
    let forgo = crate_dir().join("../forgo_lib_toml");
    let forgo = forgo.canonicalize().unwrap_or(forgo);
    vec![
        probe(
            FORGO,
            &format!(
                "forgo_lib_toml = {{ path = {:?} }}",
                forgo.display().to_string()
            ),
            "    let doc = forgo_lib_toml::Document::parse(&text).expect(\"valid\");\n    println!(\"{}\", format!(\"{doc:?}\").len());",
        ),
        probe(
            "toml-spanner",
            "toml-spanner = \"=1.0.3\"",
            "    let arena = toml_spanner::Arena::new();\n    let doc = toml_spanner::parse(&text, &arena).expect(\"valid\");\n    println!(\"{}\", format!(\"{:?}\", doc.table()).len());",
        ),
        probe(
            "toml",
            "toml = \"=1.2.3\"",
            "    let t: toml::Table = text.parse().expect(\"valid\");\n    println!(\"{}\", format!(\"{t:?}\").len());",
        ),
        probe(
            "toml_edit",
            "toml_edit = \"=0.25.21\"",
            "    let d: toml_edit::DocumentMut = text.parse().expect(\"valid\");\n    println!(\"{}\", format!(\"{d:?}\").len());",
        ),
        probe(
            "basic-toml",
            "basic-toml = \"=0.1.10\"\nserde_json = \"1\"",
            "    let v: serde_json::Value = basic_toml::from_str(&text).expect(\"valid\");\n    println!(\"{}\", format!(\"{v:?}\").len());",
        ),
        probe(
            "toml-span",
            "toml-span = \"=0.7.2\"",
            "    let v = toml_span::parse(&text).expect(\"valid\");\n    println!(\"{}\", format!(\"{v:?}\").len());",
        ),
        probe(
            "boml",
            "boml = \"=2.0.1\"",
            "    let t = boml::parse(&text).expect(\"valid\");\n    println!(\"{}\", format!(\"{t:?}\").len());",
        ),
        probe(
            "taplo",
            "taplo = \"=0.14.0\"",
            "    let dom = taplo::parser::parse(&text).into_dom();\n    println!(\"{}\", format!(\"{dom:?}\").len());",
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
    println!("# forgo_lib_toml: how it compares\n");
    println!(
        "Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_toml_bench` from {} saved run{} ([`results/`](results)), on {} ({} performance and {} efficiency cores, {:.0} GiB), {}, {} profile, commit `{}`.\n",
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
        "forgo_lib_toml against the best other crate on each measurement: {}. A win is at least {:.0}% better in every run; a loss at least {:.0}% worse in the median run; anything between is a tie. Every tie and loss says why.\n",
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
    official_runner();
    agreement();
    speed(runs);
    latency(runs);
    memory(runs);
    threads(runs);
    shared(runs);
    writing(runs);
    editing(runs);
    typed(runs);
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

fn speed(runs: &[Run]) {
    if !has(runs, "speed") {
        return not_measured("Speed: parse and read every value");
    }
    println!("## Speed: parse and read every value\n");
    println!(
        "MB/s, higher is better: parse the text, then read every key and value the crate produced, so no crate can defer work until values are read. forgo_lib_toml is timed twice (\"again\"), as a check on the measurement.\n"
    );
    let inputs: Vec<String> = INPUTS.iter().map(|(n, _)| n.to_string()).collect();
    print!(
        "{}",
        Grid {
            section: "speed",
            index: 0,
            crates: crates(runs, "speed"),
            inputs,
            titles: None,
            better: Better::Higher,
            format: sig,
        }
        .render(runs)
    );
    println!("\nThe inputs:\n");
    for (name, about) in INPUTS {
        let len = forgo_lib_toml_bench::input_text(name).map_or(0, |t| t.len());
        println!("- **{name}** ({}): {about}", bytes(len as f64));
    }
    println!(
        "\nThe real files are fetched at pinned commits by `scripts/fetch-inputs.sh` (zed `f38d614`, ruff `29e26e5`). toml-span and basic-toml don't read date-times, so they reject the mixed inputs. toml-span, boml and taplo build their own trees, which this measures after parsing without reading every value (taplo: syntax tree, then its DOM, validated).\n"
    );
}

fn latency(runs: &[Run]) {
    if !has(runs, "latency") {
        return not_measured("Latency");
    }
    println!("## Latency\n");
    println!(
        "Single parses of the 1 KB manifest (parse and read every value), each timed on its own: µs at each percentile of {} calls, and the first call in a fresh process (cold). Lower is better.\n",
        if runs[0].quick { "20,000" } else { "200,000" }
    );
    let titles = ["cold", "p50", "p90", "p99", "p99.9"];
    let input = "Cargo.toml 1 KB";
    let names = crates(runs, "latency");
    println!("| Crate | {} |", titles.join(" | "));
    println!("|---|{}", "--:|".repeat(titles.len()));
    for c in &names {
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
        "forgo_lib_toml keeps a copy of the text in the document (it is part of its peak and of what it keeps); toml-spanner, toml's `DeTable` and boml borrow the caller's text instead. toml-spanner's arena is counted with its tree.\n"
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

fn threads(runs: &[Run]) {
    if !has(runs, "threads") {
        return not_measured("Threads: separate documents");
    }
    let m = &runs[0].machine;
    println!("## Threads: separate documents\n");
    println!(
        "Each thread parses and reads its own copy of the input in a loop; MB/s summed over the threads, higher is better. This machine has {} performance and {} efficiency cores. The last column is the speed-up from one thread to all of them.\n",
        m.p_cores, m.e_cores
    );
    for input in THREAD_INPUTS {
        let cols = thread_columns(runs, "threads", input);
        let names = crates(runs, "threads");
        println!("**{input}:**\n");
        let titles: Vec<String> = cols
            .iter()
            .map(|(_, t)| {
                if *t == 1 {
                    "1 thread".into()
                } else {
                    format!("{t} threads")
                }
            })
            .collect();
        println!("| Crate | {} | Speed-up |", titles.join(" | "));
        println!("|---|{}--:|", "--:|".repeat(titles.len()));
        let best: Vec<Option<f64>> = cols
            .iter()
            .map(|(l, _)| {
                names
                    .iter()
                    .filter_map(|c| across(runs, "threads", c, l, 0))
                    .fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| a.max(v))))
            })
            .collect();
        for c in &names {
            let vals: Vec<Option<f64>> = cols
                .iter()
                .map(|(l, _)| across(runs, "threads", c, l, 0))
                .collect();
            let cells: Vec<String> = vals
                .iter()
                .zip(&best)
                .map(|(v, b)| match v {
                    Some(v) if b.is_some_and(|b| sig(b) == sig(*v)) => format!("**{}**", sig(*v)),
                    Some(v) => sig(*v),
                    None => "—".into(),
                })
                .collect();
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
    println!(
        "None of the crates shares anything between parses, so they scale with the cores and with the allocator. Efficiency cores are slower than performance cores, so the last step adds less than the others.\n"
    );
}

fn shared(runs: &[Run]) {
    if !has(runs, "shared") {
        return not_measured("Threads: one shared document");
    }
    println!("## Threads: one shared document\n");
    println!(
        "zed's Cargo.lock is parsed once, then every thread reads every value of that one document in a loop: reads per second summed over the threads, higher is better. A crate whose document isn't `Sync` can't be shared this way.\n"
    );
    let cols = thread_columns(runs, "shared", "zed Cargo.lock");
    let names = crates(runs, "shared");
    let titles: Vec<String> = cols
        .iter()
        .map(|(_, t)| {
            if *t == 1 {
                "1 thread".into()
            } else {
                format!("{t} threads")
            }
        })
        .collect();
    print!(
        "{}",
        Grid {
            section: "shared",
            index: 0,
            crates: names,
            inputs: cols.iter().map(|(l, _)| l.clone()).collect(),
            titles: Some(titles),
            better: Better::Higher,
            format: sig,
        }
        .render(runs)
    );
    println!();
}

fn writing(runs: &[Run]) {
    if !has(runs, "write") {
        return not_measured("Writing TOML");
    }
    println!("## Writing TOML\n");
    println!(
        "Turning each crate's own value tree back into TOML text, µs per document, lower is better. The tree is built beforehand; only writing is timed. (`toml_edit` writes its document back as it was parsed, so its time is copying the layout, not choosing one.)\n"
    );
    print!(
        "{}",
        Grid {
            section: "write",
            index: 0,
            crates: crates(runs, "write"),
            inputs: vec!["zed Cargo.lock".into(), "zed Cargo.toml".into()],
            titles: None,
            better: Better::Lower,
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
        "Parse, edit, and write the text, keeping everything else as it was. µs per edit, lower is better. Every crate's output is checked against forgo_lib_toml's before it is timed.\n"
    );
    println!(
        "- **manifest**: set `package.version`, add `dependencies.anyhow`, in the 1 KB manifest."
    );
    println!("- **lock file**: set the version of the 100th package of zed's Cargo.lock.\n");
    print!(
        "{}",
        Grid {
            section: "edit",
            index: 0,
            crates: crates(runs, "edit"),
            inputs: vec!["manifest".into(), "lock file".into()],
            titles: None,
            better: Better::Lower,
            format: sig,
        }
        .render(runs)
    );
    println!();
}

fn typed(runs: &[Run]) {
    if !has(runs, "typed") {
        return not_measured("Typed loads");
    }
    use forgo_lib_toml_bench::typed;
    println!("## Typed loads\n");
    println!(
        "Reading the real files into Rust types (`src/typed.rs`: a lock file, a workspace manifest's members and dependencies, a pyproject's project): through serde for forgo_lib_toml, `toml` and basic-toml, and through toml-spanner's own `FromToml` derive on the same types. Every crate's values are checked against forgo_lib_toml's before it is timed. MB/s, higher is better. \"borrowed\" deserializes the parsed document into types that borrow its strings (`from_document`).\n"
    );
    let inputs: Vec<String> = typed::INPUTS.iter().map(|s| s.to_string()).collect();
    print!(
        "{}",
        Grid {
            section: "typed",
            index: 0,
            crates: crates(runs, "typed"),
            inputs: inputs.clone(),
            titles: None,
            better: Better::Higher,
            format: sig,
        }
        .render(runs)
    );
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
                    inputs: inputs.clone(),
                    titles: None,
                    better: Better::Lower,
                    format,
                }
                .render(runs)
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
        "A small program per crate (read a file, parse it, print the length of the result's `Debug` text), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of {}), release with one job (`-j1`, close to the total work), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = \"z\"`, minus the same program with the standard library only.\n",
        if runs[0].quick { 1 } else { 5 }
    );
    let names = crates(runs, "build");
    println!(
        "| Crate | release | release, `-j1` | check | debug | size | size, `opt-level = \"z\"` |"
    );
    println!("|---|--:|--:|--:|--:|--:|--:|");
    for c in &names {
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
        "- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one crate on one input. Within an input the crates' order rotates every round; each cell is the median of its samples (7 rounds; 3 for memory, latency and threads; fewer with `--quick`)."
    );
    println!(
        "- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window."
    );
    println!(
        "- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for the thread sections), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`."
    );
    println!(
        "- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_toml is also timed against itself: a spread over 3% makes the runs unpublishable."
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

fn toml_test_dir() -> PathBuf {
    crate_dir().join("../forgo_lib_toml/tests/toml-test-data/tests")
}

/// The valid and invalid cases of a toml-test list.
fn toml_test(list: &str) -> (Vec<String>, Vec<String>) {
    let dir = toml_test_dir();
    let names = std::fs::read_to_string(dir.join(list)).unwrap_or_else(|e| {
        panic!("{list}: {e} (run crates/forgo_lib_toml/scripts/fetch-toml-test.sh)")
    });
    let read = |n: &str| String::from_utf8_lossy(&std::fs::read(dir.join(n)).unwrap()).into_owned();
    let (mut valid, mut invalid) = (Vec::new(), Vec::new());
    for n in names.lines().filter(|l| l.ends_with(".toml")) {
        // Invalid UTF-8 is a rejection for every crate here: they take &str.
        if std::str::from_utf8(&std::fs::read(dir.join(n)).unwrap()).is_err() {
            continue;
        }
        if n.starts_with("valid/") {
            valid.push(read(n));
        } else {
            invalid.push(read(n));
        }
    }
    (valid, invalid)
}

fn compliance() {
    println!("## Compliance: toml-test\n");
    println!(
        "Every case of [toml-test](https://github.com/toml-lang/toml-test) at commit `96fd088`, for each TOML version: is each valid document accepted, and each invalid one rejected? (Cases that aren't UTF-8 are left out: these crates take `&str`.) Only acceptance is compared here; forgo_lib_toml's values are also checked against every expected result in its own tests.\n"
    );
    let lists = [("files-toml-1.1.0", "1.1.0"), ("files-toml-1.0.0", "1.0.0")];
    let cases: Vec<_> = lists.iter().map(|(l, _)| toml_test(l)).collect();
    println!(
        "| Crate | Version | 1.1 valid ({}) | 1.1 invalid ({}) | 1.0 valid ({}) | 1.0 invalid ({}) |",
        cases[0].0.len(),
        cases[0].1.len(),
        cases[1].0.len(),
        cases[1].1.len()
    );
    println!("|---|---|---:|---:|---:|---:|");
    for c in CONTENDERS {
        let mut row = format!("| {} | {} |", c.name, c.version);
        for (valid, invalid) in &cases {
            let ok = valid.iter().filter(|s| (c.accepts)(s)).count();
            let rejected = invalid.iter().filter(|s| !(c.accepts)(s)).count();
            row.push_str(&format!(
                " {} | {} |",
                pct(ok, valid.len()),
                pct(rejected, invalid.len())
            ));
        }
        println!("{row}");
        if c.name == "forgo_lib_toml" {
            // Asked for TOML 1.0.
            let v1_0 = ParseOptions::default().with_version(forgo_lib_toml::TomlVersion::V1_0);
            let accepts = |s: &String| Document::parse_with(s, &v1_0).is_ok();
            let (valid, invalid) = &cases[1];
            let ok = valid.iter().filter(|s| accepts(s)).count();
            let rejected = invalid.iter().filter(|s| !accepts(s)).count();
            println!(
                "| forgo_lib_toml, asked for 1.0 | {} | | | {} | {} |",
                c.version,
                pct(ok, valid.len()),
                pct(rejected, invalid.len())
            );
        }
    }
    println!(
        "\nThe 1.0 lists include documents TOML 1.0 forbids and 1.1 allows (newlines in inline tables, `\\e`, times without seconds), so a 1.1 parser rejects only 98% of them. forgo_lib_toml also parses TOML 1.0 when asked (`TomlVersion::V1_0`); the other crates have one grammar each.\n"
    );
}

/// toml-test's own runner (Go), if scripts/official-toml-test.sh has
/// built it, on forgo_lib_toml's decoder and encoder.
fn official_runner() {
    println!("## Compliance: toml-test's own runner\n");
    let runner =
        crate_dir().join("target/toml-test-96fd088448ec0f4d9f061c730ed7854399c46faf/toml-test");
    let bin = crate_dir().join("target/release");
    if !runner.exists() || !bin.join("toml-test-decoder").exists() {
        println!("Not run: `scripts/official-toml-test.sh` builds the runner (it needs Go).\n");
        return;
    }
    println!(
        "toml-test's runner, built from the same commit, on forgo_lib_toml's decoder and encoder (`src/bin/toml-test-*.rs`). The runner reads the encoder's TOML with BurntSushi/toml, the Go reference implementation, so the encoder check doesn't depend on forgo_lib_toml's parser.\n"
    );
    println!("| TOML | Valid | Invalid | Encoder |");
    println!("|---|---:|---:|---:|");
    for (version, flag) in [("1.1", ""), ("1.0", " --toml-1.0")] {
        let out = std::process::Command::new(&runner)
            .arg("test")
            .arg(format!("-toml={version}"))
            .arg(format!(
                "-decoder={}{flag}",
                bin.join("toml-test-decoder").display()
            ))
            .arg(format!(
                "-encoder={}",
                bin.join("toml-test-encoder").display()
            ))
            .output()
            .expect("runner");
        let text = String::from_utf8_lossy(&out.stdout);
        let count = |what: &str| {
            text.lines()
                .find(|l| l.trim_start().starts_with(what))
                .and_then(|l| {
                    let nums: Vec<usize> = l
                        .split(|c: char| !c.is_ascii_digit())
                        .filter_map(|s| s.parse().ok())
                        .collect();
                    match nums[..] {
                        [passed, failed, ..] => Some(format!("{passed} / {}", passed + failed)),
                        _ => None,
                    }
                })
                .unwrap_or_else(|| "?".into())
        };
        println!(
            "| {version} | {} | {} | {} |",
            count("valid tests"),
            count("invalid tests"),
            count("encoder tests")
        );
    }
    println!();
}

fn agreement() {
    let inputs = forgo_lib_toml_bench::mutations(
        &forgo_lib_toml_bench::toml_test_valid().expect("toml-test data"),
    );
    println!("## Agreement on mutated documents\n");
    println!(
        "{} documents made from the valid toml-test cases: truncated, or with one of 17 characters inserted at a dozen places each. Each is read by forgo_lib_toml and by the three other crates that parse TOML 1.1 into values, and their answers compared: does each accept the document, and when both do, are the values equal?\n",
        inputs.len()
    );
    let names = ["toml", "toml_edit", "toml-spanner"];
    let mut same_verdict = [0usize; 3];
    let mut same_values = [0usize; 3];
    let mut both = [0usize; 3];
    let mut examples: [Vec<(String, bool, bool)>; 3] = Default::default();
    for s in &inputs {
        let r = readings(s);
        let ours = &r[0].1;
        for (k, (_, theirs)) in r[1..].iter().enumerate() {
            if ours.is_some() == theirs.is_some() {
                same_verdict[k] += 1;
            } else if examples[k].len() < 400 {
                examples[k].push((s.clone(), ours.is_some(), theirs.is_some()));
            }
            if let (Some(a), Some(b)) = (ours, theirs) {
                both[k] += 1;
                if same(a, b) {
                    same_values[k] += 1;
                }
            }
        }
    }
    println!(
        "| Compared with | Same verdict | Same values (both accept) | Only forgo_lib_toml accepts | Only it accepts | …of those, newlines inside an inline table's pair |"
    );
    println!("|---|---:|---:|---:|---:|---:|");
    let mut unexplained = 0;
    for k in 0..3 {
        let only_ours = examples[k].iter().filter(|e| e.1).count();
        let theirs: Vec<&String> = examples[k].iter().filter(|e| e.2).map(|e| &e.0).collect();
        // Do they read the same as forgo_lib_toml once the pairs are on
        // one line?
        let explained = theirs
            .iter()
            .filter(|s| {
                readings(s)[k + 1]
                    .1
                    .as_ref()
                    .is_some_and(|t| forgo_lib_toml_bench::only_split_pairs(s, t))
            })
            .count();
        unexplained += only_ours + theirs.len() - explained;
        println!(
            "| {} | {} | {} of {} | {} | {} | {} |",
            names[k],
            pct(same_verdict[k], inputs.len()),
            pct(same_values[k], both[k]),
            both[k],
            count(only_ours),
            count(theirs.len()),
            count(explained)
        );
    }
    println!(
        "\nWhere they differ, the other crates accept a line break inside a key/value pair of an inline table: a key at the end of one line and its `= value` on the next, for example. TOML 1.1 allows newlines *between* an inline table's pairs, but not within one: its ABNF has `keyval-sep = ws %x3D ws`, and `ws` is spaces and tabs. forgo_lib_toml rejects them.{}\n",
        if unexplained == 0 {
            " Every difference found is of this kind.".to_string()
        } else {
            format!(" **{unexplained} other differences need a look.**")
        }
    );
    // The disagreements, by what each crate says about them, for the notes.
    if std::env::var("SHOW_DISAGREEMENTS").is_ok() {
        for k in 0..3 {
            for (s, ours, _) in examples[k].iter().take(40) {
                eprintln!(
                    "--- {} (forgo_lib_toml {}):\n{s}",
                    names[k],
                    if *ours { "accepts" } else { "rejects" }
                );
            }
        }
    }
}

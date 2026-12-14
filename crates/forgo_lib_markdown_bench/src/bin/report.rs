//! The comparison report, as GitHub-flavored markdown.
//!
//! ```text
//! scripts/fetch-inputs.sh                         # the real files, once
//! cargo run --release --bin report -- run         # measure, save target/runs/<time>.json
//! cargo run --release --bin report -- render results/*.json > RESULTS.md
//! cargo run --release --bin report -- --quick     # measure once (fewer rounds), print
//! ```
//!
//! `--only html,memory` runs some sections; `render --strict` fails when
//! the runs can't be published (see `forgo_bench_harness::score`). The
//! spec.txt input and the compliance section need the CommonMark and GFM
//! specs, fetched by crates/forgo_lib_markdown/scripts/fetch-*-spec.sh.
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
use forgo_lib_markdown_bench::measure::AGAIN;
use forgo_lib_markdown_bench::{
    CONTENDERS, Example, FORGO, GFM_INPUTS, INPUTS, commonmark_examples, gfm_examples, input_text,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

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
        section: "html",
        index: 0,
        metric: "Markdown to HTML, MB/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "gfm",
        index: 0,
        metric: "GFM to HTML, MB/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "walk",
        index: 0,
        metric: "Parse and visit every node, MB/s",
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
        metric: "Allocations, to HTML",
        better: Better::Lower,
        forgo: FORGO,
        format: int,
        pick: every,
    },
    Scored {
        section: "memory",
        index: 1,
        metric: "Peak heap, to HTML",
        better: Better::Lower,
        forgo: FORGO,
        format: bytes,
        pick: every,
    },
    Scored {
        section: "memory",
        index: 3,
        metric: "Heap kept by the parsed result",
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
        section: "build",
        index: 0,
        metric: "Clean release build, s",
        better: Better::Lower,
        forgo: FORGO,
        format: seconds,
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

/// Why forgo_lib_markdown ties or loses, where it does. A reason with no
/// input covers every input of its metric.
const REASONS: &[Reason] = &[
    Reason {
        metric: "Markdown to HTML, MB/s",
        input: "spec.txt",
        why: "half of spec.txt is its examples, fenced code full of `<`, `>`, `&` and `\"` that HTML must escape (pulldown-cmark leaves `\"` as it is in text, where CommonMark's HTML has `&quot;`); the rest is prose dense with code spans and links, each kept as a record of the document with where it is written and then walked to write HTML, where pulldown-cmark writes HTML from its event stream and keeps no tree",
    },
    Reason {
        metric: "Markdown to HTML, MB/s",
        input: "",
        why: "pulldown-cmark writes HTML from its event stream and keeps no tree; forgo_lib_markdown builds a document (every block and inline, with where each is written) and walks it, so on a small text its fixed costs (a copy of the text, a dozen arrays) weigh more",
    },
    Reason {
        metric: "GFM to HTML, MB/s",
        input: "",
        why: "as for CommonMark, and pulldown-cmark has no autolinks without `<>` and no tag filter, so it skips the scans for `www.`, `http://` and email addresses, and the tag check, that GFM asks for",
    },
    Reason {
        metric: "Parse and visit every node, MB/s",
        input: "spec.txt",
        why: "spec.txt's prose is dense with code spans, links and emphasis: forgo_lib_markdown makes each an inline record in the document, with where it is written, before any is visited; pulldown-cmark's events are made as they are read, and dropped",
    },
    Reason {
        metric: "Parse and visit every node, MB/s",
        input: "",
        why: "pulldown-cmark's events are made as they are read, and dropped; the document is built whole (every block and inline, with where each is written) before it is visited",
    },
    Reason {
        metric: "Latency, p99 µs",
        input: "",
        why: "a document is a copy of the text and a dozen arrays (blocks, lines, inlines, links, side text, labels), against pulldown-cmark's event stream: on a 1 KB text, that fixed cost is much of the time",
    },
    Reason {
        metric: "Allocations, to HTML",
        input: "",
        why: "a document is a copy of the text and separate arrays (blocks, lines, inlines, links, side text, definitions' labels), and the inline parser keeps its own stacks: about 20 allocations for any document, however small; pulldown-cmark keeps one tree of blocks and reuses its buffers",
    },
    Reason {
        metric: "Peak heap, to HTML",
        input: "",
        why: "the document keeps a copy of the text, and a record for every block (68 bytes) and inline (40 bytes) with where it is written, until the HTML is written; pulldown-cmark holds its block tree and the HTML",
    },
    Reason {
        metric: "Heap kept by the parsed result",
        input: "",
        why: "the document owns a copy of the text and records where every block and inline is written; pulldown-cmark's events borrow the text and carry no positions",
    },
    Reason {
        metric: "Threads, separate documents: MB/s in total",
        input: "",
        why: "each thread converts its own document, so the single-thread result holds thread for thread, and the documents' arrays meet in the allocator",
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

/// Inputs of the thread section.
const THREAD_INPUTS: &[&str] = &["spec.txt", "README 1 KB"];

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
    let timeout = Duration::from_secs(300);
    let names: Vec<&str> = CONTENDERS.iter().map(|c| c.name).collect();
    let threads = sample::thread_counts(run.machine.p_cores, run.machine.logical_cpus);
    let all_inputs: Vec<&str> = INPUTS.iter().map(|(n, _)| *n).collect();
    let grid = |section: &str, exe: &Path, crates: &[&str], inputs: &[&str]| -> Vec<Job> {
        let mut jobs = Vec::new();
        for input in inputs {
            for c in crates {
                jobs.push(job(exe, section, c, input, input, &[], quick));
            }
        }
        jobs
    };

    if args.wants("html") {
        run.section("html", 2.0, || {
            let mut jobs = Vec::new();
            for input in &all_inputs {
                for name in &names {
                    jobs.push(job(&m, "html", name, input, input, &[], quick));
                    if *name == FORGO {
                        jobs.push(job(&m, "html", AGAIN, input, input, &[], quick));
                    }
                }
            }
            child::interleave("html", &jobs, rounds, timeout)
        });
    }
    if args.wants("gfm") {
        run.section("gfm", 2.0, || {
            let jobs = grid("gfm", &m, &names, GFM_INPUTS);
            child::interleave("gfm", &jobs, rounds, timeout)
        });
    }
    if args.wants("walk") {
        run.section("walk", 2.0, || {
            let jobs = grid("walk", &m, &names, &all_inputs);
            child::interleave("walk", &jobs, rounds, timeout)
        });
    }
    if args.wants("latency") {
        run.section("latency", 2.0, || {
            let jobs = grid("latency", &m, &names, &["README 1 KB"]);
            child::interleave("latency", &jobs, if quick { 1 } else { 2 }, timeout)
        });
    }
    if args.wants("memory") {
        run.section("memory", 2.0, || {
            let jobs = grid("memory", &mm, &names, &all_inputs);
            child::interleave("memory", &jobs, 1, timeout)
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

/// Write a file as HTML, and print the HTML's length, with each crate's
/// default features.
fn probe_list() -> Vec<probes::Probe> {
    let forgo = crate_dir().join("../forgo_lib_markdown");
    let forgo = forgo.canonicalize().unwrap_or(forgo);
    vec![
        probe(
            FORGO,
            &format!(
                "forgo_lib_markdown = {{ path = {:?} }}",
                forgo.display().to_string()
            ),
            "    let html = forgo_lib_markdown::Document::parse(&text).to_html();\n    println!(\"{}\", html.len());",
        ),
        probe(
            "pulldown-cmark",
            "pulldown-cmark = \"=0.13.6\"",
            "    let mut html = String::new();\n    pulldown_cmark::html::push_html(&mut html, pulldown_cmark::Parser::new(&text));\n    println!(\"{}\", html.len());",
        ),
        probe(
            "comrak",
            "comrak = \"=1.4.0\"",
            "    let html = comrak::markdown_to_html(&text, &comrak::Options::default());\n    println!(\"{}\", html.len());",
        ),
        probe(
            "markdown",
            "markdown = \"=1.0.0\"",
            "    let html = markdown::to_html(&text);\n    println!(\"{}\", html.len());",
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
    let problems = score::problems(runs, &rows, Some(("html", FORGO, AGAIN)));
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
    println!("# forgo_lib_markdown: how it compares\n");
    println!(
        "Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_markdown_bench` from {} saved run{} ([`results/`](results)), on {} ({} performance and {} efficiency cores, {:.0} GiB), {}, {} profile, commit `{}`.\n",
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
        "forgo_lib_markdown against the best other crate on each measurement: {}. A win is at least {:.0}% better in every run; a loss at least {:.0}% worse in the median run; anything between is a tie. Every tie and loss says why.\n",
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
    crates_table();
    compliance();
    speed(runs);
    gfm(runs);
    walk(runs);
    latency(runs);
    memory(runs);
    threads(runs);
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

fn crates_table() {
    println!("## The crates\n");
    println!("| Crate | Version | What it parses into |");
    println!("|---|---|---|");
    for c in CONTENDERS {
        println!("| {} | {} | {} |", c.name, c.version, c.produces);
    }
    println!(
        "\nEach is set to write HTML as CommonMark has it: raw HTML kept and no link left out (comrak's `render.unsafe`, markdown's `allow_dangerous_html` and `allow_dangerous_protocol`).\n"
    );
}

fn speed(runs: &[Run]) {
    if !has(runs, "html") {
        return not_measured("Speed: Markdown to HTML");
    }
    println!("## Speed: Markdown to HTML\n");
    println!(
        "MB/s of Markdown written as HTML (CommonMark, no extensions), higher is better. forgo_lib_markdown is timed twice (\"again\"), as a check on the measurement.\n"
    );
    let inputs: Vec<&str> = INPUTS.iter().map(|(n, _)| *n).collect();
    grid(runs, "html", &inputs, Better::Higher, sig);
    println!("\nThe inputs:\n");
    for (name, about) in INPUTS {
        let len = input_text(name).map_or(0, |t| t.len());
        println!("- **{name}** ({}): {about}", bytes(len as f64));
    }
    println!(
        "\nspec.txt is fetched by forgo_lib_markdown's `scripts/fetch-commonmark-spec.sh` (tag 0.31.2); RELEASES.md (rust-lang/rust at `d30ea07`) and the awesome-rust README (at `962b157`) by `scripts/fetch-inputs.sh`, checked by SHA-256.\n"
    );
}

fn gfm(runs: &[Run]) {
    if !has(runs, "gfm") {
        return not_measured("Speed: GitHub Flavored Markdown to HTML");
    }
    println!("## Speed: GitHub Flavored Markdown to HTML\n");
    println!(
        "The same with GFM's extensions on, as each crate has them: tables, strikethrough, task lists and footnotes in all four; autolinks without `<>` in all but pulldown-cmark; the tag filter in forgo_lib_markdown and markdown. MB/s, higher is better.\n"
    );
    grid(runs, "gfm", GFM_INPUTS, Better::Higher, sig);
    println!();
}

fn walk(runs: &[Run]) {
    if !has(runs, "walk") {
        return not_measured("Speed: parse and visit every node");
    }
    println!("## Speed: parse and visit every node\n");
    println!(
        "Parse, then visit every node of what the parser made (blocks, inlines, text) and read its text: forgo_lib_markdown's document, pulldown-cmark's events, comrak's arena, markdown's mdast. MB/s, higher is better.\n"
    );
    let inputs: Vec<&str> = INPUTS.iter().map(|(n, _)| *n).collect();
    grid(runs, "walk", &inputs, Better::Higher, sig);
    println!();
}

fn latency(runs: &[Run]) {
    if !has(runs, "latency") {
        return not_measured("Latency");
    }
    println!("## Latency\n");
    println!(
        "Single conversions of the 1 KB README to HTML, each timed on its own: µs at each percentile of {} calls, and the first call in a fresh process (cold). Lower is better.\n",
        if runs[0].quick { "20,000" } else { "200,000" }
    );
    let titles = ["cold", "p50", "p90", "p99", "p99.9"];
    let input = "README 1 KB";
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
        "Counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is). Lower is better.\n"
    );
    let inputs: Vec<String> = INPUTS.iter().map(|(n, _)| n.to_string()).collect();
    let names = crates(runs, "memory");
    let tables: [MemoryTable; 4] = [
        (
            "Allocations, to HTML",
            0,
            int,
            "one conversion, including reallocations",
        ),
        (
            "Peak heap, to HTML",
            1,
            bytes,
            "the most held at once, in bytes requested, the HTML included",
        ),
        (
            "Peak heap, to HTML, as reserved",
            2,
            bytes,
            "the same in the system allocator's size classes",
        ),
        (
            "Heap kept by the parsed result",
            3,
            bytes,
            "what the parsed document holds; pulldown-cmark's events collected in a `Vec`",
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
            let t: usize = t.parse().ok()?;
            Some((label.clone(), t))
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
        "Each thread converts its own copy of the input to HTML in a loop; MB/s summed over the threads, higher is better. This machine has {} performance and {} efficiency cores.\n",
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

fn builds(runs: &[Run]) {
    if !has(runs, "build") {
        return not_measured("Build time and binary size");
    }
    println!("## Build time and binary size\n");
    println!(
        "A small program per crate (read a file, write it as HTML, print the HTML's length), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of {}), release with one job (`-j1`), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = \"z\"`, minus the same program with the standard library only.\n",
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
    println!(
        "\ncomrak's default features include its command-line tool and syntect highlighting; the probe uses them, as a `cargo add comrak` would.\n"
    );
}

fn method(runs: &[Run]) {
    println!("## How this is measured\n");
    println!(
        "- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one crate on one input. Within an input the crates' order rotates every round; each cell is the median of its samples (7 rounds; 1 for memory, 2 for latency, 3 for threads; fewer with `--quick`)."
    );
    println!(
        "- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window."
    );
    println!(
        "- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for threads), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`."
    );
    println!(
        "- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_markdown is also timed against itself: a spread over 3% makes the runs unpublishable."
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
// Compliance (no timing: computed when rendering)
// ---------------------------------------------------------------------------

/// How many of `examples` `f` writes exactly, and with line breaks between
/// tags ignored.
fn passes(examples: &[Example], f: fn(&str) -> String) -> (usize, usize) {
    let (mut exact, mut loose) = (0, 0);
    for e in examples {
        let got = f(&e.markdown);
        exact += usize::from(e.matches(&got, false));
        loose += usize::from(e.matches(&got, true));
    }
    (exact, loose)
}

fn compliance() {
    let commonmark = commonmark_examples();
    let gfm = gfm_examples();
    if commonmark.is_empty() {
        return not_measured("Compliance");
    }
    println!("## Compliance\n");
    println!(
        "The CommonMark spec's {} examples (0.31.2), and GFM's {} extension examples (the GFM spec's, and cmark-gfm's `extensions.txt`), through each crate's HTML: written exactly as the spec writes them, and the same but for line breaks between tags. The specs are fetched by forgo_lib_markdown's `scripts/fetch-commonmark-spec.sh` and `fetch-gfm-spec.sh`.\n",
        count(commonmark.len()),
        count(gfm.len())
    );
    println!(
        "| Crate | CommonMark, exact | CommonMark, but for line breaks | GFM, exact | GFM, but for line breaks |"
    );
    println!("|---|--:|--:|--:|--:|");
    for c in CONTENDERS {
        let (a, b) = passes(&commonmark, c.html);
        let (g, h) = if gfm.is_empty() {
            (0, 0)
        } else {
            passes(&gfm, c.gfm)
        };
        let of = |n: usize, total: usize| format!("{} / {}", count(n), count(total));
        println!(
            "| {} | {} | {} | {} | {} |",
            c.name,
            of(a, commonmark.len()),
            of(b, commonmark.len()),
            of(g, gfm.len()),
            of(h, gfm.len())
        );
    }
    println!(
        "\nThe spec's examples change between versions: pulldown-cmark, comrak and markdown may follow an earlier CommonMark (0.30, or 0.29 under GFM) where 0.31.2 differs, as in what counts as punctuation, an HTML comment or a block-level tag. pulldown-cmark has no autolinks without `<>` or tag filter, and comrak no tag filter.\n"
    );
}

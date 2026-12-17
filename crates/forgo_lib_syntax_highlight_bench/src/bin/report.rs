//! The comparison report, as GitHub-flavored markdown.
//!
//! ```text
//! scripts/fetch-inputs.sh                         # the real files, once
//! other/setup.sh                                  # Shiki (npm), once
//! cargo run --release --bin report -- run         # measure, save target/runs/<time>.json
//! cargo run --release --bin report -- render results/*.json > RESULTS.md
//! cargo run --release --bin report -- --quick     # measure once (fewer rounds), print
//! ```
//!
//! `--only html,memory` runs some sections; `render --strict` fails when
//! the runs can't be published (see `forgo_bench_harness::score`).
//!
//! Every number comes from the `measure` and `measure-mem` binaries (and
//! Shiki's driver, under Node), a fresh process per sample; this binary
//! schedules them and renders the results.

use forgo_bench_harness::child::{self, Job, Samples};
use forgo_bench_harness::format::{bytes, int, seconds, sig};
use forgo_bench_harness::machine::{self, Machine};
use forgo_bench_harness::runs::{Run, across};
use forgo_bench_harness::score::{self, Better, Reason, Scored, every};
use forgo_bench_harness::table::Grid;
use forgo_bench_harness::{Args, Command, probes, sample, sibling};
use forgo_lib_syntax_highlight_bench::measure::AGAIN;
use forgo_lib_syntax_highlight_bench::{
    CONTENDERS, FORGO, INPUTS, RUST_1K, SHIKI, SHIKI_VERSION, SMALL, input_language, input_path,
    input_text, shiki_driver, shiki_installed, shiki_modules,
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
        metric: "Highlight to HTML, MB/s",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "cold",
        index: 0,
        metric: "First highlight in a new process, ms",
        better: Better::Lower,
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
        metric: "Allocations, per highlight",
        better: Better::Lower,
        forgo: FORGO,
        format: int,
        pick: every,
    },
    Scored {
        section: "memory",
        index: 1,
        metric: "Peak heap, per highlight",
        better: Better::Lower,
        forgo: FORGO,
        format: bytes,
        pick: every,
    },
    Scored {
        section: "threads",
        index: 0,
        metric: "Threads: MB/s in total",
        better: Better::Higher,
        forgo: FORGO,
        format: sig,
        pick: at_p_and_all,
    },
    Scored {
        section: "edit",
        index: 1,
        metric: "Keystroke to repaint, p50 µs",
        better: Better::Lower,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "edit",
        index: 3,
        metric: "Keystroke to repaint, p99 µs",
        better: Better::Lower,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "open",
        index: 0,
        metric: "A file opened, its first 60 lines painted, ms",
        better: Better::Lower,
        forgo: FORGO,
        format: sig,
        pick: every,
    },
    Scored {
        section: "document",
        index: 0,
        metric: "An open document's memory",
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

/// Why forgo_lib_syntax_highlight ties or loses, where it does. A reason
/// with no input covers every input of its metric.
const REASONS: &[Reason] = &[
    Reason {
        metric: "Highlight to HTML, MB/s",
        input: "jquery.min.js",
        why: "a line of 87 KB: JavaScript's grammar asks at many places whether an arrow function follows, its look-ahead reading on through the line (near linear since A2, at a third of the speed of jQuery's 10,000 lines); tree-sitter parses the line once",
    },
    Reason {
        metric: "Highlight to HTML, MB/s",
        input: "",
        why: "VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes, asked in VS Code's order at each place an automaton says one could match; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML",
    },
    Reason {
        metric: "First highlight in a new process, ms",
        input: "twitter.json",
        why: "JSON has a fast lexer, so no grammar is read: the time is the first lookup making the list of the 72 languages (0.1 ms) and the theme read from its JSON for the inline styles (0.08 ms); tree-sitter writes classes and has no theme",
    },
    Reason {
        metric: "First highlight in a new process, ms",
        input: "jquery.min.js",
        why: "its first 2 KB is one line, the licence comment: syntect compiles its regexes as it first meets them, so a comment needs few; JavaScript's grammar is read and its rules built whole on first use (its patterns are stored compiled)",
    },
    Reason {
        metric: "First highlight in a new process, ms",
        input: "",
        why: "a TextMate grammar is read from its JSON and its rules built on first use (its patterns are stored compiled), with the grammars it includes; tree-sitter's parsers are compiled C tables, ready at once",
    },
    Reason {
        metric: "Allocations, per highlight",
        input: "vec.rs",
        why: "Rust has a fast lexer: what's counted is the HTML, one string grown as it's written (by doubling), and the style of each scope met, made once",
    },
    Reason {
        metric: "Allocations, per highlight",
        input: "twitter.json",
        why: "JSON has a fast lexer: what's counted is the HTML, one string grown as it's written (by doubling), and the style of each scope met, made once",
    },
    Reason {
        metric: "Allocations, per highlight",
        input: "",
        why: "a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes",
    },
    Reason {
        metric: "Peak heap, per highlight",
        input: "jquery.min.js",
        why: "a line of 87 KB: the regex VM's backtracking stack grows with the text a pattern loops over (19 MB at its height here, 32 bytes for each step it may undo)",
    },
    Reason {
        metric: "Peak heap, per highlight",
        input: "bootstrap.min.css",
        why: "a line of 233 KB is tokenized at once: its 50,000 tokens are held together (1.6 MB), besides the HTML with inline styles",
    },
    Reason {
        metric: "Peak heap, per highlight",
        input: "",
        why: "the HTML with inline styles is a span for every scope, nested as the scopes are, with its `style`; syntect writes a span for each run of one colour, so its HTML is smaller (the HTML grows by doubling); and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half)",
    },
    Reason {
        metric: "Keystroke to repaint, p50 µs",
        input: "jquery.min.js",
        why: "a line of 87 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before",
    },
    Reason {
        metric: "Keystroke to repaint, p50 µs",
        input: "bootstrap.min.css",
        why: "a line of 233 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before",
    },
    Reason {
        metric: "Keystroke to repaint, p99 µs",
        input: "jquery.min.js",
        why: "a line of 87 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before",
    },
    Reason {
        metric: "Keystroke to repaint, p99 µs",
        input: "bootstrap.min.css",
        why: "a line of 233 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before",
    },
    Reason {
        metric: "A file opened, its first 60 lines painted, ms",
        input: "jquery.min.js",
        why: "the first screen holds a line of 87 KB, highlighted whole before it's painted; tree-sitter parses the file once and queries what's on screen. Planned: a long line highlighted as far as the screen shows, the rest between frames",
    },
    Reason {
        metric: "A file opened, its first 60 lines painted, ms",
        input: "bootstrap.min.css",
        why: "the first screen holds a line of 233 KB, highlighted whole before it's painted; tree-sitter parses the file once and queries what's on screen. Planned: a long line highlighted as far as the screen shows, the rest between frames",
    },
    Reason {
        metric: "An open document's memory",
        input: "jquery.min.js",
        why: "a line of 87 KB: the regex VM's backtracking stack grows to 12.6 MB on it and is kept for the next search, as are the line's tokens (1.6 MB); to be trimmed after a long line",
    },
    Reason {
        metric: "An open document's memory",
        input: "server.go",
        why: "of the document's memory, 1.7 MB is the tokenizer's own (the same for any highlight): mostly its memo of where each scanner's patterns last matched, with their captures, kept per scanner; each line's state and highlighting are the rest. tree-sitter's tree is compact",
    },
    Reason {
        metric: "Threads: MB/s in total",
        input: "",
        why: "each thread highlights its own copy with its own highlighter, so the single-thread result holds thread for thread",
    },
    Reason {
        metric: "Clean release build, s",
        input: "",
        why: "the crate holds VS Code's 72 grammars (4.9 MB of JSON, and their patterns compiled, 2 MB) and a regex engine with Unicode's tables by default; a program that wants a few languages can turn the rest off",
    },
    Reason {
        metric: "Binary size (fat LTO, stripped)",
        input: "",
        why: "the default build embeds every grammar (4.9 MB of JSON, and their patterns compiled, 2 MB) for 72 languages; the other probes have a few languages, or syntect's packed definitions; features keep only the languages a program wants",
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
    name: &str,
    input: &str,
    label: &str,
    extra: &[String],
    quick: bool,
) -> Job {
    let mut args: Vec<String> = vec![section.into(), name.into(), input.into()];
    args.extend(extra.iter().cloned());
    if quick {
        args.push("--quick".into());
    }
    Job {
        krate: name.into(),
        input: label.into(),
        exe: exe.to_path_buf(),
        args,
    }
}

/// Shiki's driver on an input, under Node.
fn shiki_job(section: &str, input: &str, quick: bool) -> Job {
    let file = if input == SMALL {
        let path = crate_dir().join("target/other/rust-1k.rs");
        std::fs::write(&path, RUST_1K).unwrap_or_else(|e| fail(e));
        path
    } else {
        input_path(input)
    };
    // The driver finds Shiki through this; Job has no environment, so it
    // runs `env`.
    let mut args = vec![
        format!("SHIKI_MODULES={}", shiki_modules().display()),
        "node".into(),
        shiki_driver().display().to_string(),
        section.into(),
        file.display().to_string(),
        input_language(input).unwrap_or("text").into(),
    ];
    if quick {
        args.push("--quick".into());
    }
    Job {
        krate: SHIKI.into(),
        input: input.into(),
        exe: PathBuf::from("/usr/bin/env"),
        args,
    }
}

/// Inputs of the thread section.
const THREAD_INPUTS: &[&str] = &["vec.rs", "server.go"];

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
    let shiki = shiki_installed();
    if !shiki {
        eprintln!("Shiki isn't installed (other/setup.sh): measuring without it");
    }
    let rounds = if quick { 3 } else { 7 };
    let timeout = Duration::from_secs(300);
    let names: Vec<&str> = CONTENDERS.iter().map(|c| c.name).collect();
    let threads = sample::thread_counts(run.machine.p_cores, run.machine.logical_cpus);
    let inputs: Vec<&str> = INPUTS.iter().map(|i| i.0).collect();
    let with_shiki = |section: &str, inputs: &[&str], jobs: &mut Vec<Job>| {
        if shiki {
            for input in inputs {
                jobs.push(shiki_job(section, input, quick));
            }
        }
    };

    if args.wants("html") {
        run.section("html", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for name in &names {
                    jobs.push(job(&m, "html", name, input, input, &[], quick));
                    if *name == FORGO {
                        jobs.push(job(&m, "html", AGAIN, input, input, &[], quick));
                    }
                }
            }
            with_shiki("html", &inputs, &mut jobs);
            child::interleave("html", &jobs, rounds, timeout)
        });
    }
    if args.wants("cold") {
        run.section("cold", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for name in &names {
                    jobs.push(job(&m, "cold", name, input, input, &[], quick));
                }
            }
            with_shiki("cold", &inputs, &mut jobs);
            child::interleave("cold", &jobs, rounds, timeout)
        });
    }
    if args.wants("latency") {
        run.section("latency", 2.0, || {
            let mut jobs: Vec<Job> = names
                .iter()
                .map(|n| job(&m, "latency", n, SMALL, SMALL, &[], quick))
                .collect();
            with_shiki("latency", &[SMALL], &mut jobs);
            child::interleave("latency", &jobs, if quick { 1 } else { 2 }, timeout)
        });
    }
    if args.wants("memory") {
        run.section("memory", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for name in &names {
                    jobs.push(job(&mm, "memory", name, input, input, &[], quick));
                }
            }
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
    // The editor's measures: each highlighter with a document open.
    let editors: Vec<&str> = names.clone();
    if args.wants("edit") {
        run.section("edit", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for name in &editors {
                    jobs.push(job(&m, "edit", name, input, input, &[], quick));
                }
            }
            child::interleave("edit", &jobs, if quick { 1 } else { 3 }, timeout)
        });
    }
    if args.wants("open") {
        run.section("open", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for name in &editors {
                    jobs.push(job(&m, "open", name, input, input, &[], quick));
                }
            }
            child::interleave("open", &jobs, rounds, timeout)
        });
    }
    if args.wants("document") {
        run.section("document", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for name in &editors {
                    jobs.push(job(&mm, "document", name, input, input, &[], quick));
                }
            }
            child::interleave("document", &jobs, 1, timeout)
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

/// Highlight a file as Rust to HTML, and print the HTML's length, with
/// each crate's default features.
fn probe_list() -> Vec<probes::Probe> {
    let forgo = crate_dir().join("../forgo_lib_syntax_highlight");
    let forgo = forgo.canonicalize().unwrap_or(forgo);
    vec![
        probe(
            FORGO,
            &format!(
                "forgo_lib_syntax_highlight = {{ path = {:?} }}",
                forgo.display().to_string()
            ),
            "    use forgo_lib_syntax_highlight::{Highlighter, Language, Theme, html};\n    let options = html::Options::inline(Theme::github_dark_default());\n    let out = Highlighter::new(Language::find(\"rust\").unwrap()).to_html(&text, &options);\n    println!(\"{}\", out.len());",
        ),
        probe(
            "syntect",
            "syntect = { version = \"=5.3.0\", default-features = false, features = [\"default-fancy\"] }",
            "    let ss = syntect::parsing::SyntaxSet::load_defaults_newlines();\n    let ts = syntect::highlighting::ThemeSet::load_defaults();\n    let syntax = ss.find_syntax_by_token(\"rs\").unwrap();\n    let out = syntect::html::highlighted_html_for_string(&text, &ss, syntax, &ts.themes[\"base16-ocean.dark\"]).unwrap();\n    println!(\"{}\", out.len());",
        ),
        probe(
            "tree-sitter-highlight",
            "tree-sitter-highlight = \"=0.27.3\"\ntree-sitter-rust = \"=0.24.2\"",
            "    use tree_sitter_highlight::{HighlightConfiguration, Highlighter, HtmlRenderer};\n    let names = [\"comment\", \"function\", \"keyword\", \"string\", \"type\", \"variable\"];\n    let mut c = HighlightConfiguration::new(tree_sitter_rust::LANGUAGE.into(), \"rust\", tree_sitter_rust::HIGHLIGHTS_QUERY, tree_sitter_rust::INJECTIONS_QUERY, \"\").unwrap();\n    c.configure(&names);\n    let mut h = Highlighter::new();\n    let events = h.highlight(&c, text.as_bytes(), None, None, |_| None).unwrap();\n    let mut r = HtmlRenderer::new();\n    r.render(events, text.as_bytes(), &|hl, out: &mut Vec<u8>| out.extend_from_slice(names[hl.0].as_bytes())).unwrap();\n    println!(\"{}\", r.html.len());",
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
    let sample_of = |name: &str, input: &str, r: Result<Vec<f64>, String>| match r {
        Ok(v) => Samples {
            krate: name.into(),
            input: input.into(),
            values: vec![v],
            failure: None,
        },
        Err(e) => Samples {
            krate: name.into(),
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
    println!("# forgo_lib_syntax_highlight: how it compares\n");
    println!(
        "Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_syntax_highlight_bench` from {} saved run{} ([`results/`](results)), on {} ({} performance and {} efficiency cores, {:.0} GiB), {}, {} profile, commit `{}`.\n",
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
        "forgo_lib_syntax_highlight against the best other highlighter on each measurement: {}. A win is at least {:.0}% better in every run; a loss at least {:.0}% worse in the median run; anything between is a tie. Every tie and loss says why.\n",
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
    highlighters();
    agreement();
    speed(runs);
    cold(runs);
    latency(runs);
    memory(runs);
    threads(runs);
    editing(runs);
    builds(runs);
    method(runs);
}

/// The highlighters a section measured, from the first run that has it.
fn crates(runs: &[Run], section: &str) -> Vec<String> {
    runs.iter()
        .find(|r| r.sections.iter().any(|s| s.name == section))
        .map_or_else(Vec::new, |r| r.crates(section))
}

/// Whether any run has a section (builds can be measured on their own).
fn has(runs: &[Run], section: &str) -> bool {
    runs.iter()
        .any(|r| r.sections.iter().any(|s| s.name == section))
}

fn not_measured(title: &str) {
    println!("## {title}\n\nNot measured in these runs.\n");
}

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

fn highlighters() {
    println!("## The highlighters\n");
    println!("| Highlighter | Version | What it runs |");
    println!("|---|---|---|");
    for c in CONTENDERS {
        println!("| {} | {} | {} |", c.name, c.version, c.engine);
    }
    println!(
        "| {SHIKI} | {SHIKI_VERSION} (Node {}) | VS Code's TextMate grammars on vscode-textmate's port and Oniguruma compiled to WebAssembly (JavaScript) |",
        node_version()
    );
    println!(
        "\nEach writes HTML in its own usual way: forgo_lib_syntax_highlight, syntect and Shiki with inline styles (GitHub Dark; syntect's base16-ocean.dark, as it has no GitHub theme), tree-sitter-highlight with a class per highlight name (it has no themes). syntect's Sublime syntaxes have no TypeScript, and tree-sitter's Markdown needs two grammars joined by injections, not set up here: those cells are empty. inkjet isn't here: it pins tree-sitter 0.23, which can't share a build with tree-sitter-highlight 0.27 (both link tree-sitter's C library), and runs the same engine.\n"
    );
}

fn node_version() -> String {
    std::process::Command::new("node")
        .arg("--version")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "not found".into())
}

fn agreement() {
    println!("## What they colour like\n");
    println!(
        "Speed means little without the colours people expect. forgo_lib_syntax_highlight gives the scopes VS Code gives: its tests run VS Code's own colorize tests (109 fixtures, every token's scopes, and 196,910 colours under VS Code's ten default themes) with no difference, and its fast lexers give the scopes of the grammars they stand for, byte for byte. Shiki runs the same grammars on vscode-textmate's code and Oniguruma itself, so it colours as VS Code does too. syntect runs Sublime Text's definitions, and tree-sitter its own queries: both colour differently, by design.\n"
    );
}

fn speed(runs: &[Run]) {
    if !has(runs, "html") {
        return not_measured("Speed: highlighting to HTML");
    }
    println!("## Speed: highlighting to HTML\n");
    println!(
        "MB/s of source highlighted and written as HTML, higher is better; \"—\" where a highlighter doesn't have the language. forgo_lib_syntax_highlight uses its fast lexers where it has one (Rust, JSON) and VS Code's grammars elsewhere; the (TextMate) row runs every language on its grammar. It's timed twice (\"again\"), as a check on the measurement.\n"
    );
    let inputs: Vec<&str> = INPUTS.iter().map(|i| i.0).collect();
    grid(runs, "html", &inputs, Better::Higher, sig);
    println!(
        "\nThe inputs, fetched by `scripts/fetch-inputs.sh` at pinned commits and tags and checked by SHA-256:\n"
    );
    for (name, language, about) in INPUTS {
        let len = input_text(name).map_or(0, |t| t.len());
        println!("- **{name}** ({language}, {}): {about}", bytes(len as f64));
    }
    println!();
}

fn cold(runs: &[Run]) {
    if !has(runs, "cold") {
        return not_measured("First highlight in a new process");
    }
    println!("## First highlight in a new process\n");
    println!(
        "Milliseconds from nothing loaded to the HTML of the input's first 2 KB, in a fresh process: what a command-line tool, or a page's first code block, waits. Grammars, syntax sets, queries and (for Shiki) its modules and WebAssembly load in this time. Lower is better.\n"
    );
    let inputs: Vec<&str> = INPUTS.iter().map(|i| i.0).collect();
    grid(runs, "cold", &inputs, Better::Lower, sig);
    println!();
}

fn latency(runs: &[Run]) {
    if !has(runs, "latency") {
        return not_measured("Latency");
    }
    println!("## Latency\n");
    println!(
        "Single highlights of a 1 KB Rust module to HTML, each timed on its own: µs at each percentile of {} calls, and the first call in a fresh process (cold). Lower is better.\n",
        if runs[0].quick { "5,000" } else { "50,000" }
    );
    let titles = ["cold", "p50", "p90", "p99", "p99.9"];
    println!("| Highlighter | {} |", titles.join(" | "));
    println!("|---|{}", "--:|".repeat(titles.len()));
    for c in &crates(runs, "latency") {
        let cells: Vec<String> = (0..titles.len())
            .map(|i| across(runs, "latency", c, SMALL, i).map_or("—".into(), sig))
            .collect();
        println!("| {c} | {} |", cells.join(" | "));
    }
    println!();
}

/// An editing table: title, section, value index, format, what it shows.
type EditingTable = (
    &'static str,
    &'static str,
    usize,
    fn(f64) -> String,
    &'static str,
);

fn editing(runs: &[Run]) {
    if !has(runs, "edit") && !has(runs, "open") && !has(runs, "document") {
        return not_measured("Editing");
    }
    println!("## Editing\n");
    println!(
        "Each highlighter with a document open, as an editor keeps it (see `src/editing.rs`): forgo_lib_syntax_highlight's `Document`; syntect with each line's start state and scope operations kept, lines parsed again from an edit until one ends as before; tree-sitter's tree edited and parsed again incrementally, then its highlight query run over the lines on screen (as Helix, Zed and Neovim do; tree-sitter-highlight has no incremental API, and its locals and injections are left out). Lines are written as HTML with classes. Lower is better.\n"
    );
    let inputs: Vec<String> = INPUTS.iter().map(|i| i.0.to_string()).collect();
    let tables: [EditingTable; 4] = [
        (
            "Keystroke to repaint, p50 µs",
            "edit",
            1,
            sig,
            "a character typed at a random place, then the 60 lines around it brought up to date and painted; the rest of the document is brought up to date between keystrokes, untimed. The median of up to 2,000 keystrokes (20,000 in full runs) or 1 s of them (5 s)",
        ),
        (
            "Keystroke to repaint, p99 µs",
            "edit",
            3,
            sig,
            "the same, the 99th percentile",
        ),
        (
            "A file opened, its first 60 lines painted, ms",
            "open",
            0,
            sig,
            "the document made from the whole text and its first screen painted, the grammar already loaded: what opening a file waits",
        ),
        (
            "An open document's memory",
            "document",
            0,
            bytes,
            "the heap a document holds with every line highlighted, after two others were opened and dropped (so what a highlighter makes lazily and shares between documents isn't counted against one), counted as the memory section counts (tree-sitter's C allocations included): the text, line states and highlighting, or the tree",
        ),
    ];
    for (title, section, index, format, about) in tables {
        if !has(runs, section) {
            continue;
        }
        println!("**{title}** ({about}):\n");
        print!(
            "{}",
            Grid {
                section,
                index,
                crates: crates(runs, section),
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

/// A memory table: title, value index, format, what it shows.
type MemoryTable = (&'static str, usize, fn(f64) -> String, &'static str);

fn memory(runs: &[Run]) {
    if !has(runs, "memory") {
        return not_measured("Memory");
    }
    println!("## Memory\n");
    println!(
        "Counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is), for one highlight after a first one (so grammars loaded once aren't counted). Shiki, under Node, isn't counted. Lower is better.\n"
    );
    let inputs: Vec<String> = INPUTS.iter().map(|i| i.0.to_string()).collect();
    let names = crates(runs, "memory");
    let tables: [MemoryTable; 3] = [
        (
            "Allocations, per highlight",
            0,
            int,
            "including reallocations",
        ),
        (
            "Peak heap, per highlight",
            1,
            bytes,
            "the most held at once, in bytes requested, the HTML included",
        ),
        (
            "Peak heap, as reserved",
            2,
            bytes,
            "the same in the system allocator's size classes",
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

fn threads(runs: &[Run]) {
    if !has(runs, "threads") {
        return not_measured("Threads");
    }
    let m = &runs[0].machine;
    println!("## Threads\n");
    println!(
        "Each thread highlights its own copy of the input to HTML in a loop; MB/s summed over the threads, higher is better. This machine has {} performance and {} efficiency cores.\n",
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
                titles: Some(
                    cols.iter()
                        .map(|(_, t)| if *t == 1 {
                            "1 thread".into()
                        } else {
                            format!("{t} threads")
                        })
                        .collect()
                ),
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
        "A small program per highlighter (read a file, highlight it as Rust to HTML, print the length), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of {}), release with one job (`-j1`), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = \"z\"`, minus the same program with the standard library only.\n",
        if runs[0].quick { 1 } else { 5 }
    );
    println!(
        "| Highlighter | release | release, `-j1` | check | debug | size | size, `opt-level = \"z\"` |"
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
        "\nforgo_lib_syntax_highlight's defaults hold all 72 of VS Code's languages; tree-sitter's probe holds Rust only, syntect's its packed definitions for some 70 languages.\n"
    );
}

fn method(runs: &[Run]) {
    println!("## How this is measured\n");
    println!(
        "- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one highlighter on one input; Shiki's samples run its driver (`other/shiki_driver.mjs`) under Node the same way. Within an input the highlighters' order rotates every round; each cell is the median of its samples (7 rounds; 1 for memory, 2 for latency, 3 for threads; fewer with `--quick`)."
    );
    println!(
        "- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window."
    );
    println!(
        "- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for threads), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`."
    );
    println!(
        "- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_syntax_highlight is also timed against itself: a spread over 3% makes the runs unpublishable."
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

//! The comparison report, as GitHub-flavored markdown.
//!
//! ```text
//! scripts/fetch-inputs.sh                         # the Silesia files, once
//! cargo build --release --bins                    # the report runs the other binaries
//! cargo run --release --bin report -- run         # measure, save target/runs/<time>.json
//! cargo run --release --bin report -- render results/*.json > RESULTS.md
//! cargo run --release --bin report -- --quick     # measure once (fewer rounds), print
//! ```
//!
//! `--only compress-6,decompress` runs some sections; `render --strict`
//! fails when the runs can't be published (see
//! `forgo_bench_harness::score`).
//!
//! Every number comes from the `measure` and `measure-mem` binaries, a fresh
//! process per sample; this binary schedules them and renders the results.

use forgo_bench_harness::child::{self, Job, Samples};
use forgo_bench_harness::format::{bytes, int, seconds, sig};
use forgo_bench_harness::machine;
use forgo_bench_harness::runs::{Run, across};
use forgo_bench_harness::score::{self, Better, Reason, Scored, every};
use forgo_bench_harness::table::Grid;
use forgo_bench_harness::{Args, Command, probes, sibling};
use forgo_lib_deflate_bench::measure::{AGAIN, DECOMPRESS_LEVEL};
use forgo_lib_deflate_bench::{CONTENDERS, FORGO, INPUTS, LEVELS, agree};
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

const fn scored(
    section: &'static str,
    index: usize,
    metric: &'static str,
    better: Better,
    format: fn(f64) -> String,
) -> Scored {
    Scored {
        section,
        index,
        metric,
        better,
        forgo: FORGO,
        format,
        pick: every,
    }
}

const SCORED: &[Scored] = &[
    scored(
        "compress-1",
        1,
        "Compressed size, level 1",
        Better::Lower,
        bytes,
    ),
    scored(
        "compress-6",
        1,
        "Compressed size, level 6",
        Better::Lower,
        bytes,
    ),
    scored(
        "compress-9",
        1,
        "Compressed size, level 9",
        Better::Lower,
        bytes,
    ),
    scored(
        "compress-10",
        1,
        "Compressed size, level 10 (optimal)",
        Better::Lower,
        bytes,
    ),
    scored(
        "compress-1",
        0,
        "Compress, level 1, MB/s",
        Better::Higher,
        sig,
    ),
    scored(
        "compress-6",
        0,
        "Compress, level 6, MB/s",
        Better::Higher,
        sig,
    ),
    scored(
        "compress-9",
        0,
        "Compress, level 9, MB/s",
        Better::Higher,
        sig,
    ),
    scored(
        "compress-10",
        0,
        "Compress, level 10 (optimal), MB/s",
        Better::Higher,
        sig,
    ),
    scored("decompress", 0, "Decompress, MB/s", Better::Higher, sig),
    scored(
        "compress-memory",
        1,
        "Compress, peak heap",
        Better::Lower,
        bytes,
    ),
    scored(
        "decompress-memory",
        1,
        "Decompress, peak heap",
        Better::Lower,
        bytes,
    ),
];

/// Why forgo_lib_deflate ties or loses, where it does. A reason with no
/// input covers every input of its metric.
const REASONS: &[Reason] = &[];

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

fn job(exe: &Path, section: &str, krate: &str, input: &str, extra: &[String], quick: bool) -> Job {
    let mut args: Vec<String> = vec![section.into(), krate.into(), input.into()];
    args.extend(extra.iter().cloned());
    if quick {
        args.push("--quick".into());
    }
    Job {
        krate: krate.into(),
        input: input.into(),
        exe: exe.to_path_buf(),
        args,
    }
}

/// Whether a crate has a compression level.
fn has_level(krate: &str, level: u8) -> bool {
    forgo_lib_deflate_bench::contender(krate).is_some_and(|c| (c.compress)(b"x", level).is_some())
}

fn measure(args: &Args) -> Run {
    let quick = args.quick;
    let mut run = Run::new(FORGO, quick);
    if args.no_wait {
        run.wait = Duration::ZERO;
    }
    if !forgo_lib_deflate_bench::have_silesia() {
        fail("the Silesia files are missing: run scripts/fetch-inputs.sh");
    }
    machine::keep_awake();
    let (m, mm) = (sibling("measure"), sibling("measure-mem"));
    for exe in [&m, &mm] {
        if !exe.exists() {
            fail(format!(
                "{} is missing: build every binary first (cargo build --release --bins)",
                exe.display()
            ));
        }
    }
    let timeout = Duration::from_secs(300);
    let inputs: Vec<&str> = INPUTS.iter().map(|(n, _)| *n).collect();

    for &level in LEVELS {
        let section = format!("compress-{level}");
        if args.wants(&section) {
            run.section(&section, 2.0, || {
                let mut jobs = Vec::new();
                for input in &inputs {
                    for c in CONTENDERS.iter().filter(|c| has_level(c.name, level)) {
                        jobs.push(job(
                            &m,
                            "compress",
                            c.name,
                            input,
                            &[level.to_string()],
                            quick,
                        ));
                    }
                }
                child::interleave(&section, &jobs, if quick { 2 } else { 5 }, timeout)
            });
        }
    }
    if args.wants("decompress") {
        run.section("decompress", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for c in CONTENDERS.iter().filter(|c| c.decompress.is_some()) {
                    jobs.push(job(&m, "decompress", c.name, input, &[], quick));
                    if c.name == FORGO {
                        jobs.push(job(&m, "decompress", AGAIN, input, &[], quick));
                    }
                }
            }
            child::interleave("decompress", &jobs, if quick { 3 } else { 7 }, timeout)
        });
    }
    if args.wants("compress-memory") {
        run.section("compress-memory", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for c in CONTENDERS.iter().filter(|c| has_level(c.name, 6)) {
                    jobs.push(job(
                        &mm,
                        "compress-memory",
                        c.name,
                        input,
                        &["6".into()],
                        quick,
                    ));
                }
            }
            child::interleave("compress-memory", &jobs, 1, timeout)
        });
    }
    if args.wants("decompress-memory") {
        run.section("decompress-memory", 2.0, || {
            let mut jobs = Vec::new();
            for input in &inputs {
                for c in CONTENDERS.iter().filter(|c| c.decompress.is_some()) {
                    jobs.push(job(&mm, "decompress-memory", c.name, input, &[], quick));
                }
            }
            child::interleave("decompress-memory", &jobs, 1, timeout)
        });
    }
    if args.wants("build") {
        let (times, sizes) = build(quick);
        run.section("build", 4.0, || times);
        run.section("size", 4.0, || sizes);
    }
    run
}

fn probe(id: &str, name: &str, dependencies: &str, body: &str) -> probes::Probe {
    probes::Probe {
        id: id.into(),
        name: name.into(),
        dependencies: dependencies.into(),
        main: format!(
            "fn main() {{\n    let path = std::env::args().nth(1).expect(\"a file\");\n    let data = std::fs::read(path).expect(\"readable\");\n{body}\n    println!(\"{{}} {{}}\", packed.len(), out.len());\n}}\n"
        ),
    }
}

/// Compress a file at level 6 (fdeflate: its one setting) and decompress
/// it, then print both lengths, with each crate's features as the
/// benchmarks use them.
fn probe_list() -> Vec<probes::Probe> {
    let forgo = crate_dir().join("../forgo_lib_deflate");
    let forgo = forgo.canonicalize().unwrap_or(forgo);
    vec![
        probe(
            "forgo",
            FORGO,
            &format!(
                "forgo_lib_deflate = {{ path = {:?} }}",
                forgo.display().to_string()
            ),
            "    let packed = forgo_lib_deflate::zlib::compress(&data, forgo_lib_deflate::Level::DEFAULT);\n    let out = forgo_lib_deflate::zlib::decompress(&packed).expect(\"valid\");",
        ),
        probe(
            "zlib",
            "zlib (C)",
            "flate2 = { version = \"=1.1.11\", default-features = false, features = [\"zlib\"] }\nlibz-sys = { version = \"=1.1.33\", default-features = false, features = [\"static\"] }",
            "    use std::io::{Read, Write};\n    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));\n    e.write_all(&data).expect(\"write\");\n    let packed = e.finish().expect(\"finish\");\n    let mut out = Vec::new();\n    flate2::read::ZlibDecoder::new(&packed[..]).read_to_end(&mut out).expect(\"valid\");",
        ),
        probe(
            "zlib-rs",
            "zlib-rs",
            "zlib-rs = { version = \"=0.6.10\", default-features = false, features = [\"std\", \"rust-allocator\"] }",
            "    let mut buf = vec![0u8; zlib_rs::compress_bound(data.len())];\n    let (packed, _) = zlib_rs::compress_slice(&mut buf, &data, zlib_rs::DeflateConfig::new(6));\n    let packed = packed.to_vec();\n    let mut room = vec![0u8; data.len()];\n    let (out, _) = zlib_rs::decompress_slice(&mut room, &packed, zlib_rs::InflateConfig::default());",
        ),
        probe(
            "miniz_oxide",
            "miniz_oxide",
            "miniz_oxide = { version = \"=0.9.1\", features = [\"with-alloc\"] }",
            "    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);\n    let out = miniz_oxide::inflate::decompress_to_vec_zlib(&packed).expect(\"valid\");",
        ),
        probe(
            "libdeflate",
            "libdeflate (C)",
            "libdeflater = \"=1.27.1\"",
            "    let mut c = libdeflater::Compressor::new(libdeflater::CompressionLvl::new(6).expect(\"level\"));\n    let mut packed = vec![0u8; c.zlib_compress_bound(data.len())];\n    let n = c.zlib_compress(&data, &mut packed).expect(\"compress\");\n    packed.truncate(n);\n    let mut out = vec![0u8; data.len()];\n    let n = libdeflater::Decompressor::new().zlib_decompress(&packed, &mut out).expect(\"valid\");\n    out.truncate(n);",
        ),
        probe(
            "zopfli",
            "zopfli (compresses only)",
            "zopfli = { version = \"=0.8.4\", default-features = false, features = [\"std\", \"zlib\"] }",
            "    let mut packed = Vec::new();\n    zopfli::compress(zopfli::Options::default(), zopfli::Format::Zlib, &data[..], &mut packed).expect(\"compress\");\n    let out = &data;",
        ),
        probe(
            "fdeflate",
            "fdeflate",
            "fdeflate = \"=0.3.7\"",
            "    let packed = fdeflate::compress_to_vec(&data);\n    let out = fdeflate::decompress_to_vec(&packed).expect(\"valid\");",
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
    let problems = score::problems(runs, &rows, Some(("decompress", FORGO, AGAIN)));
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
    println!("# forgo_lib_deflate: how it compares\n");
    println!(
        "Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_deflate_bench` from {} saved run{} ([`results/`](results)), on {} ({} performance and {} efficiency cores, {:.0} GiB), {}, {} profile, commit `{}`.\n",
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
            "**A quick run**: fewer rounds and shorter windows. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.\n"
        );
    }
    println!("## Scoreboard\n");
    println!(
        "forgo_lib_deflate against the best other crate on each measurement: {}. A win is at least {:.0}% better in every run; a loss at least {:.0}% worse in the median run; anything between is a tie. Every tie and loss says why.\n",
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
    agreement();
    compression(runs);
    decompression(runs);
    memory(runs);
    builds(runs);
    inputs_list();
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

fn grid(runs: &[Run], section: &str, index: usize, better: Better, format: fn(f64) -> String) {
    let inputs: Vec<String> = INPUTS.iter().map(|(n, _)| n.to_string()).collect();
    print!(
        "{}",
        Grid {
            section,
            index,
            crates: crates(runs, section),
            inputs,
            titles: None,
            better,
            format,
        }
        .render(runs)
    );
}

fn crates_table() {
    println!("## The crates\n");
    println!("| Crate | Version | What it is |");
    println!("|---|---|---|");
    for c in CONTENDERS {
        println!("| {} | {} | {} |", c.name, c.version, c.about);
    }
    println!(
        "\nAll of them work in the zlib format (RFC 1950), the one PNG holds its pixels in. fdeflate has one compression setting, scored as level 1; zopfli only compresses, at level 10.\n"
    );
}

fn agreement() {
    println!("## Agreement\n");
    let inputs = agree::inputs();
    let (count, failed) = agree::cross(&inputs);
    println!(
        "Every crate's stream at every level, read by every crate, on {} inputs (small generated ones, and the first 300 KB of each Silesia file): {} of {} streams read back to their input.\n",
        inputs.len(),
        int((count - failed.len()) as f64),
        int(count as f64)
    );
    for f in &failed {
        println!(
            "- {} can't read {}'s level {} on {}: {}",
            f.consumer, f.producer, f.level, f.input, f.error
        );
    }
    let (cases, counts) = agree::damaged();
    println!(
        "Damaged streams: C zlib's streams of a small generated image at levels 1, 6 and 9, each with one random bit flipped ({} in all), read by every crate. A crate agrees with C zlib when it rejects what zlib rejects and reads the same data from what zlib accepts.\n",
        int(cases as f64)
    );
    println!("| Crate | Judged unlike C zlib |");
    println!("|---|--:|");
    for (name, n) in counts {
        println!("| {name} | {} of {} |", int(n as f64), int(cases as f64));
    }
    println!("\n`tests/differential.rs` checks both in CI.\n");
}

fn compression(runs: &[Run]) {
    println!("## Compression\n");
    println!(
        "Each crate compresses each input into a zlib stream, which C zlib must read back to the input before it's timed.\n"
    );
    for &level in LEVELS {
        let section = format!("compress-{level}");
        let title = if level == 10 {
            "Level 10 (optimal parsing)".to_string()
        } else {
            format!("Level {level}")
        };
        if !has(runs, &section) {
            not_measured(&title);
            continue;
        }
        if level == 10 {
            println!(
                "Level 10 is each crate's optimal parsing: forgo_lib_deflate's `Level::OPTIMAL`, zopfli with its default 15 iterations, and libdeflate's level 12.\n"
            );
        }
        println!("### {title}: compressed size\n\nBytes, lower is better.\n");
        grid(runs, &section, 1, Better::Lower, bytes);
        println!("\n### {title}: speed\n\nMB/s of input, higher is better.\n");
        grid(runs, &section, 0, Better::Higher, sig);
        println!();
    }
}

fn decompression(runs: &[Run]) {
    if !has(runs, "decompress") {
        return not_measured("Decompression");
    }
    println!("## Decompression\n");
    println!(
        "MB/s of output, higher is better: every crate decompresses the same stream, C zlib's at level {DECOMPRESS_LEVEL}, and must produce the input. Every crate is told the output's size, as a PNG decoder knows it: forgo_lib_deflate by `Limits::expect_output`, C zlib by the capacity of the `Vec` it writes into, and the others by an output buffer of that size. forgo_lib_deflate is timed twice (\"again\"), as a check on the measurement.\n"
    );
    grid(runs, "decompress", 0, Better::Higher, sig);
    println!();
}

fn memory(runs: &[Run]) {
    println!("## Memory\n");
    for (section, what) in [
        (
            "compress-memory",
            "Compressing at level 6 (fdeflate: its one setting is level 1, so it isn't here)",
        ),
        ("decompress-memory", "Decompressing C zlib's level-6 stream"),
    ] {
        if !has(runs, section) {
            not_measured(what);
            continue;
        }
        println!("### {what}\n\nThe most heap held at once, output included; lower is better.\n");
        grid(runs, section, 1, Better::Lower, bytes);
        println!("\nAllocations, reallocations included; lower is better.\n");
        grid(runs, section, 0, Better::Lower, int);
        println!();
    }
}

fn builds(runs: &[Run]) {
    if !has(runs, "build") {
        return not_measured("Build time and binary size");
    }
    println!("## Build time and binary size\n");
    println!(
        "A small program per crate (read a file, compress it at level 6, decompress it, print both lengths), with the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of {}), release with one job (`-j1`), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = \"z\"`, minus the same program with the standard library only. The C libraries are compiled from source by their `-sys` crates as part of the build.\n",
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

fn inputs_list() {
    println!("## The inputs\n");
    for (name, about) in INPUTS {
        let len = forgo_lib_deflate_bench::input(name).map_or(0, |d| d.len());
        println!("- **{name}** ({}): {about}", bytes(len as f64));
    }
    println!(
        "\nThe Silesia files are from the Silesia corpus (Sebastian Deorowicz), the standard set for comparing general-purpose compressors, fetched by `scripts/fetch-inputs.sh` and checked by SHA-256. Six of its twelve files, chosen for their range: text, markup, source code, machine code, and two medical images.\n"
    );
}

fn method(runs: &[Run]) {
    println!("## How this is measured\n");
    println!(
        "- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one crate on one input. Within an input the crates' order rotates every round; each cell is the median of its samples (5 rounds for compression, 7 for decompression, 1 for memory, which doesn't vary; fewer with `--quick`)."
    );
    println!(
        "- **Each sample** checks its result first (see each section), warms up for 150 ms, sizes a batch of calls from the warm-up, and times the batch for about 500 ms (at least one call)."
    );
    println!(
        "- **Conditions.** Each section waits until the 1-minute load average is under 2, and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`."
    );
    println!(
        "- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_deflate's decompression is also timed against itself: a spread over 3% makes the runs unpublishable."
    );
    println!(
        "- **The build.** A pinned toolchain (`rust-toolchain.toml`) and Cargo's release profile written out (`Cargo.toml`); `--profile release-lto` builds everything with fat LTO, to check the ranking doesn't depend on it. The C libraries are built by their `-sys` crates with the C compiler's default optimization for release builds."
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

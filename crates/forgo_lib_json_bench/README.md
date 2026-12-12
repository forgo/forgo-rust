# forgo_lib_json_bench

Compares forgo_lib_json with the other Rust JSON crates: the report in
[RESULTS.md](RESULTS.md), rendered from the saved runs in
[`results/`](results). It isn't part of the root workspace: it has its own
`[workspace]`, `Cargo.lock` and pinned toolchain (`rust-toolchain.toml`),
so the crates it compares against never enter the main lockfile.

```bash
cd crates/forgo_lib_json_bench
../forgo_lib_json/scripts/fetch-json-test-suite.sh  # JSONTestSuite, once
scripts/fetch-inputs.sh                             # the standard files, once
cargo build --release --bins                        # the report runs the other binaries
cargo run --release --bin report -- run             # measure: target/runs/<time>.json
cargo run --release --bin report -- render results/*.json > RESULTS.md
cargo run --release --bin quick                     # a quick parse-and-read table
cargo test --release                                # agreement, and the harness itself
```

`report -- --quick` measures with fewer rounds and prints the report
straight away; `--only speed,memory` runs some sections; `--no-wait`
measures without waiting for a quiet machine (such runs can't be
published).

## The crates

| Crate | Version | What it parses into |
|---|---|---|
| forgo_lib_json | this repository | a document (an arena, safe Rust) read through views |
| serde_json | 1.0.157 | an owned tree (`Value`); typed values through serde |
| simd-json | 0.19.0 | an owned or borrowed tree of a mutable copy of the text (`unsafe`, SIMD); serde |
| sonic-rs | 0.5.12 | an owned tree (`unsafe`, SIMD); serde |
| jiter | 0.19.0 | a tree that borrows strings where it can (pydantic's parser) |
| json | 0.12.4 | an owned tree |
| jsonc-parser | 0.34.2 | JSONC: a value tree, or a concrete syntax tree to edit (dprint's) |

## How it measures

The measuring is shared with the YAML and TOML benchmarks
([forgo_bench_harness](../forgo_bench_harness)):

- **Separate binaries.** `measure` times with the system allocator as it
  is; `measure-mem` counts allocations with a counting allocator. Nothing
  timed pays for counting.
- **A fresh process per sample**, for one crate on one input. Within an
  input, the crates' order rotates every round; each cell is the median of
  its samples.
- **Conditions are recorded.** Each section waits until the load average is
  low, and records the load, power source and CPU speed limit before and
  after. The toolchain and release profile are pinned (`--profile
  release-lto` builds with fat LTO, to check the rankings don't depend on
  it).
- **Results are checked before they are timed.** A typed load must read
  the correctly rounded values; written JSON must read back as the same
  values; an edit must hold the same values as forgo_lib_json's and keep
  every comment; a JSON Lines reader must read every value. A crate that
  doesn't is marked wrong instead of timed.
- **Saved runs.** Every run is saved as JSON; the report is rendered from
  saved runs, and its scoreboard needs three from one commit. `render
  --strict` fails if the runs can't be published: too few, quick, from
  uncommitted changes or different commits, measured on a busy, throttled
  or battery-powered machine, forgo_lib_json timed against itself more than
  3% apart, or a tie or loss without a reason.

## The report

- **Scoreboard**: forgo_lib_json against the best other crate on every
  measurement below, with a win, tie or loss and the reason for each tie
  and loss.
- **Compliance**: every JSONTestSuite case, through each crate.
- **Agreement**: each crate's values against forgo_lib_json's, on every
  `y_` case and every input (`tests/differential.rs` checks it in CI).
- **Speed**: parse, then read every value.
- **Latency**: single parses of a 1 KB package.json: percentiles, and the
  cold first parse.
- **Memory**: allocations, peak heap (requested and as reserved), the heap
  the result keeps, and page faults per parse.
- **Threads**: separate documents on every thread, from one thread to every
  core; and one shared document read from every thread.
- **Typed loads**: the standard files into Rust types through serde.
- **Writing JSON**: typed values through serde, and each crate's parsed
  tree.
- **Editing**: parse, edit, write, keeping the layout and comments.
- **JSONC** and **JSON Lines**.
- **Build time and binary size**: a small program per crate, built clean.

## Inputs

`scripts/fetch-inputs.sh` fetches the standard files (twitter.json,
citm_catalog.json, canada.json, from nativejson-benchmark by way of
serde-rs/json-benchmark) at a pinned commit, checked against
`scripts/inputs.sha256`, into `inputs/` (not committed). `src/lib.rs`
generates the rest: records (5 MB compact, 2 MB indented), a 1 KB
package.json, a tsconfig.json and a 100 KB settings file with comments
(JSONC), and a 20 MB JSON Lines log.

# forgo_lib_toml_bench

Compares forgo_lib_toml with the other Rust TOML crates: the report in
[RESULTS.md](RESULTS.md), rendered from the saved runs in
[`results/`](results). It isn't part of the root workspace: it has its own
`[workspace]`, `Cargo.lock` and pinned toolchain (`rust-toolchain.toml`),
so the crates it compares against never enter the main lockfile.

```bash
cd crates/forgo_lib_toml_bench
../forgo_lib_toml/scripts/fetch-toml-test.sh   # toml-test, once
scripts/fetch-inputs.sh                        # real-world files, once
scripts/official-toml-test.sh                  # toml-test's own runner (needs Go)
cargo build --release --bins                   # the report runs the other binaries
cargo run --release --bin report -- run        # measure: target/runs/<time>.json
cargo run --release --bin report -- render results/*.json > RESULTS.md
cargo test --release                           # agreement with toml, toml_edit, toml-spanner
```

`report -- --quick` measures with fewer rounds and prints the report
straight away; `--only speed,memory` runs some sections; `--no-wait`
measures without waiting for a quiet machine (such runs can't be
published).

## How it measures

The measuring is shared with the YAML benchmarks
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
- **Saved runs.** Every run is saved as JSON; the report is rendered from
  saved runs, and its scoreboard needs three from one commit. `render
  --strict` fails if the runs can't be published: too few, quick, from
  uncommitted changes or different commits, measured on a busy, throttled
  or battery-powered machine, forgo_lib_toml timed against itself more than
  3% apart, or a tie or loss without a reason.

## The report

- **Scoreboard**: forgo_lib_toml against the best other crate on every
  measurement below, with a win, tie or loss and the reason for each tie
  and loss.
- **Compliance**: every toml-test case, for TOML 1.1 and 1.0, through each
  crate. Then toml-test's own runner on forgo_lib_toml, when
  `scripts/official-toml-test.sh` has built it.
- **Agreement**: about 51,000 documents made from the valid toml-test cases
  (truncated, or with a character inserted), read by forgo_lib_toml,
  `toml`, `toml_edit` and toml-spanner. Differences are classified; any
  unexplained one is flagged.
- **Speed**: parse, then read every value, on real files and generated
  ones.
- **Latency**: single parses of a 1 KB manifest: percentiles, and the cold
  first parse.
- **Memory**: allocations, peak heap (requested and as reserved), the heap
  the result keeps, and page faults per parse.
- **Threads**: separate documents on every thread, from one thread to every
  core; and one shared document read from every thread (where the crate's
  document is `Sync`).
- **Writing TOML**: from each crate's value tree.
- **Editing**: parse, edit, write, keeping the rest of the text. The
  crates' outputs are checked against each other.
- **Build time and binary size**: a small program per crate, built clean.

## Inputs

`src/lib.rs` generates a Cargo.lock (4,500 packages), a document with every
kind of value (1 MB and 5 MiB) and a 1 KB manifest. `scripts/fetch-inputs.sh`
fetches zed's Cargo.toml and Cargo.lock and ruff's pyproject.toml at pinned
commits, checked against `scripts/inputs.sha256`, into `inputs/` (not
committed).

## toml-test's own runner

`scripts/official-toml-test.sh` downloads toml-test at the pinned commit,
builds its runner with Go (the runner embeds that commit's cases), and runs
it on forgo_lib_toml:

- `src/bin/toml-test-decoder.rs`: TOML on stdin, tagged JSON on stdout,
  exit code 1 for invalid input; `--toml-1.0` for TOML 1.0.
- `src/bin/toml-test-encoder.rs`: tagged JSON on stdin, TOML on stdout.
  The runner reads it back with BurntSushi/toml, the Go reference
  implementation.

## Tools

```bash
cargo run --release --bin quick              # parse throughput, MB/s
cargo run --release --bin quick -- --edit    # edit and write, µs
cargo run --release --bin prof -- lockfile 5 # allocations per parse, then a 5 s loop
cargo run --release --bin measure -- speed forgo_lib_toml "zed Cargo.lock"   # one sample
```

**`quick`** times each crate on each generated input, after checking that
the crate accepts it, and reports the best of five runs of 300 ms. With
`--edit`, it times editing and writing instead.

**`prof`** counts the allocations of one parse with forgo_lib_toml and
with toml-spanner, then loops for the given number of seconds, for a
sampling profiler such as macOS `sample` (`prof edit` and `prof walk` loop
over an edit, and over parsing zed's Cargo.lock and reading every value).

The crates compared, at fixed versions: toml 1.2.3 (`Table` and
`DeTable`), toml_edit 0.25.21, toml-spanner 1.0.3 (with its `to-toml`
feature, for writing and editing), toml-span 0.7.2, basic-toml 0.1.10,
boml 2.0.1 and taplo 0.14.0.

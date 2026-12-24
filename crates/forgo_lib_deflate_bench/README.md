# forgo_lib_deflate_bench

Compares forgo_lib_deflate with the other DEFLATE implementations a Rust
program can use. Its report, `RESULTS.md`, is rendered from saved runs in
`results/`. Neither exists yet: publishing needs three runs on a quiet
machine (below), and those haven't been made. This crate isn't part of the root
workspace. It has its own `[workspace]`, `Cargo.lock` and pinned toolchain
(`rust-toolchain.toml`), so the crates it compares against never enter the
main lockfile. Two of them build C libraries, so a C compiler is needed.

```bash
cd crates/forgo_lib_deflate_bench
scripts/fetch-inputs.sh                         # six Silesia corpus files, once
cargo build --release --bins                    # the report runs the other binaries
cargo run --release --bin report -- run         # measure: target/runs/<time>.json
cargo run --release --bin report -- render results/*.json > RESULTS.md
cargo run --release --bin quick                 # a quick in-process table
cargo test --release                            # agreement between the crates
```

`report -- --quick` measures with fewer rounds and prints the report
straight away. `--only compress-6,decompress` runs only the sections named.
`--no-wait` measures without waiting for a quiet machine, and such runs
can't be published.

## The crates

| Crate | Version | What it is |
|---|---|---|
| forgo_lib_deflate | this repository | safe Rust, std-only |
| zlib (C) | 1.4 (bundled by libz-sys 1.1.33, through flate2 1.1.11) | the reference implementation |
| zlib-rs | 0.6.10 | a Rust port of zlib (`unsafe`, SIMD) |
| miniz_oxide | 0.9.1 | safe Rust, flate2's default backend |
| libdeflate (C) | 1.27 (libdeflater 1.27.1) | whole-buffer only, and the fastest |
| zopfli | 0.8.4 | Zopfli in Rust: optimal parsing only, and no decoder |
| fdeflate | 0.3.7 | safe Rust, made for PNG; one compression setting |

Every crate works in the zlib format (RFC 1950), the format PNG stores its
pixels in.

## How it measures

The measuring is shared with the other benchmarks
([forgo_bench_harness](../forgo_bench_harness)):

- **Separate binaries.** `measure` times with the system allocator.
  `measure-mem` counts allocations with a counting allocator, so no timing
  pays for the counting.
- **A fresh process per sample**, for one crate on one input at one level.
  Within an input, the crates' order rotates every round. Each cell is the
  median of its samples.
- **Results are checked before they are timed.** Every compressed stream
  must decompress (through C zlib) to its input, and every decompression
  must produce the input. A crate that fails is marked wrong instead of
  timed.
- **Conditions are recorded.** Each section waits until the load average
  is low, and records the load, power source and CPU speed limit before and
  after.
- **Saved runs.** Every run is saved as JSON, and the report is rendered
  from saved runs. Its scoreboard needs three runs from one commit. `render
  --strict` fails if the runs can't be published, for any of these reasons:
  - too few runs, or quick runs;
  - uncommitted changes, or runs from different commits;
  - a busy, throttled or battery-powered machine;
  - forgo_lib_deflate's decompression timed against itself more than 3%
    apart;
  - a tie or loss without a reason.

## The report

- **Scoreboard**: forgo_lib_deflate against the best other crate on every
  measurement below. Each one is a win, tie or loss, and every tie and loss
  gives its reason.
- **Agreement**: every crate's streams read by every crate, and streams with
  one bit flipped judged as C zlib judges them. `tests/differential.rs`
  checks both in CI.
- **Compression**: size and speed at levels 1, 6 and 9, and at level 10:
  each crate's optimal parsing (forgo_lib_deflate's `Level::OPTIMAL`,
  zopfli, libdeflate's level 12).
- **Decompression**: speed on C zlib's level-6 streams.
- **Memory**: allocations and peak heap, for compressing and for
  decompressing.
- **Build time and binary size** of a small program using each crate.

## The inputs

Six files from the [Silesia corpus](https://sun.aei.polsl.pl//~sdeor/index.php?page=silesia),
the standard set for comparing general-purpose compressors:

- **dickens**: English text
- **xml**: markup
- **samba**: source code
- **ooffice**: machine code
- **mr**: an MRI image
- **x-ray**: an X-ray image

A seventh input, **png rows**, is generated: Paeth-filtered rows of a
synthetic photo-like RGB image, the data a PNG encoder compresses. The
fetch script checks the archive and each file by SHA-256.

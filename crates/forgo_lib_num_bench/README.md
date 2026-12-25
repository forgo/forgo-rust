# forgo_lib_num_bench

Compares forgo_lib_num with the number crates Rust programs use. This
crate isn't part of the root workspace. It has its own `[workspace]`,
`Cargo.lock` and pinned toolchain (`rust-toolchain.toml`), so the crates
it compares against never enter the main lockfile.

```bash
cd crates/forgo_lib_num_bench
cargo test --release              # the same digits and values as the others
cargo run --release --bin quick   # numbers per second, a quick table
```

## The crates

| Crate | Version | What it is |
|---|---|---|
| forgo_lib_num | this repository | Eisel-Lemire parsing, Schubfach printing, safe Rust |
| ryu | 1.0.23 | Ryū shortest printing, the long-time standard |
| zmij | 1.0.23 | a newer shortest printer, serde_json's |
| lexical-core | 1.0.6 | parsing and printing of every number type |
| itoa | 1.0.19 | integer printing |

## What is compared

`tests/agree.rs` checks forgo_lib_num against each of them on 300,000
floats: random bits, short decimals and whole numbers.
- The shortest digits are ryu's and zmij's. On exact ties (two candidates
  equally close: 44 of 600,000 comparisons), forgo_lib_num rounds up as
  `{:?}` does, and they round to even. The test checks that each really
  is a tie.
- Parsing gives lexical-core's values from three spellings and from
  lexical-core's own.
- Integers are written as itoa writes them and read back as lexical-core
  reads them.

`quick` times each over 100,000 numbers, keeping the best of a few
passes. Every writer's text goes onto the same `String` (as a
serializer's would), or onto the same `Vec<u8>`. It is a first look, not
a careful measurement; the forgo_lib_num README has a table.

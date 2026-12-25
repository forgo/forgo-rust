# forgo_lib_rand_bench

Compares forgo_lib_rand with the random-number crates Rust programs use.
This crate isn't part of the root workspace. It has its own `[workspace]`,
`Cargo.lock` and pinned toolchain (`rust-toolchain.toml`), so the crates it
compares against never enter the main lockfile.

```bash
cd crates/forgo_lib_rand_bench
cargo test --release              # the same numbers as rand_xoshiro
cargo run --release --bin quick   # draws per second, a quick table
```

## The crates

| Crate | Version | What it is |
|---|---|---|
| forgo_lib_rand | this repository | xoshiro256\*\*, safe Rust, no dependencies |
| rand_xoshiro | 0.8.2 | the xoshiro family for rand |
| rand | 0.10.5 | `SmallRng` (xoshiro256++) and `StdRng` (ChaCha12) |
| fastrand | 2.5.0 | wyrand |
| oorandom | 11.1.5 | PCG (`Rand64`) |

## What is compared

`tests/agree.rs` checks that `Xoshiro256` and `SplitMix64` give
rand_xoshiro's numbers: from 8 seeds, from a raw state, and after jumps.

`quick` times a million draws of `next_u64`, `below(1000)`, `below(2⁶³ +
1)` (about half of all draws rejected), `unit`, a shuffle of 1,000 items
and a 64 KiB fill, keeping the best of a few loops. It is a first look,
not a careful measurement. rand's ranges accept a tiny bias by default
(its `unbiased` feature removes it), so on `below(2⁶³ + 1)` they are not
like for like.

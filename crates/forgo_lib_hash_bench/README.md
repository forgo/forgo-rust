# forgo_lib_hash_bench

Compares forgo_lib_hash with the hashers Rust programs use. This crate
isn't part of the root workspace. It has its own `[workspace]`,
`Cargo.lock` and pinned toolchain (`rust-toolchain.toml`), so the crates
it compares against never enter the main lockfile.

```bash
cd crates/forgo_lib_hash_bench
cargo test --release              # the same hashes as rustc-hash 1.1 and fnv
cargo run --release --bin quick   # hashes and lookups per second
```

## The crates

| Crate | Version | What it is |
|---|---|---|
| forgo_lib_hash | this repository | the seeded hash, Fx, Spread, FNV-1a; safe Rust |
| rustc-hash | 2.1.5, and 1.1.0 | rustc's hashers; 1.1 is the classic Fx |
| foldhash | 0.2.0 | a fast folded-multiply hash (hashbrown's default) |
| ahash | 0.8.17 | a fast keyed hash, AES where the CPU has it |
| fnv | 1.0.7 | FNV-1a |

## What is compared

`tests/agree.rs`:
- `Fnv1a` gives fnv's hashes, on 50,000 random inputs.
- `Fx` gives rustc-hash 1.1's on whole words and integers. They read a
  tail of under eight bytes differently.

`quick` times:
- hashing 100,000 keys like a document's (3 to 40 bytes), and 100,000
  integers;
- finding each key in a `HashMap` built with each hasher, and in
  forgo_lib_hash's `KeyIndex`;
- finding counters, as the highlighter's and regex's maps hold them.

It keeps the best of a few passes. It is a first look, not a careful
measurement; the forgo_lib_hash README has a table.

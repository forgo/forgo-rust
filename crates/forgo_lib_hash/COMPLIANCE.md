# Compliance

forgo_lib_hash implements published hashes exactly, and keeps promises of
its own for the seeded hash and the index. How each one is checked:

| Promise | Checked by |
|---|---|
| `fnv1a` and `Fnv1a` give FNV-1a 64's published test vectors, and fnv's hashes on 50,000 random inputs | `tests/hash.rs`, `forgo_lib_hash_bench/tests/agree.rs` |
| `Fx` is rustc's classic Fx hash: the same hashes as rustc-hash 1.1 for whole words and integers, on 50,000 inputs. A tail of under eight bytes is read as one word (two overlapping loads) where rustc-hash 1.1 takes it in pieces. | `forgo_lib_hash_bench/tests/agree.rs` |
| `splitmix64` is SplitMix64's finalizer: forgo_lib_rand's `SplitMix64` gives its output | `tests/hash.rs` |
| `Fx`, `Seed::hash`, `Keyed`, `Identity` and `Spread` give what their definitions, written out in the test, give: 20,000 random inputs of every length to 70 bytes | `tests/hash.rs` |
| The seeded hash spreads keys like a random one: chi-square of 65,536 counter-style keys in 256 and 4,096 buckets, by the low bits and the top bits, within six standard deviations | `tests/hash.rs` |
| Keys that share a bucket under one seed are spread under another | `tests/hash.rs` |
| No key word zeroes a multiply for every seed: 16-byte keys with each constant (and zero) in either word don't collide | `tests/hash.rs` |
| `KeyIndex` and `index::find` find what `HashMap` finds, on 3,000 random keys, with good hashes and with hashes that put every key in 1 or 4 slots; `place_or_replace` keeps the last of equal keys | `tests/hash.rs` |
| The libraries behave as before: forgo_lib_json's, forgo_lib_toml's, forgo_lib_markdown's, forgo_lib_regex's and forgo_lib_syntax_highlight's full suites, unchanged | their tests |

## No cost to the libraries

The pull request that made this crate ran A/B comparisons of each
adopting library's bench, before and after (`forgo_bench_harness`'s
`ab`, medians of 5 to 31 runs, alternating):
- **forgo_lib_json** (unseeded FNV-1a → the seeded hash): parsing, typed
  reads and edits on twitter, citm and canada, within ±2.3%.
- **forgo_lib_toml** (its own seeded hash → this crate's): parsing 8.5%
  faster on zed's Cargo.toml and 3.6% on the 1 MB mixed file, measured
  over 11 runs. Every other row is within ±2.4%.
- **forgo_lib_markdown** (its label table → `KeyIndex`, still SipHash):
  within ±0.7%, on Rust's release notes (thousands of reference links)
  too.
- **forgo_lib_syntax_highlight and forgo_lib_regex** (their hashers →
  `Fx`, `Spread` and `Identity`): highlighting within noise, apart from
  bootstrap.css at +3.1% faster. The cold start on argparse.py swung
  ±5% in single runs; over 31 runs it was −1.1%, against +2.1% for the
  binary measured against itself.

## A fix

forgo_lib_json indexed large objects' keys with unseeded FNV-1a. Anyone
can compute FNV-1a collisions offline, so a document with one large
object of colliding keys made every lookup in it walk the whole object.
It now uses the seeded hash.

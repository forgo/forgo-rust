# forgo_lib_hash tests

What each test file covers. None needs any data.

| File | Covers | Needs |
|---|---|---|
| `hash.rs` | FNV-1a's published vectors; SplitMix64's output; every hasher against its definition written out; chi-square spread of the seeded hash and of `Spread`; independence of seeds; no key zeroing a multiply; `KeyIndex` and the slice functions against `HashMap`, with colliding hashes | nothing |

[forgo_lib_hash_bench](../../forgo_lib_hash_bench)'s `tests/agree.rs`
checks `Fx` against rustc-hash 1.1 and `Fnv1a` against fnv.

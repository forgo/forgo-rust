# forgo_lib_rand tests

What each test file covers. None needs any data.

| File | Covers | Needs |
|---|---|---|
| `generators.rs` | each generator's reference outputs, xoshiro's jump, and the pinned streams in `streams.txt` | nothing |
| `distributions.rs` | Lemire's rejection from scripted draws, chi-square uniformity, floats, `normal` (with `std`), shuffles, `fill`, `Permutation` at many sizes, and use through `dyn Rng` | nothing |

The bench crate ([forgo_lib_rand_bench](../../forgo_lib_rand_bench))
checks the generators against rand_xoshiro.

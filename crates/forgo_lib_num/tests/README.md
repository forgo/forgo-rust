# forgo_lib_num tests

What each test file covers. None needs any data.

| File | Covers | Needs |
|---|---|---|
| `numbers.rs` | every parser and writer against std's: `parse_f64` on edge forms, random strings and random numbers; floats read back from three forms; `write_f64` against `{:?}`; the integer writers against `to_string`; `integer` against `str::parse` | nothing |

`src/float.rs` and `src/shortest.rs` hold the tests of the algorithms
themselves: the hard rounding cases, every exponent, and the power tables
against `scripts/`. [forgo_lib_num_bench](../../forgo_lib_num_bench)'s
`tests/agree.rs` checks the results against ryu, zmij, lexical-core and
itoa.

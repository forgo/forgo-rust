# How it compares

Against the other Rust TOML crates, measured by
[forgo_lib_toml_bench](https://github.com/forgo/forgo-rust/tree/main/crates/forgo_lib_toml_bench).
The numbers are from one run on a laptop in use (Apple M2 Max, Rust 1.100.0,
November 29, 2026); a final report needs three on an idle machine. The full
tables, why each tie and loss is one, and how to run it yourself:
[RESULTS.md](https://github.com/forgo/forgo-rust/blob/main/crates/forgo_lib_toml_bench/RESULTS.md).

## Compliance

toml-test, TOML 1.1: share of valid documents accepted and invalid ones
rejected. TOML 1.0 is in the report.

| Crate | Valid (218) | Invalid (493) |
|---|---:|---:|
| **forgo_lib_toml** | **100%** | **100%** |
| toml-spanner 1.0.3 | 100% | 100% |
| toml 1.2.3 (`Table`) | 100% | 100% |
| toml 1.2.3 (`DeTable`) | 100% | 99.2% |
| toml_edit 0.25.21 | 100% | 100% |
| boml 2.0.1 | 100% | 71.2% |
| taplo 0.14.0 | 91.7% | 99.2% |
| toml-span 0.7.2 | 89.4% | 99.2% |
| basic-toml 0.1.10 | 85.3% | 99.2% |

toml-test's own runner passes forgo_lib_toml on every case too, for both
versions. On 50,958 mutated documents, forgo_lib_toml, `toml`,
`toml_edit` and toml-spanner read the same values wherever they all
accept a document. The other three also accept 46 documents that TOML
1.1 forbids (a line break inside an inline table's key/value pair);
forgo_lib_toml rejects them ([COMPLIANCE.md](../COMPLIANCE.md)).

## Speed

Parse, then read every key and value, in MB/s (higher is better):

| Crate | zed Cargo.lock | zed Cargo.toml | ruff pyproject.toml | Cargo.toml 1 KB |
|---|---:|---:|---:|---:|
| **forgo_lib_toml** | 696 | 502 | 1,178 | 430 |
| toml-spanner 1.0.3 | **858** | **575** | **1,363** | **507** |
| boml 2.0.1 | 279 | 159 | 424 | 140 |
| toml 1.2.3 (`DeTable`) | 185 | 140 | 254 | 137 |
| toml 1.2.3 (`Table`) | 129 | 87 | 190 | 82 |
| toml_edit 0.25.21 | 87 | 71 | 137 | 54 |

On the seven inputs measured, forgo_lib_toml is 3.1 to 4.6 times as fast as
`toml`'s fastest interface and 7 to 9 times `toml_edit`. toml-spanner is 3
to 23% faster than forgo_lib_toml: it uses `unsafe` code, and its values
borrow the input, while forgo_lib_toml copies the input into the document.

## Memory

At its peak, forgo_lib_toml holds the least of all the crates on six of the
seven inputs: 1.83 MB for zed's 500 KB Cargo.lock, text included, against
2.11 for toml-spanner and 8.86 for `toml`. On ruff's pyproject.toml it holds
68.7 KB, where toml-spanner holds 41.5. It makes 8 to 47 allocations a parse,
whatever the size; most other crates make one or more for each value.

## Writing and editing

Writing TOML from a value tree is the fastest measured: zed's Cargo.lock in
889 µs, against 1,163 for `toml_edit`, 1,184 for `toml` and 2,144 for
toml-spanner.

Parse, edit and write, in µs (lower is better). The crates write identical
text:

| Task | forgo_lib_toml | parsed for editing | toml-spanner | toml_edit |
|---|---:|---:|---:|---:|
| 1 KB Cargo.toml: set a version, add a dependency | 3.50 | **2.43** | 4.45 | 16.5 |
| zed's Cargo.lock: set one version | 1,318 | **745** | 2,083 | 7,071 |

Every forgo_lib_toml edit is checked, as described in
[Editing](20-editing.md).

# How it compares

Against the other Rust JSON crates, measured by
[forgo_lib_json_bench](https://github.com/forgo/forgo-rust/tree/main/crates/forgo_lib_json_bench).
The numbers are from one quick run on a laptop in use (Apple M2 Max, Rust
1.100.0, December 12, 2026); a final report needs three on an idle machine.
The full tables, why each tie and loss is one, and how to run it yourself:
[RESULTS.md](https://github.com/forgo/forgo-rust/blob/main/crates/forgo_lib_json_bench/RESULTS.md).

## Compliance

JSONTestSuite: documents every parser must accept, and must reject.

| Crate | Accepted (95) | Rejected (188) |
|---|---:|---:|
| **forgo_lib_json** | 95 | 188 |
| serde_json, simd-json, sonic-rs, jiter | 95 | 188 |
| json | 95 | 187 |

forgo_lib_json, simd-json, sonic-rs and jiter read every float as the
nearest `f64`. serde_json (without its `float_roundtrip` feature) and
`json` don't: some of canada.json's come out slightly different.

## Speed

Parse, then read every key and value, in MB/s (higher is better):

| Crate | twitter.json | citm_catalog.json | canada.json | package.json 1 KB |
|---|---:|---:|---:|---:|
| **forgo_lib_json** | 1,469 | 1,224 | 495 | 699 |
| sonic-rs (`Value`) | **1,667** | **1,929** | **756** | **1,040** |
| jiter | 1,078 | 990 | 297 | 616 |
| simd-json (`BorrowedValue`) | 999 | 1,092 | 458 | 592 |
| json | 689 | 841 | 608 | 495 |
| serde_json (`Value`) | 470 | 642 | 442 | 305 |

On the six inputs measured, forgo_lib_json is 1.1 to 3.1 times as fast as
serde_json, and sonic-rs is 1.1 to 1.6 times as fast as forgo_lib_json.
sonic-rs uses `unsafe` and SIMD, and turns numbers into binary once;
forgo_lib_json is safe Rust, and keeps numbers as they are written.

Into Rust types through serde, in MB/s:

| Crate | twitter.json | citm_catalog.json | canada.json |
|---|---:|---:|---:|
| **forgo_lib_json** | **1,513** | 1,349 | 573 |
| simd-json | 1,449 | **1,863** | **931** |
| serde_json | 1,256 | 1,299 | (floats differ) |
| sonic-rs | 1,254 | 1,732 | 743 |

## Editing, JSONC and JSON Lines

| Task | forgo_lib_json | Best other |
|---|---:|---:|
| edit package.json, keeping its layout (µs, lower is better) | **7.40** | 25.8 (jsonc-parser) |
| edit tsconfig.json, keeping its comments (µs) | **6.06** | 19.1 (jsonc-parser) |
| read a 100 KB JSONC settings file (MB/s) | **965** | 222 (jsonc-parser) |
| read a 20 MB JSON Lines log, one thread (MB/s) | **720** | 695 (sonic-rs) |
| the same, parsed on every core | **1,580** | |

## Where others are better

- **Writing.** sonic-rs writes typed values 1.7 times as fast on two of the
  three files, and serde_json writes canada.json, all floats, 3.8 times as
  fast: floats are formatted here with the standard library's algorithm.
- **Memory.** A document keeps its own copy of the text, so on the three
  real files jiter or `json` peaks 27 to 44% lower. On the other three
  inputs forgo_lib_json holds the least.
- **Allocations.** 14 to 72 a parse, where sonic-rs makes 5 to 19 and the
  others up to hundreds of thousands.

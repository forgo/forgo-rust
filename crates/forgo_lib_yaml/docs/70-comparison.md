# How it compares

Every Rust YAML library in use on crates.io, measured by
[forgo_lib_yaml_bench](https://github.com/forgo/forgo-rust/tree/main/crates/forgo_lib_yaml_bench).
The numbers are from one run on a laptop in use (Apple M2 Max, Rust 1.100.0,
November 29, 2026); a final report needs three on an idle machine. The full
tables, why each tie and loss is one, and how to run it yourself:
[RESULTS.md](https://github.com/forgo/forgo-rust/blob/main/crates/forgo_lib_yaml_bench/RESULTS.md).

## Compliance

Share of the 402 official test cases passed, counting every check that
applies: accept or reject, the loaded data, and a write and re-read.

| Library | Version | Suite | Keeps comments | Edits keep layout |
|---|---|--:|:-:|:-:|
| **forgo_lib_yaml** | 0.0.0 | **100%** | ✓ | ✓ |
| yaml-rust2 | 0.13.2 | 99.8% | — | — |
| noyalib | 0.0.63 | 99.8% | `cst` | `cst` |
| yaml-edit | 0.3.6 | 99.8% | ✓ | ✓ |
| saphyr | 0.4.0 | 96.3% | — | — |
| serde-saphyr | 2.2.0 | 95.8% | per value | — |
| yaml-rust | 0.4.5 | 82.8% | — | — |
| rust-yaml | 1.1.0 | 82.3% | partly | — |
| serde_yaml ¹ | 0.9.34 | 80.3% | — | — |
| yaml-peg | 1.0.9 | 41.8% | — | — |

¹ serde_yaml_ng 0.10.0, serde_norway 0.9.42 and yaml_serde 0.10.7 share
its parser (libyaml) and score the same.

- Only forgo_lib_yaml reproduces the suite's expected parse events
  exactly: 308 of 308, against 269 for granit-parser and 252 for libyaml.
  yaml-rust2 and saphyr-parser match at the data level, but their event
  APIs omit anchor names and styles.
- Other languages, same checks: yaml (JavaScript) 96.5%, js-yaml 92.5%,
  ruamel.yaml 80.3%, go-yaml 76.4%, PyYAML 74.1%.

## Speed and memory

Loading 800 Kubernetes manifests (0.70 MB) into each library's tree:

| Library | Load MB/s | 1 KB µs | Allocations | Peak heap MB | Emit MB/s |
|---|--:|--:|--:|--:|--:|
| **forgo_lib_yaml** | **53.4** | **17.1** | **73k** | 8.7 | **351** |
| noyalib | 42.5 | 20.4 | 130k | 12.3 | 141 |
| saphyr | 42.5 | 20.3 | 123k | 11.6 | 209 |
| yaml-rust2 | 40.5 | 21.6 | 314k | 8.7 | 172 |
| yaml-rust | 39.6 | 22.0 | 195k | 10.1 | 221 |
| yaml-edit | 33.1 | 32.1 | 271k | 17.5 | — |
| serde_yaml ¹ | 31.8 | 26.6 | 366k | 10.2 | 68.8 |
| serde-saphyr | 21.7 | 40.4 | 86k | **4.7** | 152 |

- **Load**: parse into the library's tree, in 10⁶ bytes per second. On the
  other inputs forgo_lib_yaml loads CI workflows at 61.6, deep nesting at
  198 and dense flow collections at 28.2, the fastest of all; on long
  scalars it is level with serde-saphyr (493 and 496).
- **1 KB**: the median time to load one small manifest.
- **Peak heap**: serde-saphyr keeps only the data. forgo_lib_yaml's tree also
  keeps the source text and every comment, style and position, so it can
  write the file back as it was; on some inputs that takes more than twice
  serde-saphyr's.
- **Emit**: writing the tree as YAML. An untouched document is copied from
  its source, at 3,581 MB/s.

Parsing to events (no tree), MB/s:

| Library | Kubernetes | CI | deep | long | flow |
|---|--:|--:|--:|--:|--:|
| **forgo_lib_yaml** | **87.9** | **100** | **304** | 522 | 45.7 |
| libyaml-safer | 70.4 | 78.3 | 135 | 171 | **46.8** |
| yaml-rust | 64.6 | 74.7 | 145 | 239 | 43.4 |
| yaml-rust2 | 61.9 | 73.5 | 218 | 395 | 33.4 |
| libyaml | 60.6 | 67.5 | 134 | 167 | 36.4 |
| saphyr-parser | 58.7 | 68.6 | 128 | 425 | 32.1 |
| granit-parser | 42.8 | 50.6 | 155 | **528** | 25.2 |

Five edits to a 1 KB document, parsing and writing included, take 80 µs,
against 198 for yaml-edit and 307 for noyalib.

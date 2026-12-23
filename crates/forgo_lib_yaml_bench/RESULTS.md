# YAML libraries for Rust: compliance and performance

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_yaml_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `fbd9e4f04459`.

## Scoreboard

forgo_lib_yaml against the best other library on each measurement: 23 wins, 4 ties, 15 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_yaml | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Parse to events, MB/s | k8s | 87.9 | 70.4 (libyaml-safer) | **win** | +25% |  |
| Parse to events, MB/s | CI | 100 | 78.3 (libyaml-safer) | **win** | +28% |  |
| Parse to events, MB/s | deep | 304 | 218 (yaml-rust2) | **win** | +39% |  |
| Parse to events, MB/s | long | 522 | 528 (granit-parser) | tie | -1% | nearly all of it is long runs of text, which both parsers scan eight bytes at a time in safe code |
| Parse to events, MB/s | flow | 45.7 | 46.8 (libyaml-safer) | tie | -2% | every `{`, `,` and `:` is a token in each scanner; libyaml-safer, a port of libyaml's C, is as fast on dense flow collections |
| Load, MB/s | k8s | 53.4 | 42.5 (saphyr) | **win** | +26% |  |
| Load, MB/s | CI | 61.6 | 48.6 (saphyr) | **win** | +27% |  |
| Load, MB/s | deep | 198 | 172 (noyalib) | **win** | +15% |  |
| Load, MB/s | long | 493 | 496 (serde-saphyr) | tie | -0% | as for events: serde-saphyr reads with granit-parser, which scans long runs of text eight bytes at a time as forgo_lib_yaml does |
| Load, MB/s | flow | 28.2 | 25.9 (noyalib) | **win** | +9% |  |
| Load, MB/s | 1 KB | 50.5 | 41.9 (noyalib) | **win** | +21% |  |
| Latency, p99 µs | 1 KB | 23.1 | 26.6 (noyalib) | **win** | +15% |  |
| Allocations | k8s | 72,845 | 85,616 (serde-saphyr) | **win** | +18% |  |
| Allocations | CI | 76,546 | 117,035 (serde-saphyr) | **win** | +53% |  |
| Allocations | deep | 14,572 | 19,362 (serde-saphyr) | **win** | +33% |  |
| Allocations | long | 1,496 | 1,738 (serde-saphyr) | **win** | +16% |  |
| Allocations | flow | 184,032 | 152,021 (serde-saphyr) | loss | -17% | besides each collection, the tree allocates comments and anchors (to edit and write back byte for byte), and strings that read otherwise than they are written (escapes, folded lines, block scalars); serde-saphyr keeps only data |
| Allocations | 1 KB | 112 | 115 (serde-saphyr) | tie | +3% | besides each collection, the tree allocates comments and anchors (to edit and write back byte for byte), and strings that read otherwise than they are written (escapes, folded lines, block scalars); serde-saphyr keeps only data |
| Peak heap | k8s | 8.72 MB | 4.75 MB (serde-saphyr) | loss | -46% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values. Strings written as they read share the source, but block, folded and escaped scalars are kept decoded as well: long ones are kept twice. serde-saphyr keeps only the values |
| Peak heap | CI | 9.03 MB | 4.87 MB (serde-saphyr) | loss | -46% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values. Strings written as they read share the source, but block, folded and escaped scalars are kept decoded as well: long ones are kept twice. serde-saphyr keeps only the values |
| Peak heap | deep | 2.51 MB | 2.04 MB (serde-saphyr) | loss | -19% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values. Strings written as they read share the source, but block, folded and escaped scalars are kept decoded as well: long ones are kept twice. serde-saphyr keeps only the values |
| Peak heap | long | 3.32 MB | 1.38 MB (serde-saphyr) | loss | -58% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values. Strings written as they read share the source, but block, folded and escaped scalars are kept decoded as well: long ones are kept twice. serde-saphyr keeps only the values |
| Peak heap | flow | 20.30 MB | 7.77 MB (serde-saphyr) | loss | -62% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values. Strings written as they read share the source, but block, folded and escaped scalars are kept decoded as well: long ones are kept twice. serde-saphyr keeps only the values |
| Peak heap | 1 KB | 18.8 KB | 13.2 KB (yaml-rust2) | loss | -30% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values. Strings written as they read share the source, but block, folded and escaped scalars are kept decoded as well: long ones are kept twice. serde-saphyr keeps only the values |
| Heap kept by the tree | k8s | 8.57 MB | 4.73 MB (serde-saphyr) | loss | -45% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values; serde-saphyr keeps only the values |
| Heap kept by the tree | CI | 8.73 MB | 4.79 MB (serde-saphyr) | loss | -45% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values; serde-saphyr keeps only the values |
| Heap kept by the tree | deep | 2.42 MB | 953.8 KB (yaml-edit) | loss | -61% | yaml-edit keeps only the source text, and decodes a value each time it is read; the tree also keeps a node for each of its nested collections (about 9,600), so that reads don't parse |
| Heap kept by the tree | long | 3.27 MB | 455.6 KB (yaml-edit) | loss | -86% | yaml-edit keeps only the source text, and decodes a value each time it is read; the tree also keeps block, folded and escaped scalars decoded, so that reads don't parse |
| Heap kept by the tree | flow | 18.91 MB | 7.76 MB (serde-saphyr) | loss | -59% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values; serde-saphyr keeps only the values |
| Heap kept by the tree | 1 KB | 11.5 KB | 6.0 KB (serde-saphyr) | loss | -48% | the tree keeps the source text (to write unchanged parts back as they were) and each node's span and style beside the values; serde-saphyr keeps only the values |
| Emit, MB/s | k8s | 351 | 221 (yaml-rust) | **win** | +59% |  |
| Write back unchanged, MB/s | k8s | 3,581 | 1,075 (noyalib (CST)) | **win** | +233% |  |
| Threads, separate documents: MB/s in total | k8s × 8 | 330 | 298 (saphyr) | **win** | +11% |  |
| Threads, separate documents: MB/s in total | k8s × 12 | 363 | 295 (saphyr) | **win** | +23% |  |
| Threads, separate documents: MB/s in total | 1 KB × 8 | 316 | 284 (yaml-rust) | **win** | +11% |  |
| Threads, separate documents: MB/s in total | 1 KB × 12 | 376 | 328 (noyalib) | **win** | +15% |  |
| Threads, one shared tree: reads/s | k8s × 8 | 49,262 | 42,166 (serde_yaml) | **win** | +17% |  |
| Threads, one shared tree: reads/s | k8s × 12 | 55,223 | 47,071 (serde_yaml) | **win** | +17% |  |
| Edit and write, µs | 1 KB | 80.3 | 198 (yaml-edit) | **win** | +146% |  |
| Edit and write, µs | k8s | 27,984 | 38,565 (noyalib (CST)) | **win** | +38% |  |
| Clean release build, s | clean build | 1.52 | 1.17 (yaml-rust) | loss | -23% | a full YAML 1.2.2 parser with views, an editor, an emitter and paths; yaml-rust is a smaller parser and emitter |
| Binary size (fat LTO, stripped) | binary | 132.6 KB | 99.5 KB (yaml-peg) | loss | -25% | a full YAML 1.2.2 parser with views, an editor, an emitter and paths; yaml-peg is a smaller parser |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-11-29T15:51:16Z: measured with uncommitted changes
- 2026-11-29T15:51:16Z: events started at load 5.6 (over 2)
- 2026-11-29T15:51:16Z: events ran on battery
- 2026-11-29T15:51:16Z: load started at load 3.6 (over 2)
- 2026-11-29T15:51:16Z: load ran on battery
- 2026-11-29T15:51:16Z: latency started at load 5.8 (over 2)
- 2026-11-29T15:51:16Z: latency ran on battery
- 2026-11-29T15:51:16Z: memory started at load 5.3 (over 2)
- 2026-11-29T15:51:16Z: memory ran on battery
- 2026-11-29T15:51:16Z: emit started at load 4.2 (over 2)
- 2026-11-29T15:51:16Z: emit ran on battery
- 2026-11-29T15:51:16Z: writeback started at load 3.8 (over 2)
- 2026-11-29T15:51:16Z: writeback ran on battery
- 2026-11-29T15:51:16Z: threads started at load 3.8 (over 1)
- 2026-11-29T15:51:16Z: threads ran on battery
- 2026-11-29T15:51:16Z: shared started at load 19.7 (over 1)
- 2026-11-29T15:51:16Z: edit started at load 11.8 (over 2)
- 2026-11-29T15:51:16Z: build started at load 4.2 (over 2)

## Libraries

| library | version | parser | events | tree |
|---|---|---|:-:|---|
| forgo_lib_yaml | 0.0.0 | own | ✓ | `Document` (with comments, styles, spans) |
| serde_yaml | 0.9.34+deprecated | libyaml (C, transpiled) |  | `serde_yaml::Value` |
| serde_yaml_ng | 0.10.0 | libyaml (C, transpiled) |  | `serde_yaml_ng::Value` |
| serde_norway | 0.9.42 | libyaml (C, transpiled) |  | `serde_norway::Value` |
| yaml_serde | 0.10.7 | libyaml (C, transpiled) |  | `yaml_serde::Value` |
| serde-saphyr | 2.2.0 | granit-parser (saphyr fork) |  | none (a generic serde value) |
| noyalib | 0.0.63 | own |  | `noyalib::Value` |
| noyalib (CST) | 0.0.63 | own |  | lossless syntax tree |
| saphyr | 0.4.0 | saphyr-parser (yaml-rust2 fork) | ✓ | `saphyr::Yaml` |
| yaml-rust2 | 0.13.2 | own (yaml-rust fork) | ✓ | `yaml_rust2::Yaml` |
| yaml-rust | 0.4.5 | own | ✓ | `yaml_rust::Yaml` |
| yaml-edit | 0.3.6 | own |  | lossless syntax tree |
| rust-yaml | 1.1.0 | own |  | `rust_yaml::Value` |
| yaml-peg | 1.0.9 | own |  | `yaml_peg::Node` |
| libyaml | 0.2.11 | libyaml (C, transpiled) | ✓ | |
| libyaml-safer | 0.3.0 | libyaml, ported to safe Rust | ✓ | |
| granit-parser | 2.2.0 | granit-parser (saphyr fork) | ✓ | |

## Compliance

Official [yaml-test-suite](https://github.com/yaml/yaml-test-suite) release `data-2022-01-17`: 402 cases, 308 valid and 94 invalid. Every library runs with its default options.

### Event parsers

| library | valid | invalid | events | data events | overall |
|---|--:|--:|--:|--:|--:|
| forgo_lib_yaml | **308/308** | **94/94** | **308/308** | **308/308** | **100.0%** |
| libyaml | 257/308 | 78/94 | 252/308 | 252/308 | 82.1% |
| libyaml-safer | 255/308 | 78/94 | 251/308 | 251/308 | 81.8% |
| granit-parser | **308/308** | 91/94 | 269/308 | **308/308** | 99.3% |
| saphyr-parser | **308/308** | **94/94** | — | **308/308** | **100.0%** |
| yaml-rust2 | **308/308** | **94/94** | — | **308/308** | **100.0%** |
| yaml-rust | 279/308 | 66/94 | — | 258/308 | 80.6% |

- **valid**: valid inputs parsed without error. **invalid**: invalid inputs rejected.
- **events**: the event stream equals `test.event` exactly. **—**: the event API doesn't report anchor names, flow vs. block, or explicit `---`/`...`.
- **data events**: the same nodes, anchors, tags, scalar types and values; styles and document markers are ignored.
- **overall**: share of the 402 cases where every applicable check (valid or invalid, then data events) passes.
- granit-parser runs with `emit_anchor_events` on, and its explicit `...` is read from the event's span.
- Panics, hangs (> 5s) and crashes count as failures: libyaml-safer (2 panics).

### Loaders

| library | valid | invalid | JSON | round trip | overall |
|---|--:|--:|--:|--:|--:|
| forgo_lib_yaml | **308/308** | **94/94** | **279/279** | **308/308** | **100.0%** |
| serde_yaml | 257/308 | 78/94 | 230/279 | 254/308 | 80.3% |
| serde_yaml_ng | 257/308 | 78/94 | 230/279 | 254/308 | 80.3% |
| serde_norway | 257/308 | 78/94 | 230/279 | 254/308 | 80.3% |
| yaml_serde | 257/308 | 78/94 | 230/279 | 254/308 | 80.3% |
| serde-saphyr | 307/308 | 91/94 | 265/279 | 307/308 | 95.8% |
| noyalib | **308/308** | **94/94** | 278/279 | **308/308** | 99.8% |
| noyalib (CST) | **308/308** | **94/94** | 273/279 | **308/308** | 98.5% |
| saphyr | **308/308** | **94/94** | 278/279 | 293/308 | 96.3% |
| yaml-rust2 | **308/308** | **94/94** | **279/279** | 307/308 | 99.8% |
| yaml-rust | 279/308 | 66/94 | 241/279 | 277/308 | 82.8% |
| yaml-edit | **308/308** | **94/94** | 278/279 | **308/308** | 99.8% |
| rust-yaml | **308/308** | 32/94 | 270/279 | **308/308** | 82.3% |
| yaml-peg | 186/308 | 41/94 | 124/279 | 159/308 | 41.8% |

- **JSON**: the loaded documents equal `in.json` (279 valid cases have one; tags are ignored, numbers compare by value).
- **round trip**: load, write with the library's own emitter, load again: the data is unchanged.
- **overall**: share of the 402 cases where every applicable check passes.
- `2JQS` and `X38W` repeat a mapping key, which YAML 1.2.2 §3.2.1.1 makes an error a loader may report: rejecting them counts as a pass.
- serde-saphyr skips null documents in multi-document streams (documented), and reads `y` as `true`; granit-parser and serde-saphyr accept three under-indented inputs unless `strict_indentation` is set.
- noyalib (CST) is noyalib's lossless, format-preserving tree (`noyalib::cst`); it returns a document for streams that hold none (comments only), which fails the JSON check.
- Panics, hangs (> 5s) and crashes count as failures: yaml-peg (12 hangs).

### Other languages

| library | version | valid | invalid | JSON | round trip | overall |
|---|---|--:|--:|--:|--:|--:|
| PyYAML (Python) | 6.0.4 | 227/308 | 82/94 | 210/279 | 226/308 | 74.1% |
| ruamel.yaml (Python) | 0.19.1 | 269/308 | 80/94 | 229/279 | 257/308 | 80.3% |
| yaml (JavaScript) | 2.9.1 | **308/308** | 92/94 | **273/279** | **301/308** | **96.5%** |
| js-yaml (JavaScript) | 5.5.0 | 278/308 | **94/94** | 263/279 | 278/308 | 92.5% |
| go-yaml (Go) | 3.0.6 | 238/308 | 79/94 | 223/279 | 235/308 | 76.4% |

- The same cases and checks as the Rust loaders, through each library's usual API: PyYAML `safe_load_all` and `safe_dump_all`; ruamel.yaml `YAML()` (round-trip mode); yaml `parseAllDocuments` and `stringify`; js-yaml `loadAll` and `dump`; go-yaml (`go.yaml.in/yaml/v3`) `Decoder` and `Encoder` into `any`.
- Installed by `other/setup.sh` into `target/other/`. Values typed beyond the YAML 1.2 core schema (timestamps, binary, sets, ordered maps, YAML 1.1 booleans) count as JSON mismatches.

## Speed

The inputs:

| input | size | content |
|---|--:|---|
| k8s | 700.7 KB | 800 Kubernetes Deployments (block maps, flow maps, quoted strings) |
| CI | 782.7 KB | 1,500 CI workflows (anchors, merge keys, block scalars, comments) |
| deep | 644.6 KB | 40 × 120-level nested mappings and flow sequences |
| long | 1.45 MB | long literal, folded, double-quoted and plain scalars |
| flow | 836.7 KB | 8,000 flow mappings with nested flow collections |
| 1 KB | 861 B | one Kubernetes Deployment |

### Parse to events, MB/s (higher is better)

| Crate | k8s | CI | deep | long | flow |
|---|--:|--:|--:|--:|--:|
| forgo_lib_yaml | **87.9** | **100** | **304** | 522 | 45.7 |
| libyaml | 60.6 | 67.5 | 134 | 167 | 36.4 |
| libyaml-safer | 70.4 | 78.3 | 135 | 171 | **46.8** |
| granit-parser | 42.8 | 50.6 | 155 | **528** | 25.2 |
| saphyr-parser | 58.7 | 68.6 | 128 | 425 | 32.1 |
| yaml-rust2 | 61.9 | 73.5 | 218 | 395 | 33.4 |
| yaml-rust | 64.6 | 74.7 | 145 | 239 | 43.4 |

### Load into the library's tree, MB/s (higher is better)

forgo_lib_yaml is timed twice ("again"), as a check on the measurement.

| Crate | k8s | CI | deep | long | flow | 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_yaml | **53.4** | 61.6 | **198** | 493 | **28.2** | **50.5** |
| forgo_lib_yaml (again) | **53.4** | **61.7** | **198** | 491 | 28.0 | 50.3 |
| serde_yaml | 31.8 | 35.5 | 98.5 | 159 | 18.9 | 31.8 |
| serde_yaml_ng | 31.6 | 35.3 | 96.6 | 159 | 18.8 | 31.3 |
| serde_norway | 31.7 | 35.6 | 97.7 | 159 | 18.3 | 31.3 |
| yaml_serde | 31.7 | 35.1 | 97.2 | 159 | 18.3 | 31.4 |
| serde-saphyr | 21.7 | 21.8 | 81.8 | **496** | 12.9 | 21.0 |
| noyalib | 42.5 | 46.3 | 172 | 206 | 25.9 | 41.9 |
| noyalib (CST) | 18.7 | 19.8 | 76.7 | 68.5 | 12.7 | 18.7 |
| saphyr | 42.5 | 48.6 | 156 | 317 | 25.8 | 41.1 |
| yaml-rust2 | 40.5 | 46.5 | 153 | 379 | 23.4 | 39.7 |
| yaml-rust | 39.6 | 45.8 | 86.9 | 233 | 25.4 | 39.3 |
| yaml-edit | 33.1 | 35.0 | 149 | 90.4 | 18.8 | 27.0 |
| rust-yaml | 0.101 | — | 1.70 | 208 | 0.055 | 17.0 |
| yaml-peg | 31.2 | 37.2 | 84.9 | 181 | 17.7 | 31.9 |

No number:

- rust-yaml: wrong: loaded 1 of 1500 documents

serde-saphyr and noyalib stop at 1,024 and 1,000 documents by default (serde-saphyr also at depth 64); these runs lift those limits. Trees differ: forgo_lib_yaml's also keeps comments, styles and source spans; serde-saphyr has no tree type and loads into a minimal generic serde value.

## Latency

Single loads of the 1 KB document, each timed on its own: µs at each percentile of 50,000 loads, and the first load in a fresh process (cold). Lower is better.

| Library | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_yaml | 30.1 | 17.1 | 17.6 | 23.1 | 32.0 |
| serde_yaml | 48.8 | 26.6 | 27.6 | 35.5 | 42.1 |
| serde_yaml_ng | 48.6 | 27.0 | 28.1 | 35.9 | 43.9 |
| serde_norway | 53.5 | 27.1 | 28.2 | 35.1 | 42.6 |
| yaml_serde | 53.3 | 27.3 | 28.1 | 35.6 | 45.9 |
| serde-saphyr | 47.9 | 40.4 | 41.9 | 50.2 | 61.8 |
| noyalib | 37.4 | 20.4 | 20.9 | 26.6 | 35.9 |
| noyalib (CST) | 74.6 | 45.9 | 47.6 | 56.9 | 71.4 |
| saphyr | 29.1 | 20.3 | 20.9 | 27.6 | 36.7 |
| yaml-rust2 | 34.2 | 21.6 | 22.2 | 27.5 | 37.3 |
| yaml-rust | 35.6 | 22.0 | 22.4 | 40.0 | 92.9 |
| yaml-edit | 54.8 | 32.1 | 42.6 | 74.1 | 531 |
| rust-yaml | 78.2 | 51.3 | 64.1 | 94.9 | 133 |
| yaml-peg | 46.4 | 26.8 | 27.4 | 35.0 | 45.5 |

## Memory

Loading each input once and holding the tree, counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is). Lower is better.

**Allocations** (including reallocations):

| Crate | k8s | CI | deep | long | flow | 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_yaml | **72,845** | **76,546** | **14,572** | **1,496** | 184,032 | **112** |
| serde_yaml | 366,418 | 348,019 | 43,977 | 3,357 | 840,054 | 468 |
| serde_yaml_ng | 366,418 | 348,019 | 43,977 | 3,357 | 840,054 | 468 |
| serde_norway | 366,418 | 348,019 | 43,977 | 3,357 | 840,054 | 468 |
| yaml_serde | 366,418 | 348,019 | 43,977 | 3,357 | 840,054 | 468 |
| serde-saphyr | 85,616 | 117,035 | 19,362 | 1,738 | **152,021** | 115 |
| noyalib | 130,430 | 160,536 | 29,047 | 2,153 | 200,031 | 176 |
| noyalib (CST) | 364,856 | 438,058 | 77,755 | 6,361 | 376,124 | 475 |
| saphyr | 123,225 | 148,774 | 24,256 | 2,097 | 264,020 | 171 |
| yaml-rust2 | 313,621 | 310,770 | 43,924 | 2,975 | 752,021 | 405 |
| yaml-rust | 195,221 | 211,671 | 29,205 | 2,566 | 368,019 | 257 |
| yaml-edit | 270,650 | 279,184 | 47,594 | 26,248 | 664,158 | 554 |
| rust-yaml | 656,208 | — | 217,919 | 44,793 | 1,072,082 | 809 |
| yaml-peg | 328,030 | 306,031 | 62,986 | 128,621 | 832,024 | 423 |

No number:

- rust-yaml: wrong: loaded 1 of 1500 documents

**Peak heap** (the most held at once, in bytes requested):

| Crate | k8s | CI | deep | long | flow | 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_yaml | 8.72 MB | 9.03 MB | 2.51 MB | 3.32 MB | 20.30 MB | 18.8 KB |
| serde_yaml | 10.22 MB | 10.81 MB | 7.11 MB | 2.80 MB | 42.10 MB | 94.1 KB |
| serde_yaml_ng | 10.22 MB | 10.81 MB | 7.11 MB | 2.80 MB | 42.10 MB | 94.1 KB |
| serde_norway | 10.22 MB | 10.81 MB | 7.11 MB | 2.80 MB | 42.10 MB | 94.1 KB |
| yaml_serde | 10.22 MB | 10.81 MB | 7.11 MB | 2.80 MB | 42.10 MB | 94.1 KB |
| serde-saphyr | **4.75 MB** | **4.87 MB** | **2.04 MB** | **1.38 MB** | **7.77 MB** | 25.9 KB |
| noyalib | 12.27 MB | 12.34 MB | 5.37 MB | 1.71 MB | 20.70 MB | 34.8 KB |
| noyalib (CST) | 18.33 MB | 18.44 MB | 9.20 MB | 3.20 MB | 48.49 MB | 38.4 KB |
| saphyr | 11.59 MB | 13.14 MB | 3.68 MB | 1.83 MB | 21.50 MB | 18.4 KB |
| yaml-rust2 | 8.69 MB | 10.20 MB | 2.92 MB | 1.82 MB | 15.51 MB | **13.2 KB** |
| yaml-rust | 10.08 MB | 11.79 MB | 3.38 MB | 1.67 MB | 17.88 MB | 14.9 KB |
| yaml-edit | 17.50 MB | 15.72 MB | 3.63 MB | 6.85 MB | 37.69 MB | 27.8 KB |
| rust-yaml | 41.13 MB | — | 14.47 MB | 13.30 MB | 100.62 MB | 60.5 KB |
| yaml-peg | 18.72 MB | 18.73 MB | 4.52 MB | 2.39 MB | 39.42 MB | 24.4 KB |

No number:

- rust-yaml: wrong: loaded 1 of 1500 documents

**Peak heap, as reserved** (the same in the system allocator's size classes):

| Crate | k8s | CI | deep | long | flow | 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_yaml | 9.54 MB | 9.69 MB | 2.69 MB | 3.35 MB | 22.93 MB | 20.4 KB |
| serde_yaml | 12.08 MB | 12.58 MB | 7.67 MB | 2.98 MB | 47.61 MB | 118.0 KB |
| serde_yaml_ng | 12.08 MB | 12.58 MB | 7.67 MB | 2.98 MB | 47.61 MB | 118.0 KB |
| serde_norway | 12.08 MB | 12.58 MB | 7.67 MB | 2.98 MB | 47.61 MB | 118.0 KB |
| yaml_serde | 12.08 MB | 12.58 MB | 7.67 MB | 2.98 MB | 47.61 MB | 118.0 KB |
| serde-saphyr | **5.24 MB** | **5.27 MB** | **2.13 MB** | **1.47 MB** | **8.98 MB** | 29.6 KB |
| noyalib | 13.12 MB | 13.07 MB | 5.64 MB | 1.72 MB | 22.66 MB | 37.2 KB |
| noyalib (CST) | 19.63 MB | 19.71 MB | 9.66 MB | 3.22 MB | 51.11 MB | 40.2 KB |
| saphyr | 12.41 MB | 14.13 MB | 3.86 MB | 1.84 MB | 22.81 MB | 19.8 KB |
| yaml-rust2 | 9.96 MB | 11.59 MB | 3.13 MB | 1.84 MB | 18.19 MB | **14.8 KB** |
| yaml-rust | 10.76 MB | 12.40 MB | 3.60 MB | 1.68 MB | 19.67 MB | 15.8 KB |
| yaml-edit | 19.79 MB | 16.39 MB | 4.03 MB | 7.15 MB | 44.42 MB | 29.7 KB |
| rust-yaml | 43.92 MB | — | 15.08 MB | 13.54 MB | 107.78 MB | 66.0 KB |
| yaml-peg | 20.32 MB | 20.22 MB | 4.82 MB | 2.40 MB | 42.95 MB | 26.5 KB |

No number:

- rust-yaml: wrong: loaded 1 of 1500 documents

**Heap kept by the tree** (what the loaded tree holds):

| Crate | k8s | CI | deep | long | flow | 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_yaml | 8.57 MB | 8.73 MB | 2.42 MB | 3.27 MB | 18.91 MB | 11.5 KB |
| serde_yaml | 10.14 MB | 10.73 MB | 3.84 MB | 1.36 MB | 16.38 MB | 12.9 KB |
| serde_yaml_ng | 10.14 MB | 10.73 MB | 3.84 MB | 1.36 MB | 16.38 MB | 12.9 KB |
| serde_norway | 10.14 MB | 10.73 MB | 3.84 MB | 1.36 MB | 16.38 MB | 12.9 KB |
| yaml_serde | 10.14 MB | 10.73 MB | 3.84 MB | 1.36 MB | 16.38 MB | 12.9 KB |
| serde-saphyr | **4.73 MB** | **4.79 MB** | 1.89 MB | 1.34 MB | **7.76 MB** | **6.0 KB** |
| noyalib | 7.62 MB | 7.65 MB | 3.14 MB | 1.66 MB | 12.58 MB | 9.7 KB |
| noyalib (CST) | 18.30 MB | 18.39 MB | 7.23 MB | 3.14 MB | 32.56 MB | 22.8 KB |
| saphyr | 11.59 MB | 11.97 MB | 3.61 MB | 1.83 MB | 21.49 MB | 14.7 KB |
| yaml-rust2 | 8.69 MB | 9.23 MB | 2.87 MB | 1.81 MB | 15.51 MB | 11.0 KB |
| yaml-rust | 10.08 MB | 10.68 MB | 3.33 MB | 1.66 MB | 17.88 MB | 12.8 KB |
| yaml-edit | 5.88 MB | 6.13 MB | **953.8 KB** | **455.6 KB** | 14.27 MB | 13.6 KB |
| rust-yaml | 9.62 MB | — | 2.80 MB | 1.36 MB | 15.79 MB | 12.2 KB |
| yaml-peg | 18.69 MB | 17.59 MB | 4.51 MB | 2.36 MB | 39.41 MB | 23.4 KB |

No number:

- rust-yaml: wrong: loaded 1 of 1500 documents

**Page faults per load** (minor faults per load, in a steady state):

| Crate | k8s | CI | deep | long | flow | 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_yaml | 0.703 | 0.324 | 0.138 | 0.612 | 0.438 | **0.001** |
| serde_yaml | 0.619 | 0.474 | 0.205 | 0.308 | 1,081 | **0.001** |
| serde_yaml_ng | 0.524 | 0.333 | 1.51 | 0.400 | 1,088 | **0.001** |
| serde_norway | 0.762 | 0.591 | 0.250 | 0.396 | 1,081 | **0.001** |
| yaml_serde | 0.450 | 0.333 | 1.56 | 0.345 | 1,081 | **0.001** |
| serde-saphyr | 0.267 | 1.86 | 0.226 | **0.029** | 2.86 | **0.001** |
| noyalib | 0.690 | 1.14 | 0.123 | 0.129 | 3.57 | **0.001** |
| noyalib (CST) | 238 | 229 | **0.074** | 0.524 | 1,129 | 0.002 |
| saphyr | 0.516 | 0.742 | 0.086 | 0.121 | 3.71 | **0.001** |
| yaml-rust2 | 0.519 | 0.481 | 0.088 | 0.070 | 0.500 | **0.001** |
| yaml-rust | **0.259** | **0.074** | 0.148 | 0.063 | 2.71 | **0.001** |
| yaml-edit | 630 | 362 | 1.24 | 2.52 | 1,617 | 0.002 |
| rust-yaml | 1,694 | — | 113 | 4.38 | 3,054 | 0.003 |
| yaml-peg | 0.400 | 0.909 | 0.111 | 0.035 | **0.333** | **0.001** |

No number:

- rust-yaml: wrong: loaded 1 of 1500 documents

## Writing YAML

Rendering the loaded k8s tree as YAML with the library's own emitter, MB of output per second (higher is better). forgo_lib_yaml's documents are reformatted first, so it renders every node.

| Crate | k8s |
|---|--:|
| forgo_lib_yaml | **351** |
| serde_yaml | 68.8 |
| serde_yaml_ng | 68.2 |
| serde_norway | 68.2 |
| yaml_serde | 67.7 |
| serde-saphyr | 152 |
| noyalib | 141 |
| saphyr | 209 |
| yaml-rust2 | 172 |
| yaml-rust | 221 |
| rust-yaml | 26.2 |
| yaml-peg | — |

No number:

- yaml-peg: over 120 s

**Write back** an untouched loaded tree as its source text: a lossless tree's only way of writing, so it is compared separately. MB/s, higher is better.

| Crate | k8s |
|---|--:|
| forgo_lib_yaml | **3,581** |
| noyalib (CST) | 1,075 |
| yaml-edit | 29.9 |

## Threads: separate documents

Each thread loads its own copy of the input in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores. The last column is the speed-up from one thread to all of them.

**k8s:**

| Library | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads | Speed-up |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_yaml | 54.0 | 101 | 187 | 330 | 363 | 6.7× |
| serde_yaml | 32.5 | 57.6 | 114 | 213 | 221 | 6.8× |
| serde_yaml_ng | 31.5 | 59.6 | 111 | 209 | 227 | 7.2× |
| serde_norway | 31.4 | 60.2 | 112 | 210 | 222 | 7.1× |
| yaml_serde | 31.9 | 60.8 | 112 | 212 | 216 | 6.8× |
| serde-saphyr | 22.2 | 42.2 | 79.1 | 151 | 149 | 6.7× |
| noyalib | 42.8 | 79.0 | 147 | 271 | 270 | 6.3× |
| noyalib (CST) | 19.1 | 34.7 | 64.2 | 118 | 122 | 6.4× |
| saphyr | 45.4 | 87.4 | 159 | 298 | 295 | 6.5× |
| yaml-rust2 | 40.6 | 79.0 | 149 | 283 | 290 | 7.1× |
| yaml-rust | 40.6 | 78.9 | 149 | 284 | 286 | 7.0× |
| yaml-edit | 33.3 | 59.4 | 117 | 214 | 225 | 6.7× |
| rust-yaml | 0.102 | 0.206 | 0.356 | 0.298 | 0.273 | 2.7× |
| yaml-peg | 31.9 | 59.7 | 107 | 189 | 211 | 6.6× |

**1 KB:**

| Library | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads | Speed-up |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_yaml | 50.2 | 91.9 | 175 | 316 | 376 | 7.5× |
| serde_yaml | 31.8 | 56.8 | 106 | 188 | 214 | 6.7× |
| serde_yaml_ng | 32.0 | 55.0 | 105 | 192 | 213 | 6.6× |
| serde_norway | 31.8 | 55.2 | 104 | 192 | 218 | 6.9× |
| yaml_serde | 31.0 | 55.3 | 107 | 188 | 221 | 7.1× |
| serde-saphyr | 21.3 | 41.1 | 80.3 | 147 | 170 | 8.0× |
| noyalib | 42.4 | 74.5 | 149 | 271 | 328 | 7.7× |
| noyalib (CST) | 18.7 | 33.5 | 66.5 | 125 | 143 | 7.7× |
| saphyr | 41.9 | 79.2 | 158 | 282 | 322 | 7.7× |
| yaml-rust2 | 38.4 | 75.6 | 151 | 284 | 312 | 8.1× |
| yaml-rust | 38.4 | 76.3 | 151 | 284 | 326 | 8.5× |
| yaml-edit | 26.5 | 51.8 | 100 | 182 | 218 | 8.2× |
| rust-yaml | 18.0 | 34.8 | 66.7 | 119 | 141 | 7.8× |
| yaml-peg | 31.6 | 60.1 | 111 | 203 | 230 | 7.3× |

## Threads: one shared tree

The k8s input is loaded once, then every thread reads every value of that one tree in a loop: reads per second summed over the threads, higher is better. Libraries whose tree is read value by value here: forgo_lib_yaml, serde_yaml, yaml-rust2.

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_yaml | **6,354** | **12,652** | **25,343** | **49,262** | **55,223** |
| serde_yaml | 5,792 | 11,937 | 23,479 | 42,166 | 47,071 |
| yaml-rust2 | 5,696 | 9,988 | 20,228 | 39,460 | 46,759 |

## Editing

Parse, make five edits, and write the text back, keeping everything else as it was: set `spec.replicas`, add a label to a flow mapping, remove `metadata.annotations`, and append to a flow sequence and to a block sequence. On the 1 KB document, and on document 400 of the k8s stream (the other 799 must come out unchanged). µs, lower is better. Every library's output is checked before it is timed.

| Crate | 1 KB | k8s |
|---|--:|--:|
| forgo_lib_yaml | **80.3** | **27,984** |
| yaml-edit | 198 | 45,894 |
| noyalib (CST) | 307 | 38,565 |

## Build time and binary size

A small program per crate (read a file, load it, print the length of the tree's `Debug` text), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of 5), release with one job (`-j1`, close to the total work), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = "z"`, minus the same program with the standard library only. serde-saphyr loads into `serde_json::Value`, which is included.

| Crate | release | release, `-j1` | check | debug | size | size, `opt-level = "z"` |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_yaml | 1.52 s | 4.44 s | 0.404 s | 0.794 s | 132.6 KB | 66.9 KB |
| serde_yaml | 4.89 s | 8.32 s | 2.69 s | 3.92 s | 165.7 KB | 116.5 KB |
| serde_yaml_ng | 3.91 s | 8.30 s | 3.58 s | 5.25 s | 165.7 KB | 116.5 KB |
| serde_norway | 4.02 s | 8.51 s | 3.36 s | 3.75 s | 165.7 KB | 116.5 KB |
| yaml_serde | 4.04 s | 29.7 s | 3.47 s | 2.96 s | 165.7 KB | 116.5 KB |
| serde-saphyr | 15.2 s | 30.1 s | 13.4 s | 10.5 s | 827.3 KB | 449.7 KB |
| noyalib | 7.16 s | 17.9 s | 4.33 s | 5.36 s | 264.8 KB | 166.3 KB |
| saphyr | 12.5 s | 20.5 s | 10.6 s | 10.6 s | 182.1 KB | 116.4 KB |
| yaml-rust2 | 7.28 s | 10.7 s | 5.42 s | 5.21 s | 149.1 KB | 83.3 KB |
| yaml-rust | 1.17 s | 1.96 s | 0.284 s | 0.536 s | 132.5 KB | 66.7 KB |
| yaml-edit | 4.77 s | 18.5 s | 1.40 s | 2.59 s | 149.1 KB | 83.3 KB |
| rust-yaml | 5.79 s | 25.9 s | 2.86 s | 3.41 s | 248.3 KB | 166.3 KB |
| yaml-peg | 8.72 s | 14.1 s | 12.3 s | 8.24 s | 99.5 KB | 66.7 KB |

## How this is measured

- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one library on one input. Within an input the libraries' order rotates every round; each cell is the median of its samples (7 rounds; 3 for memory and threads, 2 for latency; fewer with `--quick`).
- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window.
- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for the thread sections), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`.
- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_yaml is also timed against itself: a spread over 3% makes the runs unpublishable.
- **The build.** A pinned toolchain (`rust-toolchain.toml`) and Cargo's release profile written out (`Cargo.toml`); `--profile release-lto` builds everything with fat LTO, to check the ranking doesn't depend on it.

The runs:

| Started (UTC) | Commit | Profile | Seconds | Load at start of each section |
|---|---|---|--:|---|
| 2026-11-29T15:51:16Z | `fbd9e4f04459` (uncommitted changes) | release | 3838 | events 5.6, load 3.6, latency 5.8, memory 5.3, emit 4.2, writeback 3.8, threads 3.8, shared 19.7, edit 11.8, build 4.2, size 4.2 |


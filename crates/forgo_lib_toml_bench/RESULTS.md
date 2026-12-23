# forgo_lib_toml: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_toml_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `af46fd6d936d`.

## Scoreboard

forgo_lib_toml against the best other crate on each measurement: 17 wins, 1 tie, 23 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_toml | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Parse and read every value, MB/s | zed Cargo.lock | 696 | 858 (toml-spanner) | loss | -19% | toml-spanner uses `unsafe` (a bump arena, unchecked indexing) and values that borrow the input; forgo_lib_toml stays safe, copies the text into the document and indexes it for editing (stable ids and spans) |
| Parse and read every value, MB/s | zed Cargo.toml | 502 | 575 (toml-spanner) | loss | -13% | toml-spanner uses `unsafe` (a bump arena, unchecked indexing) and values that borrow the input; forgo_lib_toml stays safe, copies the text into the document and indexes it for editing (stable ids and spans) |
| Parse and read every value, MB/s | ruff pyproject.toml | 1,178 | 1,363 (toml-spanner) | loss | -14% | toml-spanner uses `unsafe` (a bump arena, unchecked indexing) and values that borrow the input; forgo_lib_toml stays safe, copies the text into the document and indexes it for editing (stable ids and spans) |
| Parse and read every value, MB/s | Cargo.lock 1 MB | 912 | 1,005 (toml-spanner) | loss | -9% | toml-spanner uses `unsafe` (a bump arena, unchecked indexing) and values that borrow the input; forgo_lib_toml stays safe, copies the text into the document and indexes it for editing (stable ids and spans) |
| Parse and read every value, MB/s | mixed 1 MB | 309 | 318 (toml-spanner) | tie | -3% | toml-spanner uses `unsafe` (a bump arena, unchecked indexing) and values that borrow the input; forgo_lib_toml stays safe, copies the text into the document and indexes it for editing (stable ids and spans) |
| Parse and read every value, MB/s | mixed 5 MiB | 293 | 321 (toml-spanner) | loss | -9% | toml-spanner uses `unsafe` (a bump arena, unchecked indexing) and values that borrow the input; forgo_lib_toml stays safe, copies the text into the document and indexes it for editing (stable ids and spans) |
| Parse and read every value, MB/s | Cargo.toml 1 KB | 430 | 507 (toml-spanner) | loss | -15% | toml-spanner uses `unsafe` (a bump arena, unchecked indexing) and values that borrow the input; forgo_lib_toml stays safe, copies the text into the document and indexes it for editing (stable ids and spans) |
| Latency, p99 µs | Cargo.toml 1 KB | 2.00 | 1.69 (toml-spanner) | loss | -16% | as for parsing: a document also costs a copy of its text and the index an editable document keeps |
| Allocations | zed Cargo.lock | 15 | 11 (toml-spanner) | loss | -27% | a document is a copy of its text and a few arrays (nodes, tables, entries, arrays, items), each allocated on its own, and a hash index for each large table; toml-spanner puts everything in one `unsafe` bump arena. In return, the document holds less at its peak than toml-spanner's on every input but ruff's pyproject.toml |
| Allocations | zed Cargo.toml | 23 | 9 (toml-spanner) | loss | -61% | a document is a copy of its text and a few arrays (nodes, tables, entries, arrays, items), each allocated on its own, and a hash index for each large table; toml-spanner puts everything in one `unsafe` bump arena. In return, the document holds less at its peak than toml-spanner's on every input but ruff's pyproject.toml |
| Allocations | ruff pyproject.toml | 15 | 5 (toml-spanner) | loss | -67% | a document is a copy of its text and a few arrays (nodes, tables, entries, arrays, items), each allocated on its own, and a hash index for each large table; toml-spanner puts everything in one `unsafe` bump arena. In return, the document holds less at its peak than toml-spanner's on every input but ruff's pyproject.toml |
| Allocations | Cargo.lock 1 MB | 9 | 12 (toml-spanner) | **win** | +33% |  |
| Allocations | mixed 1 MB | 42 | 20 (toml-spanner) | loss | -52% | a document is a copy of its text and a few arrays (nodes, tables, entries, arrays, items), each allocated on its own, and a hash index for each large table; toml-spanner puts everything in one `unsafe` bump arena. In return, the document holds less at its peak than toml-spanner's on every input but ruff's pyproject.toml |
| Allocations | mixed 5 MiB | 47 | 24 (toml-spanner) | loss | -49% | a document is a copy of its text and a few arrays (nodes, tables, entries, arrays, items), each allocated on its own, and a hash index for each large table; toml-spanner puts everything in one `unsafe` bump arena. In return, the document holds less at its peak than toml-spanner's on every input but ruff's pyproject.toml |
| Allocations | Cargo.toml 1 KB | 8 | 3 (toml-spanner) | loss | -62% | a document is a copy of its text and a few arrays (nodes, tables, entries, arrays, items), each allocated on its own, and a hash index for each large table; toml-spanner puts everything in one `unsafe` bump arena. In return, the document holds less at its peak than toml-spanner's on every input but ruff's pyproject.toml |
| Peak heap | zed Cargo.lock | 1.83 MB | 2.11 MB (toml-spanner) | **win** | +15% |  |
| Peak heap | zed Cargo.toml | 184.3 KB | 296.5 KB (toml-spanner) | **win** | +61% |  |
| Peak heap | ruff pyproject.toml | 68.7 KB | 41.5 KB (toml-spanner) | loss | -40% | the document holds a copy of its text beside its index, for editing; toml-spanner borrows the text |
| Peak heap | Cargo.lock 1 MB | 3.93 MB | 4.20 MB (toml-spanner) | **win** | +7% |  |
| Peak heap | mixed 1 MB | 6.60 MB | 10.84 MB (toml-spanner) | **win** | +64% |  |
| Peak heap | mixed 5 MiB | 30.84 MB | 43.38 MB (toml-spanner) | **win** | +41% |  |
| Peak heap | Cargo.toml 1 KB | 2.8 KB | 9.1 KB (boml) | **win** | +228% |  |
| Heap kept by the result | zed Cargo.lock | 1.83 MB | 2.07 MB (toml (Table)) | **win** | +13% |  |
| Heap kept by the result | zed Cargo.toml | 184.3 KB | 283.7 KB (toml-spanner) | **win** | +54% |  |
| Heap kept by the result | ruff pyproject.toml | 68.7 KB | 41.5 KB (toml-spanner) | loss | -40% | the document holds a copy of its text beside its index, for editing; toml-spanner borrows the text |
| Heap kept by the result | Cargo.lock 1 MB | 3.93 MB | 4.20 MB (toml-spanner) | **win** | +7% |  |
| Heap kept by the result | mixed 1 MB | 6.60 MB | 10.02 MB (toml-spanner) | **win** | +52% |  |
| Heap kept by the result | mixed 5 MiB | 30.84 MB | 40.10 MB (toml-spanner) | **win** | +30% |  |
| Heap kept by the result | Cargo.toml 1 KB | 2.8 KB | 7.7 KB (toml (Table)) | **win** | +175% |  |
| Threads, separate documents: MB/s in total | zed Cargo.lock × 8 | 5,140 | 6,039 (toml-spanner) | loss | -15% | each thread parses its own document, so the parsing gap to toml-spanner holds thread for thread; nothing is shared, and both scale alike |
| Threads, separate documents: MB/s in total | zed Cargo.lock × 12 | 5,860 | 7,328 (toml-spanner) | loss | -20% | each thread parses its own document, so the parsing gap to toml-spanner holds thread for thread; nothing is shared, and both scale alike |
| Threads, separate documents: MB/s in total | Cargo.toml 1 KB × 8 | 2,775 | 3,598 (toml-spanner) | loss | -23% | each thread parses its own document, so the parsing gap to toml-spanner holds thread for thread; nothing is shared, and both scale alike |
| Threads, separate documents: MB/s in total | Cargo.toml 1 KB × 12 | 3,038 | 4,099 (toml-spanner) | loss | -26% | each thread parses its own document, so the parsing gap to toml-spanner holds thread for thread; nothing is shared, and both scale alike |
| Threads, one shared document: reads/s | zed Cargo.lock × 8 | 52,080 | 99,821 (basic-toml) | loss | -48% | a read walks the document's index (nodes, entry lists, text ranges) through checked, safe slicing; basic-toml and toml (Table) walk a plain tree of owned values |
| Threads, one shared document: reads/s | zed Cargo.lock × 12 | 57,349 | 116,896 (toml (Table)) | loss | -51% | a read walks the document's index (nodes, entry lists, text ranges) through checked, safe slicing; basic-toml and toml (Table) walk a plain tree of owned values |
| Write TOML, µs | zed Cargo.lock | 889 | 1,163 (toml_edit (as parsed)) | **win** | +31% |  |
| Write TOML, µs | zed Cargo.toml | 89.0 | 115 (toml (Table)) | **win** | +29% |  |
| Edit and write, µs | manifest | 3.50 | 4.45 (toml-spanner) | **win** | +27% |  |
| Edit and write, µs | lock file | 1,318 | 2,083 (toml-spanner) | **win** | +58% |  |
| Clean release build, s | clean build | 1.24 | 0.644 (boml) | loss | -48% | forgo_lib_toml has an editor, an encoder, paths and typed reads besides its parser; boml only parses |
| Binary size (fat LTO, stripped) | binary | 99.5 KB | 82.9 KB (boml) | loss | -17% | forgo_lib_toml has an editor, an encoder, paths and typed reads besides its parser; boml only parses |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-11-29T15:29:30Z: measured with uncommitted changes
- 2026-11-29T15:29:30Z: speed started at load 3.8 (over 2)
- 2026-11-29T15:29:30Z: speed ran on battery
- 2026-11-29T15:29:30Z: latency started at load 2.5 (over 2)
- 2026-11-29T15:29:30Z: latency ran on battery
- 2026-11-29T15:29:30Z: memory started at load 2.8 (over 2)
- 2026-11-29T15:29:30Z: memory ran on battery
- 2026-11-29T15:29:30Z: threads started at load 2.7 (over 1)
- 2026-11-29T15:29:30Z: threads ran on battery
- 2026-11-29T15:29:30Z: shared started at load 16.1 (over 1)
- 2026-11-29T15:29:30Z: shared ran on battery
- 2026-11-29T15:29:30Z: write started at load 14.7 (over 2)
- 2026-11-29T15:29:30Z: write ran on battery
- 2026-11-29T15:29:30Z: edit started at load 12.3 (over 2)
- 2026-11-29T15:29:30Z: edit ran on battery
- 2026-11-29T15:29:30Z: build started at load 5.8 (over 2)
- 2026-11-29T15:29:30Z: build ran on battery
- 2026-11-29T15:29:30Z: size ran on battery

## Compliance: toml-test

Every case of [toml-test](https://github.com/toml-lang/toml-test) at commit `96fd088`, for each TOML version: is each valid document accepted, and each invalid one rejected? (Cases that aren't UTF-8 are left out: these crates take `&str`.) Only acceptance is compared here; forgo_lib_toml's values are also checked against every expected result in its own tests.

| Crate | Version | 1.1 valid (218) | 1.1 invalid (493) | 1.0 valid (208) | 1.0 invalid (500) |
|---|---|---:|---:|---:|---:|
| forgo_lib_toml | 0.0.0 | 100% | 100% | 100% | 98.2% |
| forgo_lib_toml, asked for 1.0 | 0.0.0 | | | 100% | 100% |
| toml-spanner | 1.0.3 | 100% | 100% | 100% | 98.2% |
| toml (DeTable) | 1.2.3 | 100% | 99.2% | 100% | 97.4% |
| toml (Table) | 1.2.3 | 100% | 100% | 100% | 98.2% |
| toml_edit | 0.25.21 | 100% | 100% | 100% | 98.2% |
| basic-toml | 0.1.10 | 85.3% | 99.2% | 89.9% | 99.2% |
| toml-span | 0.7.2 | 89.4% | 99.2% | 90.9% | 98.0% |
| boml | 2.0.1 | 100% | 71.2% | 100% | 70.2% |
| taplo | 0.14.0 | 91.7% | 99.2% | 96.6% | 99.6% |

The 1.0 lists include documents TOML 1.0 forbids and 1.1 allows (newlines in inline tables, `\e`, times without seconds), so a 1.1 parser rejects only 98% of them. forgo_lib_toml also parses TOML 1.0 when asked (`TomlVersion::V1_0`); the other crates have one grammar each.

## Compliance: toml-test's own runner

toml-test's runner, built from the same commit, on forgo_lib_toml's decoder and encoder (`src/bin/toml-test-*.rs`). The runner reads the encoder's TOML with BurntSushi/toml, the Go reference implementation, so the encoder check doesn't depend on forgo_lib_toml's parser.

| TOML | Valid | Invalid | Encoder |
|---|---:|---:|---:|
| 1.1 | 218 / 218 | 502 / 502 | 218 / 218 |
| 1.0 | 208 / 208 | 509 / 509 | 208 / 208 |

## Agreement on mutated documents

50958 documents made from the valid toml-test cases: truncated, or with one of 17 characters inserted at a dozen places each. Each is read by forgo_lib_toml and by the three other crates that parse TOML 1.1 into values, and their answers compared: does each accept the document, and when both do, are the values equal?

| Compared with | Same verdict | Same values (both accept) | Only forgo_lib_toml accepts | Only it accepts | …of those, newlines inside an inline table's pair |
|---|---:|---:|---:|---:|---:|
| toml | 99.9% | 100% of 20021 | 0 | 46 | 46 |
| toml_edit | 99.9% | 100% of 20021 | 0 | 46 | 46 |
| toml-spanner | 99.9% | 100% of 20021 | 0 | 46 | 46 |

Where they differ, the other crates accept a line break inside a key/value pair of an inline table: a key at the end of one line and its `= value` on the next, for example. TOML 1.1 allows newlines *between* an inline table's pairs, but not within one: its ABNF has `keyval-sep = ws %x3D ws`, and `ws` is spaces and tabs. forgo_lib_toml rejects them. Every difference found is of this kind.

## Speed: parse and read every value

MB/s, higher is better: parse the text, then read every key and value the crate produced, so no crate can defer work until values are read. forgo_lib_toml is timed twice ("again"), as a check on the measurement.

| Crate | zed Cargo.lock | zed Cargo.toml | ruff pyproject.toml | Cargo.lock 1 MB | mixed 1 MB | mixed 5 MiB | Cargo.toml 1 KB |
|---|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_toml | 696 | 502 | 1,178 | 912 | 309 | 293 | 430 |
| forgo_lib_toml (again) | 697 | 505 | 1,180 | 914 | 310 | 293 | 432 |
| toml-spanner | **858** | **575** | **1,363** | **1,005** | **318** | **321** | **507** |
| toml (DeTable) | 185 | 140 | 254 | 225 | 79.8 | 72.1 | 137 |
| toml (Table) | 129 | 87.0 | 190 | 154 | 51.6 | 46.9 | 81.9 |
| toml_edit | 86.8 | 70.9 | 137 | 98.0 | 44.3 | 41.2 | 53.9 |
| basic-toml | 54.7 | 58.9 | 76.6 | 43.2 | — | — | 39.0 |
| toml-span | 76.6 | 59.2 | 80.0 | 87.3 | — | — | 45.9 |
| boml | 279 | 159 | 424 | 281 | 124 | 108 | 140 |
| taplo | 19.0 | 12.7 | 45.7 | 11.0 | 4.91 | 1.40 | 16.7 |

No number:

- basic-toml: rejects the input
- toml-span: rejects the input

The inputs:

- **zed Cargo.lock** (500.4 KB): zed's lock file (real)
- **zed Cargo.toml** (46.3 KB): zed's workspace manifest (real)
- **ruff pyproject.toml** (19.0 KB): ruff's Python project file (real)
- **Cargo.lock 1 MB** (1.09 MB): 4,500 packages (generated)
- **mixed 1 MB** (1.05 MB): every kind of value (generated)
- **mixed 5 MiB** (5.24 MB): the same, larger (generated)
- **Cargo.toml 1 KB** (662 B): a small manifest

The real files are fetched at pinned commits by `scripts/fetch-inputs.sh` (zed `f38d614`, ruff `29e26e5`). toml-span and basic-toml don't read date-times, so they reject the mixed inputs. toml-span, boml and taplo build their own trees, which this measures after parsing without reading every value (taplo: syntax tree, then its DOM, validated).

## Latency

Single parses of the 1 KB manifest (parse and read every value), each timed on its own: µs at each percentile of 200,000 calls, and the first call in a fresh process (cold). Lower is better.

| Crate | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_toml | 3.42 | 1.50 | 1.56 | 2.00 | 7.92 |
| toml-spanner | 3.98 | 1.29 | 1.33 | 1.69 | 6.46 |
| toml (DeTable) | 10.8 | 4.77 | 4.90 | 6.54 | 14.5 |
| toml (Table) | 18.2 | 7.92 | 8.17 | 12.2 | 19.2 |
| toml_edit | 27.2 | 12.0 | 12.4 | 17.3 | 24.7 |
| basic-toml | 31.1 | 16.5 | 17.2 | 24.1 | 29.9 |
| toml-span | 20.6 | 14.1 | 14.7 | 20.9 | 27.2 |
| boml | 8.29 | 4.63 | 4.77 | 6.69 | 14.3 |
| taplo | 76.4 | 38.6 | 42.5 | 49.3 | 56.4 |

## Memory

Parsing each input once and holding the result, counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is). Lower is better.

**Allocations** (including reallocations):

| Crate | zed Cargo.lock | zed Cargo.toml | ruff pyproject.toml | Cargo.lock 1 MB | mixed 1 MB | mixed 5 MiB | Cargo.toml 1 KB |
|---|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_toml | 15 | 23 | 15 | **9** | 42 | 47 | 8 |
| toml-spanner | **11** | **9** | **5** | 12 | **20** | **24** | **3** |
| toml (DeTable) | 4,391 | 684 | 140 | 8,115 | 48,505 | 233,002 | 21 |
| toml (Table) | 33,750 | 3,884 | 739 | 64,230 | 156,959 | 762,693 | 94 |
| toml_edit | 90,780 | 10,670 | 1,905 | 180,623 | 372,077 | 1,813,251 | 220 |
| basic-toml | 57,270 | 5,859 | 1,161 | 124,270 | — | — | 190 |
| toml-span | 18,036 | 2,677 | 418 | 40,255 | — | — | 72 |
| boml | 5,937 | 603 | 137 | 12,613 | 34,239 | 163,301 | 21 |
| taplo | 246,169 | 33,349 | 5,780 | 560,972 | 1,306,527 | 6,371,558 | 807 |

No number:

- basic-toml: rejects the input
- toml-span: rejects the input

**Peak heap** (the most held at once, in bytes requested):

| Crate | zed Cargo.lock | zed Cargo.toml | ruff pyproject.toml | Cargo.lock 1 MB | mixed 1 MB | mixed 5 MiB | Cargo.toml 1 KB |
|---|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_toml | **1.83 MB** | **184.3 KB** | 68.7 KB | **3.93 MB** | **6.60 MB** | **30.84 MB** | **2.8 KB** |
| toml-spanner | 2.11 MB | 296.5 KB | **41.5 KB** | 4.20 MB | 10.84 MB | 43.38 MB | 16.9 KB |
| toml (DeTable) | 8.86 MB | 1.25 MB | 261.5 KB | 18.37 MB | 49.21 MB | 241.91 MB | 26.4 KB |
| toml (Table) | 8.86 MB | 1.25 MB | 261.5 KB | 18.37 MB | 49.21 MB | 241.91 MB | 26.4 KB |
| toml_edit | 13.30 MB | 1.61 MB | 363.3 KB | 27.81 MB | 56.33 MB | 275.64 MB | 36.2 KB |
| basic-toml | 2.55 MB | 512.6 KB | 75.2 KB | 5.87 MB | — | — | 11.8 KB |
| toml-span | 3.25 MB | 676.0 KB | 92.2 KB | 8.01 MB | — | — | 17.6 KB |
| boml | 2.74 MB | 431.6 KB | 66.2 KB | 5.84 MB | 14.22 MB | 68.93 MB | 9.1 KB |
| taplo | 11.57 MB | 1.55 MB | 279.8 KB | 24.17 MB | 51.73 MB | 252.27 MB | 35.0 KB |

No number:

- basic-toml: rejects the input
- toml-span: rejects the input

**Peak heap, as reserved** (the same in the system allocator's size classes):

| Crate | zed Cargo.lock | zed Cargo.toml | ruff pyproject.toml | Cargo.lock 1 MB | mixed 1 MB | mixed 5 MiB | Cargo.toml 1 KB |
|---|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_toml | **1.87 MB** | **193.9 KB** | 75.1 KB | **3.98 MB** | **6.68 MB** | **30.92 MB** | **3.0 KB** |
| toml-spanner | 2.11 MB | 301.1 KB | **43.0 KB** | 4.20 MB | 10.87 MB | 43.41 MB | 18.4 KB |
| toml (DeTable) | 9.26 MB | 1.38 MB | 284.0 KB | 19.33 MB | 53.67 MB | 263.70 MB | 29.7 KB |
| toml (Table) | 9.26 MB | 1.38 MB | 284.0 KB | 19.33 MB | 53.67 MB | 263.70 MB | 29.7 KB |
| toml_edit | 14.19 MB | 1.70 MB | 394.6 KB | 29.59 MB | 59.63 MB | 291.64 MB | 39.8 KB |
| basic-toml | 2.76 MB | 551.3 KB | 80.0 KB | 6.25 MB | — | — | 12.7 KB |
| toml-span | 3.32 MB | 697.2 KB | 96.7 KB | 8.19 MB | — | — | 18.3 KB |
| boml | 2.82 MB | 449.0 KB | 67.8 KB | 6.05 MB | 14.81 MB | 71.76 MB | 9.5 KB |
| taplo | 12.43 MB | 1.68 MB | 303.7 KB | 25.91 MB | 55.74 MB | 271.66 MB | 37.9 KB |

No number:

- basic-toml: rejects the input
- toml-span: rejects the input

**Heap kept by the result** (what the parsed result holds):

| Crate | zed Cargo.lock | zed Cargo.toml | ruff pyproject.toml | Cargo.lock 1 MB | mixed 1 MB | mixed 5 MiB | Cargo.toml 1 KB |
|---|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_toml | **1.83 MB** | **184.3 KB** | 68.7 KB | **3.93 MB** | **6.60 MB** | **30.84 MB** | **2.8 KB** |
| toml-spanner | 2.11 MB | 283.7 KB | **41.5 KB** | 4.20 MB | 10.02 MB | 40.10 MB | 16.9 KB |
| toml (DeTable) | 2.91 MB | 654.7 KB | 77.6 KB | 6.09 MB | 25.86 MB | 126.18 MB | 12.3 KB |
| toml (Table) | 2.07 MB | 422.1 KB | 58.7 KB | 4.43 MB | 15.77 MB | 76.95 MB | 7.7 KB |
| toml_edit | 7.80 MB | 1.07 MB | 197.1 KB | 16.51 MB | 33.80 MB | 164.04 MB | 22.6 KB |
| basic-toml | 2.07 MB | 415.0 KB | 58.7 KB | 4.43 MB | — | — | 7.7 KB |
| toml-span | 2.61 MB | 597.8 KB | 69.6 KB | 5.51 MB | — | — | 11.2 KB |
| boml | 2.74 MB | 431.6 KB | 66.2 KB | 5.84 MB | 14.22 MB | 68.93 MB | 9.1 KB |
| taplo | 11.52 MB | 1.55 MB | 279.8 KB | 24.03 MB | 51.73 MB | 252.27 MB | 34.9 KB |

No number:

- basic-toml: rejects the input
- toml-span: rejects the input

**Page faults per parse** (minor faults per parse and read, in a steady state):

| Crate | zed Cargo.lock | zed Cargo.toml | ruff pyproject.toml | Cargo.lock 1 MB | mixed 1 MB | mixed 5 MiB | Cargo.toml 1 KB |
|---|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_toml | 0.140 | 0.002 | 0.001 | 0.473 | 1.82 | 644 | 0.001 |
| toml-spanner | **0.000** | **0.000** | **0.000** | 0.351 | 2.98 | **0.000** | **0.000** |
| toml (DeTable) | 0.044 | 0.001 | 0.002 | 0.194 | 549 | **0.000** | **0.000** |
| toml (Table) | 0.108 | 0.006 | 0.005 | **0.104** | 549 | **0.000** | **0.000** |
| toml_edit | 0.310 | 0.073 | 0.006 | 1.31 | 549 | 5,231 | **0.000** |
| basic-toml | 0.275 | 0.015 | 0.009 | 1.53 | — | — | 0.001 |
| toml-span | 0.083 | 0.022 | 0.003 | 0.211 | — | — | 0.001 |
| boml | **0.000** | 0.008 | **0.000** | 0.167 | **1.07** | **0.000** | **0.000** |
| taplo | 0.111 | 0.071 | 0.020 | 1.40 | 235 | 1,737 | 0.002 |

No number:

- basic-toml: rejects the input
- toml-span: rejects the input

forgo_lib_toml keeps a copy of the text in the document (it is part of its peak and of what it keeps); toml-spanner, toml's `DeTable` and boml borrow the caller's text instead. toml-spanner's arena is counted with its tree.

## Threads: separate documents

Each thread parses and reads its own copy of the input in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores. The last column is the speed-up from one thread to all of them.

**zed Cargo.lock:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads | Speed-up |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_toml | 701 | 1,381 | 2,742 | 5,140 | 5,860 | 8.4× |
| toml-spanner | **857** | **1,694** | **3,370** | **6,039** | **7,328** | 8.6× |
| toml (DeTable) | 181 | 347 | 656 | 1,119 | 1,307 | 7.2× |
| toml (Table) | 127 | 245 | 451 | 771 | 860 | 6.8× |
| toml_edit | 85.3 | 149 | 297 | 496 | 582 | 6.8× |
| basic-toml | 54.7 | 101 | 201 | 368 | 418 | 7.6× |
| toml-span | 75.6 | 137 | 274 | 491 | 555 | 7.3× |
| boml | 276 | 478 | 892 | 1,681 | 1,822 | 6.6× |
| taplo | 18.2 | 29.7 | 38.4 | 29.3 | 24.9 | 1.4× |

**Cargo.toml 1 KB:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads | Speed-up |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_toml | 426 | 748 | 1,544 | 2,775 | 3,038 | 7.1× |
| toml-spanner | **501** | **971** | **1,968** | **3,598** | **4,099** | 8.2× |
| toml (DeTable) | 137 | 215 | 373 | 748 | 955 | 7.0× |
| toml (Table) | 81.3 | 135 | 245 | 415 | 592 | 7.3× |
| toml_edit | 53.9 | 88.3 | 176 | 306 | 369 | 6.8× |
| basic-toml | 39.0 | 71.6 | 134 | 231 | 288 | 7.4× |
| toml-span | 45.7 | 79.5 | 148 | 288 | 328 | 7.2× |
| boml | 139 | 241 | 515 | 833 | 990 | 7.1× |
| taplo | 16.3 | 24.5 | 24.3 | 18.0 | 16.3 | 1.0× |

None of the crates shares anything between parses, so they scale with the cores and with the allocator. Efficiency cores are slower than performance cores, so the last step adds less than the others.

## Threads: one shared document

zed's Cargo.lock is parsed once, then every thread reads every value of that one document in a loop: reads per second summed over the threads, higher is better. A crate whose document isn't `Sync` can't be shared this way.

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_toml | 7,263 | 14,479 | 28,967 | 52,080 | 57,349 |
| toml-spanner | — | — | — | — | — |
| toml (DeTable) | 13,078 | 26,317 | 52,640 | 97,838 | 105,512 |
| toml (Table) | 13,193 | 26,491 | 53,018 | 99,668 | **116,896** |
| toml_edit | 6,553 | 13,222 | 26,449 | 46,912 | 48,380 |
| basic-toml | **13,314** | **26,888** | **53,770** | **99,821** | 108,697 |
| toml-span | — | — | — | — | — |
| boml | — | — | — | — | — |
| taplo | — | — | — | — | — |

No number:

- toml-spanner: not Sync: its document borrows an arena that isn't
- toml-span: no walk: the result isn't read value by value
- boml: no walk: the result isn't read value by value
- taplo: no walk: the result isn't read value by value

## Writing TOML

Turning each crate's own value tree back into TOML text, µs per document, lower is better. The tree is built beforehand; only writing is timed. (`toml_edit` writes its document back as it was parsed, so its time is copying the layout, not choosing one.)

| Crate | zed Cargo.lock | zed Cargo.toml |
|---|--:|--:|
| forgo_lib_toml (Item) | **889** | **89.0** |
| toml (Table) | 1,184 | 115 |
| toml-spanner (Table) | 2,144 | 138 |
| basic-toml (serde) | — | — |
| toml_edit (as parsed) | 1,163 | 143 |

No number:

- basic-toml (serde): values must be emitted before tables

## Editing

Parse, edit, and write the text, keeping everything else as it was. µs per edit, lower is better. Every crate's output is checked against forgo_lib_toml's before it is timed.

- **manifest**: set `package.version`, add `dependencies.anyhow`, in the 1 KB manifest.
- **lock file**: set the version of the 100th package of zed's Cargo.lock.

| Crate | manifest | lock file |
|---|--:|--:|
| forgo_lib_toml | 3.50 | 1,318 |
| forgo_lib_toml (parsed for editing) | **2.43** | **745** |
| toml-spanner | 4.45 | 2,083 |
| toml_edit | 16.5 | 7,071 |

## Build time and binary size

A small program per crate (read a file, parse it, print the length of the result's `Debug` text), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of 5), release with one job (`-j1`, close to the total work), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = "z"`, minus the same program with the standard library only.

| Crate | release | release, `-j1` | check | debug | size | size, `opt-level = "z"` |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_toml | 1.24 s | 2.85 s | 0.342 s | 0.655 s | 99.5 KB | 66.6 KB |
| toml-spanner | 0.904 s | 1.45 s | 0.376 s | 0.620 s | 99.4 KB | 66.5 KB |
| toml | 2.45 s | 5.54 s | 1.64 s | 2.26 s | 182.3 KB | 116.6 KB |
| toml_edit | 1.78 s | 5.23 s | 0.859 s | 1.20 s | 182.3 KB | 116.7 KB |
| basic-toml | 3.03 s | 6.10 s | 1.88 s | 2.64 s | 132.5 KB | 66.8 KB |
| toml-span | 1.18 s | 2.22 s | 0.326 s | 0.589 s | 149.0 KB | 99.7 KB |
| boml | 0.644 s | 0.842 s | 0.198 s | 0.337 s | 82.9 KB | 50.0 KB |
| taplo | 10.7 s | 48.4 s | 6.04 s | 6.63 s | 364.3 KB | 250.0 KB |

## How this is measured

- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one crate on one input. Within an input the crates' order rotates every round; each cell is the median of its samples (7 rounds; 3 for memory, latency and threads; fewer with `--quick`).
- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window.
- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for the thread sections), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`.
- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_toml is also timed against itself: a spread over 3% makes the runs unpublishable.
- **The build.** A pinned toolchain (`rust-toolchain.toml`) and Cargo's release profile written out (`Cargo.toml`); `--profile release-lto` builds everything with fat LTO, to check the ranking doesn't depend on it.

The runs:

| Started (UTC) | Commit | Profile | Seconds | Load at start of each section |
|---|---|---|--:|---|
| 2026-11-29T15:29:30Z | `af46fd6d936d` (uncommitted changes) | release | 1300 | speed 3.8, latency 2.5, memory 2.8, threads 2.7, shared 16.1, write 14.7, edit 12.3, build 5.8, size 5.8 |


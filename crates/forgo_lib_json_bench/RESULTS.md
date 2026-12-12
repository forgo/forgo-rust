# forgo_lib_json: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_json_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `6b31b0881268`.

**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.

## Scoreboard

forgo_lib_json against the best other crate on each measurement: 9 wins, 5 ties, 34 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_json | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Parse and read every value, MB/s | twitter.json | 1,469 | 1,667 (sonic-rs (Value)) | loss | -12% | sonic-rs uses `unsafe` and SIMD to find structure 16 bytes and more at a time, and parses numbers into binary once; forgo_lib_json is safe Rust, scans eight bytes at a time, copies the text into its document, and keeps numbers as text, parsed again whenever they are read (this walk reads every one) |
| Parse and read every value, MB/s | citm_catalog.json | 1,224 | 1,929 (sonic-rs (Value)) | loss | -37% | sonic-rs uses `unsafe` and SIMD to find structure 16 bytes and more at a time, and parses numbers into binary once; forgo_lib_json is safe Rust, scans eight bytes at a time, copies the text into its document, and keeps numbers as text, parsed again whenever they are read (this walk reads every one) |
| Parse and read every value, MB/s | canada.json | 495 | 756 (sonic-rs (Value)) | loss | -34% | sonic-rs uses `unsafe` and SIMD to find structure 16 bytes and more at a time, and parses numbers into binary once; forgo_lib_json is safe Rust, scans eight bytes at a time, copies the text into its document, and keeps numbers as text, parsed again whenever they are read (this walk reads every one) |
| Parse and read every value, MB/s | records 5 MB | 611 | 842 (sonic-rs (Value)) | loss | -27% | sonic-rs uses `unsafe` and SIMD to find structure 16 bytes and more at a time, and parses numbers into binary once; forgo_lib_json is safe Rust, scans eight bytes at a time, copies the text into its document, and keeps numbers as text, parsed again whenever they are read (this walk reads every one) |
| Parse and read every value, MB/s | pretty 2 MB | 725 | 910 (sonic-rs (Value)) | loss | -20% | sonic-rs uses `unsafe` and SIMD to find structure 16 bytes and more at a time, and parses numbers into binary once; forgo_lib_json is safe Rust, scans eight bytes at a time, copies the text into its document, and keeps numbers as text, parsed again whenever they are read (this walk reads every one) |
| Parse and read every value, MB/s | package.json 1 KB | 699 | 1,040 (sonic-rs (Value)) | loss | -33% | sonic-rs uses `unsafe` and SIMD to find structure 16 bytes and more at a time, and parses numbers into binary once; forgo_lib_json is safe Rust, scans eight bytes at a time, copies the text into its document, and keeps numbers as text, parsed again whenever they are read (this walk reads every one) |
| Latency, p99 µs | package.json 1 KB | 1.38 | 0.916 (sonic-rs (Value)) | loss | -33% | a document is a copy of the text and several arrays allocated on their own (14 allocations for this 1 KB file, against sonic-rs's 5), and sonic-rs parses faster (see Speed) |
| Allocations | twitter.json | 53 | 13 (sonic-rs (Value)) | loss | -75% | a document is a copy of the text and separate arrays (values, arrays, items, objects, members, decoded strings) plus the parser's working stacks, each grown by doubling; sonic-rs builds its tree in a few large blocks |
| Allocations | citm_catalog.json | 49 | 15 (sonic-rs (Value)) | loss | -69% | a document is a copy of the text and separate arrays (values, arrays, items, objects, members, decoded strings) plus the parser's working stacks, each grown by doubling; sonic-rs builds its tree in a few large blocks |
| Allocations | canada.json | 40 | 17 (sonic-rs (Value)) | loss | -57% | a document is a copy of the text and separate arrays (values, arrays, items, objects, members, decoded strings) plus the parser's working stacks, each grown by doubling; sonic-rs builds its tree in a few large blocks |
| Allocations | records 5 MB | 72 | 19 (sonic-rs (Value)) | loss | -74% | a document is a copy of the text and separate arrays (values, arrays, items, objects, members, decoded strings) plus the parser's working stacks, each grown by doubling; sonic-rs builds its tree in a few large blocks |
| Allocations | pretty 2 MB | 63 | 17 (sonic-rs (Value)) | loss | -73% | a document is a copy of the text and separate arrays (values, arrays, items, objects, members, decoded strings) plus the parser's working stacks, each grown by doubling; sonic-rs builds its tree in a few large blocks |
| Allocations | package.json 1 KB | 14 | 5 (sonic-rs (Value)) | loss | -64% | a document is a copy of the text and separate arrays (values, arrays, items, objects, members, decoded strings) plus the parser's working stacks, each grown by doubling; sonic-rs builds its tree in a few large blocks |
| Peak heap | twitter.json | 1.55 MB | 890.0 KB (jiter (JsonValue)) | loss | -43% | the document keeps its own copy of the text (for error positions, editing, and strings that borrow from it), which jiter and the `json` crate don't, and its arrays grow by doubling, leaving room unused; on the generated inputs, whose values are many and short, its compact arena wins |
| Peak heap | citm_catalog.json | 4.28 MB | 2.39 MB (jiter (JsonValue)) | loss | -44% | the document keeps its own copy of the text (for error positions, editing, and strings that borrow from it), which jiter and the `json` crate don't, and its arrays grow by doubling, leaving room unused; on the generated inputs, whose values are many and short, its compact arena wins |
| Peak heap | canada.json | 8.45 MB | 6.20 MB (json (JsonValue)) | loss | -27% | the document keeps its own copy of the text (for error positions, editing, and strings that borrow from it), which jiter and the `json` crate don't, and its arrays grow by doubling, leaving room unused; on the generated inputs, whose values are many and short, its compact arena wins |
| Peak heap | records 5 MB | 21.43 MB | 31.86 MB (jiter (JsonValue)) | **win** | +49% |  |
| Peak heap | pretty 2 MB | 6.44 MB | 9.84 MB (jiter (JsonValue)) | **win** | +53% |  |
| Peak heap | package.json 1 KB | 2.7 KB | 4.0 KB (jiter (JsonValue)) | **win** | +48% |  |
| Heap kept by the result | twitter.json | 1.55 MB | 874.1 KB (jiter (JsonValue)) | loss | -44% | the document keeps its own copy of the text beside its arena, and the arena's arrays keep the room they grew into; the trees of the others hold only their values |
| Heap kept by the result | citm_catalog.json | 4.28 MB | 2.35 MB (jiter (JsonValue)) | loss | -45% | the document keeps its own copy of the text beside its arena, and the arena's arrays keep the room they grew into; the trees of the others hold only their values |
| Heap kept by the result | canada.json | 8.38 MB | 5.36 MB (simd-json (OwnedValue)) | loss | -36% | the document keeps its own copy of the text beside its arena, and the arena's arrays keep the room they grew into; the trees of the others hold only their values |
| Heap kept by the result | records 5 MB | 21.30 MB | 20.53 MB (simd-json (OwnedValue)) | loss | -4% | the document keeps its own copy of the text beside its arena, and the arena's arrays keep the room they grew into; the trees of the others hold only their values |
| Heap kept by the result | pretty 2 MB | 6.41 MB | 6.29 MB (sonic-rs (Value)) | tie | -2% | the document keeps its own copy of the text beside its arena, and the arena's arrays keep the room they grew into; the trees of the others hold only their values |
| Heap kept by the result | package.json 1 KB | 2.3 KB | 2.3 KB (jiter (JsonValue)) | tie | -1% | the document keeps its own copy of the text beside its arena, and the arena's arrays keep the room they grew into; the trees of the others hold only their values |
| Threads, separate documents: MB/s in total | twitter.json × 8 | 10,772 | 12,051 (sonic-rs (Value)) | loss | -11% | each thread parses its own document, so the parsing gap to sonic-rs holds thread for thread, and on small documents the document's separate allocations meet in the allocator |
| Threads, separate documents: MB/s in total | twitter.json × 12 | 12,551 | 14,206 (sonic-rs (Value)) | loss | -12% | each thread parses its own document, so the parsing gap to sonic-rs holds thread for thread, and on small documents the document's separate allocations meet in the allocator |
| Threads, separate documents: MB/s in total | package.json 1 KB × 8 | 3,380 | 6,099 (sonic-rs (Value)) | loss | -45% | each thread parses its own document, so the parsing gap to sonic-rs holds thread for thread, and on small documents the document's separate allocations meet in the allocator |
| Threads, separate documents: MB/s in total | package.json 1 KB × 12 | 4,394 | 7,088 (sonic-rs (Value)) | loss | -38% | each thread parses its own document, so the parsing gap to sonic-rs holds thread for thread, and on small documents the document's separate allocations meet in the allocator |
| Threads, one shared document: reads/s | twitter.json × 8 | 70,385 | 109,578 (jiter (JsonValue)) | loss | -36% | a read goes through a view of the arena (a node, then its text range), and every number is parsed from its text on every read; the other crates' trees hold values ready to read, numbers parsed |
| Threads, one shared document: reads/s | twitter.json × 12 | 83,425 | 137,991 (serde_json (Value)) | loss | -40% | a read goes through a view of the arena (a node, then its text range), and every number is parsed from its text on every read; the other crates' trees hold values ready to read, numbers parsed |
| Typed load (serde), MB/s | twitter.json | 1,513 | 1,449 (simd-json) | **win** | +4% |  |
| Typed load (serde), MB/s | citm_catalog.json | 1,349 | 1,863 (simd-json) | loss | -28% | simd-json finds the whole document's structure with SIMD first and parses numbers with its own fast parser; forgo_lib_json parses floats with std's correctly rounded parser (canada.json holds 111,126) and number-keyed maps (citm_catalog.json's) from their text |
| Typed load (serde), MB/s | canada.json | 573 | 931 (simd-json) | loss | -38% | simd-json finds the whole document's structure with SIMD first and parses numbers with its own fast parser; forgo_lib_json parses floats with std's correctly rounded parser (canada.json holds 111,126) and number-keyed maps (citm_catalog.json's) from their text |
| Typed load, peak heap | twitter.json | 340.1 KB | 340.1 KB (serde_json) | tie | +0% | every crate builds the same values, straight from the text: nothing else is held (simd-json and the document path excepted) |
| Typed load, peak heap | citm_catalog.json | 594.8 KB | 594.8 KB (serde_json) | tie | +0% | every crate builds the same values, straight from the text: nothing else is held (simd-json and the document path excepted) |
| Typed load, peak heap | canada.json | 1.32 MB | 1.32 MB (serde_json) | tie | +0% | every crate builds the same values, straight from the text: nothing else is held (simd-json and the document path excepted) |
| Write typed values (serde), MB/s | twitter.json | 1,651 | 2,834 (sonic-rs (serde)) | loss | -42% | floats are written with std's shortest round-trip formatting, 1.6 to 3.7 times slower per float than the Ryu algorithm serde_json and sonic-rs use (canada.json is all floats), and sonic-rs escapes strings with SIMD |
| Write typed values (serde), MB/s | citm_catalog.json | 913 | 1,537 (sonic-rs (serde)) | loss | -41% | floats are written with std's shortest round-trip formatting, 1.6 to 3.7 times slower per float than the Ryu algorithm serde_json and sonic-rs use (canada.json is all floats), and sonic-rs escapes strings with SIMD |
| Write typed values (serde), MB/s | canada.json | 289 | 1,111 (serde_json (serde)) | loss | -74% | floats are written with std's shortest round-trip formatting, 1.6 to 3.7 times slower per float than the Ryu algorithm serde_json and sonic-rs use (canada.json is all floats), and sonic-rs escapes strings with SIMD |
| Write a parsed tree, MB/s | twitter.json | 1,367 | 2,598 (sonic-rs (Value)) | loss | -47% | writing walks the document's arena through views and escapes strings eight bytes at a time; sonic-rs writes its tree with SIMD. On canada.json, forgo_lib_json writes each number as its text, with no formatting |
| Write a parsed tree, MB/s | citm_catalog.json | 773 | 1,348 (sonic-rs (Value)) | loss | -43% | writing walks the document's arena through views and escapes strings eight bytes at a time; sonic-rs writes its tree with SIMD. On canada.json, forgo_lib_json writes each number as its text, with no formatting |
| Write a parsed tree, MB/s | canada.json | 1,440 | 1,528 (json (JsonValue)) | loss | -6% | writing walks the document's arena through views and escapes strings eight bytes at a time; sonic-rs writes its tree with SIMD. On canada.json, forgo_lib_json writes each number as its text, with no formatting |
| Edit keeping the layout, µs | package.json | 7.40 | 25.8 (jsonc-parser (CST)) | **win** | +249% |  |
| Edit keeping the layout, µs | tsconfig.json | 6.06 | 19.1 (jsonc-parser (CST)) | **win** | +215% |  |
| JSONC: parse and read every value, MB/s | tsconfig.json | 1,006 | 378 (jsonc-parser) | **win** | +166% |  |
| JSONC: parse and read every value, MB/s | settings 100 KB (JSONC) | 965 | 222 (jsonc-parser) | **win** | +334% |  |
| JSON Lines on one thread, MB/s | log 20 MB (JSONL) | 720 | 695 (sonic-rs (per line)) | **win** | +4% |  |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-12-12T19:34:47Z: a quick run
- 2026-12-12T19:34:47Z: measured with uncommitted changes
- 2026-12-12T19:34:47Z: speed started at load 4.1 (over 2)
- 2026-12-12T19:34:47Z: latency started at load 3.8 (over 2)
- 2026-12-12T19:34:47Z: memory started at load 3.8 (over 2)
- 2026-12-12T19:34:47Z: threads started at load 3.7 (over 1)
- 2026-12-12T19:34:47Z: shared started at load 5.9 (over 1)
- 2026-12-12T19:34:47Z: typed started at load 5.7 (over 2)
- 2026-12-12T19:34:47Z: typed-memory started at load 5.1 (over 2)
- 2026-12-12T19:34:47Z: write started at load 5.1 (over 2)
- 2026-12-12T19:34:47Z: write-tree started at load 4.9 (over 2)
- 2026-12-12T19:34:47Z: edit started at load 4.7 (over 2)
- 2026-12-12T19:34:47Z: jsonc started at load 4.5 (over 2)
- 2026-12-12T19:34:47Z: lines started at load 4.5 (over 2)

## Compliance (JSONTestSuite)

Every case of [JSONTestSuite](https://github.com/nst/JSONTestSuite)'s `test_parsing`, fetched by `crates/forgo_lib_json/scripts/fetch-json-test-suite.sh`: `y_` documents must be accepted, `n_` documents rejected; `i_` documents may be either. A crate that takes text (`&str`) can't be given bytes that aren't UTF-8: those count as rejected.

| Crate | `y_` accepted | `n_` rejected | `i_` accepted |
|---|--:|--:|--:|
| forgo_lib_json | 95 / 95 | 188 / 188 | 12 / 35 |
| serde_json (Value) | 95 / 95 | 188 / 188 | 5 / 35 |
| simd-json (OwnedValue) | 95 / 95 | 188 / 188 | 3 / 35 |
| simd-json (BorrowedValue) | 95 / 95 | 188 / 188 | 3 / 35 |
| sonic-rs (Value) | 95 / 95 | 188 / 188 | 5 / 35 |
| jiter (JsonValue) | 95 / 95 | 188 / 188 | 10 / 35 |
| json (JsonValue) | 95 / 95 | 187 / 188 | 11 / 35 |

## Agreement

Each crate's values compared with forgo_lib_json's, as values (numbers by value, objects in any order), on every `y_` case of JSONTestSuite and every benchmark input (`tests/differential.rs` checks the same in CI):

| Crate | Same values | Differs on |
|---|--:|---|
| serde_json (Value) | 100 / 101 | canada.json |
| simd-json (OwnedValue) | 101 / 101 | — |
| simd-json (BorrowedValue) | 101 / 101 | — |
| sonic-rs (Value) | 101 / 101 | — |
| jiter (JsonValue) | 101 / 101 | — |
| json (JsonValue) | 100 / 101 | canada.json |

Where a crate differs, it is in floats: serde_json's default parse and the `json` crate's conversion are fast but not correctly rounded (serde_json's `float_roundtrip` feature reads them exactly). forgo_lib_json, simd-json, sonic-rs and jiter read every float as the nearest `f64`.

## Speed: parse and read every value

MB/s, higher is better: parse the text, then read every key and value the crate produced (numbers as an `i64`, or an `f64`), so no crate can defer work until values are read. forgo_lib_json is timed twice ("again"), as a check on the measurement.

| Crate | twitter.json | citm_catalog.json | canada.json | records 5 MB | pretty 2 MB | package.json 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_json | 1,469 | 1,224 | 495 | 611 | 725 | 699 |
| forgo_lib_json (again) | 1,459 | 1,219 | 506 | 606 | 725 | 694 |
| serde_json (Value) | 470 | 642 | 442 | 226 | 283 | 305 |
| simd-json (OwnedValue) | 630 | 841 | 464 | 299 | 374 | 374 |
| simd-json (BorrowedValue) | 999 | 1,092 | 458 | 481 | 601 | 592 |
| sonic-rs (Value) | **1,667** | **1,929** | **756** | **842** | **910** | **1,040** |
| jiter (JsonValue) | 1,078 | 990 | 297 | 351 | 428 | 616 |
| json (JsonValue) | 689 | 841 | 608 | 341 | 420 | 495 |

The inputs:

- **twitter.json** (631.5 KB): tweets: objects, many strings, much non-ASCII (real)
- **citm_catalog.json** (1.73 MB): an event catalog: objects and integers, much indentation (real)
- **canada.json** (2.25 MB): a country's border: floats (real)
- **records 5 MB** (5.24 MB): an array of small records (generated)
- **pretty 2 MB** (2.10 MB): the same, indented (generated)
- **package.json 1 KB** (804 B): a small package manifest

The real files are the standard ones from nativejson-benchmark, fetched from serde-rs/json-benchmark at commit `17b13dd` by `scripts/fetch-inputs.sh` and checked by SHA-256. simd-json parses a mutable copy of the text (the copy is part of its time), as it must.

## Latency

Single parses of the 1 KB package.json (parse and read every value), each timed on its own: µs at each percentile of 20,000 calls, and the first call in a fresh process (cold). Lower is better.

| Crate | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_json | 4.58 | 1.21 | 1.25 | 1.38 | 7.96 |
| serde_json (Value) | 7.33 | 2.67 | 2.75 | 6.42 | 11.6 |
| simd-json (OwnedValue) | 7.08 | 2.25 | 2.33 | 2.88 | 9.79 |
| simd-json (BorrowedValue) | 5.67 | 1.46 | 1.54 | 1.71 | 8.50 |
| sonic-rs (Value) | 3.25 | 0.792 | 0.792 | 0.916 | 1.04 |
| jiter (JsonValue) | 3.83 | 1.38 | 1.46 | 1.54 | 8.63 |
| json (JsonValue) | 5.54 | 1.67 | 1.71 | 1.83 | 7.04 |

## Memory

Parsing each input once and holding the result, counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is). Lower is better.

**Allocations** (including reallocations):

| Crate | twitter.json | citm_catalog.json | canada.json | records 5 MB | pretty 2 MB | package.json 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_json | 53 | 49 | 40 | 72 | 63 | 14 |
| serde_json (Value) | 20,845 | 41,010 | 57,683 | 482,078 | 149,956 | 67 |
| simd-json (OwnedValue) | 21,845 | 60,690 | 112,118 | 554,379 | 172,441 | 82 |
| simd-json (BorrowedValue) | 3,889 | 34,086 | 112,106 | 144,628 | 44,992 | 25 |
| sonic-rs (Value) | **13** | **15** | **17** | **19** | **17** | **5** |
| jiter (JsonValue) | 3,461 | 25,421 | 112,114 | 241,045 | 74,983 | 19 |
| json (JsonValue) | 4,792 | 17,113 | 58,156 | 168,754 | 52,508 | 18 |

**Peak heap** (the most held at once, in bytes requested):

| Crate | twitter.json | citm_catalog.json | canada.json | records 5 MB | pretty 2 MB | package.json 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_json | 1.55 MB | 4.28 MB | 8.45 MB | **21.43 MB** | **6.44 MB** | **2.7 KB** |
| serde_json (Value) | 2.07 MB | 7.68 MB | 9.75 MB | 37.58 MB | 11.61 MB | 5.9 KB |
| simd-json (OwnedValue) | 3.66 MB | 9.63 MB | 17.45 MB | 55.85 MB | 18.14 MB | 9.6 KB |
| simd-json (BorrowedValue) | 3.66 MB | 9.63 MB | 17.45 MB | 52.87 MB | 18.14 MB | 9.6 KB |
| sonic-rs (Value) | 6.21 MB | 17.64 MB | 24.45 MB | 63.96 MB | 23.07 MB | 8.9 KB |
| jiter (JsonValue) | **890.0 KB** | **2.39 MB** | 8.12 MB | 31.86 MB | 9.84 MB | 4.0 KB |
| json (JsonValue) | 1.97 MB | 4.37 MB | **6.20 MB** | 44.70 MB | 13.71 MB | 5.1 KB |

**Peak heap, as reserved** (the same in the system allocator's size classes):

| Crate | twitter.json | citm_catalog.json | canada.json | records 5 MB | pretty 2 MB | package.json 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_json | 1.58 MB | 4.33 MB | 8.49 MB | **21.50 MB** | **6.50 MB** | **2.9 KB** |
| serde_json (Value) | 2.26 MB | 8.00 MB | 9.75 MB | 42.70 MB | 13.22 MB | 6.5 KB |
| simd-json (OwnedValue) | 3.70 MB | 9.68 MB | 17.50 MB | 61.77 MB | 19.70 MB | 10.8 KB |
| simd-json (BorrowedValue) | 3.70 MB | 9.68 MB | 17.50 MB | 54.06 MB | 18.24 MB | 10.8 KB |
| sonic-rs (Value) | 6.22 MB | 17.66 MB | 24.48 MB | 64.00 MB | 23.10 MB | 9.7 KB |
| jiter (JsonValue) | **1.01 MB** | **2.53 MB** | 8.69 MB | 32.68 MB | 10.11 MB | 4.2 KB |
| json (JsonValue) | 2.03 MB | 4.47 MB | **6.20 MB** | 45.82 MB | 14.07 MB | 5.2 KB |

**Heap kept by the result** (what the parsed result holds):

| Crate | twitter.json | citm_catalog.json | canada.json | records 5 MB | pretty 2 MB | package.json 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_json | 1.55 MB | 4.28 MB | 8.38 MB | 21.30 MB | 6.41 MB | **2.3 KB** |
| serde_json (Value) | 2.07 MB | 7.68 MB | 9.75 MB | 37.58 MB | 11.61 MB | 5.9 KB |
| simd-json (OwnedValue) | 1.31 MB | 2.44 MB | **5.36 MB** | **20.53 MB** | 6.37 MB | **2.3 KB** |
| simd-json (BorrowedValue) | 1.57 MB | 3.95 MB | 7.61 MB | 22.79 MB | 7.56 MB | 2.7 KB |
| sonic-rs (Value) | 1.15 MB | 3.82 MB | 6.44 MB | 22.02 MB | **6.29 MB** | 8.9 KB |
| jiter (JsonValue) | **874.1 KB** | **2.35 MB** | 7.59 MB | 31.85 MB | 9.83 MB | **2.3 KB** |
| json (JsonValue) | 1.91 MB | 4.37 MB | 6.20 MB | 42.74 MB | 13.22 MB | 4.9 KB |

**Page faults per parse** (minor faults per parse and read, in a steady state):

| Crate | twitter.json | citm_catalog.json | canada.json | records 5 MB | pretty 2 MB | package.json 1 KB |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_json | 0.123 | 0.028 | 2.14 | 6.42 | 2.38 | 0.001 |
| serde_json (Value) | 0.034 | 0.028 | 0.926 | 0.222 | 0.092 | **0.000** |
| simd-json (OwnedValue) | **0.007** | **0.023** | 1.09 | **0.000** | **0.000** | 0.001 |
| simd-json (BorrowedValue) | 0.189 | 0.912 | **0.022** | **0.000** | **0.000** | 0.001 |
| sonic-rs (Value) | 0.053 | 0.336 | 1.58 | 0.051 | 1.18 | **0.000** |
| jiter (JsonValue) | 0.010 | 0.037 | 0.438 | 0.154 | 0.047 | 0.001 |
| json (JsonValue) | 0.020 | 0.026 | 0.611 | 10.7 | 0.034 | 0.001 |

forgo_lib_json keeps a copy of the text in the document (part of its peak and of what it keeps); its strings and numbers are ranges of it. simd-json's borrowed tree is counted with the copy of the text it parses.

## Threads: separate documents

Each thread parses and reads its own copy of the input in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores.

**twitter.json:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_json | 1,478 | **2,852** | 3,632 | 10,772 | 12,551 |
| serde_json (Value) | 480 | 723 | 957 | 2,558 | 2,696 |
| simd-json (OwnedValue) | 598 | 683 | 2,001 | 3,532 | 4,124 |
| simd-json (BorrowedValue) | 967 | 1,110 | 3,181 | 5,824 | 6,843 |
| sonic-rs (Value) | **1,672** | 2,136 | **6,543** | **12,051** | **14,206** |
| jiter (JsonValue) | 1,060 | 1,093 | 3,667 | 5,490 | 6,079 |
| json (JsonValue) | 681 | 626 | 2,061 | 3,625 | 4,375 |

**package.json 1 KB:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_json | 709 | 1,134 | 2,110 | 3,380 | 4,394 |
| serde_json (Value) | 306 | 501 | 1,133 | 1,948 | 2,337 |
| simd-json (OwnedValue) | 374 | 650 | 1,066 | 1,742 | 1,978 |
| simd-json (BorrowedValue) | 590 | 915 | 2,025 | 2,310 | 2,537 |
| sonic-rs (Value) | **1,039** | **1,712** | **3,725** | **6,099** | **7,088** |
| jiter (JsonValue) | 611 | 1,011 | 1,941 | 3,346 | 3,788 |
| json (JsonValue) | 498 | 667 | 1,671 | 2,399 | 2,843 |

## Threads: one shared document

twitter.json is parsed once, then every thread reads every value of that one document in a loop: reads per second summed over the threads, higher is better.

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_json | 9,583 | 18,445 | 37,488 | 70,385 | 83,425 |
| serde_json (Value) | 14,496 | **28,310** | 57,082 | 106,696 | **137,991** |
| simd-json (OwnedValue) | 13,592 | 26,359 | 54,739 | 100,862 | 123,692 |
| simd-json (BorrowedValue) | 12,811 | 25,277 | 53,822 | 100,195 | 126,833 |
| sonic-rs (Value) | 12,290 | 23,969 | 48,699 | 90,319 | 110,067 |
| jiter (JsonValue) | **14,858** | 28,041 | **58,388** | **109,578** | 133,498 |
| json (JsonValue) | 14,621 | 26,400 | 57,430 | 108,625 | 135,264 |

## Typed loads

Reading the standard files into Rust types through serde (`src/typed.rs`: every field of canada.json, most of citm_catalog.json's and twitter.json's; the rest are skipped). Every crate's values are checked against the correctly rounded ones before it is timed. MB/s, higher is better. "from a document" parses a `Document` first and deserializes from it.

| Crate | twitter.json | citm_catalog.json | canada.json |
|---|--:|--:|--:|
| forgo_lib_json | **1,513** | 1,349 | 573 |
| forgo_lib_json (from a document) | 1,184 | 1,117 | 474 |
| serde_json | 1,256 | 1,299 | — |
| simd-json | 1,449 | **1,863** | **931** |
| sonic-rs | 1,254 | 1,732 | 743 |

No number:

- serde_json: wrong: reads different values (floats not correctly rounded)

**Allocations** for one typed load:

| Crate | twitter.json | citm_catalog.json | canada.json |
|---|--:|--:|--:|
| forgo_lib_json | 3,588 | 4,215 | 2,110 |
| forgo_lib_json (from a document) | 3,446 | 2,592 | 528 |
| serde_json | 3,405 | 4,215 | 2,110 |
| simd-json | **3,400** | **2,550** | **496** |
| sonic-rs | 3,588 | 4,216 | 2,110 |

**Peak heap** for one typed load:

| Crate | twitter.json | citm_catalog.json | canada.json |
|---|--:|--:|--:|
| forgo_lib_json | **340.1 KB** | **594.8 KB** | **1.32 MB** |
| forgo_lib_json (from a document) | 1.84 MB | 4.74 MB | 9.29 MB |
| serde_json | **340.1 KB** | **594.8 KB** | **1.32 MB** |
| simd-json | 3.66 MB | 9.63 MB | 17.45 MB |
| sonic-rs | **340.1 KB** | 594.9 KB | **1.32 MB** |

serde_json's default float parse isn't correctly rounded (see [Agreement](#agreement)), so its canada.json load is marked wrong.

## Writing JSON

MB/s of compact JSON written, higher is better; the value is built beforehand, and every output is checked to read back as the same values.

**Typed values, through serde:**

| Crate | twitter.json | citm_catalog.json | canada.json |
|---|--:|--:|--:|
| forgo_lib_json (serde) | 1,651 | 913 | 289 |
| serde_json (serde) | 1,653 | 1,362 | **1,111** |
| simd-json (serde) | 1,899 | 1,317 | 910 |
| sonic-rs (serde) | **2,834** | **1,537** | 1,092 |

**Each crate's own parsed tree:**

| Crate | twitter.json | citm_catalog.json | canada.json |
|---|--:|--:|--:|
| forgo_lib_json (Document) | 1,367 | 773 | 1,440 |
| serde_json (Value) | 1,259 | 934 | — |
| simd-json (OwnedValue) | 1,371 | 1,174 | 823 |
| sonic-rs (Value) | **2,598** | **1,348** | 855 |
| json (JsonValue) | 1,630 | 1,257 | **1,528** |

No number:

- serde_json (Value): wrong: writes different values

## Editing

Parse, edit, and write the text, keeping everything else as it was. µs per edit, lower is better. Every crate's output is checked: the same values as forgo_lib_json's, and every comment of the input.

- **package.json**: set `version`, add `dependencies.anyhow`.
- **tsconfig.json** (JSONC): set `compilerOptions.strict`, add `compilerOptions.noEmit`.

| Crate | package.json | tsconfig.json |
|---|--:|--:|
| forgo_lib_json | **7.40** | **6.06** |
| jsonc-parser (CST) | 25.8 | 19.1 |

## JSONC

Parse JSON with comments and trailing commas, and read every value. MB/s, higher is better.

| Crate | tsconfig.json | settings 100 KB (JSONC) |
|---|--:|--:|
| forgo_lib_json | **1,006** | **965** |
| jsonc-parser | 378 | 222 |

## JSON Lines

A 20 MB log of one JSON object per line: parse every line and read every value. MB/s, higher is better. "every core" parses on every core (reading stays on one); the other crates parse one line at a time on one thread.

| Crate | log 20 MB (JSONL) |
|---|--:|
| forgo_lib_json (Lines) | 720 |
| forgo_lib_json (Lines, every core) | **1,580** |
| forgo_lib_json (reader) | 351 |
| serde_json (StreamDeserializer) | 253 |
| simd-json (per line) | 278 |
| sonic-rs (per line) | 695 |

## Build time and binary size

Not measured in these runs.

## How this is measured

- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one crate on one input. Within an input the crates' order rotates every round; each cell is the median of its samples (7 rounds; 3 for memory, latency, threads and JSON Lines; fewer with `--quick`).
- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window.
- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for the thread sections), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`.
- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_json is also timed against itself: a spread over 3% makes the runs unpublishable.
- **The build.** A pinned toolchain (`rust-toolchain.toml`) and Cargo's release profile written out (`Cargo.toml`); `--profile release-lto` builds everything with fat LTO, to check the ranking doesn't depend on it.

The runs:

| Started (UTC) | Commit | Profile | Seconds | Load at start of each section |
|---|---|---|--:|---|
| 2026-12-12T19:34:47Z | `6b31b0881268` (uncommitted changes) | release, quick | 112 | speed 4.1, latency 3.8, memory 3.8, threads 3.7, shared 5.9, typed 5.7, typed-memory 5.1, write 5.1, write-tree 4.9, edit 4.7, jsonc 4.5, lines 4.5 |


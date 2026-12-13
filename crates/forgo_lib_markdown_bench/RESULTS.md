# forgo_lib_markdown: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_markdown_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `ad01ac11f2bd`.

**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.

## Scoreboard

forgo_lib_markdown against the best other crate on each measurement: 5 wins, 0 ties, 28 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_markdown | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Markdown to HTML, MB/s | spec.txt | 204 | 315 (pulldown-cmark) | loss | -35% | pulldown-cmark writes HTML straight from its event stream and never builds a tree; forgo_lib_markdown builds a document (an arena of every block and inline, with where each is written) and then walks it to write HTML, so it does the work a reader of the tree needs as well |
| Markdown to HTML, MB/s | RELEASES.md | 140 | 174 (pulldown-cmark) | loss | -19% | pulldown-cmark writes HTML straight from its event stream and never builds a tree; forgo_lib_markdown builds a document (an arena of every block and inline, with where each is written) and then walks it to write HTML, so it does the work a reader of the tree needs as well |
| Markdown to HTML, MB/s | awesome-rust | 179 | 270 (pulldown-cmark) | loss | -33% | pulldown-cmark writes HTML straight from its event stream and never builds a tree; forgo_lib_markdown builds a document (an arena of every block and inline, with where each is written) and then walks it to write HTML, so it does the work a reader of the tree needs as well |
| Markdown to HTML, MB/s | mixed 2 MB | 140 | 176 (pulldown-cmark) | loss | -20% | pulldown-cmark writes HTML straight from its event stream and never builds a tree; forgo_lib_markdown builds a document (an arena of every block and inline, with where each is written) and then walks it to write HTML, so it does the work a reader of the tree needs as well |
| Markdown to HTML, MB/s | README 1 KB | 142 | 195 (pulldown-cmark) | loss | -27% | pulldown-cmark writes HTML straight from its event stream and never builds a tree; forgo_lib_markdown builds a document (an arena of every block and inline, with where each is written) and then walks it to write HTML, so it does the work a reader of the tree needs as well |
| GFM to HTML, MB/s | awesome-rust | 158 | 268 (pulldown-cmark) | loss | -41% | as for CommonMark (pulldown-cmark writes from events, with no tree), and pulldown-cmark has no autolinks without `<>`, so on these inputs it skips the scan for `www.`, `http` and email addresses that GFM asks for |
| GFM to HTML, MB/s | mixed 2 MB | 93.7 | 158 (pulldown-cmark) | loss | -41% | as for CommonMark (pulldown-cmark writes from events, with no tree), and pulldown-cmark has no autolinks without `<>`, so on these inputs it skips the scan for `www.`, `http` and email addresses that GFM asks for |
| GFM to HTML, MB/s | README 1 KB | 104 | 183 (pulldown-cmark) | loss | -43% | as for CommonMark (pulldown-cmark writes from events, with no tree), and pulldown-cmark has no autolinks without `<>`, so on these inputs it skips the scan for `www.`, `http` and email addresses that GFM asks for |
| Parse and visit every node, MB/s | spec.txt | 307 | 455 (pulldown-cmark) | loss | -33% | pulldown-cmark's events are made as they are read and dropped; the document is built whole (every block and inline in an arena) before it is visited |
| Parse and visit every node, MB/s | RELEASES.md | 180 | 200 (pulldown-cmark) | loss | -10% | pulldown-cmark's events are made as they are read and dropped; the document is built whole (every block and inline in an arena) before it is visited |
| Parse and visit every node, MB/s | awesome-rust | 262 | 338 (pulldown-cmark) | loss | -23% | pulldown-cmark's events are made as they are read and dropped; the document is built whole (every block and inline in an arena) before it is visited |
| Parse and visit every node, MB/s | mixed 2 MB | 153 | 195 (pulldown-cmark) | loss | -22% | pulldown-cmark's events are made as they are read and dropped; the document is built whole (every block and inline in an arena) before it is visited |
| Parse and visit every node, MB/s | README 1 KB | 154 | 228 (pulldown-cmark) | loss | -32% | pulldown-cmark's events are made as they are read and dropped; the document is built whole (every block and inline in an arena) before it is visited |
| Latency, p99 µs | README 1 KB | 9.50 | 6.71 (pulldown-cmark) | loss | -29% | a document is several arrays allocated on their own (blocks, lines, inlines, links, side text), against pulldown-cmark's event stream (see Speed) |
| Allocations, to HTML | spec.txt | 2,670 | 76 (pulldown-cmark) | loss | -97% | a document is a copy of the text and separate arrays (blocks, lines, inlines, links, decoded text) each grown as parsing goes; pulldown-cmark keeps one tree of blocks and writes inlines as it goes |
| Allocations, to HTML | RELEASES.md | 57,572 | 1,462 (pulldown-cmark) | loss | -97% | a document is a copy of the text and separate arrays (blocks, lines, inlines, links, decoded text) each grown as parsing goes; pulldown-cmark keeps one tree of blocks and writes inlines as it goes |
| Allocations, to HTML | awesome-rust | 15,222 | 21 (pulldown-cmark) | loss | -100% | a document is a copy of the text and separate arrays (blocks, lines, inlines, links, decoded text) each grown as parsing goes; pulldown-cmark keeps one tree of blocks and writes inlines as it goes |
| Allocations, to HTML | mixed 2 MB | 153,291 | 5,153 (pulldown-cmark) | loss | -97% | a document is a copy of the text and separate arrays (blocks, lines, inlines, links, decoded text) each grown as parsing goes; pulldown-cmark keeps one tree of blocks and writes inlines as it goes |
| Allocations, to HTML | README 1 KB | 90 | 11 (pulldown-cmark) | loss | -88% | a document is a copy of the text and separate arrays (blocks, lines, inlines, links, decoded text) each grown as parsing goes; pulldown-cmark keeps one tree of blocks and writes inlines as it goes |
| Peak heap, to HTML | spec.txt | 1.05 MB | 931.2 KB (pulldown-cmark) | loss | -11% | the document keeps a copy of the text and a record for every block and inline (with its span) until the HTML is written; pulldown-cmark holds only its block tree and the HTML |
| Peak heap, to HTML | RELEASES.md | 7.11 MB | 8.11 MB (pulldown-cmark) | **win** | +14% |  |
| Peak heap, to HTML | awesome-rust | 3.48 MB | 2.65 MB (pulldown-cmark) | loss | -24% | the document keeps a copy of the text and a record for every block and inline (with its span) until the HTML is written; pulldown-cmark holds only its block tree and the HTML |
| Peak heap, to HTML | mixed 2 MB | 39.54 MB | 32.52 MB (pulldown-cmark) | loss | -18% | the document keeps a copy of the text and a record for every block and inline (with its span) until the HTML is written; pulldown-cmark holds only its block tree and the HTML |
| Peak heap, to HTML | README 1 KB | 13.0 KB | 18.7 KB (comrak) | **win** | +44% |  |
| Heap kept by the parsed result | spec.txt | 789.2 KB | 1.31 MB (pulldown-cmark) | **win** | +66% |  |
| Heap kept by the parsed result | RELEASES.md | 5.92 MB | 5.24 MB (pulldown-cmark) | loss | -11% | pulldown-cmark's events borrow the text and carry no positions; the document owns a copy of the text and records where every block and inline is written |
| Heap kept by the parsed result | awesome-rust | 2.89 MB | 2.62 MB (pulldown-cmark) | loss | -9% | pulldown-cmark's events borrow the text and carry no positions; the document owns a copy of the text and records where every block and inline is written |
| Heap kept by the parsed result | mixed 2 MB | 34.29 MB | 41.97 MB (pulldown-cmark) | **win** | +22% |  |
| Heap kept by the parsed result | README 1 KB | 9.4 KB | 10.2 KB (pulldown-cmark) | **win** | +8% |  |
| Threads, separate documents: MB/s in total | spec.txt × 8 | 1,431 | 2,109 (pulldown-cmark) | loss | -32% | each thread converts its own document, so the single-thread gap to pulldown-cmark holds thread for thread |
| Threads, separate documents: MB/s in total | spec.txt × 12 | 1,779 | 2,525 (pulldown-cmark) | loss | -30% | each thread converts its own document, so the single-thread gap to pulldown-cmark holds thread for thread |
| Threads, separate documents: MB/s in total | README 1 KB × 8 | 730 | 1,314 (pulldown-cmark) | loss | -44% | each thread converts its own document, so the single-thread gap to pulldown-cmark holds thread for thread |
| Threads, separate documents: MB/s in total | README 1 KB × 12 | 881 | 1,556 (pulldown-cmark) | loss | -43% | each thread converts its own document, so the single-thread gap to pulldown-cmark holds thread for thread |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-12-13T17:42:55Z: a quick run
- 2026-12-13T17:42:55Z: measured with uncommitted changes
- 2026-12-13T17:42:55Z: html started at load 2.7 (over 2)
- 2026-12-13T17:42:55Z: gfm started at load 2.3 (over 2)
- 2026-12-13T17:42:55Z: walk started at load 2.2 (over 2)
- 2026-12-13T17:42:55Z: latency started at load 2.4 (over 2)
- 2026-12-13T17:42:55Z: memory started at load 2.4 (over 2)
- 2026-12-13T17:42:55Z: threads started at load 2.3 (over 1)

## The crates

| Crate | Version | What it parses into |
|---|---|---|
| forgo_lib_markdown | this repository | a tree of blocks and inlines (an arena) that knows where each is written |
| pulldown-cmark | 0.13.6 | a stream of events (a pull parser); no tree |
| comrak | 1.4.0 | a tree of nodes in an arena (a port of cmark-gfm) |
| markdown | 1.0.0 | events, then HTML or a syntax tree (mdast); a port of micromark |

Each is set to write HTML as CommonMark has it: raw HTML kept and no link left out (comrak's `render.unsafe`, markdown's `allow_dangerous_html` and `allow_dangerous_protocol`).

## Compliance

The CommonMark spec's 652 examples (0.31.2), and GFM's 52 extension examples (the GFM spec's, and cmark-gfm's `extensions.txt`), through each crate's HTML: written exactly as the spec writes them, and the same but for line breaks between tags. The specs are fetched by forgo_lib_markdown's `scripts/fetch-commonmark-spec.sh` and `fetch-gfm-spec.sh`.

| Crate | CommonMark, exact | CommonMark, but for line breaks | GFM, exact | GFM, but for line breaks |
|---|--:|--:|--:|--:|
| forgo_lib_markdown | 652 / 652 | 652 / 652 | 52 / 52 | 52 / 52 |
| pulldown-cmark | 630 / 652 | 631 / 652 | 8 / 52 | 25 / 52 |
| comrak | 652 / 652 | 652 / 652 | 49 / 52 | 49 / 52 |
| markdown | 652 / 652 | 652 / 652 | 44 / 52 | 44 / 52 |

The spec's examples change between versions: pulldown-cmark, comrak and markdown may follow an earlier CommonMark (0.30, or 0.29 under GFM) where 0.31.2 differs, as in what counts as punctuation, an HTML comment or a block-level tag. pulldown-cmark has no autolinks without `<>` or tag filter, and comrak no tag filter.

## Speed: Markdown to HTML

MB/s of Markdown written as HTML (CommonMark, no extensions), higher is better. forgo_lib_markdown is timed twice ("again"), as a check on the measurement.

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 204 | 140 | 179 | 140 | 142 |
| forgo_lib_markdown (again) | 200 | 141 | 176 | 141 | 142 |
| pulldown-cmark | **315** | **174** | **270** | **176** | **195** |
| comrak | 135 | 107 | 164 | 80.4 | 86.3 |
| markdown | 6.46 | 3.69 | 10.9 | 0.698 | 9.80 |

The inputs:

- **spec.txt** (205.0 KB): the CommonMark spec 0.31.2: prose, and 652 examples in fenced code blocks (real)
- **RELEASES.md** (945.9 KB): Rust's release notes: lists, inline code, thousands of reference links (real)
- **awesome-rust** (469.6 KB): the awesome-rust README: nested lists of links and badges (real)
- **mixed 2 MB** (2.10 MB): headings, paragraphs with emphasis, links and code, lists, quotes, code blocks, tables (generated)
- **README 1 KB** (965 B): a small project README

spec.txt is fetched by forgo_lib_markdown's `scripts/fetch-commonmark-spec.sh` (tag 0.31.2); RELEASES.md (rust-lang/rust at `d30ea07`) and the awesome-rust README (at `962b157`) by `scripts/fetch-inputs.sh`, checked by SHA-256.

## Speed: GitHub Flavored Markdown to HTML

The same with GFM's extensions on, as each crate has them: tables, strikethrough, task lists and footnotes in all four; autolinks without `<>` in all but pulldown-cmark; the tag filter in forgo_lib_markdown and markdown. MB/s, higher is better.

| Crate | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|
| forgo_lib_markdown | 158 | 93.7 | 104 |
| pulldown-cmark | **268** | **158** | **183** |
| comrak | 147 | 56.4 | 64.8 |
| markdown | 9.31 | 0.366 | 7.88 |

## Speed: parse and visit every node

Parse, then visit every node of what the parser made (blocks, inlines, text) and read its text: forgo_lib_markdown's document, pulldown-cmark's events, comrak's arena, markdown's mdast. MB/s, higher is better.

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 307 | 180 | 262 | 153 | 154 |
| pulldown-cmark | **455** | **200** | **338** | **195** | **228** |
| comrak | 183 | 127 | 203 | 98.1 | 112 |
| markdown | 6.39 | 3.68 | 10.4 | 0.687 | 9.55 |

## Latency

Single conversions of the 1 KB README to HTML, each timed on its own: µs at each percentile of 20,000 calls, and the first call in a fresh process (cold). Lower is better.

| Crate | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 54.5 | 7.38 | 7.75 | 9.50 | 11.9 |
| pulldown-cmark | 46.0 | 5.33 | 5.46 | 6.71 | 10.1 |
| comrak | 80.9 | 12.0 | 12.4 | 15.6 | 19.0 |
| markdown | 242 | 101 | 104 | 113 | 131 |

## Memory

Counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is). Lower is better.

**Allocations, to HTML** (one conversion, including reallocations):

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 2,670 | 57,572 | 15,222 | 153,291 | 90 |
| pulldown-cmark | **76** | **1,462** | **21** | **5,153** | **11** |
| comrak | 12,385 | 81,667 | 25,076 | 306,465 | 148 |
| markdown | 87,219 | 691,810 | 297,348 | 2,167,902 | 1,031 |

**Peak heap, to HTML** (the most held at once, in bytes requested, the HTML included):

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 1.05 MB | **7.11 MB** | 3.48 MB | 39.54 MB | **13.0 KB** |
| pulldown-cmark | **931.2 KB** | 8.11 MB | **2.65 MB** | **32.52 MB** | 19.8 KB |
| comrak | 2.52 MB | 11.39 MB | 5.57 MB | 73.10 MB | 18.7 KB |
| markdown | 19.84 MB | 111.95 MB | 43.30 MB | 405.43 MB | 184.9 KB |

**Peak heap, to HTML, as reserved** (the same in the system allocator's size classes):

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 1.07 MB | **7.17 MB** | 3.49 MB | 39.57 MB | **13.5 KB** |
| pulldown-cmark | **944.6 KB** | 8.14 MB | **2.66 MB** | **32.55 MB** | 20.0 KB |
| comrak | 2.61 MB | 11.70 MB | 5.74 MB | 75.00 MB | 20.9 KB |
| markdown | 20.03 MB | 115.41 MB | 44.85 MB | 420.12 MB | 191.8 KB |

**Heap kept by the parsed result** (what the parsed document holds; pulldown-cmark's events collected in a `Vec`):

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | **789.2 KB** | 5.92 MB | 2.89 MB | **34.29 MB** | **9.4 KB** |
| pulldown-cmark | 1.31 MB | **5.24 MB** | **2.62 MB** | 41.97 MB | 10.2 KB |
| comrak | 2.23 MB | 9.23 MB | 4.74 MB | 66.81 MB | 16.0 KB |
| markdown | 1.40 MB | 14.71 MB | 4.98 MB | 62.88 MB | 22.3 KB |

## Threads: separate documents

Each thread converts its own copy of the input to HTML in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores.

**spec.txt:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 203 | 388 | 730 | 1,431 | 1,779 |
| pulldown-cmark | **308** | **591** | **1,113** | **2,109** | **2,525** |
| comrak | 133 | 253 | 485 | 905 | 1,064 |
| markdown | 6.36 | 11.3 | 22.4 | 36.4 | 44.0 |

**README 1 KB:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 131 | 243 | 435 | 730 | 881 |
| pulldown-cmark | **187** | **345** | **668** | **1,314** | **1,556** |
| comrak | 82.4 | 157 | 292 | 515 | 644 |
| markdown | 9.36 | 17.2 | 31.5 | 54.2 | 64.8 |

## Build time and binary size

Not measured in these runs.

## How this is measured

- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one crate on one input. Within an input the crates' order rotates every round; each cell is the median of its samples (7 rounds; 1 for memory, 2 for latency, 3 for threads; fewer with `--quick`).
- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window.
- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for threads), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`.
- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_markdown is also timed against itself: a spread over 3% makes the runs unpublishable.
- **The build.** A pinned toolchain (`rust-toolchain.toml`) and Cargo's release profile written out (`Cargo.toml`); `--profile release-lto` builds everything with fat LTO, to check the ranking doesn't depend on it.

The runs:

| Started (UTC) | Commit | Profile | Seconds | Load at start of each section |
|---|---|---|--:|---|
| 2026-12-13T17:42:55Z | `ad01ac11f2bd` (uncommitted changes) | release, quick | 127 | html 2.7, gfm 2.3, walk 2.2, latency 2.4, memory 2.4, threads 2.3 |


# forgo_lib_markdown: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_markdown_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `7d8d06c51182`.

**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.

## Scoreboard

forgo_lib_markdown against the best other crate on each measurement: 26 wins, 1 tie, 6 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_markdown | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Markdown to HTML, MB/s | spec.txt | 292 | 296 (pulldown-cmark) | tie | -1% | half of spec.txt is its examples, fenced code full of `<`, `>`, `&` and `"` that HTML must escape (pulldown-cmark leaves `"` as it is in text, where CommonMark's HTML has `&quot;`); the rest is prose dense with code spans and links, each kept as a record of the document with where it is written and then walked to write HTML, where pulldown-cmark writes HTML from its event stream and keeps no tree |
| Markdown to HTML, MB/s | RELEASES.md | 215 | 163 (pulldown-cmark) | **win** | +32% |  |
| Markdown to HTML, MB/s | awesome-rust | 338 | 256 (pulldown-cmark) | **win** | +32% |  |
| Markdown to HTML, MB/s | mixed 2 MB | 194 | 161 (pulldown-cmark) | **win** | +21% |  |
| Markdown to HTML, MB/s | README 1 KB | 211 | 183 (pulldown-cmark) | **win** | +15% |  |
| GFM to HTML, MB/s | awesome-rust | 312 | 249 (pulldown-cmark) | **win** | +25% |  |
| GFM to HTML, MB/s | mixed 2 MB | 164 | 148 (pulldown-cmark) | **win** | +11% |  |
| GFM to HTML, MB/s | README 1 KB | 188 | 177 (pulldown-cmark) | **win** | +6% |  |
| Parse and visit every node, MB/s | spec.txt | 401 | 439 (pulldown-cmark) | loss | -9% | spec.txt's prose is dense with code spans, links and emphasis: forgo_lib_markdown makes each an inline record in the document, with where it is written, before any is visited; pulldown-cmark's events are made as they are read, and dropped |
| Parse and visit every node, MB/s | RELEASES.md | 254 | 188 (pulldown-cmark) | **win** | +35% |  |
| Parse and visit every node, MB/s | awesome-rust | 429 | 317 (pulldown-cmark) | **win** | +35% |  |
| Parse and visit every node, MB/s | mixed 2 MB | 219 | 185 (pulldown-cmark) | **win** | +18% |  |
| Parse and visit every node, MB/s | README 1 KB | 228 | 220 (pulldown-cmark) | **win** | +3% |  |
| Latency, p99 µs | README 1 KB | 5.75 | 6.46 (pulldown-cmark) | **win** | +12% |  |
| Allocations, to HTML | spec.txt | 31 | 76 (pulldown-cmark) | **win** | +145% |  |
| Allocations, to HTML | RELEASES.md | 103 | 1,462 (pulldown-cmark) | **win** | +1319% |  |
| Allocations, to HTML | awesome-rust | 22 | 21 (pulldown-cmark) | loss | -5% | a document is a copy of the text and separate arrays (blocks, lines, inlines, links, side text, definitions' labels), and the inline parser keeps its own stacks: about 20 allocations for any document, however small; pulldown-cmark keeps one tree of blocks and reuses its buffers |
| Allocations, to HTML | mixed 2 MB | 50 | 5,153 (pulldown-cmark) | **win** | +10206% |  |
| Allocations, to HTML | README 1 KB | 23 | 11 (pulldown-cmark) | loss | -52% | a document is a copy of the text and separate arrays (blocks, lines, inlines, links, side text, definitions' labels), and the inline parser keeps its own stacks: about 20 allocations for any document, however small; pulldown-cmark keeps one tree of blocks and reuses its buffers |
| Peak heap, to HTML | spec.txt | 1.04 MB | 931.2 KB (pulldown-cmark) | loss | -10% | the document keeps a copy of the text, and a record for every block (68 bytes) and inline (40 bytes) with where it is written, until the HTML is written; pulldown-cmark holds its block tree and the HTML |
| Peak heap, to HTML | RELEASES.md | 6.03 MB | 8.11 MB (pulldown-cmark) | **win** | +34% |  |
| Peak heap, to HTML | awesome-rust | 2.47 MB | 2.65 MB (pulldown-cmark) | **win** | +8% |  |
| Peak heap, to HTML | mixed 2 MB | 24.95 MB | 32.52 MB (pulldown-cmark) | **win** | +30% |  |
| Peak heap, to HTML | README 1 KB | 9.4 KB | 18.7 KB (comrak) | **win** | +99% |  |
| Heap kept by the parsed result | spec.txt | 786.2 KB | 1.31 MB (pulldown-cmark) | **win** | +67% |  |
| Heap kept by the parsed result | RELEASES.md | 4.77 MB | 5.24 MB (pulldown-cmark) | **win** | +10% |  |
| Heap kept by the parsed result | awesome-rust | 1.87 MB | 2.62 MB (pulldown-cmark) | **win** | +40% |  |
| Heap kept by the parsed result | mixed 2 MB | 21.33 MB | 41.97 MB (pulldown-cmark) | **win** | +97% |  |
| Heap kept by the parsed result | README 1 KB | 7.9 KB | 10.2 KB (pulldown-cmark) | **win** | +29% |  |
| Threads, separate documents: MB/s in total | spec.txt × 8 | 663 | 828 (pulldown-cmark) | loss | -20% | each thread converts its own document, so the single-thread result holds thread for thread, and the documents' arrays meet in the allocator |
| Threads, separate documents: MB/s in total | spec.txt × 12 | 976 | 639 (pulldown-cmark) | **win** | +53% |  |
| Threads, separate documents: MB/s in total | README 1 KB × 8 | 411 | 473 (pulldown-cmark) | loss | -13% | each thread converts its own document, so the single-thread result holds thread for thread, and the documents' arrays meet in the allocator |
| Threads, separate documents: MB/s in total | README 1 KB × 12 | 1,294 | 1,001 (pulldown-cmark) | **win** | +29% |  |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-12-14T03:40:06Z: a quick run
- 2026-12-14T03:40:06Z: measured with uncommitted changes
- 2026-12-14T03:40:06Z: html started at load 2.9 (over 2)
- 2026-12-14T03:40:06Z: gfm started at load 2.5 (over 2)
- 2026-12-14T03:40:06Z: walk started at load 2.2 (over 2)
- 2026-12-14T03:40:06Z: latency started at load 2.6 (over 2)
- 2026-12-14T03:40:06Z: memory started at load 2.6 (over 2)
- 2026-12-14T03:40:06Z: threads started at load 2.7 (over 1)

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
| forgo_lib_markdown | 292 | 215 | 338 | 194 | 211 |
| forgo_lib_markdown (again) | 286 | **218** | **344** | **195** | **212** |
| pulldown-cmark | **296** | 163 | 256 | 161 | 183 |
| comrak | 127 | 100.0 | 155 | 76.0 | 81.2 |
| markdown | 6.06 | 3.48 | 9.95 | 0.655 | 9.13 |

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
| forgo_lib_markdown | **312** | **164** | **188** |
| pulldown-cmark | 249 | 148 | 177 |
| comrak | 138 | 52.9 | 62.0 |
| markdown | 8.89 | 0.344 | 7.44 |

## Speed: parse and visit every node

Parse, then visit every node of what the parser made (blocks, inlines, text) and read its text: forgo_lib_markdown's document, pulldown-cmark's events, comrak's arena, markdown's mdast. MB/s, higher is better.

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 401 | **254** | **429** | **219** | **228** |
| pulldown-cmark | **439** | 188 | 317 | 185 | 220 |
| comrak | 174 | 119 | 192 | 94.2 | 108 |
| markdown | 6.05 | 3.47 | 10.1 | 0.653 | 9.24 |

## Latency

Single conversions of the 1 KB README to HTML, each timed on its own: µs at each percentile of 20,000 calls, and the first call in a fresh process (cold). Lower is better.

| Crate | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 35.5 | 4.63 | 4.75 | 5.75 | 9.50 |
| pulldown-cmark | 35.2 | 5.25 | 5.33 | 6.46 | 11.2 |
| comrak | 76.6 | 11.9 | 12.5 | 15.6 | 19.8 |
| markdown | 244 | 103 | 106 | 115 | 132 |

## Memory

Counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is). Lower is better.

**Allocations, to HTML** (one conversion, including reallocations):

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | **31** | **103** | 22 | **50** | 23 |
| pulldown-cmark | 76 | 1,462 | **21** | 5,153 | **11** |
| comrak | 12,385 | 81,667 | 25,076 | 306,465 | 148 |
| markdown | 87,219 | 691,810 | 297,348 | 2,167,902 | 1,031 |

**Peak heap, to HTML** (the most held at once, in bytes requested, the HTML included):

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 1.04 MB | **6.03 MB** | **2.47 MB** | **24.95 MB** | **9.4 KB** |
| pulldown-cmark | **931.2 KB** | 8.11 MB | 2.65 MB | 32.52 MB | 19.8 KB |
| comrak | 2.52 MB | 11.39 MB | 5.57 MB | 73.10 MB | 18.7 KB |
| markdown | 19.84 MB | 111.95 MB | 43.30 MB | 405.43 MB | 184.9 KB |

**Peak heap, to HTML, as reserved** (the same in the system allocator's size classes):

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 1.07 MB | **6.06 MB** | **2.51 MB** | **25.02 MB** | **10.6 KB** |
| pulldown-cmark | **944.6 KB** | 8.14 MB | 2.66 MB | 32.55 MB | 20.0 KB |
| comrak | 2.61 MB | 11.70 MB | 5.74 MB | 75.00 MB | 20.9 KB |
| markdown | 20.03 MB | 115.41 MB | 44.85 MB | 420.12 MB | 191.8 KB |

**Heap kept by the parsed result** (what the parsed document holds; pulldown-cmark's events collected in a `Vec`):

| Crate | spec.txt | RELEASES.md | awesome-rust | mixed 2 MB | README 1 KB |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | **786.2 KB** | **4.77 MB** | **1.87 MB** | **21.33 MB** | **7.9 KB** |
| pulldown-cmark | 1.31 MB | 5.24 MB | 2.62 MB | 41.97 MB | 10.2 KB |
| comrak | 2.23 MB | 9.23 MB | 4.74 MB | 66.81 MB | 16.0 KB |
| markdown | 1.40 MB | 14.71 MB | 4.98 MB | 62.88 MB | 22.3 KB |

## Threads: separate documents

Each thread converts its own copy of the input to HTML in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores.

**spec.txt:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 279 | 547 | 1,083 | 663 | **976** |
| pulldown-cmark | **290** | **572** | **1,085** | **828** | 639 |
| comrak | 125 | 241 | 443 | 476 | 232 |
| markdown | 5.80 | 10.8 | 17.1 | 23.9 | 12.7 |

**README 1 KB:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_markdown | 57.4 | 244 | 332 | 411 | **1,294** |
| pulldown-cmark | **144** | **261** | **352** | **473** | 1,001 |
| comrak | 76.6 | 95.0 | 93.1 | 269 | 453 |
| markdown | 7.38 | 9.62 | 11.8 | 39.8 | 49.1 |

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
| 2026-12-14T03:40:06Z | `7d8d06c51182` (uncommitted changes) | release, quick | 132 | html 2.9, gfm 2.5, walk 2.2, latency 2.6, memory 2.6, threads 2.7 |


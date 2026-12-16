# forgo_lib_syntax_highlight: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_syntax_highlight_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `375a08d9b39a`.

**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.

## Scoreboard

forgo_lib_syntax_highlight against the best other highlighter on each measurement: 23 wins, 1 tie, 15 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_syntax_highlight | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Highlight to HTML, MB/s | vec.rs | 62.9 | 11.0 (tree-sitter-highlight) | **win** | +474% |  |
| Highlight to HTML, MB/s | jquery.js | 10.6 | 6.32 (tree-sitter-highlight) | **win** | +68% |  |
| Highlight to HTML, MB/s | scanner.ts | 12.0 | 8.37 (tree-sitter-highlight) | **win** | +44% |  |
| Highlight to HTML, MB/s | argparse.py | 18.7 | 9.55 (tree-sitter-highlight) | **win** | +96% |  |
| Highlight to HTML, MB/s | server.go | 18.3 | 11.1 (tree-sitter-highlight) | **win** | +65% |  |
| Highlight to HTML, MB/s | bootstrap.css | 12.1 | 9.34 (tree-sitter-highlight) | **win** | +30% |  |
| Highlight to HTML, MB/s | twitter.json | 84.6 | 19.0 (tree-sitter-highlight) | **win** | +344% |  |
| Highlight to HTML, MB/s | RELEASES.md | 18.5 | 4.76 (Shiki) | **win** | +290% |  |
| First highlight in a new process, ms | vec.rs | 0.288 | 13.9 (tree-sitter-highlight) | **win** | +4739% |  |
| First highlight in a new process, ms | jquery.js | 5.62 | 11.3 (tree-sitter-highlight) | **win** | +101% |  |
| First highlight in a new process, ms | scanner.ts | 4.48 | 15.6 (tree-sitter-highlight) | **win** | +248% |  |
| First highlight in a new process, ms | argparse.py | 1.27 | 5.72 (tree-sitter-highlight) | **win** | +351% |  |
| First highlight in a new process, ms | server.go | 1.37 | 1.59 (tree-sitter-highlight) | **win** | +16% |  |
| First highlight in a new process, ms | bootstrap.css | 1.94 | 0.694 (tree-sitter-highlight) | loss | -64% | a TextMate grammar is read from its JSON and its rules built on first use (its patterns are stored compiled), with the grammars it includes; tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | twitter.json | 0.304 | 0.216 (tree-sitter-highlight) | loss | -29% | JSON has a fast lexer, so no grammar is read: the time is the first lookup making the list of the 72 languages (0.1 ms) and the theme read from its JSON for the inline styles (0.08 ms); tree-sitter writes classes and has no theme |
| First highlight in a new process, ms | RELEASES.md | 22.9 | 42.2 (syntect) | **win** | +84% |  |
| Latency, p99 µs | Rust 1 KB | 49.1 | 453 (tree-sitter-highlight) | **win** | +822% |  |
| Allocations, per highlight | vec.rs | 60 | 19 (tree-sitter-highlight) | loss | -68% | Rust has a fast lexer: what's counted is the HTML, one string grown as it's written (by doubling), and the style of each scope met, made once |
| Allocations, per highlight | jquery.js | 62,057 | 817 (tree-sitter-highlight) | loss | -99% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | scanner.ts | 61,508 | 285 (tree-sitter-highlight) | loss | -100% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | argparse.py | 17,838 | 17 (tree-sitter-highlight) | loss | -100% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | server.go | 30,709 | 17 (tree-sitter-highlight) | loss | -100% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | bootstrap.css | 56,640 | 21 (tree-sitter-highlight) | loss | -100% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | twitter.json | 66 | 21 (tree-sitter-highlight) | loss | -68% | JSON has a fast lexer: what's counted is the HTML, one string grown as it's written (by doubling), and the style of each scope met, made once |
| Allocations, per highlight | RELEASES.md | 49,768 | 2,563,941 (syntect) | **win** | +5052% |  |
| Peak heap, per highlight | vec.rs | 504.6 KB | 1.13 MB (syntect) | **win** | +125% |  |
| Peak heap, per highlight | jquery.js | 3.14 MB | 2.26 MB (syntect) | loss | -28% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | scanner.ts | 5.40 MB | 1.36 MB (tree-sitter-highlight) | loss | -75% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | argparse.py | 1.38 MB | 577.2 KB (syntect) | loss | -58% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | server.go | 2.59 MB | 671.9 KB (tree-sitter-highlight) | loss | -74% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | bootstrap.css | 2.38 MB | 2.25 MB (syntect) | loss | -5% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | twitter.json | 1.99 MB | 2.69 MB (tree-sitter-highlight) | **win** | +35% |  |
| Peak heap, per highlight | RELEASES.md | 4.40 MB | 4.48 MB (syntect) | tie | +2% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Threads: MB/s in total | vec.rs × 8 | 243 | 51.4 (tree-sitter-highlight) | **win** | +374% |  |
| Threads: MB/s in total | vec.rs × 12 | 328 | 52.4 (tree-sitter-highlight) | **win** | +526% |  |
| Threads: MB/s in total | server.go × 8 | 76.2 | 47.1 (tree-sitter-highlight) | **win** | +62% |  |
| Threads: MB/s in total | server.go × 12 | 96.8 | 60.5 (tree-sitter-highlight) | **win** | +60% |  |
| Clean release build, s | clean build | 4.77 s | 6.31 s (tree-sitter-highlight) | **win** | +32% |  |
| Binary size (fat LTO, stripped) | binary | 7.56 MB | 1.90 MB (syntect) | loss | -75% | the default build embeds every grammar (4.9 MB of JSON, and their patterns compiled, 2 MB) for 72 languages; the other probes have a few languages, or syntect's packed definitions; features keep only the languages a program wants |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-12-16T16:31:20Z: a quick run
- 2026-12-16T16:31:20Z: html started at load 10.3 (over 2)
- 2026-12-16T16:31:20Z: cold started at load 9.2 (over 2)
- 2026-12-16T16:31:20Z: latency started at load 9.1 (over 2)
- 2026-12-16T16:31:20Z: memory started at load 9.1 (over 2)
- 2026-12-16T16:31:20Z: threads started at load 9.1 (over 1)
- 2026-12-16T16:31:20Z: build started at load 12.3 (over 2)

## The highlighters

| Highlighter | Version | What it runs |
|---|---|---|
| forgo_lib_syntax_highlight | this repository | VS Code's TextMate grammars on its own Oniguruma-compatible regex engine, and fast lexers of its own (Rust, JSON) that give the same scopes |
| forgo_lib_syntax_highlight (TextMate) | this repository | the same, every language on its TextMate grammar |
| syntect | 5.3.0 | Sublime Text's syntax definitions on fancy-regex (pure Rust; `default-fancy`) |
| tree-sitter-highlight | 0.27.3 | tree-sitter's parsers (C) and their highlight queries |
| Shiki | 4.6.1 (Node v24.12.0) | VS Code's TextMate grammars on vscode-textmate's port and Oniguruma compiled to WebAssembly (JavaScript) |

Each writes HTML in its own usual way: forgo_lib_syntax_highlight, syntect and Shiki with inline styles (GitHub Dark; syntect's base16-ocean.dark, as it has no GitHub theme), tree-sitter-highlight with a class per highlight name (it has no themes). syntect's Sublime syntaxes have no TypeScript, and tree-sitter's Markdown needs two grammars joined by injections, not set up here: those cells are empty. inkjet isn't here: it pins tree-sitter 0.23, which can't share a build with tree-sitter-highlight 0.27 (both link tree-sitter's C library), and runs the same engine.

## What they colour like

Speed means little without the colours people expect. forgo_lib_syntax_highlight gives the scopes VS Code gives: its tests run VS Code's own colorize tests (109 fixtures, every token's scopes, and 196,910 colours under VS Code's ten default themes) with no difference, and its fast lexers give the scopes of the grammars they stand for, byte for byte. Shiki runs the same grammars on vscode-textmate's code and Oniguruma itself, so it colours as VS Code does too. syntect runs Sublime Text's definitions, and tree-sitter its own queries: both colour differently, by design.

## Speed: highlighting to HTML

MB/s of source highlighted and written as HTML, higher is better; "—" where a highlighter doesn't have the language. forgo_lib_syntax_highlight uses its fast lexers where it has one (Rust, JSON) and VS Code's grammars elsewhere; the (TextMate) row runs every language on its grammar. It's timed twice ("again"), as a check on the measurement.

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 62.9 | **10.6** | 12.0 | 18.7 | **18.3** | **12.1** | **84.6** | 18.5 |
| forgo_lib_syntax_highlight (again) | **63.0** | **10.6** | 12.0 | 18.8 | **18.3** | 12.0 | 83.9 | 18.5 |
| forgo_lib_syntax_highlight (TextMate) | 30.3 | 10.0 | **12.1** | **18.9** | 18.2 | **12.1** | 29.0 | **18.6** |
| syntect | 0.531 | 0.447 | — | 0.511 | 1.14 | 0.747 | 6.34 | 1.21 |
| tree-sitter-highlight | 11.0 | 6.32 | 8.37 | 9.55 | 11.1 | 9.34 | 19.0 | — |
| Shiki | 1.68 | 0.691 | 0.701 | 1.15 | 1.13 | 0.373 | 5.28 | 4.76 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

The inputs, fetched by `scripts/fetch-inputs.sh` at pinned commits and tags and checked by SHA-256:

- **vec.rs** (rust, 173.0 KB): Rust's `Vec` (rust-lang/rust, library/alloc/src/vec/mod.rs)
- **jquery.js** (javascript, 285.3 KB): jQuery 3.7.1
- **scanner.ts** (typescript, 219.0 KB): TypeScript's scanner (microsoft/TypeScript v5.6.3)
- **argparse.py** (python, 102.2 KB): argparse (CPython 3.13.0)
- **server.go** (go, 126.5 KB): net/http's server (Go 1.23.0)
- **bootstrap.css** (css, 281.0 KB): Bootstrap 5.3.3's stylesheet
- **twitter.json** (json, 631.5 KB): the standard JSON benchmark file
- **RELEASES.md** (markdown, 945.9 KB): Rust's release notes

## First highlight in a new process

Milliseconds from nothing loaded to the HTML of the input's first 2 KB, in a fresh process: what a command-line tool, or a page's first code block, waits. Grammars, syntax sets, queries and (for Shiki) its modules and WebAssembly load in this time. Lower is better.

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **0.288** | **5.62** | **4.48** | **1.27** | **1.37** | 1.94 | 0.304 | 22.9 |
| forgo_lib_syntax_highlight (TextMate) | 2.56 | 6.92 | 5.78 | 2.86 | 3.02 | 3.59 | 2.41 | **22.7** |
| syntect | 14.9 | 29.8 | — | 9.59 | 12.9 | 29.5 | 2.48 | 42.2 |
| tree-sitter-highlight | 13.9 | 11.3 | 15.6 | 5.72 | 1.59 | **0.694** | **0.216** | — |
| Shiki | 61.1 | 186 | 143 | 68.5 | 83.0 | 111 | 64.2 | 69.1 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Latency

Single highlights of a 1 KB Rust module to HTML, each timed on its own: µs at each percentile of 5,000 calls, and the first call in a fresh process (cold). Lower is better.

| Highlighter | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 347 | 47.1 | 47.7 | 49.1 | 66.6 |
| forgo_lib_syntax_highlight (TextMate) | 3,000 | 82.2 | 83.1 | 88.1 | 193 |
| syntect | 25,644 | 1,929 | 1,948 | 3,479 | 5,236 |
| tree-sitter-highlight | 17,903 | 174 | 178 | 453 | 585 |
| Shiki | 23,756 | 1,313 | 1,355 | 3,077 | 4,429 |

## Memory

Counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is), for one highlight after a first one (so grammars loaded once aren't counted). Shiki, under Node, isn't counted. Lower is better.

**Allocations, per highlight** (including reallocations):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 60 | 62,057 | 61,508 | 17,838 | 30,709 | 56,640 | 66 | **49,768** |
| forgo_lib_syntax_highlight (TextMate) | 13,192 | 62,057 | 61,508 | 17,838 | 30,709 | 56,640 | 42,186 | **49,768** |
| syntect | 1,163,018 | 2,710,760 | — | 968,174 | 608,609 | 2,076,497 | 1,195,706 | 2,563,941 |
| tree-sitter-highlight | **19** | **817** | **285** | **17** | **17** | **21** | **21** | — |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, per highlight** (the most held at once, in bytes requested, the HTML included):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **504.6 KB** | 3.14 MB | 5.40 MB | 1.38 MB | 2.59 MB | 2.38 MB | **1.99 MB** | **4.40 MB** |
| forgo_lib_syntax_highlight (TextMate) | 743.3 KB | 3.14 MB | 5.40 MB | 1.38 MB | 2.59 MB | 2.38 MB | 2.00 MB | **4.40 MB** |
| syntect | 1.13 MB | **2.26 MB** | — | **577.2 KB** | 1.14 MB | **2.25 MB** | 4.48 MB | 4.48 MB |
| tree-sitter-highlight | 1.34 MB | 2.70 MB | **1.36 MB** | 671.9 KB | **671.9 KB** | 2.69 MB | 2.69 MB | — |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, as reserved** (the same in the system allocator's size classes):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **505.5 KB** | 3.26 MB | 5.65 MB | 1.48 MB | 2.89 MB | 2.43 MB | **1.99 MB** | **4.44 MB** |
| forgo_lib_syntax_highlight (TextMate) | 766.6 KB | 3.26 MB | 5.65 MB | 1.48 MB | 2.89 MB | 2.43 MB | 2.00 MB | **4.44 MB** |
| syntect | 1.14 MB | **2.26 MB** | — | **579.5 KB** | 1.14 MB | **2.26 MB** | 4.48 MB | 4.48 MB |
| tree-sitter-highlight | 1.34 MB | 2.70 MB | **1.36 MB** | 672.3 KB | **672.3 KB** | 2.69 MB | 2.69 MB | — |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Threads

Each thread highlights its own copy of the input to HTML in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores.

**vec.rs:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **62.3** | **105** | **181** | **243** | **328** |
| forgo_lib_syntax_highlight (TextMate) | 29.1 | 46.0 | 74.8 | 122 | 151 |
| syntect | 0.482 | 0.779 | 1.36 | 2.01 | 2.39 |
| tree-sitter-highlight | 10.8 | 17.0 | 32.6 | 51.4 | 52.4 |

**server.go:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 18.7 | **31.9** | 46.2 | **76.2** | **96.8** |
| forgo_lib_syntax_highlight (TextMate) | **18.8** | 31.0 | **48.4** | 68.4 | 88.2 |
| syntect | 1.03 | 1.71 | 2.58 | 3.51 | 3.83 |
| tree-sitter-highlight | 11.0 | 16.9 | 29.1 | 47.1 | 60.5 |

## Build time and binary size

A small program per highlighter (read a file, highlight it as Rust to HTML, print the length), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of 1), release with one job (`-j1`), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = "z"`, minus the same program with the standard library only.

| Highlighter | release | release, `-j1` | check | debug | size | size, `opt-level = "z"` |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 4.77 s | 15.8 s | 1.34 s | 2.45 s | 7.56 MB | 7.32 MB |
| syntect | 8.53 s | 44.0 s | 3.49 s | 4.87 s | 1.90 MB | 1.43 MB |
| tree-sitter-highlight | 6.31 s | 24.2 s | 2.46 s | 3.01 s | 2.45 MB | 2.06 MB |

forgo_lib_syntax_highlight's defaults hold all 72 of VS Code's languages; tree-sitter's probe holds Rust only, syntect's its packed definitions for some 70 languages.

## How this is measured

- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one highlighter on one input; Shiki's samples run its driver (`other/shiki_driver.mjs`) under Node the same way. Within an input the highlighters' order rotates every round; each cell is the median of its samples (7 rounds; 1 for memory, 2 for latency, 3 for threads; fewer with `--quick`).
- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window.
- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for threads), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`.
- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_syntax_highlight is also timed against itself: a spread over 3% makes the runs unpublishable.
- **The build.** A pinned toolchain (`rust-toolchain.toml`) and Cargo's release profile written out (`Cargo.toml`); `--profile release-lto` builds everything with fat LTO, to check the ranking doesn't depend on it.

The runs:

| Started (UTC) | Commit | Profile | Seconds | Load at start of each section |
|---|---|---|--:|---|
| 2026-12-16T16:31:20Z | `375a08d9b39a` | release, quick | 321 | html 10.3, cold 9.2, latency 9.1, memory 9.1, threads 9.1, build 12.3, size 12.3 |


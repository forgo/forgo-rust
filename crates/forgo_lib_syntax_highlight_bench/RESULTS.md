# forgo_lib_syntax_highlight: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_syntax_highlight_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `76fe86a56493`.

**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.

## Scoreboard

forgo_lib_syntax_highlight against the best other highlighter on each measurement: 12 wins, 1 tie, 26 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_syntax_highlight | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Highlight to HTML, MB/s | vec.rs | 62.4 | 10.2 (tree-sitter-highlight) | **win** | +513% |  |
| Highlight to HTML, MB/s | jquery.js | 1.48 | 6.06 (tree-sitter-highlight) | loss | -75% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | scanner.ts | 1.45 | 8.19 (tree-sitter-highlight) | loss | -82% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | argparse.py | 4.06 | 9.34 (tree-sitter-highlight) | loss | -57% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | server.go | 4.04 | 10.9 (tree-sitter-highlight) | loss | -63% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | bootstrap.css | 0.631 | 9.06 (tree-sitter-highlight) | loss | -93% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | twitter.json | 83.9 | 18.8 (tree-sitter-highlight) | **win** | +347% |  |
| Highlight to HTML, MB/s | RELEASES.md | 6.42 | 4.71 (Shiki) | **win** | +36% |  |
| First highlight in a new process, ms | vec.rs | 16.5 | 14.1 (tree-sitter-highlight) | loss | -14% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | jquery.js | 145 | 11.6 (tree-sitter-highlight) | loss | -92% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | scanner.ts | 98.8 | 15.8 (tree-sitter-highlight) | loss | -84% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | argparse.py | 18.8 | 5.97 (tree-sitter-highlight) | loss | -68% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | server.go | 30.2 | 1.64 (tree-sitter-highlight) | loss | -95% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | bootstrap.css | 38.7 | 0.704 (tree-sitter-highlight) | loss | -98% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | twitter.json | 16.9 | 0.224 (tree-sitter-highlight) | loss | -99% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | RELEASES.md | 56.6 | 43.7 (syntect) | loss | -23% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| Latency, p99 µs | Rust 1 KB | 61.3 | 246 (tree-sitter-highlight) | **win** | +301% |  |
| Allocations, per highlight | vec.rs | 60 | 19 (tree-sitter-highlight) | loss | -68% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | jquery.js | 1,010,536 | 817 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | scanner.ts | 559,560 | 285 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | argparse.py | 173,664 | 17 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | server.go | 200,628 | 17 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | bootstrap.css | 567,726 | 21 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | twitter.json | 66 | 21 (tree-sitter-highlight) | loss | -68% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | RELEASES.md | 742,981 | 2,563,941 (syntect) | **win** | +245% |  |
| Peak heap, per highlight | vec.rs | 504.6 KB | 1.13 MB (syntect) | **win** | +125% |  |
| Peak heap, per highlight | jquery.js | 1.60 MB | 2.26 MB (syntect) | **win** | +41% |  |
| Peak heap, per highlight | scanner.ts | 1.97 MB | 1.36 MB (tree-sitter-highlight) | loss | -31% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes; the rest is a line's tokens at a time |
| Peak heap, per highlight | argparse.py | 1.09 MB | 577.2 KB (syntect) | loss | -47% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes; the rest is a line's tokens at a time |
| Peak heap, per highlight | server.go | 787.5 KB | 671.9 KB (tree-sitter-highlight) | loss | -15% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes; the rest is a line's tokens at a time |
| Peak heap, per highlight | bootstrap.css | 2.07 MB | 2.25 MB (syntect) | **win** | +9% |  |
| Peak heap, per highlight | twitter.json | 1.99 MB | 2.69 MB (tree-sitter-highlight) | **win** | +35% |  |
| Peak heap, per highlight | RELEASES.md | 4.44 MB | 4.48 MB (syntect) | tie | +1% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes; the rest is a line's tokens at a time |
| Threads: MB/s in total | vec.rs × 8 | 380 | 50.3 (tree-sitter-highlight) | **win** | +656% |  |
| Threads: MB/s in total | vec.rs × 12 | 402 | 59.8 (tree-sitter-highlight) | **win** | +572% |  |
| Threads: MB/s in total | server.go × 8 | 12.6 | 46.3 (tree-sitter-highlight) | loss | -73% | each thread highlights its own copy with its own highlighter, so the single-thread result holds thread for thread |
| Threads: MB/s in total | server.go × 12 | 6.03 | 37.3 (tree-sitter-highlight) | loss | -84% | each thread highlights its own copy with its own highlighter, so the single-thread result holds thread for thread |
| Clean release build, s | clean build | 4.25 s | 10.5 s (syntect) | **win** | +147% |  |
| Binary size (fat LTO, stripped) | binary | 5.68 MB | 1.90 MB (syntect) | loss | -67% | the default build embeds every grammar (4.9 MB of JSON) for 72 languages; the other probes have a few languages, or syntect's packed definitions; features keep only the languages a program wants |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-12-15T06:06:21Z: a quick run
- 2026-12-15T06:06:21Z: measured with uncommitted changes
- 2026-12-15T06:06:21Z: html started at load 10.9 (over 2)
- 2026-12-15T06:06:21Z: cold started at load 9.5 (over 2)
- 2026-12-15T06:06:21Z: latency started at load 9.0 (over 2)
- 2026-12-15T06:06:21Z: memory started at load 9.3 (over 2)
- 2026-12-15T06:06:21Z: threads started at load 8.9 (over 1)
- 2026-12-15T06:06:21Z: build started at load 22.6 (over 2)

## The highlighters

| Highlighter | Version | What it runs |
|---|---|---|
| forgo_lib_syntax_highlight | this repository | VS Code's TextMate grammars on its own Oniguruma-compatible regex engine, and fast lexers of its own (Rust, JSON) that give the same scopes |
| forgo_lib_syntax_highlight (TextMate) | this repository | the same, every language on its TextMate grammar |
| syntect | 5.3.0 | Sublime Text's syntax definitions on fancy-regex (pure Rust; `default-fancy`) |
| tree-sitter-highlight | 0.27.3 | tree-sitter's parsers (C) and their highlight queries |
| Shiki | 4.6.1 (Node v18.14.0
v24.12.0) | VS Code's TextMate grammars on vscode-textmate's port and Oniguruma compiled to WebAssembly (JavaScript) |

Each writes HTML in its own usual way: forgo_lib_syntax_highlight, syntect and Shiki with inline styles (GitHub Dark; syntect's base16-ocean.dark, as it has no GitHub theme), tree-sitter-highlight with a class per highlight name (it has no themes). syntect's Sublime syntaxes have no TypeScript, and tree-sitter's Markdown needs two grammars joined by injections, not set up here: those cells are empty. inkjet isn't here: it pins tree-sitter 0.23, which can't share a build with tree-sitter-highlight 0.27 (both link tree-sitter's C library), and runs the same engine.

## What they colour like

Speed means little without the colours people expect. forgo_lib_syntax_highlight gives the scopes VS Code gives: its tests run VS Code's own colorize tests (109 fixtures, every token's scopes, and 196,910 colours under VS Code's ten default themes) with no difference, and its fast lexers give the scopes of the grammars they stand for, byte for byte. Shiki runs the same grammars on vscode-textmate's code and Oniguruma itself, so it colours as VS Code does too. syntect runs Sublime Text's definitions, and tree-sitter its own queries: both colour differently, by design.

## Speed: highlighting to HTML

MB/s of source highlighted and written as HTML, higher is better; "—" where a highlighter doesn't have the language. forgo_lib_syntax_highlight uses its fast lexers where it has one (Rust, JSON) and VS Code's grammars elsewhere; the (TextMate) row runs every language on its grammar. It's timed twice ("again"), as a check on the measurement.

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **62.4** | 1.48 | 1.45 | 4.06 | 4.04 | 0.631 | **83.9** | **6.42** |
| forgo_lib_syntax_highlight (again) | 62.0 | 1.49 | 1.46 | 4.08 | 4.06 | 0.637 | 83.7 | 6.35 |
| forgo_lib_syntax_highlight (TextMate) | 6.61 | 1.47 | 1.46 | 3.97 | 4.02 | 0.637 | 14.4 | 6.40 |
| syntect | 0.508 | 0.430 | — | 0.493 | 1.12 | 0.724 | 6.27 | 1.21 |
| tree-sitter-highlight | 10.2 | **6.06** | **8.19** | **9.34** | **10.9** | **9.06** | 18.8 | — |
| Shiki | 1.66 | 0.670 | 0.694 | 1.12 | 1.08 | 0.367 | 5.36 | 4.71 |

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
| forgo_lib_syntax_highlight | 16.5 | 145 | 98.8 | 18.8 | 30.2 | 38.7 | 16.9 | 56.6 |
| forgo_lib_syntax_highlight (TextMate) | 17.6 | 145 | 99.3 | 19.2 | 30.6 | 38.8 | 17.1 | 57.0 |
| syntect | 15.3 | 31.5 | — | 9.86 | 13.4 | 30.8 | 2.59 | **43.7** |
| tree-sitter-highlight | **14.1** | **11.6** | **15.8** | **5.97** | **1.64** | **0.704** | **0.224** | — |
| Shiki | 63.5 | 179 | 141 | 67.5 | 82.2 | 110 | 66.2 | 70.0 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Latency

Single highlights of a 1 KB Rust module to HTML, each timed on its own: µs at each percentile of 5,000 calls, and the first call in a fresh process (cold). Lower is better.

| Highlighter | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 16,658 | 45.9 | 50.2 | 61.3 | 88.9 |
| forgo_lib_syntax_highlight (TextMate) | 20,026 | 264 | 287 | 351 | 458 |
| syntect | 25,850 | 1,958 | 2,129 | 10,719 | 64,076 |
| tree-sitter-highlight | 14,189 | 174 | 194 | 246 | 291 |
| Shiki | 15,309 | 1,334 | 1,443 | 1,638 | 2,877 |

## Memory

Counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is), for one highlight after a first one (so grammars loaded once aren't counted). Shiki, under Node, isn't counted. Lower is better.

**Allocations, per highlight** (including reallocations):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 60 | 1,010,536 | 559,560 | 173,664 | 200,628 | 567,726 | 66 | **742,981** |
| forgo_lib_syntax_highlight (TextMate) | 216,532 | 1,010,536 | 559,560 | 173,664 | 200,628 | 567,726 | 962,171 | **742,981** |
| syntect | 1,163,018 | 2,710,760 | — | 968,174 | 608,609 | 2,076,497 | 1,195,706 | 2,563,941 |
| tree-sitter-highlight | **19** | **817** | **285** | **17** | **17** | **21** | **21** | — |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, per highlight** (the most held at once, in bytes requested, the HTML included):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **504.6 KB** | **1.60 MB** | 1.97 MB | 1.09 MB | 787.5 KB | **2.07 MB** | **1.99 MB** | **4.44 MB** |
| forgo_lib_syntax_highlight (TextMate) | 554.9 KB | **1.60 MB** | 1.97 MB | 1.09 MB | 787.5 KB | **2.07 MB** | 2.00 MB | **4.44 MB** |
| syntect | 1.13 MB | 2.26 MB | — | **577.2 KB** | 1.14 MB | 2.25 MB | 4.48 MB | 4.48 MB |
| tree-sitter-highlight | 1.34 MB | 2.70 MB | **1.36 MB** | 671.9 KB | **671.9 KB** | 2.69 MB | 2.69 MB | — |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, as reserved** (the same in the system allocator's size classes):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **505.5 KB** | **1.63 MB** | 2.01 MB | 1.11 MB | 825.2 KB | **2.08 MB** | **1.99 MB** | **4.47 MB** |
| forgo_lib_syntax_highlight (TextMate) | 561.7 KB | **1.63 MB** | 2.01 MB | 1.11 MB | 825.2 KB | **2.08 MB** | 2.00 MB | **4.47 MB** |
| syntect | 1.14 MB | 2.26 MB | — | **579.5 KB** | 1.14 MB | 2.26 MB | 4.48 MB | 4.48 MB |
| tree-sitter-highlight | 1.34 MB | 2.70 MB | **1.36 MB** | 672.3 KB | **672.3 KB** | 2.69 MB | 2.69 MB | — |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Threads

Each thread highlights its own copy of the input to HTML in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores.

**vec.rs:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **61.9** | **122** | **233** | **380** | **402** |
| forgo_lib_syntax_highlight (TextMate) | 6.59 | 12.9 | 22.9 | 31.0 | 31.3 |
| syntect | 0.475 | 0.908 | 1.49 | 1.85 | 2.53 |
| tree-sitter-highlight | 10.9 | 19.4 | 31.2 | 50.3 | 59.8 |

**server.go:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 3.94 | 7.87 | 13.9 | 12.6 | 6.03 |
| forgo_lib_syntax_highlight (TextMate) | 4.00 | 7.46 | **15.4** | 15.2 | 8.63 |
| syntect | 0.954 | 1.76 | 3.22 | 1.61 | 1.58 |
| tree-sitter-highlight | **10.8** | **20.1** | 10.5 | **46.3** | **37.3** |

## Build time and binary size

A small program per highlighter (read a file, highlight it as Rust to HTML, print the length), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of 1), release with one job (`-j1`), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = "z"`, minus the same program with the standard library only.

| Highlighter | release | release, `-j1` | check | debug | size | size, `opt-level = "z"` |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 4.25 s | 32.6 s | 2.52 s | 3.96 s | 5.68 MB | 5.48 MB |
| syntect | 10.5 s | 64.4 s | 6.58 s | 15.0 s | 1.90 MB | 1.43 MB |
| tree-sitter-highlight | 10.7 s | 34.7 s | 3.61 s | 3.29 s | 2.45 MB | 2.06 MB |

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
| 2026-12-15T06:06:21Z | `76fe86a56493` (uncommitted changes) | release, quick | 480 | html 10.9, cold 9.5, latency 9.0, memory 9.3, threads 8.9, build 22.6, size 22.6 |


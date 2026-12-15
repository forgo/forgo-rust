# forgo_lib_syntax_highlight: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_syntax_highlight_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `f532c66fe47f`.

**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.

## Scoreboard

forgo_lib_syntax_highlight against the best other highlighter on each measurement: 13 wins, 1 tie, 25 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_syntax_highlight | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Highlight to HTML, MB/s | vec.rs | 61.1 | 10.8 (tree-sitter-highlight) | **win** | +466% |  |
| Highlight to HTML, MB/s | jquery.js | 1.75 | 6.10 (tree-sitter-highlight) | loss | -71% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | scanner.ts | 1.90 | 8.17 (tree-sitter-highlight) | loss | -77% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | argparse.py | 4.43 | 9.42 (tree-sitter-highlight) | loss | -53% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | server.go | 4.12 | 10.9 (tree-sitter-highlight) | loss | -62% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | bootstrap.css | 1.46 | 9.10 (tree-sitter-highlight) | loss | -84% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes tried at each position, as VS Code tries them; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | twitter.json | 81.4 | 19.1 (tree-sitter-highlight) | **win** | +327% |  |
| Highlight to HTML, MB/s | RELEASES.md | 5.40 | 3.67 (Shiki) | **win** | +47% |  |
| First highlight in a new process, ms | vec.rs | 0.285 | 13.9 (tree-sitter-highlight) | **win** | +4791% |  |
| First highlight in a new process, ms | jquery.js | 128 | 12.0 (tree-sitter-highlight) | loss | -91% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | scanner.ts | 80.9 | 17.1 (tree-sitter-highlight) | loss | -79% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | argparse.py | 3.12 | 5.72 (tree-sitter-highlight) | **win** | +84% |  |
| First highlight in a new process, ms | server.go | 14.0 | 1.61 (tree-sitter-highlight) | loss | -88% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | bootstrap.css | 20.2 | 0.863 (tree-sitter-highlight) | loss | -96% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | twitter.json | 0.551 | 0.447 (tree-sitter-highlight) | loss | -19% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | RELEASES.md | 53.5 | 42.5 (syntect) | loss | -21% | a TextMate grammar is read from its JSON and its regexes compiled on first use (and the grammars it includes, such as JavaScript's regular expressions); tree-sitter's parsers are compiled C tables, ready at once |
| Latency, p99 µs | Rust 1 KB | 119 | 447 (tree-sitter-highlight) | **win** | +275% |  |
| Allocations, per highlight | vec.rs | 60 | 19 (tree-sitter-highlight) | loss | -68% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | jquery.js | 264,689 | 817 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | scanner.ts | 130,374 | 285 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | argparse.py | 43,995 | 17 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | server.go | 46,716 | 17 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | bootstrap.css | 147,990 | 21 (tree-sitter-highlight) | loss | -100% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | twitter.json | 66 | 21 (tree-sitter-highlight) | loss | -68% | every token of a TextMate grammar carries a list of scopes, and each line a rule stack, allocated as the tokenizer goes (as vscode-textmate's are); syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | RELEASES.md | 301,399 | 2,563,941 (syntect) | **win** | +751% |  |
| Peak heap, per highlight | vec.rs | 504.6 KB | 1.13 MB (syntect) | **win** | +125% |  |
| Peak heap, per highlight | jquery.js | 1.98 MB | 2.26 MB (syntect) | **win** | +14% |  |
| Peak heap, per highlight | scanner.ts | 2.57 MB | 1.36 MB (tree-sitter-highlight) | loss | -47% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes; the rest is a line's tokens at a time |
| Peak heap, per highlight | argparse.py | 1.32 MB | 577.2 KB (syntect) | loss | -56% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes; the rest is a line's tokens at a time |
| Peak heap, per highlight | server.go | 1.60 MB | 671.9 KB (tree-sitter-highlight) | loss | -58% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes; the rest is a line's tokens at a time |
| Peak heap, per highlight | bootstrap.css | 2.19 MB | 2.25 MB (syntect) | tie | +3% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes; the rest is a line's tokens at a time |
| Peak heap, per highlight | twitter.json | 1.99 MB | 2.69 MB (tree-sitter-highlight) | **win** | +35% |  |
| Peak heap, per highlight | RELEASES.md | 4.67 MB | 4.48 MB (syntect) | loss | -4% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes; the rest is a line's tokens at a time |
| Threads: MB/s in total | vec.rs × 8 | 267 | 42.1 (tree-sitter-highlight) | **win** | +536% |  |
| Threads: MB/s in total | vec.rs × 12 | 263 | 29.5 (tree-sitter-highlight) | **win** | +793% |  |
| Threads: MB/s in total | server.go × 8 | 8.10 | 26.6 (tree-sitter-highlight) | loss | -70% | each thread highlights its own copy with its own highlighter, so the single-thread result holds thread for thread |
| Threads: MB/s in total | server.go × 12 | 14.3 | 35.9 (tree-sitter-highlight) | loss | -60% | each thread highlights its own copy with its own highlighter, so the single-thread result holds thread for thread |
| Clean release build, s | clean build | 4.72 s | 7.47 s (tree-sitter-highlight) | **win** | +58% |  |
| Binary size (fat LTO, stripped) | binary | 5.70 MB | 1.90 MB (syntect) | loss | -67% | the default build embeds every grammar (4.9 MB of JSON) for 72 languages; the other probes have a few languages, or syntect's packed definitions; features keep only the languages a program wants |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-12-15T07:07:03Z: a quick run
- 2026-12-15T07:07:03Z: html started at load 29.9 (over 2)
- 2026-12-15T07:07:03Z: cold started at load 32.0 (over 2)
- 2026-12-15T07:07:03Z: latency started at load 31.2 (over 2)
- 2026-12-15T07:07:03Z: memory started at load 30.8 (over 2)
- 2026-12-15T07:07:03Z: threads started at load 32.9 (over 1)
- 2026-12-15T07:07:03Z: build started at load 52.1 (over 2)
- 2026-12-15T07:07:03Z: forgo timed against itself differs by 4.8% on jquery.js
- 2026-12-15T07:07:03Z: forgo timed against itself differs by 4.4% on argparse.py
- 2026-12-15T07:07:03Z: forgo timed against itself differs by 4.0% on server.go
- 2026-12-15T07:07:03Z: forgo timed against itself differs by 14.3% on bootstrap.css
- 2026-12-15T07:07:03Z: forgo timed against itself differs by 3.5% on twitter.json
- 2026-12-15T07:07:03Z: forgo timed against itself differs by 11.6% on RELEASES.md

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
| forgo_lib_syntax_highlight | **61.1** | 1.75 | 1.90 | 4.43 | 4.12 | 1.46 | 81.4 | 5.40 |
| forgo_lib_syntax_highlight (again) | **61.1** | 1.67 | 1.86 | 4.64 | 4.29 | 1.25 | **84.4** | **6.12** |
| forgo_lib_syntax_highlight (TextMate) | 7.99 | 1.80 | 1.93 | 4.55 | 4.10 | 1.26 | 14.3 | 6.00 |
| syntect | 0.411 | 0.376 | — | 0.492 | 1.14 | 0.638 | 5.84 | 1.05 |
| tree-sitter-highlight | 10.8 | **6.10** | **8.17** | **9.42** | **10.9** | **9.10** | 19.1 | — |
| Shiki | 1.48 | 0.624 | 0.626 | 0.777 | 0.863 | 0.312 | 3.90 | 3.67 |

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
| forgo_lib_syntax_highlight | **0.285** | 128 | 80.9 | **3.12** | 14.0 | 20.2 | 0.551 | 53.5 |
| forgo_lib_syntax_highlight (TextMate) | 3.62 | 139 | 84.3 | 5.06 | 16.0 | 22.0 | 2.93 | 52.6 |
| syntect | 16.0 | 29.9 | — | 9.67 | 13.1 | 29.5 | 2.49 | **42.5** |
| tree-sitter-highlight | 13.9 | **12.0** | **17.1** | 5.72 | **1.61** | **0.863** | **0.447** | — |
| Shiki | 77.5 | 214 | 165 | 102 | 98.7 | 133 | 76.7 | 103 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Latency

Single highlights of a 1 KB Rust module to HTML, each timed on its own: µs at each percentile of 5,000 calls, and the first call in a fresh process (cold). Lower is better.

| Highlighter | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 350 | 47.2 | 48.1 | 119 | 1,543 |
| forgo_lib_syntax_highlight (TextMate) | 6,100 | 270 | 277 | 1,344 | 5,656 |
| syntect | 26,674 | 1,930 | 2,006 | 7,459 | 27,076 |
| tree-sitter-highlight | 14,143 | 174 | 176 | 447 | 2,329 |
| Shiki | 15,865 | 1,331 | 1,411 | 4,755 | 12,423 |

## Memory

Counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is), for one highlight after a first one (so grammars loaded once aren't counted). Shiki, under Node, isn't counted. Lower is better.

**Allocations, per highlight** (including reallocations):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 60 | 264,689 | 130,374 | 43,995 | 46,716 | 147,990 | 66 | **301,399** |
| forgo_lib_syntax_highlight (TextMate) | 38,290 | 264,689 | 130,374 | 43,995 | 46,716 | 147,990 | 269,532 | **301,399** |
| syntect | 1,163,018 | 2,710,760 | — | 968,174 | 608,609 | 2,076,497 | 1,195,706 | 2,563,941 |
| tree-sitter-highlight | **19** | **817** | **285** | **17** | **17** | **21** | **21** | — |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, per highlight** (the most held at once, in bytes requested, the HTML included):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **504.6 KB** | **1.98 MB** | 2.57 MB | 1.32 MB | 1.60 MB | **2.19 MB** | **1.99 MB** | 4.67 MB |
| forgo_lib_syntax_highlight (TextMate) | 676.4 KB | **1.98 MB** | 2.57 MB | 1.32 MB | 1.60 MB | **2.19 MB** | 2.01 MB | 4.67 MB |
| syntect | 1.13 MB | 2.26 MB | — | **577.2 KB** | 1.14 MB | 2.25 MB | 4.48 MB | **4.48 MB** |
| tree-sitter-highlight | 1.34 MB | 2.70 MB | **1.36 MB** | 671.9 KB | **671.9 KB** | 2.69 MB | 2.69 MB | — |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, as reserved** (the same in the system allocator's size classes):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **505.5 KB** | **2.04 MB** | 2.65 MB | 1.35 MB | 1.78 MB | **2.21 MB** | **1.99 MB** | 4.73 MB |
| forgo_lib_syntax_highlight (TextMate) | 699.1 KB | **2.04 MB** | 2.65 MB | 1.35 MB | 1.78 MB | **2.21 MB** | 2.01 MB | 4.73 MB |
| syntect | 1.14 MB | 2.26 MB | — | **579.5 KB** | 1.14 MB | 2.26 MB | 4.48 MB | **4.48 MB** |
| tree-sitter-highlight | 1.34 MB | 2.70 MB | **1.36 MB** | 672.3 KB | **672.3 KB** | 2.69 MB | 2.69 MB | — |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Threads

Each thread highlights its own copy of the input to HTML in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores.

**vec.rs:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **57.0** | **104** | **184** | **267** | **263** |
| forgo_lib_syntax_highlight (TextMate) | 6.51 | 14.2 | 18.3 | 28.8 | 30.3 |
| syntect | 0.443 | 0.728 | 1.05 | 1.50 | 1.47 |
| tree-sitter-highlight | 9.10 | 15.8 | 33.2 | 42.1 | 29.5 |

**server.go:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 2.45 | 6.01 | 4.76 | 8.10 | 14.3 |
| forgo_lib_syntax_highlight (TextMate) | 4.51 | 5.11 | 3.16 | 7.83 | 14.1 |
| syntect | 0.660 | 1.13 | 0.890 | 2.12 | 2.57 |
| tree-sitter-highlight | **9.67** | **14.4** | **11.3** | **26.6** | **35.9** |

## Build time and binary size

A small program per highlighter (read a file, highlight it as Rust to HTML, print the length), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of 1), release with one job (`-j1`), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = "z"`, minus the same program with the standard library only.

| Highlighter | release | release, `-j1` | check | debug | size | size, `opt-level = "z"` |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 4.72 s | 15.2 s | 1.50 s | 2.67 s | 5.70 MB | 5.48 MB |
| syntect | 10.8 s | 61.6 s | 8.23 s | 11.5 s | 1.90 MB | 1.43 MB |
| tree-sitter-highlight | 7.47 s | 27.9 s | 2.72 s | 4.09 s | 2.45 MB | 2.06 MB |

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
| 2026-12-15T07:07:03Z | `f532c66fe47f` | release, quick | 424 | html 29.9, cold 32.0, latency 31.2, memory 30.8, threads 32.9, build 52.1, size 52.1 |


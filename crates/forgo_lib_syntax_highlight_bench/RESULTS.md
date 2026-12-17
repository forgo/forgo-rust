# forgo_lib_syntax_highlight: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_syntax_highlight_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `58311d9a9f2a`.

**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.

## Scoreboard

forgo_lib_syntax_highlight against the best other highlighter on each measurement: 67 wins, 2 ties, 16 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_syntax_highlight | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Highlight to HTML, MB/s | vec.rs | 63.9 | 11.0 (tree-sitter-highlight) | **win** | +483% |  |
| Highlight to HTML, MB/s | jquery.js | 10.4 | 6.22 (tree-sitter-highlight) | **win** | +67% |  |
| Highlight to HTML, MB/s | scanner.ts | 11.5 | 8.24 (tree-sitter-highlight) | **win** | +40% |  |
| Highlight to HTML, MB/s | argparse.py | 13.7 | 9.47 (tree-sitter-highlight) | **win** | +44% |  |
| Highlight to HTML, MB/s | server.go | 6.80 | 7.71 (tree-sitter-highlight) | loss | -12% | VS Code's TextMate grammars (where there's no fast lexer) are hundreds of regexes, asked in VS Code's order at each place an automaton says one could match; tree-sitter runs one compiled parser per language, in C, and its own highlight queries, which mark less (no scopes for most punctuation or for meta regions), so it writes less HTML |
| Highlight to HTML, MB/s | bootstrap.css | 11.7 | 6.58 (tree-sitter-highlight) | **win** | +78% |  |
| Highlight to HTML, MB/s | twitter.json | 82.7 | 7.49 (tree-sitter-highlight) | **win** | +1004% |  |
| Highlight to HTML, MB/s | RELEASES.md | 17.9 | 4.60 (Shiki) | **win** | +289% |  |
| Highlight to HTML, MB/s | jquery.min.js | 2.11 | 2.25 (tree-sitter-highlight) | loss | -6% | a line of 87 KB: JavaScript's grammar asks at many places whether an arrow function follows, its look-ahead reading on through the line (near linear since A2, at a third of the speed of jQuery's 10,000 lines); tree-sitter parses the line once |
| Highlight to HTML, MB/s | bootstrap.min.css | 9.42 | 8.86 (tree-sitter-highlight) | **win** | +6% |  |
| First highlight in a new process, ms | vec.rs | 0.204 | 16.1 (syntect) | **win** | +7774% |  |
| First highlight in a new process, ms | jquery.js | 5.76 | 13.5 (tree-sitter-highlight) | **win** | +135% |  |
| First highlight in a new process, ms | scanner.ts | 4.97 | 18.1 (tree-sitter-highlight) | **win** | +264% |  |
| First highlight in a new process, ms | argparse.py | 2.58 | 6.04 (tree-sitter-highlight) | **win** | +134% |  |
| First highlight in a new process, ms | server.go | 1.45 | 3.74 (tree-sitter-highlight) | **win** | +159% |  |
| First highlight in a new process, ms | bootstrap.css | 1.96 | 0.723 (tree-sitter-highlight) | loss | -63% | a TextMate grammar is read from its JSON and its rules built on first use (its patterns are stored compiled), with the grammars it includes; tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | twitter.json | 0.207 | 0.226 (tree-sitter-highlight) | **win** | +9% |  |
| First highlight in a new process, ms | RELEASES.md | 31.3 | 72.8 (syntect) | **win** | +133% |  |
| First highlight in a new process, ms | jquery.min.js | 5.07 | 4.11 (syntect) | loss | -19% | its first 2 KB is one line, the licence comment: syntect compiles its regexes as it first meets them, so a comment needs few; JavaScript's grammar is read and its rules built whole on first use (its patterns are stored compiled) |
| First highlight in a new process, ms | bootstrap.min.css | 1.05 | 1.25 (tree-sitter-highlight) | **win** | +19% |  |
| Latency, p99 µs | Rust 1 KB | 466 | 18,006 (tree-sitter-highlight) | **win** | +3764% |  |
| Allocations, per highlight | vec.rs | 62 | 43,221 (tree-sitter-highlight) | **win** | +69611% |  |
| Allocations, per highlight | jquery.js | 20,771 | 71,611 (tree-sitter-highlight) | **win** | +245% |  |
| Allocations, per highlight | scanner.ts | 30,198 | 56,554 (tree-sitter-highlight) | **win** | +87% |  |
| Allocations, per highlight | argparse.py | 5,318 | 22,449 (tree-sitter-highlight) | **win** | +322% |  |
| Allocations, per highlight | server.go | 16,347 | 27,336 (tree-sitter-highlight) | **win** | +67% |  |
| Allocations, per highlight | bootstrap.css | 13,904 | 48,372 (tree-sitter-highlight) | **win** | +248% |  |
| Allocations, per highlight | twitter.json | 68 | 73,771 (tree-sitter-highlight) | **win** | +108387% |  |
| Allocations, per highlight | RELEASES.md | 31,482 | 2,563,941 (syntect) | **win** | +8044% |  |
| Allocations, per highlight | jquery.min.js | 17,808 | 71,019 (tree-sitter-highlight) | **win** | +299% |  |
| Allocations, per highlight | bootstrap.min.css | 11,135 | 46,797 (tree-sitter-highlight) | **win** | +320% |  |
| Peak heap, per highlight | vec.rs | 504.6 KB | 1.13 MB (syntect) | **win** | +125% |  |
| Peak heap, per highlight | jquery.js | 3.14 MB | 2.26 MB (syntect) | loss | -28% | the HTML with inline styles is a span for every scope, nested as the scopes are, with its `style`; syntect writes a span for each run of one colour, so its HTML is smaller (the HTML grows by doubling); and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | scanner.ts | 5.40 MB | 7.18 MB (tree-sitter-highlight) | **win** | +33% |  |
| Peak heap, per highlight | argparse.py | 1.38 MB | 577.2 KB (syntect) | loss | -58% | the HTML with inline styles is a span for every scope, nested as the scopes are, with its `style`; syntect writes a span for each run of one colour, so its HTML is smaller (the HTML grows by doubling); and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | server.go | 2.59 MB | 1.14 MB (syntect) | loss | -56% | the HTML with inline styles is a span for every scope, nested as the scopes are, with its `style`; syntect writes a span for each run of one colour, so its HTML is smaller (the HTML grows by doubling); and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | bootstrap.css | 2.38 MB | 2.25 MB (syntect) | loss | -5% | the HTML with inline styles is a span for every scope, nested as the scopes are, with its `style`; syntect writes a span for each run of one colour, so its HTML is smaller (the HTML grows by doubling); and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | twitter.json | 1.99 MB | 4.48 MB (syntect) | **win** | +125% |  |
| Peak heap, per highlight | RELEASES.md | 4.40 MB | 4.48 MB (syntect) | tie | +2% | the HTML with inline styles is a span for every scope, nested as the scopes are, with its `style`; syntect writes a span for each run of one colour, so its HTML is smaller (the HTML grows by doubling); and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | jquery.min.js | 16.63 MB | 6.30 MB (syntect) | loss | -62% | a line of 87 KB: the regex VM's backtracking stack grows with the text a pattern loops over (19 MB at its height here, 32 bytes for each step it may undo) |
| Peak heap, per highlight | bootstrap.min.css | 4.42 MB | 7.85 MB (tree-sitter-highlight) | **win** | +78% |  |
| Threads: MB/s in total | vec.rs × 8 | 336 | 20.7 (tree-sitter-highlight) | **win** | +1522% |  |
| Threads: MB/s in total | vec.rs × 12 | 136 | 73.0 (tree-sitter-highlight) | **win** | +86% |  |
| Threads: MB/s in total | server.go × 8 | 87.8 | 64.8 (tree-sitter-highlight) | **win** | +36% |  |
| Threads: MB/s in total | server.go × 12 | 97.0 | 40.5 (tree-sitter-highlight) | **win** | +140% |  |
| Keystroke to repaint, p50 µs | vec.rs | 15.1 | 160 (syntect) | **win** | +956% |  |
| Keystroke to repaint, p50 µs | jquery.js | 39.0 | 223 (syntect) | **win** | +472% |  |
| Keystroke to repaint, p50 µs | scanner.ts | 40.9 | 4,418 (tree-sitter-highlight) | **win** | +10708% |  |
| Keystroke to repaint, p50 µs | argparse.py | 23.4 | 173 (syntect) | **win** | +638% |  |
| Keystroke to repaint, p50 µs | server.go | 18.4 | 84.5 (syntect) | **win** | +360% |  |
| Keystroke to repaint, p50 µs | bootstrap.css | 22.2 | 104 (syntect) | **win** | +368% |  |
| Keystroke to repaint, p50 µs | twitter.json | 31.0 | 111 (syntect) | **win** | +258% |  |
| Keystroke to repaint, p50 µs | RELEASES.md | 24.4 | 108 (syntect) | **win** | +344% |  |
| Keystroke to repaint, p50 µs | jquery.min.js | 40,420 | 15,901 (tree-sitter-highlight) | loss | -61% | a line of 87 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before |
| Keystroke to repaint, p50 µs | bootstrap.min.css | 23,922 | 10,383 (tree-sitter-highlight) | loss | -57% | a line of 233 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before |
| Keystroke to repaint, p99 µs | vec.rs | 25.2 | 754 (syntect) | **win** | +2897% |  |
| Keystroke to repaint, p99 µs | jquery.js | 161 | 2,921 (syntect) | **win** | +1716% |  |
| Keystroke to repaint, p99 µs | scanner.ts | 2,342 | 16,874 (tree-sitter-highlight) | **win** | +620% |  |
| Keystroke to repaint, p99 µs | argparse.py | 89.3 | 585 (syntect) | **win** | +555% |  |
| Keystroke to repaint, p99 µs | server.go | 74.6 | 260 (syntect) | **win** | +248% |  |
| Keystroke to repaint, p99 µs | bootstrap.css | 50.8 | 632 (syntect) | **win** | +1143% |  |
| Keystroke to repaint, p99 µs | twitter.json | 35.0 | 148 (syntect) | **win** | +322% |  |
| Keystroke to repaint, p99 µs | RELEASES.md | 45.0 | 589 (syntect) | **win** | +1208% |  |
| Keystroke to repaint, p99 µs | jquery.min.js | 45,577 | 21,717 (tree-sitter-highlight) | loss | -52% | a line of 87 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before |
| Keystroke to repaint, p99 µs | bootstrap.min.css | 51,921 | 14,926 (tree-sitter-highlight) | loss | -71% | a line of 233 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before |
| A file opened, its first 60 lines painted, ms | vec.rs | 0.295 | 2.19 (syntect) | **win** | +643% |  |
| A file opened, its first 60 lines painted, ms | jquery.js | 0.796 | 3.06 (syntect) | **win** | +285% |  |
| A file opened, its first 60 lines painted, ms | scanner.ts | 0.386 | 14.5 (tree-sitter-highlight) | **win** | +3654% |  |
| A file opened, its first 60 lines painted, ms | argparse.py | 0.194 | 0.389 (syntect) | **win** | +100% |  |
| A file opened, its first 60 lines painted, ms | server.go | 0.290 | 1.22 (syntect) | **win** | +321% |  |
| A file opened, its first 60 lines painted, ms | bootstrap.css | 0.915 | 3.01 (syntect) | **win** | +229% |  |
| A file opened, its first 60 lines painted, ms | twitter.json | 1.15 | 1.46 (syntect) | **win** | +28% |  |
| A file opened, its first 60 lines painted, ms | RELEASES.md | 1.16 | 3.68 (syntect) | **win** | +217% |  |
| A file opened, its first 60 lines painted, ms | jquery.min.js | 40.9 | 30.1 (tree-sitter-highlight) | loss | -26% | the first screen holds a line of 87 KB, highlighted whole before it's painted; tree-sitter parses the file once and queries what's on screen. Planned: a long line highlighted as far as the screen shows, the rest between frames |
| A file opened, its first 60 lines painted, ms | bootstrap.min.css | 24.0 | 24.4 (tree-sitter-highlight) | tie | +2% | the first screen holds a line of 233 KB, highlighted whole before it's painted; tree-sitter parses the file once and queries what's on screen. Planned: a long line highlighted as far as the screen shows, the rest between frames |
| An open document's memory | vec.rs | 844.3 KB | 3.87 MB (tree-sitter-highlight) | **win** | +359% |  |
| An open document's memory | jquery.js | 4.59 MB | 7.83 MB (tree-sitter-highlight) | **win** | +71% |  |
| An open document's memory | scanner.ts | 5.47 MB | 6.06 MB (tree-sitter-highlight) | **win** | +11% |  |
| An open document's memory | argparse.py | 1.39 MB | 2.52 MB (tree-sitter-highlight) | **win** | +82% |  |
| An open document's memory | server.go | 2.82 MB | 2.54 MB (tree-sitter-highlight) | loss | -10% | of the document's memory, 1.7 MB is the tokenizer's own (the same for any highlight): mostly its memo of where each scanner's patterns last matched, with their captures, kept per scanner; each line's state and highlighting are the rest. tree-sitter's tree is compact |
| An open document's memory | bootstrap.css | 2.96 MB | 5.81 MB (tree-sitter-highlight) | **win** | +97% |  |
| An open document's memory | twitter.json | 3.42 MB | 9.19 MB (tree-sitter-highlight) | **win** | +168% |  |
| An open document's memory | RELEASES.md | 4.97 MB | 28.16 MB (syntect) | **win** | +467% |  |
| An open document's memory | jquery.min.js | 16.93 MB | 4.29 MB (syntect) | loss | -75% | a line of 87 KB: the regex VM's backtracking stack grows to 12.6 MB on it and is kept for the next search, as are the line's tokens (1.6 MB); to be trimmed after a long line |
| An open document's memory | bootstrap.min.css | 4.35 MB | 5.46 MB (tree-sitter-highlight) | **win** | +25% |  |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-12-17T05:07:25Z: a quick run
- 2026-12-17T05:07:25Z: measured with uncommitted changes
- 2026-12-17T05:07:25Z: html started at load 9.3 (over 2)
- 2026-12-17T05:07:25Z: cold started at load 30.8 (over 2)
- 2026-12-17T05:07:25Z: latency started at load 32.6 (over 2)
- 2026-12-17T05:07:25Z: memory started at load 36.6 (over 2)
- 2026-12-17T05:07:25Z: threads started at load 31.6 (over 1)
- 2026-12-17T05:07:25Z: edit started at load 26.5 (over 2)
- 2026-12-17T05:07:25Z: open started at load 26.6 (over 2)
- 2026-12-17T05:07:25Z: document started at load 23.1 (over 2)
- 2026-12-17T05:07:25Z: forgo timed against itself differs by 15.3% on argparse.py
- 2026-12-17T05:07:25Z: forgo timed against itself differs by 31.6% on server.go
- 2026-12-17T05:07:25Z: forgo timed against itself differs by 4.0% on bootstrap.css
- 2026-12-17T05:07:25Z: forgo timed against itself differs by 8.6% on twitter.json
- 2026-12-17T05:07:25Z: forgo timed against itself differs by 3.1% on RELEASES.md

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

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **63.9** | **10.4** | 11.5 | 13.7 | 6.80 | **11.7** | **82.7** | **17.9** | 2.11 | 9.42 |
| forgo_lib_syntax_highlight (again) | 62.8 | 10.2 | 11.7 | 16.1 | 9.94 | 11.2 | 75.6 | 17.3 | 2.12 | 9.46 |
| forgo_lib_syntax_highlight (TextMate) | 30.0 | 10.2 | **12.2** | **17.8** | **16.1** | 4.26 | 27.8 | 15.0 | 2.13 | **9.54** |
| syntect | 0.546 | 0.441 | — | 0.489 | 0.512 | 0.318 | 3.73 | 1.20 | 0.192 | 0.284 |
| tree-sitter-highlight | 11.0 | 6.22 | 8.24 | 9.47 | 7.71 | 6.58 | 7.49 | — | **2.25** | 8.86 |
| Shiki | 1.72 | 0.700 | 0.697 | 0.811 | 0.277 | 0.176 | 5.16 | 4.60 | 0.155 | 0.371 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

The inputs, fetched by `scripts/fetch-inputs.sh` at pinned commits and tags and checked by SHA-256:

- **vec.rs** (rust, 173.0 KB): Rust's `Vec` (rust-lang/rust, library/alloc/src/vec/mod.rs); its nightly syntax (`const impl`, `[const]` bounds) is past tree-sitter-rust 0.24.2, which reads the whole file as one ERROR node
- **jquery.js** (javascript, 285.3 KB): jQuery 3.7.1
- **scanner.ts** (typescript, 219.0 KB): TypeScript's scanner (microsoft/TypeScript v5.6.3)
- **argparse.py** (python, 102.2 KB): argparse (CPython 3.13.0)
- **server.go** (go, 126.5 KB): net/http's server (Go 1.23.0)
- **bootstrap.css** (css, 281.0 KB): Bootstrap 5.3.3's stylesheet
- **twitter.json** (json, 631.5 KB): the standard JSON benchmark file
- **RELEASES.md** (markdown, 945.9 KB): Rust's release notes
- **jquery.min.js** (javascript, 87.5 KB): jQuery 3.7.1, minified: a line of 87 KB
- **bootstrap.min.css** (css, 232.8 KB): Bootstrap 5.3.3's stylesheet, minified: a line of 233 KB

## First highlight in a new process

Milliseconds from nothing loaded to the HTML of the input's first 2 KB, in a fresh process: what a command-line tool, or a page's first code block, waits. Grammars, syntax sets, queries and (for Shiki) its modules and WebAssembly load in this time. Lower is better.

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **0.204** | **5.76** | **4.97** | **2.58** | **1.45** | 1.96 | **0.207** | **31.3** | 5.07 | **1.05** |
| forgo_lib_syntax_highlight (TextMate) | 3.23 | 7.19 | 6.02 | 3.19 | 3.22 | 3.75 | 2.50 | 37.6 | 5.77 | 3.70 |
| syntect | 16.1 | 31.5 | — | 10.5 | 13.5 | 31.4 | 3.43 | 72.8 | **4.11** | 19.2 |
| tree-sitter-highlight | 18.2 | 13.5 | 18.1 | 6.04 | 3.74 | **0.723** | 0.226 | — | 19.5 | 1.25 |
| Shiki | 233 | 720 | 452 | 200 | 195 | 464 | 126 | 199 | 182 | 202 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Latency

Single highlights of a 1 KB Rust module to HTML, each timed on its own: µs at each percentile of 5,000 calls, and the first call in a fresh process (cold). Lower is better.

| Highlighter | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 701 | 47.9 | 58.0 | 466 | 12,070 |
| forgo_lib_syntax_highlight (TextMate) | 6,211 | 85.2 | 90.8 | 2,332 | 25,628 |
| syntect | 27,241 | 1,988 | 6,453 | 49,658 | 141,066 |
| tree-sitter-highlight | 36,953 | 177 | 453 | 18,006 | 63,620 |
| Shiki | 30,317 | 1,283 | 1,426 | 20,581 | 65,935 |

## Memory

Counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is), for one highlight after a first one (so grammars loaded once aren't counted). Shiki, under Node, isn't counted. Lower is better.

**Allocations, per highlight** (including reallocations):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **62** | 20,771 | 30,198 | 5,318 | 16,347 | 13,904 | **68** | 31,482 | 17,808 | 11,135 |
| forgo_lib_syntax_highlight (TextMate) | 1,155 | **20,769** | **30,196** | **5,316** | **16,345** | **13,902** | 3,787 | **31,480** | **17,806** | **11,133** |
| syntect | 1,163,018 | 2,710,760 | — | 968,174 | 608,609 | 2,076,497 | 1,195,706 | 2,563,941 | 1,523,605 | 782,700 |
| tree-sitter-highlight | 43,221 | 71,611 | 56,554 | 22,449 | 27,336 | 48,372 | 73,771 | — | 71,019 | 46,797 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, per highlight** (the most held at once, in bytes requested, the HTML included):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **504.6 KB** | 3.14 MB | **5.40 MB** | 1.38 MB | 2.59 MB | 2.38 MB | **1.99 MB** | **4.40 MB** | 16.63 MB | **4.42 MB** |
| forgo_lib_syntax_highlight (TextMate) | 746.6 KB | 3.14 MB | **5.40 MB** | 1.38 MB | 2.59 MB | 2.38 MB | 2.00 MB | **4.40 MB** | 16.63 MB | **4.42 MB** |
| syntect | 1.13 MB | **2.26 MB** | — | **577.2 KB** | **1.14 MB** | **2.25 MB** | 4.48 MB | 4.48 MB | **6.30 MB** | 10.49 MB |
| tree-sitter-highlight | 4.99 MB | 10.12 MB | 7.18 MB | 3.06 MB | 3.05 MB | 8.09 MB | 11.12 MB | — | 9.63 MB | 7.85 MB |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, as reserved** (the same in the system allocator's size classes):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **505.5 KB** | 3.27 MB | **5.66 MB** | 1.48 MB | 2.89 MB | 2.44 MB | **1.99 MB** | **4.45 MB** | 16.73 MB | **4.49 MB** |
| forgo_lib_syntax_highlight (TextMate) | 769.9 KB | 3.27 MB | **5.66 MB** | 1.48 MB | 2.89 MB | 2.44 MB | 2.00 MB | **4.45 MB** | 16.73 MB | **4.49 MB** |
| syntect | 1.14 MB | **2.26 MB** | — | **579.5 KB** | **1.14 MB** | **2.26 MB** | 4.48 MB | 4.48 MB | **6.30 MB** | 10.50 MB |
| tree-sitter-highlight | 5.20 MB | 10.56 MB | 7.47 MB | 3.17 MB | 3.18 MB | 8.32 MB | 11.49 MB | — | 10.03 MB | 8.04 MB |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Threads

Each thread highlights its own copy of the input to HTML in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores.

**vec.rs:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **61.2** | **88.8** | **182** | **336** | **136** |
| forgo_lib_syntax_highlight (TextMate) | 30.0 | 46.4 | 77.5 | 134 | 63.9 |
| syntect | 0.388 | 0.597 | 0.551 | 0.980 | 3.09 |
| tree-sitter-highlight | 8.63 | 15.2 | 29.6 | 20.7 | 73.0 |

**server.go:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **18.7** | 33.5 | 45.6 | 87.8 | 97.0 |
| forgo_lib_syntax_highlight (TextMate) | **18.7** | **34.1** | **52.6** | **89.1** | **114** |
| syntect | 1.04 | 1.80 | 2.28 | 5.19 | 3.06 |
| tree-sitter-highlight | 11.1 | 19.8 | 38.6 | 64.8 | 40.5 |

## Editing

Each highlighter with a document open, as an editor keeps it (see `src/editing.rs`): forgo_lib_syntax_highlight's `Document`; syntect with each line's start state and scope operations kept, lines parsed again from an edit until one ends as before; tree-sitter's tree edited and parsed again incrementally, then its highlight query run over the lines on screen (as Helix, Zed and Neovim do; tree-sitter-highlight has no incremental API, and its locals and injections are left out). Lines are written as HTML with classes. Lower is better.

**Keystroke to repaint, p50 µs** (a character typed at a random place, then the 60 lines around it brought up to date and painted; the rest of the document is brought up to date between keystrokes, untimed. The median of up to 2,000 keystrokes (20,000 in full runs) or 1 s of them (5 s)):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **15.1** | 39.0 | **40.9** | 23.4 | **18.4** | 22.2 | **31.0** | **24.4** | 40,420 | 23,922 |
| forgo_lib_syntax_highlight (TextMate) | 15.8 | **38.8** | 41.0 | **23.0** | 19.6 | **21.8** | 32.8 | **24.4** | 40,528 | 23,621 |
| syntect | 160 | 223 | — | 173 | 84.5 | 104 | 111 | 108 | 444,258 | 992,834 |
| tree-sitter-highlight | 3,450 | 4,783 | 4,418 | 5,424 | 1,787 | 2,483 | 542 | — | **15,901** | **10,383** |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Keystroke to repaint, p99 µs** (the same, the 99th percentile):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **25.2** | 161 | 2,342 | 89.3 | **74.6** | 50.8 | **35.0** | 45.0 | 45,577 | 51,921 |
| forgo_lib_syntax_highlight (TextMate) | 31.3 | **139** | **1,804** | **44.2** | 86.0 | **45.5** | 47.9 | **44.8** | 46,815 | 29,780 |
| syntect | 754 | 2,921 | — | 585 | 260 | 632 | 148 | 589 | 627,529 | 2,670,787 |
| tree-sitter-highlight | 17,322 | 12,807 | 16,874 | 16,783 | 3,983 | 4,887 | 1,868 | — | **21,717** | **14,926** |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**A file opened, its first 60 lines painted, ms** (the document made from the whole text and its first screen painted, the grammar already loaded: what opening a file waits):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **0.295** | **0.796** | **0.386** | **0.194** | **0.290** | 0.915 | 1.15 | **1.16** | 40.9 | **24.0** |
| forgo_lib_syntax_highlight (TextMate) | 0.346 | 0.830 | 0.395 | 0.195 | 0.291 | **0.814** | **1.01** | 2.08 | 52.7 | **24.0** |
| syntect | 2.19 | 3.06 | — | 0.389 | 1.22 | 3.01 | 1.46 | 3.68 | 443 | 794 |
| tree-sitter-highlight | 9.44 | 18.2 | 14.5 | 6.35 | 7.17 | 25.7 | 20.3 | — | **30.1** | 24.4 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**An open document's memory** (the heap a document holds with every line highlighted, counted as the memory section counts (tree-sitter's C allocations included): the text, line states and highlighting, or the tree):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **844.3 KB** | **4.59 MB** | **5.47 MB** | **1.39 MB** | 2.82 MB | **2.96 MB** | **3.42 MB** | **4.97 MB** | 16.93 MB | **4.35 MB** |
| forgo_lib_syntax_highlight (TextMate) | 1.08 MB | **4.59 MB** | **5.47 MB** | **1.39 MB** | 2.82 MB | **2.96 MB** | 3.66 MB | **4.97 MB** | 16.93 MB | **4.35 MB** |
| syntect | 6.84 MB | 33.30 MB | — | 3.73 MB | 4.75 MB | 18.12 MB | 38.93 MB | 28.16 MB | **4.29 MB** | 8.63 MB |
| tree-sitter-highlight | 3.87 MB | 7.83 MB | 6.06 MB | 2.52 MB | **2.54 MB** | 5.81 MB | 9.19 MB | — | 7.06 MB | 5.46 MB |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Build time and binary size

Not measured in these runs.

## How this is measured

- **A fresh process per sample.** `report` runs the `measure` binary (system allocator) for timing and `measure-mem` (counting allocator) for memory, once per sample of one highlighter on one input; Shiki's samples run its driver (`other/shiki_driver.mjs`) under Node the same way. Within an input the highlighters' order rotates every round; each cell is the median of its samples (7 rounds; 1 for memory, 2 for latency, 3 for threads; fewer with `--quick`).
- **Each sample** warms up, sizes a batch of calls from the warm-up, and times the batch: about 100 ms then 250 ms; thread runs warm every thread for 300 ms, then count calls in a 1 s window.
- **Conditions.** Each section waits until the 1-minute load average is under 2 (1 for threads), and records the load, power source and CPU speed limit before and after. A Mac is kept awake with `caffeinate`.
- **Several runs.** The scoreboard needs three runs from one commit; a win must hold in every run. forgo_lib_syntax_highlight is also timed against itself: a spread over 3% makes the runs unpublishable.
- **The build.** A pinned toolchain (`rust-toolchain.toml`) and Cargo's release profile written out (`Cargo.toml`); `--profile release-lto` builds everything with fat LTO, to check the ranking doesn't depend on it.

The runs:

| Started (UTC) | Commit | Profile | Seconds | Load at start of each section |
|---|---|---|--:|---|
| 2026-12-17T05:07:25Z | `58311d9a9f2a` (uncommitted changes) | release, quick | 330 | html 9.3, cold 30.8, latency 32.6, memory 36.6, threads 31.6, edit 26.5, open 26.6, document 23.1 |


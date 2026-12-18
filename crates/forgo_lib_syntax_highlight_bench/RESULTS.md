# forgo_lib_syntax_highlight: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_syntax_highlight_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `e94f2077279f`.

**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.

## Scoreboard

forgo_lib_syntax_highlight against the best other highlighter on each measurement: 70 wins, 2 ties, 13 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_syntax_highlight | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Highlight to HTML, MB/s | vec.rs | 60.8 | 9.94 (tree-sitter-highlight) | **win** | +512% |  |
| Highlight to HTML, MB/s | jquery.js | 9.79 | 6.08 (tree-sitter-highlight) | **win** | +61% |  |
| Highlight to HTML, MB/s | scanner.ts | 11.7 | 8.20 (tree-sitter-highlight) | **win** | +43% |  |
| Highlight to HTML, MB/s | argparse.py | 18.4 | 9.40 (tree-sitter-highlight) | **win** | +96% |  |
| Highlight to HTML, MB/s | server.go | 17.5 | 10.8 (tree-sitter-highlight) | **win** | +61% |  |
| Highlight to HTML, MB/s | bootstrap.css | 11.5 | 9.22 (tree-sitter-highlight) | **win** | +25% |  |
| Highlight to HTML, MB/s | twitter.json | 82.3 | 18.3 (tree-sitter-highlight) | **win** | +351% |  |
| Highlight to HTML, MB/s | RELEASES.md | 17.5 | 4.10 (Shiki) | **win** | +327% |  |
| Highlight to HTML, MB/s | jquery.min.js | 2.02 | 2.03 (tree-sitter-highlight) | tie | -0% | a line of 87 KB: JavaScript's grammar asks at many places whether an arrow function follows, its look-ahead reading on through the line (near linear since A2, at a third of the speed of jQuery's 10,000 lines); tree-sitter parses the line once |
| Highlight to HTML, MB/s | bootstrap.min.css | 8.96 | 8.40 (tree-sitter-highlight) | **win** | +7% |  |
| First highlight in a new process, ms | vec.rs | 0.198 | 14.7 (tree-sitter-highlight) | **win** | +7330% |  |
| First highlight in a new process, ms | jquery.js | 5.81 | 11.5 (tree-sitter-highlight) | **win** | +98% |  |
| First highlight in a new process, ms | scanner.ts | 4.58 | 16.1 (tree-sitter-highlight) | **win** | +251% |  |
| First highlight in a new process, ms | argparse.py | 1.31 | 5.94 (tree-sitter-highlight) | **win** | +354% |  |
| First highlight in a new process, ms | server.go | 1.43 | 1.67 (tree-sitter-highlight) | **win** | +17% |  |
| First highlight in a new process, ms | bootstrap.css | 1.98 | 0.717 (tree-sitter-highlight) | loss | -64% | a TextMate grammar is read from its JSON and its rules built on first use (its patterns are stored compiled), with the grammars it includes; tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | twitter.json | 0.209 | 0.221 (tree-sitter-highlight) | **win** | +6% |  |
| First highlight in a new process, ms | RELEASES.md | 24.1 | 43.1 (syntect) | **win** | +79% |  |
| First highlight in a new process, ms | jquery.min.js | 3.43 | 2.30 (syntect) | loss | -33% | its first 2 KB is one line, the licence comment: syntect compiles its regexes as it first meets them, so a comment needs few; JavaScript's grammar is read and its rules built whole on first use (its patterns are stored compiled) |
| First highlight in a new process, ms | bootstrap.min.css | 0.996 | 0.626 (tree-sitter-highlight) | loss | -37% | a TextMate grammar is read from its JSON and its rules built on first use (its patterns are stored compiled), with the grammars it includes; tree-sitter's parsers are compiled C tables, ready at once |
| Latency, p99 µs | Rust 1 KB | 54.2 | 303 (tree-sitter-highlight) | **win** | +459% |  |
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
| Peak heap, per highlight | jquery.min.js | 15.25 MB | 6.30 MB (syntect) | loss | -59% | a line of 87 KB: the regex VM's backtracking stack grows with the text a pattern loops over (15 MB at its height here, 32 bytes for each step it may undo; let go of after the line) |
| Peak heap, per highlight | bootstrap.min.css | 4.42 MB | 7.85 MB (tree-sitter-highlight) | **win** | +78% |  |
| Threads: MB/s in total | vec.rs × 8 | 361 | 73.4 (tree-sitter-highlight) | **win** | +392% |  |
| Threads: MB/s in total | vec.rs × 12 | 450 | 77.8 (tree-sitter-highlight) | **win** | +478% |  |
| Threads: MB/s in total | server.go × 8 | 24.9 | 15.4 (tree-sitter-highlight) | **win** | +62% |  |
| Threads: MB/s in total | server.go × 12 | 47.8 | 36.5 (tree-sitter-highlight) | **win** | +31% |  |
| Keystroke to repaint, p50 µs | vec.rs | 15.3 | 158 (syntect) | **win** | +933% |  |
| Keystroke to repaint, p50 µs | jquery.js | 44.0 | 219 (syntect) | **win** | +397% |  |
| Keystroke to repaint, p50 µs | scanner.ts | 47.1 | 1,823 (tree-sitter-highlight) | **win** | +3772% |  |
| Keystroke to repaint, p50 µs | argparse.py | 23.9 | 178 (syntect) | **win** | +645% |  |
| Keystroke to repaint, p50 µs | server.go | 19.0 | 88.2 (syntect) | **win** | +363% |  |
| Keystroke to repaint, p50 µs | bootstrap.css | 23.8 | 106 (syntect) | **win** | +344% |  |
| Keystroke to repaint, p50 µs | twitter.json | 32.3 | 119 (syntect) | **win** | +267% |  |
| Keystroke to repaint, p50 µs | RELEASES.md | 25.4 | 106 (syntect) | **win** | +319% |  |
| Keystroke to repaint, p50 µs | jquery.min.js | 41,194 | 16,255 (tree-sitter-highlight) | loss | -61% | a line of 87 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before |
| Keystroke to repaint, p50 µs | bootstrap.min.css | 23,610 | 10,542 (tree-sitter-highlight) | loss | -55% | a line of 233 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before |
| Keystroke to repaint, p99 µs | vec.rs | 47.6 | 396 (syntect) | **win** | +732% |  |
| Keystroke to repaint, p99 µs | jquery.js | 255 | 13,361 (syntect) | **win** | +5134% |  |
| Keystroke to repaint, p99 µs | scanner.ts | 17,616 | 76,741 (tree-sitter-highlight) | **win** | +336% |  |
| Keystroke to repaint, p99 µs | argparse.py | 107 | 15,175 (syntect) | **win** | +14110% |  |
| Keystroke to repaint, p99 µs | server.go | 94.2 | 3,229 (syntect) | **win** | +3326% |  |
| Keystroke to repaint, p99 µs | bootstrap.css | 86.3 | 1,058 (syntect) | **win** | +1125% |  |
| Keystroke to repaint, p99 µs | twitter.json | 120 | 4,388 (syntect) | **win** | +3544% |  |
| Keystroke to repaint, p99 µs | RELEASES.md | 56.5 | 596 (syntect) | **win** | +955% |  |
| Keystroke to repaint, p99 µs | jquery.min.js | 48,466 | 20,267 (tree-sitter-highlight) | loss | -58% | a line of 87 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before |
| Keystroke to repaint, p99 µs | bootstrap.min.css | 25,675 | 11,301 (tree-sitter-highlight) | loss | -56% | a line of 233 KB: a line is the unit of highlighting (its end state is kept, as VS Code keeps it), so a keystroke in it highlights the whole line again; tree-sitter parses again only around the edit. Planned: the tokenizer's state kept at points along a long line, so an edit is highlighted again from the point before it until a point ends as before |
| A file opened, its first 60 lines painted, ms | vec.rs | 0.284 | 2.25 (syntect) | **win** | +693% |  |
| A file opened, its first 60 lines painted, ms | jquery.js | 0.809 | 3.14 (syntect) | **win** | +289% |  |
| A file opened, its first 60 lines painted, ms | scanner.ts | 0.390 | 13.7 (tree-sitter-highlight) | **win** | +3419% |  |
| A file opened, its first 60 lines painted, ms | argparse.py | 0.188 | 0.404 (syntect) | **win** | +115% |  |
| A file opened, its first 60 lines painted, ms | server.go | 0.300 | 1.19 (syntect) | **win** | +299% |  |
| A file opened, its first 60 lines painted, ms | bootstrap.css | 0.731 | 2.96 (syntect) | **win** | +305% |  |
| A file opened, its first 60 lines painted, ms | twitter.json | 0.821 | 1.22 (syntect) | **win** | +49% |  |
| A file opened, its first 60 lines painted, ms | RELEASES.md | 1.18 | 3.58 (syntect) | **win** | +202% |  |
| A file opened, its first 60 lines painted, ms | jquery.min.js | 43.4 | 30.9 (tree-sitter-highlight) | loss | -29% | the first screen holds a line of 87 KB, highlighted whole before it's painted; tree-sitter parses the file once and queries what's on screen. Planned: a long line highlighted as far as the screen shows, the rest between frames |
| A file opened, its first 60 lines painted, ms | bootstrap.min.css | 25.2 | 26.0 (tree-sitter-highlight) | **win** | +3% |  |
| An open document's memory | vec.rs | 844.3 KB | 3.87 MB (tree-sitter-highlight) | **win** | +359% |  |
| An open document's memory | jquery.js | 2.96 MB | 7.83 MB (tree-sitter-highlight) | **win** | +165% |  |
| An open document's memory | scanner.ts | 1.33 MB | 6.06 MB (tree-sitter-highlight) | **win** | +355% |  |
| An open document's memory | argparse.py | 1.05 MB | 2.52 MB (tree-sitter-highlight) | **win** | +141% |  |
| An open document's memory | server.go | 1.60 MB | 2.54 MB (tree-sitter-highlight) | **win** | +59% |  |
| An open document's memory | bootstrap.css | 2.71 MB | 5.81 MB (tree-sitter-highlight) | **win** | +115% |  |
| An open document's memory | twitter.json | 3.42 MB | 9.19 MB (tree-sitter-highlight) | **win** | +168% |  |
| An open document's memory | RELEASES.md | 4.65 MB | 28.16 MB (syntect) | **win** | +506% |  |
| An open document's memory | jquery.min.js | 1.42 MB | 4.29 MB (syntect) | **win** | +202% |  |
| An open document's memory | bootstrap.min.css | 1.01 MB | 5.46 MB (tree-sitter-highlight) | **win** | +440% |  |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-12-17T05:45:24Z: a quick run
- 2026-12-17T05:45:24Z: html started at load 8.1 (over 2)
- 2026-12-17T05:45:24Z: cold started at load 17.5 (over 2)
- 2026-12-17T05:45:24Z: latency started at load 17.0 (over 2)
- 2026-12-17T05:45:24Z: memory started at load 14.3 (over 2)
- 2026-12-17T05:45:24Z: threads started at load 12.5 (over 1)
- 2026-12-17T05:45:24Z: edit started at load 19.8 (over 2)
- 2026-12-17T05:45:24Z: open started at load 20.9 (over 2)
- 2026-12-17T05:45:24Z: document started at load 17.0 (over 2)
- 2026-12-17T05:45:24Z: forgo timed against itself differs by 3.2% on jquery.min.js
- 2026-12-17T05:45:24Z: forgo timed against itself differs by 7.0% on bootstrap.min.css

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
| forgo_lib_syntax_highlight | 60.8 | 9.79 | 11.7 | **18.4** | **17.5** | 11.5 | 82.3 | 17.5 | 2.02 | 8.96 |
| forgo_lib_syntax_highlight (again) | **61.7** | **10.0** | **11.8** | 18.3 | 17.3 | 11.5 | **82.5** | 17.5 | 1.95 | 8.33 |
| forgo_lib_syntax_highlight (TextMate) | 29.1 | 9.94 | 11.0 | 18.3 | 17.3 | **11.8** | 27.5 | **17.6** | 1.26 | **9.00** |
| syntect | 0.486 | 0.437 | — | 0.498 | 1.11 | 0.742 | 5.97 | 1.18 | 0.163 | 0.270 |
| tree-sitter-highlight | 9.94 | 6.08 | 8.20 | 9.40 | 10.8 | 9.22 | 18.3 | — | **2.03** | 8.40 |
| Shiki | 1.63 | 0.661 | 0.695 | 1.13 | 1.09 | 0.368 | 5.13 | 4.10 | 0.150 | 0.453 |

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
| forgo_lib_syntax_highlight | **0.198** | **5.81** | **4.58** | **1.31** | **1.43** | 1.98 | **0.209** | 24.1 | 3.43 | 0.996 |
| forgo_lib_syntax_highlight (TextMate) | 2.67 | 7.13 | 5.97 | 2.98 | 3.06 | 3.74 | 2.52 | **23.9** | 4.75 | 2.71 |
| syntect | 15.5 | 30.4 | — | 9.95 | 13.5 | 29.7 | 2.50 | 43.1 | **2.30** | 10.5 |
| tree-sitter-highlight | 14.7 | 11.5 | 16.1 | 5.94 | 1.67 | **0.717** | 0.221 | — | 11.2 | **0.626** |
| Shiki | 64.9 | 173 | 139 | 65.5 | 82.6 | 106 | 63.3 | 70.8 | 86.1 | 70.0 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Latency

Single highlights of a 1 KB Rust module to HTML, each timed on its own: µs at each percentile of 5,000 calls, and the first call in a fresh process (cold). Lower is better.

| Highlighter | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 250 | 46.8 | 47.7 | 54.2 | 88.6 |
| forgo_lib_syntax_highlight (TextMate) | 2,995 | 84.1 | 87.8 | 117 | 188 |
| syntect | 26,141 | 1,963 | 2,066 | 2,200 | 3,413 |
| tree-sitter-highlight | 14,913 | 177 | 198 | 303 | 502 |
| Shiki | 17,326 | 1,342 | 1,466 | 2,504 | 4,231 |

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
| forgo_lib_syntax_highlight | **504.6 KB** | 3.14 MB | **5.40 MB** | 1.38 MB | 2.59 MB | 2.38 MB | **1.99 MB** | **4.40 MB** | 15.25 MB | **4.42 MB** |
| forgo_lib_syntax_highlight (TextMate) | 746.6 KB | 3.14 MB | **5.40 MB** | 1.38 MB | 2.59 MB | 2.38 MB | 2.00 MB | **4.40 MB** | 15.25 MB | **4.42 MB** |
| syntect | 1.13 MB | **2.26 MB** | — | **577.2 KB** | **1.14 MB** | **2.25 MB** | 4.48 MB | 4.48 MB | **6.30 MB** | 10.49 MB |
| tree-sitter-highlight | 4.99 MB | 10.12 MB | 7.18 MB | 3.06 MB | 3.05 MB | 8.09 MB | 11.12 MB | — | 9.63 MB | 7.85 MB |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, as reserved** (the same in the system allocator's size classes):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **505.5 KB** | 3.27 MB | **5.66 MB** | 1.48 MB | 2.89 MB | 2.44 MB | **1.99 MB** | **4.45 MB** | 15.34 MB | **4.49 MB** |
| forgo_lib_syntax_highlight (TextMate) | 769.9 KB | 3.27 MB | **5.66 MB** | 1.48 MB | 2.89 MB | 2.44 MB | 2.00 MB | **4.45 MB** | 15.34 MB | **4.49 MB** |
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
| forgo_lib_syntax_highlight | **63.0** | **116** | **239** | **361** | **450** |
| forgo_lib_syntax_highlight (TextMate) | 30.3 | 51.7 | 104 | 143 | 166 |
| syntect | 0.483 | 0.896 | 1.64 | 3.30 | 3.38 |
| tree-sitter-highlight | 11.0 | 19.0 | 33.6 | 73.4 | 77.8 |

**server.go:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **18.2** | **29.1** | 13.3 | 24.9 | **47.8** |
| forgo_lib_syntax_highlight (TextMate) | 14.3 | 28.2 | **63.5** | **40.4** | 45.2 |
| syntect | 0.992 | 1.05 | 0.764 | 4.50 | 3.36 |
| tree-sitter-highlight | 9.34 | 16.4 | 11.9 | 15.4 | 36.5 |

## Editing

Each highlighter with a document open, as an editor keeps it (see `src/editing.rs`): forgo_lib_syntax_highlight with forgo_lib_code's `Document`; syntect with each line's start state and scope operations kept, lines parsed again from an edit until one ends as before; tree-sitter's tree edited and parsed again incrementally, then its highlight query run over the lines on screen (as Helix, Zed and Neovim do; tree-sitter-highlight has no incremental API, and its locals and injections are left out). Lines are written as HTML with classes. Lower is better.

**Keystroke to repaint, p50 µs** (a character typed at a random place, then the 60 lines around it brought up to date and painted; the rest of the document is brought up to date between keystrokes, untimed. The median of up to 2,000 keystrokes (20,000 in full runs) or 1 s of them (5 s)):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **15.3** | 44.0 | **47.1** | 23.9 | 19.0 | 23.8 | **32.3** | 25.4 | 41,194 | 23,610 |
| forgo_lib_syntax_highlight (TextMate) | 16.0 | **42.1** | 47.6 | **23.7** | **18.7** | **23.5** | 33.9 | **25.2** | 41,913 | 23,440 |
| syntect | 158 | 219 | — | 178 | 88.2 | 106 | 119 | 106 | 463,329 | 800,071 |
| tree-sitter-highlight | 3,612 | 2,289 | 1,823 | 4,388 | 1,415 | 1,780 | 496 | — | **16,255** | **10,542** |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Keystroke to repaint, p99 µs** (the same, the 99th percentile):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 47.6 | 255 | 17,616 | 107 | 94.2 | **86.3** | 120 | 56.5 | 48,466 | 25,675 |
| forgo_lib_syntax_highlight (TextMate) | **36.6** | **216** | **10,023** | **55.8** | **73.8** | 108 | **104** | **51.5** | 47,874 | 26,108 |
| syntect | 396 | 13,361 | — | 15,175 | 3,229 | 1,058 | 4,388 | 596 | 678,209 | 908,960 |
| tree-sitter-highlight | 37,401 | 89,694 | 76,741 | 101,997 | 66,162 | 27,336 | 4,610 | — | **20,267** | **11,301** |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**A file opened, its first 60 lines painted, ms** (the document made from the whole text and its first screen painted, the grammar already loaded: what opening a file waits):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **0.284** | **0.809** | 0.390 | 0.188 | 0.300 | **0.731** | **0.821** | **1.18** | 43.4 | 25.2 |
| forgo_lib_syntax_highlight (TextMate) | 0.317 | 0.811 | **0.381** | **0.185** | **0.282** | 0.739 | 0.915 | **1.18** | 42.5 | **25.1** |
| syntect | 2.25 | 3.14 | — | 0.404 | 1.19 | 2.96 | 1.22 | 3.58 | 450 | 813 |
| tree-sitter-highlight | 9.69 | 19.3 | 13.7 | 6.57 | 7.15 | 17.6 | 18.0 | — | **30.9** | 26.0 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**An open document's memory** (the heap a document holds with every line highlighted, after two others were opened and dropped (so what a highlighter makes lazily and shares between documents isn't counted against one), counted as the memory section counts (tree-sitter's C allocations included): the text, line states and highlighting, or the tree):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **844.3 KB** | **2.96 MB** | **1.33 MB** | **1.05 MB** | **1.60 MB** | **2.71 MB** | **3.42 MB** | **4.65 MB** | **1.42 MB** | **1.01 MB** |
| forgo_lib_syntax_highlight (TextMate) | 908.5 KB | **2.96 MB** | **1.33 MB** | **1.05 MB** | **1.60 MB** | **2.71 MB** | 3.66 MB | **4.65 MB** | **1.42 MB** | **1.01 MB** |
| syntect | 6.84 MB | 33.30 MB | — | 3.73 MB | 4.75 MB | 18.12 MB | 38.93 MB | 28.16 MB | 4.29 MB | 8.63 MB |
| tree-sitter-highlight | 3.87 MB | 7.83 MB | 6.06 MB | 2.52 MB | 2.54 MB | 5.81 MB | 9.19 MB | — | 7.06 MB | 5.46 MB |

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
| 2026-12-17T05:45:24Z | `e94f2077279f` | release, quick | 287 | html 8.1, cold 17.5, latency 17.0, memory 14.3, threads 12.5, edit 19.8, open 20.9, document 17.0 |


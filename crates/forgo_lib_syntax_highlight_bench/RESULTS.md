# forgo_lib_syntax_highlight: how it compares

Rendered by `cargo run --release --bin report -- render` in `crates/forgo_lib_syntax_highlight_bench` from 1 saved run ([`results/`](results)), on Mac14,6 (8 performance and 4 efficiency cores, 32 GiB), rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, commit `54804baf2a5d`.

**A quick run**: fewer rounds and shorter windows, on a machine that was in use. The numbers show the shape of the comparison; the published scoreboard needs strict runs on a quiet machine.

## Scoreboard

forgo_lib_syntax_highlight against the best other highlighter on each measurement: 24 wins, 2 ties, 21 losses. A win is at least 3% better in every run; a loss at least 3% worse in the median run; anything between is a tie. Every tie and loss says why.

| Metric | Input | forgo_lib_syntax_highlight | Best other | Result | Margin | Why |
|---|---|--:|---|---|--:|---|
| Highlight to HTML, MB/s | vec.rs | 60.1 | 10.3 (tree-sitter-highlight) | **win** | +485% |  |
| Highlight to HTML, MB/s | jquery.js | 9.34 | 5.93 (tree-sitter-highlight) | **win** | +57% |  |
| Highlight to HTML, MB/s | scanner.ts | 11.0 | 7.62 (tree-sitter-highlight) | **win** | +44% |  |
| Highlight to HTML, MB/s | argparse.py | 17.2 | 9.12 (tree-sitter-highlight) | **win** | +89% |  |
| Highlight to HTML, MB/s | server.go | 16.8 | 10.3 (tree-sitter-highlight) | **win** | +62% |  |
| Highlight to HTML, MB/s | bootstrap.css | 11.1 | 8.86 (tree-sitter-highlight) | **win** | +25% |  |
| Highlight to HTML, MB/s | twitter.json | 81.6 | 17.0 (tree-sitter-highlight) | **win** | +380% |  |
| Highlight to HTML, MB/s | RELEASES.md | 16.8 | 4.27 (Shiki) | **win** | +294% |  |
| Highlight to HTML, MB/s | jquery.min.js | 1.90 | 2.12 (tree-sitter-highlight) | loss | -10% | a line of 87 KB: JavaScript's grammar asks at many places whether an arrow function follows, its look-ahead reading on through the line (near linear since A2, at a third of the speed of jQuery's 10,000 lines); tree-sitter parses the line once |
| Highlight to HTML, MB/s | bootstrap.min.css | 9.11 | 8.31 (tree-sitter-highlight) | **win** | +10% |  |
| First highlight in a new process, ms | vec.rs | 0.256 | 14.9 (tree-sitter-highlight) | **win** | +5708% |  |
| First highlight in a new process, ms | jquery.js | 6.09 | 12.0 (tree-sitter-highlight) | **win** | +96% |  |
| First highlight in a new process, ms | scanner.ts | 4.92 | 16.7 (tree-sitter-highlight) | **win** | +240% |  |
| First highlight in a new process, ms | argparse.py | 1.35 | 6.03 (tree-sitter-highlight) | **win** | +346% |  |
| First highlight in a new process, ms | server.go | 1.53 | 1.76 (tree-sitter-highlight) | **win** | +15% |  |
| First highlight in a new process, ms | bootstrap.css | 2.07 | 0.805 (tree-sitter-highlight) | loss | -61% | a TextMate grammar is read from its JSON and its rules built on first use (its patterns are stored compiled), with the grammars it includes; tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | twitter.json | 0.228 | 0.230 (tree-sitter-highlight) | tie | +1% | JSON has a fast lexer, so no grammar is read: the time is the first lookup making the list of the 72 languages (0.1 ms) and the theme read from its JSON for the inline styles (0.08 ms); tree-sitter writes classes and has no theme |
| First highlight in a new process, ms | RELEASES.md | 30.0 | 46.2 (syntect) | **win** | +54% |  |
| First highlight in a new process, ms | jquery.min.js | 3.43 | 2.41 (syntect) | loss | -30% | a TextMate grammar is read from its JSON and its rules built on first use (its patterns are stored compiled), with the grammars it includes; tree-sitter's parsers are compiled C tables, ready at once |
| First highlight in a new process, ms | bootstrap.min.css | 1.12 | 0.637 (tree-sitter-highlight) | loss | -43% | a TextMate grammar is read from its JSON and its rules built on first use (its patterns are stored compiled), with the grammars it includes; tree-sitter's parsers are compiled C tables, ready at once |
| Latency, p99 µs | Rust 1 KB | 67.2 | 242 (tree-sitter-highlight) | **win** | +260% |  |
| Allocations, per highlight | vec.rs | 62 | 19 (tree-sitter-highlight) | loss | -69% | Rust has a fast lexer: what's counted is the HTML, one string grown as it's written (by doubling), and the style of each scope met, made once |
| Allocations, per highlight | jquery.js | 20,771 | 817 (tree-sitter-highlight) | loss | -96% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | scanner.ts | 30,198 | 285 (tree-sitter-highlight) | loss | -99% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | argparse.py | 5,318 | 17 (tree-sitter-highlight) | loss | -100% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | server.go | 16,347 | 17 (tree-sitter-highlight) | loss | -100% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | bootstrap.css | 13,904 | 21 (tree-sitter-highlight) | loss | -100% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | twitter.json | 68 | 21 (tree-sitter-highlight) | loss | -69% | JSON has a fast lexer: what's counted is the HTML, one string grown as it's written (by doubling), and the style of each scope met, made once |
| Allocations, per highlight | RELEASES.md | 31,482 | 2,563,941 (syntect) | **win** | +8044% |  |
| Allocations, per highlight | jquery.min.js | 17,808 | 801 (tree-sitter-highlight) | loss | -96% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Allocations, per highlight | bootstrap.min.css | 11,135 | 17 (tree-sitter-highlight) | loss | -100% | a TextMate grammar's rule stack has a frame for each begin rule entered (as vscode-textmate's has), and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some; syntect's scope stacks are fixed-size values, and tree-sitter's highlight events carry indexes |
| Peak heap, per highlight | vec.rs | 504.6 KB | 1.13 MB (syntect) | **win** | +125% |  |
| Peak heap, per highlight | jquery.js | 3.14 MB | 2.26 MB (syntect) | loss | -28% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | scanner.ts | 5.40 MB | 1.36 MB (tree-sitter-highlight) | loss | -75% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | argparse.py | 1.38 MB | 577.2 KB (syntect) | loss | -58% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | server.go | 2.59 MB | 671.9 KB (tree-sitter-highlight) | loss | -74% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | bootstrap.css | 2.38 MB | 2.25 MB (syntect) | loss | -5% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | twitter.json | 1.99 MB | 2.69 MB (tree-sitter-highlight) | **win** | +35% |  |
| Peak heap, per highlight | RELEASES.md | 4.40 MB | 4.48 MB (syntect) | tie | +2% | the HTML with inline styles (`style="color:#…"` on every token, and every scope's span) is larger than tree-sitter's classes, and grows by doubling; and a context's automaton is made at its 256th scan, so the measured highlight (the second) still makes some (a third peaks at about half) |
| Peak heap, per highlight | jquery.min.js | 16.63 MB | 2.64 MB (tree-sitter-highlight) | loss | -84% | a line of 87 KB: the regex VM's backtracking stack grows with the text a pattern loops over (19 MB at its height here, 32 bytes for each step it may undo) |
| Peak heap, per highlight | bootstrap.min.css | 4.42 MB | 2.63 MB (tree-sitter-highlight) | loss | -41% | a line of 233 KB is tokenized at once: its 50,000 tokens are held together (1.6 MB), besides the HTML with inline styles |
| Threads: MB/s in total | vec.rs × 8 | 404 | 57.3 (tree-sitter-highlight) | **win** | +606% |  |
| Threads: MB/s in total | vec.rs × 12 | 457 | 71.7 (tree-sitter-highlight) | **win** | +538% |  |
| Threads: MB/s in total | server.go × 8 | 77.7 | 63.0 (tree-sitter-highlight) | **win** | +23% |  |
| Threads: MB/s in total | server.go × 12 | 111 | 75.2 (tree-sitter-highlight) | **win** | +47% |  |
| Clean release build, s | clean build | 4.10 s | 5.60 s (tree-sitter-highlight) | **win** | +37% |  |
| Binary size (fat LTO, stripped) | binary | 7.56 MB | 1.90 MB (syntect) | loss | -75% | the default build embeds every grammar (4.9 MB of JSON, and their patterns compiled, 2 MB) for 72 languages; the other probes have a few languages, or syntect's packed definitions; features keep only the languages a program wants |

**Not yet publishable:**

- 1 run(s); publishing needs 3
- 2026-12-17T03:35:12Z: a quick run
- 2026-12-17T03:35:12Z: html started at load 10.2 (over 2)
- 2026-12-17T03:35:12Z: cold started at load 15.5 (over 2)
- 2026-12-17T03:35:12Z: latency started at load 14.7 (over 2)
- 2026-12-17T03:35:12Z: memory started at load 11.5 (over 2)
- 2026-12-17T03:35:12Z: threads started at load 10.3 (over 1)
- 2026-12-17T03:35:12Z: build started at load 6.9 (over 2)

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
| forgo_lib_syntax_highlight | **60.1** | 9.34 | **11.0** | **17.2** | **16.8** | 11.1 | **81.6** | 16.8 | 1.90 | **9.11** |
| forgo_lib_syntax_highlight (again) | 60.0 | **9.54** | **11.0** | 16.7 | **16.8** | 11.1 | 80.4 | 17.0 | 1.91 | 8.95 |
| forgo_lib_syntax_highlight (TextMate) | 28.6 | 9.46 | **11.0** | **17.2** | 16.7 | **11.2** | 26.5 | **17.2** | 1.87 | 8.98 |
| syntect | 0.502 | 0.424 | — | 0.483 | 1.07 | 0.702 | 5.92 | 1.15 | 0.185 | 0.272 |
| tree-sitter-highlight | 10.3 | 5.93 | 7.62 | 9.12 | 10.3 | 8.86 | 17.0 | — | **2.12** | 8.31 |
| Shiki | 1.55 | 0.635 | 0.653 | 1.13 | 1.06 | 0.345 | 4.86 | 4.27 | 0.147 | 0.459 |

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
- **jquery.min.js** (javascript, 87.5 KB): jQuery 3.7.1, minified: a line of 87 KB
- **bootstrap.min.css** (css, 232.8 KB): Bootstrap 5.3.3's stylesheet, minified: a line of 233 KB

## First highlight in a new process

Milliseconds from nothing loaded to the HTML of the input's first 2 KB, in a fresh process: what a command-line tool, or a page's first code block, waits. Grammars, syntax sets, queries and (for Shiki) its modules and WebAssembly load in this time. Lower is better.

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **0.256** | **6.09** | **4.92** | **1.35** | **1.53** | 2.07 | **0.228** | 30.0 | 3.43 | 1.12 |
| forgo_lib_syntax_highlight (TextMate) | 2.77 | 7.74 | 6.33 | 3.12 | 3.35 | 3.91 | 2.59 | **27.9** | 5.04 | 2.89 |
| syntect | 16.5 | 33.4 | — | 10.6 | 14.2 | 32.1 | 2.72 | 46.2 | **2.41** | 10.9 |
| tree-sitter-highlight | 14.9 | 12.0 | 16.7 | 6.03 | 1.76 | **0.805** | 0.230 | — | 11.5 | **0.637** |
| Shiki | 69.6 | 194 | 146 | 73.7 | 86.7 | 117 | 71.8 | 87.3 | 94.9 | 83.3 |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Latency

Single highlights of a 1 KB Rust module to HTML, each timed on its own: µs at each percentile of 5,000 calls, and the first call in a fresh process (cold). Lower is better.

| Highlighter | cold | p50 | p90 | p99 | p99.9 |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 269 | 48.9 | 52.8 | 67.2 | 157 |
| forgo_lib_syntax_highlight (TextMate) | 3,106 | 86.8 | 93.0 | 121 | 158 |
| syntect | 27,849 | 1,965 | 2,130 | 2,543 | 4,263 |
| tree-sitter-highlight | 14,409 | 176 | 184 | 242 | 479 |
| Shiki | 17,143 | 1,293 | 1,382 | 1,579 | 2,093 |

## Memory

Counted by a separate binary with a counting allocator (the timed ones use the system allocator as it is), for one highlight after a first one (so grammars loaded once aren't counted). Shiki, under Node, isn't counted. Lower is better.

**Allocations, per highlight** (including reallocations):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 62 | 20,771 | 30,198 | 5,318 | 16,347 | 13,904 | 68 | 31,482 | 17,808 | 11,135 |
| forgo_lib_syntax_highlight (TextMate) | 1,155 | 20,769 | 30,196 | 5,316 | 16,345 | 13,902 | 3,787 | **31,480** | 17,806 | 11,133 |
| syntect | 1,163,018 | 2,710,760 | — | 968,174 | 608,609 | 2,076,497 | 1,195,706 | 2,563,941 | 1,523,605 | 782,700 |
| tree-sitter-highlight | **19** | **817** | **285** | **17** | **17** | **21** | **21** | — | **801** | **17** |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, per highlight** (the most held at once, in bytes requested, the HTML included):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **504.6 KB** | 3.14 MB | 5.40 MB | 1.38 MB | 2.59 MB | 2.38 MB | **1.99 MB** | **4.40 MB** | 16.63 MB | 4.42 MB |
| forgo_lib_syntax_highlight (TextMate) | 746.6 KB | 3.14 MB | 5.40 MB | 1.38 MB | 2.59 MB | 2.38 MB | 2.00 MB | **4.40 MB** | 16.63 MB | 4.42 MB |
| syntect | 1.13 MB | **2.26 MB** | — | **577.2 KB** | 1.14 MB | **2.25 MB** | 4.48 MB | 4.48 MB | 6.30 MB | 10.49 MB |
| tree-sitter-highlight | 1.34 MB | 2.70 MB | **1.36 MB** | 671.9 KB | **671.9 KB** | 2.69 MB | 2.69 MB | — | **2.64 MB** | **2.63 MB** |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

**Peak heap, as reserved** (the same in the system allocator's size classes):

| Crate | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | bootstrap.css | twitter.json | RELEASES.md | jquery.min.js | bootstrap.min.css |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **505.5 KB** | 3.27 MB | 5.66 MB | 1.48 MB | 2.89 MB | 2.44 MB | **1.99 MB** | **4.45 MB** | 16.73 MB | 4.49 MB |
| forgo_lib_syntax_highlight (TextMate) | 769.9 KB | 3.27 MB | 5.66 MB | 1.48 MB | 2.89 MB | 2.44 MB | 2.00 MB | **4.45 MB** | 16.73 MB | 4.49 MB |
| syntect | 1.14 MB | **2.26 MB** | — | **579.5 KB** | 1.14 MB | **2.26 MB** | 4.48 MB | 4.48 MB | 6.30 MB | 10.50 MB |
| tree-sitter-highlight | 1.34 MB | 2.70 MB | **1.36 MB** | 672.3 KB | **672.3 KB** | 2.69 MB | 2.69 MB | — | **2.64 MB** | **2.63 MB** |

No number:

- syntect: doesn't have the language
- tree-sitter-highlight: doesn't have the language

## Threads

Each thread highlights its own copy of the input to HTML in a loop; MB/s summed over the threads, higher is better. This machine has 8 performance and 4 efficiency cores.

**vec.rs:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | **62.1** | **125** | **245** | **404** | **457** |
| forgo_lib_syntax_highlight (TextMate) | 31.2 | 59.0 | 109 | 154 | 165 |
| syntect | 0.503 | 0.976 | 1.80 | 2.58 | 3.22 |
| tree-sitter-highlight | 11.2 | 21.5 | 39.1 | 57.3 | 71.7 |

**server.go:**

| Crate | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|---|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 18.4 | **33.7** | 55.7 | 77.7 | 111 |
| forgo_lib_syntax_highlight (TextMate) | **18.7** | 30.8 | **57.1** | **78.6** | **115** |
| syntect | 1.04 | 1.69 | 2.63 | 5.37 | 5.73 |
| tree-sitter-highlight | 11.2 | 19.9 | 33.4 | 63.0 | 75.2 |

## Build time and binary size

A small program per highlighter (read a file, highlight it as Rust to HTML, print the length), with the crate's default features and the versions in this crate's lockfile, built from a clean target directory. Seconds of wall time, lower is better: release (median of 1), release with one job (`-j1`), `cargo check`, and a debug build. Sizes are of the stripped release binary with fat LTO and one codegen unit, and with `opt-level = "z"`, minus the same program with the standard library only.

| Highlighter | release | release, `-j1` | check | debug | size | size, `opt-level = "z"` |
|---|--:|--:|--:|--:|--:|--:|
| forgo_lib_syntax_highlight | 4.10 s | 16.3 s | 1.50 s | 2.78 s | 7.56 MB | 7.32 MB |
| syntect | 6.63 s | 44.2 s | 3.46 s | 4.21 s | 1.90 MB | 1.43 MB |
| tree-sitter-highlight | 5.60 s | 25.9 s | 2.29 s | 2.82 s | 2.45 MB | 2.06 MB |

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
| 2026-12-17T03:35:12Z | `54804baf2a5d` | release, quick | 353 | html 10.2, cold 15.5, latency 14.7, memory 11.5, threads 10.3, build 6.9, size 6.9 |


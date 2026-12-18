# forgo_lib_syntax_highlight_bench

Compares forgo_lib_syntax_highlight with the other syntax highlighters:
the report in [RESULTS.md](RESULTS.md), rendered from the saved runs in
[`results/`](results). It isn't part of the root workspace: it has its own
`[workspace]`, `Cargo.lock` and pinned toolchain (`rust-toolchain.toml`),
so the crates it compares against never enter the main lockfile.

```bash
cd crates/forgo_lib_syntax_highlight_bench
scripts/fetch-inputs.sh                                 # the source files, once
other/setup.sh                                          # Shiki (npm, into target/other), once
cargo build --release --bins                            # the report runs the other binaries
cargo run --release --bin report -- run                 # measure: target/runs/<time>.json
cargo run --release --bin report -- render results/*.json > RESULTS.md
cargo run --release --bin quick                         # a quick table of speed to HTML
cargo test --release                                    # the harness itself
```

`report -- --quick` measures with fewer rounds and prints the report
straight away; `--only html,cold` runs some sections; `--no-wait`
measures without waiting for a quiet machine (such runs can't be
published). `ab` compares two builds of `measure` (see
[forgo_bench_harness](../forgo_bench_harness)). Without Shiki installed,
the report measures the rest.

## The highlighters

| Highlighter | Version | What it runs |
|---|---|---|
| forgo_lib_syntax_highlight | this repository | VS Code's TextMate grammars on its own Oniguruma-compatible regex engine, and fast lexers (Rust, JSON) that give the same scopes |
| forgo_lib_syntax_highlight (TextMate) | this repository | the same, every language on its grammar (not scored: it shows what the fast lexers add) |
| syntect | 5.3.0 | Sublime Text's syntax definitions on fancy-regex (pure Rust) |
| tree-sitter-highlight | 0.27.3 | tree-sitter's parsers (C) and their highlight queries |
| Shiki | 4.6.1 | VS Code's grammars on vscode-textmate and Oniguruma in WebAssembly, under Node |

Each writes HTML in its own usual way: inline styles for
forgo_lib_syntax_highlight, syntect and Shiki, classes for
tree-sitter-highlight (it has no themes). syntect's definitions have no
TypeScript; tree-sitter's Markdown needs two grammars joined by injections
(not set up), so those cells are empty. inkjet isn't compared: it pins
tree-sitter 0.23, which can't share a build with tree-sitter-highlight
0.27 (both link tree-sitter's C library), and runs the same engine.

Only forgo_lib_syntax_highlight and Shiki colour as VS Code does (the
same grammars, run the same way); syntect and tree-sitter colour by their
own rules. The speed comparison is of work that differs in kind.

## How it measures

The measuring is shared with the YAML, TOML, JSON and Markdown
benchmarks ([forgo_bench_harness](../forgo_bench_harness)):

- **Separate binaries.** `measure` times with the system allocator as it
  is; `measure-mem` counts allocations with a counting allocator. Shiki
  runs in `other/shiki_driver.mjs`, under Node, which replies the same way.
- **A fresh process per sample**, for one highlighter on one input; the
  order rotates every round, and each cell is the median of its samples.
- **Conditions are recorded**, each section waiting for a low load
  average; runs are saved as JSON, and the report's scoreboard needs
  three from one commit (`render --strict` fails otherwise).

## The report

- **Scoreboard**: forgo_lib_syntax_highlight against the best other
  highlighter on every measurement below, with a reason for each tie and
  loss.
- **Speed**: highlighting to HTML, MB/s, on eight real files (Rust,
  JavaScript, TypeScript, Python, Go, CSS, JSON, Markdown).
- **First highlight in a new process**: what a command-line tool, or a
  page's first code block, waits for grammars to load.
- **Latency**: single highlights of a 1 KB Rust module.
- **Memory**: allocations and peak heap of one highlight.
- **Threads**: separate inputs on every thread.
- **Editing** (`src/editing.rs`): each highlighter with a document open,
  as an editor keeps it. Keystroke to repaint (p50 and p99: a character
  typed, then the 60 lines around it brought up to date and painted), a
  file opened with its first 60 lines painted, and an open document's
  memory. forgo_lib_syntax_highlight uses forgo_lib_code's `Document`;
  syntect keeps each line's start state and scope operations, parsing
  again from an edit until a line ends as before; tree-sitter edits its
  tree, parses again incrementally, and runs its highlight query over the
  lines on screen (as Helix, Zed and Neovim do). `measure-mem` sends
  tree-sitter's C allocations through the counting allocator, so its
  trees count in every memory measure.
- **Build time and binary size**: a small program per highlighter.

## Inputs

`scripts/fetch-inputs.sh` fetches them at pinned commits and tags, each
checked against `scripts/inputs.sha256`, into `inputs/` (not committed):
Rust's `Vec` and release notes (rust-lang/rust at `d30ea07`), jQuery
3.7.1, TypeScript's scanner (v5.6.3), CPython 3.13.0's argparse, Go
1.23.0's net/http server, Bootstrap 5.3.3's stylesheet, and twitter.json
(serde-rs/json-benchmark at `17b13dd`).

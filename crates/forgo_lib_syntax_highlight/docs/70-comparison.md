# How it compares

Against the highlighters people use from Rust, and Shiki, measured by
[forgo_lib_syntax_highlight_bench](https://github.com/forgo/forgo-rust/tree/main/crates/forgo_lib_syntax_highlight_bench).
The numbers are from one quick run on a laptop in use (Apple M2 Max, Rust
1.100.0, December 17, 2026); a final report needs three on an idle machine.
The full tables, why each tie and loss is one, and how to run it yourself:
[RESULTS.md](https://github.com/forgo/forgo-rust/blob/main/crates/forgo_lib_syntax_highlight_bench/RESULTS.md).

## The colours

forgo_lib_syntax_highlight gives the scopes VS Code gives: VS Code's own 109
colorize tests, and 196,910 colours under its ten default themes, with no
difference ([COMPLIANCE.md](../COMPLIANCE.md)). Shiki runs the same grammars,
so it colours as VS Code does too. syntect runs Sublime Text's definitions
and tree-sitter its own queries: both colour differently, by design.

## Speed

Source highlighted and written as HTML, in MB/s (higher is better):

| Highlighter | vec.rs | jquery.js | scanner.ts | argparse.py | server.go | twitter.json |
|---|---:|---:|---:|---:|---:|---:|
| **forgo_lib_syntax_highlight** | **60.8** | **9.79** | **11.7** | **18.4** | **17.5** | **82.3** |
| tree-sitter-highlight 0.27.3 | 9.94 | 6.08 | 8.20 | 9.40 | 10.8 | 18.3 |
| Shiki 4.6.1 (Node) | 1.63 | 0.661 | 0.695 | 1.13 | 1.09 | 5.13 |
| syntect 5.3.0 | 0.486 | 0.437 | (none) | 0.498 | 1.11 | 5.97 |

A first highlight in a new process, loading the grammar included, takes 0.2 ms for Rust
and JSON and 1 to 24 ms for the other inputs. It is the fastest on seven of
the ten; tree-sitter starts sooner on the two CSS files, and syntect on
minified JavaScript.

## In an editor

From a keystroke to the lines around it painted, the median in µs (lower is
better), with [forgo_lib_code](../../forgo_lib_code) keeping the document:

| Highlighter | vec.rs | jquery.js | scanner.ts | argparse.py | server.go |
|---|---:|---:|---:|---:|---:|
| **forgo_lib_syntax_highlight** | **15** | **44** | **47** | **24** | **19** |
| syntect | 158 | 219 | (none) | 178 | 88 |
| tree-sitter | 3,612 | 2,289 | 1,823 | 4,388 | 1,415 |

An open document takes the least memory of the three on every input.

## Where others are better

- **Very long lines.** A line is highlighted whole, so a keystroke in
  minified code (a line of 87 or 233 KB) takes 24 to 41 ms, where
  tree-sitter takes 11 to 16.
- **Peak memory, for HTML.** syntect holds less on five of the ten inputs,
  mostly because its HTML has a span for each run of one colour, where this crate's has one
  for each scope.

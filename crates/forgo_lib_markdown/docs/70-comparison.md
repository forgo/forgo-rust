# How it compares

Against the other Rust Markdown crates, measured by
[forgo_lib_markdown_bench](https://github.com/forgo/forgo-rust/tree/main/crates/forgo_lib_markdown_bench).
The numbers are from one quick run on a laptop in use (Apple M2 Max, Rust
1.100.0, December 14, 2026); a final report needs three on an idle machine.
The full tables, why each tie and loss is one, and how to run it yourself:
[RESULTS.md](https://github.com/forgo/forgo-rust/blob/main/crates/forgo_lib_markdown_bench/RESULTS.md).

## Compliance

The examples of CommonMark 0.31.2 (652) and of GitHub's extensions (52),
written exactly as the specs write them:

| Crate | CommonMark | GitHub's extensions |
|---|---:|---:|
| **forgo_lib_markdown** | **652** | **52** |
| comrak 1.4.0 | 652 | 49 |
| markdown 1.0.0 | 652 | 44 |
| pulldown-cmark 0.13.6 | 630 | 8 |

Leaving aside line breaks between tags, pulldown-cmark has 631 and 25; the
others stay the same. It has no autolinks without `<>` and no tag filter,
and comrak has no tag filter.

## Speed

Markdown to HTML, in MB/s (higher is better):

| Crate | CommonMark's spec | Rust's release notes | awesome-rust | README 1 KB |
|---|---:|---:|---:|---:|
| **forgo_lib_markdown** | 292 | **215** | **338** | **211** |
| pulldown-cmark | **296** | 163 | 256 | 183 |
| comrak | 127 | 100 | 155 | 81 |
| markdown | 6 | 3 | 10 | 9 |

forgo_lib_markdown is 15 to 32% faster than pulldown-cmark on four of the
five inputs measured and level with it on the spec, half of which is code
examples full of characters to escape. It builds a tree that knows where
everything is written; pulldown-cmark gives a stream of events. Only
parsing and visiting every node, it is 3 to 35% faster on four inputs, and
9% slower on the spec.

## Memory

The least at its peak on four of the five inputs: 6.0 MB for Rust's release
notes (946 KB), HTML included, against 8.1 for pulldown-cmark and 11.4 for
comrak. On the spec, pulldown-cmark holds 10% less. A conversion makes 22 to
103 allocations, whatever the size; pulldown-cmark makes fewer on two
inputs.

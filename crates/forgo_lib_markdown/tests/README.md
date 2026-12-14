# forgo_lib_markdown tests

```bash
scripts/fetch-commonmark-spec.sh    # once
scripts/fetch-gfm-spec.sh           # once
cargo test -p forgo_lib_markdown --all-features
```

| Target | Inputs | Checks |
|---|---|---|
| `commonmark_spec` | the CommonMark spec 0.31.2 (fetched): its 652 examples | each example's HTML, exactly (all pass); `commonmark_known_failures.txt` would list any that don't, and the test fails when one passes or any other fails |
| `gfm_spec` | cmark-gfm 0.29.0.gfm.14's tests (fetched): the GFM spec's 22 extension examples and `extensions.txt`'s 30 | each example's HTML, read with `ParseOptions::gfm()`, exactly (all pass); `gfm_known_failures.txt` would list any that don't |
| `gfm` | | tables (kinds, alignment, spans, cells, pipes), task lists, strikethrough, autolinks (kinds, spans, not in links), footnotes (numbering, definitions, back links), the tag filter, each extension on its own and off by default |
| `blocks` | | kinds, spans and lines; headings; tight and loose lists; nesting; code blocks (info strings, tabs, trailing blank lines, the lines of a top-level fence); HTML blocks; link reference definitions; line endings, byte order mark, NUL; the `{:?}` outline |
| `inlines` | | inline kinds and nesting, spans, links of every kind, images, code, raw HTML, breaks, escapes and character references, text pieces joined |
| `front_matter` | | YAML and TOML fences, closing with `...`, empty and at the end; off by default and in GFM; no closing fence; only at the start; CRLF and a byte order mark; spans and lines after it; with the features, values, edits written back in place, and errors positioned in the Markdown |
| `html` | | `HtmlOptions`: raw HTML kept, escaped, left out (with the tag filter); unsafe URLs however spelled (references, autolinks, entities); heading ids (repeats, nesting, prefix, empty, Unicode, links and footnotes) and `Slugger`; hard breaks; highlighters (closures and types, falling back); `plain_text`; `safe()` |
| `robustness` | the spec's and GFM's examples and six documents of our own, cut short and with one character changed at every position (about 66,000), each read as CommonMark and as GFM with front matter; 50 inputs built to be slow | no panic; the same HTML twice; every HTML option at once; spans inside the text, inside their parent's and in order; lists hold only items, tables only rows, with a cell per column; each slow input in time |
| unit (`src/`) | | the block scanners, HTML block starts and ends, link reference definitions and label matching, character references, escaping, unsafe URLs, the Unicode classes, front matter fences, heading ids, the eight-byte scans, the label table, array growth; `swar.rs` identical to the other libraries' copies |
| doctests | README and API docs | the examples |

**`commonmark_spec`** needs `tests/commonmark-spec-data/`, made by
`scripts/fetch-commonmark-spec.sh`, and **`gfm_spec`**
`tests/gfm-spec-data/`, made by `scripts/fetch-gfm-spec.sh` (neither
committed). Without them they are skipped, and **`robustness`** uses
only our own documents, unless `COMMONMARK_SPEC_REQUIRED=1` and
`GFM_SPEC_REQUIRED=1` (as in CI), when they fail. cmark-gfm's tests are
BSD-2-Clause. The script
downloads the spec's archive at the pinned commit (tag 0.31.2), checks
it has 652 examples, and keeps only `spec.txt` and the license. The
spec's text is CC-BY-SA 4.0.

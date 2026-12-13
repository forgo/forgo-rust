# forgo_lib_markdown tests

```bash
scripts/fetch-commonmark-spec.sh    # once
scripts/fetch-gfm-spec.sh           # once
cargo test -p forgo_lib_markdown
```

| Target | Inputs | Checks |
|---|---|---|
| `commonmark_spec` | the CommonMark spec 0.31.2 (fetched): its 652 examples | each example's HTML, exactly (all pass); `commonmark_known_failures.txt` would list any that don't, and the test fails when one passes or any other fails |
| `gfm_spec` | cmark-gfm 0.29.0.gfm.14's tests (fetched): the GFM spec's 22 extension examples and `extensions.txt`'s 30 | each example's HTML, read with `ParseOptions::gfm()`, exactly (all pass); `gfm_known_failures.txt` would list any that don't |
| `gfm` | | tables (kinds, alignment, spans, cells, pipes), task lists, strikethrough, autolinks (kinds, spans, not in links), footnotes (numbering, definitions, back links), the tag filter, each extension on its own and off by default |
| `blocks` | | kinds, spans and lines; headings; tight and loose lists; nesting; code blocks (info strings, tabs, trailing blank lines); HTML blocks; link reference definitions; line endings, byte order mark, NUL; the `{:?}` outline |
| `inlines` | | inline kinds and nesting, spans, links of every kind, images, code, raw HTML, breaks, escapes and character references, text pieces joined |
| `robustness` | the spec's and GFM's examples and four documents of our own, cut short and with one character changed at every position (about 66,000), each read as CommonMark and as GFM; 48 inputs built to be slow | no panic; the same HTML twice; spans inside the text, inside their parent's and in order; lists hold only items, tables only rows, with a cell per column; each slow input in time |
| unit (`src/`) | | the block scanners, HTML block starts and ends, link reference definitions and label matching, character references, escaping, the Unicode classes |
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

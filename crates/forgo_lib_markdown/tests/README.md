# forgo_lib_markdown tests

```bash
scripts/fetch-commonmark-spec.sh    # once
cargo test -p forgo_lib_markdown
```

| Target | Inputs | Checks |
|---|---|---|
| `commonmark_spec` | the CommonMark spec 0.31.2 (fetched): its 652 examples | each example's HTML, exactly (all pass); `commonmark_known_failures.txt` would list any that don't, and the test fails when one passes or any other fails |
| `blocks` | | kinds, spans and lines; headings; tight and loose lists; nesting; code blocks (info strings, tabs, trailing blank lines); HTML blocks; link reference definitions; line endings, byte order mark, NUL; the `{:?}` outline |
| `inlines` | | inline kinds and nesting, spans, links of every kind, images, code, raw HTML, breaks, escapes and character references, text pieces joined |
| `robustness` | the spec's examples and three documents of our own, cut short and with one character changed at every position (about 47,000); 36 inputs built to be slow | no panic; the same HTML twice; spans inside the text, inside their parent's and in order; lists hold only items; each slow input in time |
| unit (`src/`) | | the block scanners, HTML block starts and ends, link reference definitions and label matching, character references, escaping, the Unicode classes |
| doctests | README and API docs | the examples |

**`commonmark_spec`** needs `tests/commonmark-spec-data/`, made by
`scripts/fetch-commonmark-spec.sh` (not committed). Without it the test
is skipped, and **`robustness`** uses only our own documents, unless
`COMMONMARK_SPEC_REQUIRED=1` (as in CI), when they fail. The script
downloads the spec's archive at the pinned commit (tag 0.31.2), checks
it has 652 examples, and keeps only `spec.txt` and the license. The
spec's text is CC-BY-SA 4.0.

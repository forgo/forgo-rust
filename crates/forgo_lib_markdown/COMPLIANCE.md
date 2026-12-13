# Compliance

forgo_lib_markdown implements Markdown as
[CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/) specifies it.

| Check | Inputs | Result |
|---|---|---|
| CommonMark spec examples | 652 | all 652 written exactly as the spec writes them |
| Robustness | the spec's examples and our own documents, cut short and with one character changed at every position (about 47,000) | no panics; the same HTML every time; well-formed trees |
| Slow inputs | 36 built to be slow (deep nesting, long lines of markers, cmark's pathological inline cases, unclosed comments and quotes repeated) | each parses in milliseconds |

## The CommonMark spec

`tests/commonmark_spec.rs` runs every example of the spec's `spec.txt`
at tag 0.31.2 (commit `9103e34`, pinned in
`scripts/fetch-commonmark-spec.sh`) and compares the HTML with the
spec's exactly (no normalizing). All 652 pass, in every section.
`tests/commonmark_known_failures.txt` would list any that don't (the
test fails if a listed one passes, or any other fails); it lists none.

The spec's text is licensed CC-BY-SA 4.0; it is fetched for the tests,
not part of this crate.

## Choices the spec leaves open

- **Spans**: a block's span runs from its first character (an indented
  code block's, from its indentation) to the end of its last line;
  lists and list items end with their last block, not the blank lines
  after it.
- **Data**: character references are HTML5's named references
  (WHATWG's `entities.json`, through `scripts/entities.py`) and numeric
  ones; Unicode punctuation (the P and S categories) and whitespace (Zs,
  tab, line feed, form feed, carriage return) follow Unicode 16.0
  (`scripts/unicode.py`).
- **Code spans** count a line ending as a space before deciding whether
  to trim one space from each end (as the spec's prose says; the
  reference implementation decides first).
- **Collapsed references** are `[]` exactly: `[foo][ ]` is the shortcut
  `[foo]` and the text `[ ]`, since `[ ]` isn't a link label.
- **A thematic break** ends at its line. (The reference implementation
  keeps it open, so a blank line after one in a list item doesn't make
  the list loose; the spec's definition of a loose list says it does.)

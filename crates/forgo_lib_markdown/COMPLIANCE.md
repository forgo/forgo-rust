# Compliance

forgo_lib_markdown implements Markdown as
[CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/) specifies it.

| Check | Inputs | Result |
|---|---|---|
| CommonMark spec examples | 652 | 341 written exactly as the spec writes them; the other 311 need inline parsing, which comes next |
| Robustness | the spec's examples and our own documents, cut short and with one character changed at every position (about 47,000) | no panics; the same HTML every time; well-formed trees |
| Slow inputs | 12 built to be slow (deep nesting, long lines of markers, many definitions) | each parses in milliseconds |

## The CommonMark spec

`tests/commonmark_spec.rs` runs every example of the spec's `spec.txt`
at tag 0.31.2 (commit `9103e34`, pinned in
`scripts/fetch-commonmark-spec.sh`) and compares the HTML with the
spec's exactly (no normalizing).

Every example about block structure passes: tabs, precedence, thematic
breaks, headings, code blocks, HTML blocks, link reference definitions,
paragraphs, blank lines, block quotes, list items and lists. The examples
that don't pass yet each need inline syntax: emphasis, links, code
spans, backslash escapes, entities, raw HTML or line breaks
(`tests/commonmark_known_failures.txt` lists them by section, and the
test fails if one passes and isn't taken off the list).

| Section | Passing |
|---|---:|
| Tabs, Precedence, Indented code blocks, Blank lines, Block quotes, List items, Lists | all |
| Thematic breaks | 18 / 19 |
| ATX headings | 15 / 18 |
| Setext headings | 22 / 27 |
| Fenced code blocks | 26 / 29 |
| HTML blocks | 35 / 44 |
| Link reference definitions | 9 / 27 |
| Paragraphs | 7 / 8 |
| Inline sections (escapes, entities, code spans, emphasis, links, images, autolinks, raw HTML, line breaks, text) | 85 / 356 |

The spec's text is licensed CC-BY-SA 4.0; it is fetched for the tests,
not part of this crate.

## Choices the spec leaves open

- **Spans**: a block's span runs from its first character (an indented
  code block's, from its indentation) to the end of its last line;
  lists and list items end with their last block, not the blank lines
  after it.
- **A thematic break** ends at its line. (The reference implementation
  keeps it open, so a blank line after one in a list item doesn't make
  the list loose; the spec's definition of a loose list says it does.)

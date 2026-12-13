# Compliance

forgo_lib_markdown implements Markdown as
[CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/) specifies it,
and GitHub Flavored Markdown's extensions as github.com's cmark-gfm
writes them.

| Check | Inputs | Result |
|---|---|---|
| CommonMark spec examples | 652 | all 652 written exactly as the spec writes them |
| GFM extension examples | 52: the GFM spec's 22 for tables, strikethrough, autolinks and the tag filter; cmark-gfm's `extensions.txt`, 30 (those, footnotes, task lists) | all 52 written exactly as cmark-gfm writes them |
| Robustness | the spec's and GFM's examples and our own documents, cut short and with one character changed at every position (about 66,000), each read as CommonMark and as GFM with front matter, and written with every HTML option | no panics; the same HTML every time; well-formed trees |
| Slow inputs | 50 built to be slow (deep nesting, long lines of markers, cmark's pathological inline cases, unclosed comments and quotes repeated; wide tables, `www.` and `@` repeated, many footnotes; repeated heading ids, unclosed front matter) | each parses in milliseconds |

## The CommonMark spec

`tests/commonmark_spec.rs` runs every example of the spec's `spec.txt`
at tag 0.31.2 (commit `9103e34`, pinned in
`scripts/fetch-commonmark-spec.sh`) and compares the HTML with the
spec's exactly (no normalizing). All 652 pass, in every section.
`tests/commonmark_known_failures.txt` would list any that don't (the
test fails if a listed one passes, or any other fails); it lists none.

## GitHub Flavored Markdown

`tests/gfm_spec.rs` runs the extension examples of the GFM spec
(`test/spec.txt` in cmark-gfm 0.29.0.gfm.14, commit `7fe8904`, pinned in
`scripts/fetch-gfm-spec.sh`: those marked table, strikethrough, autolink
and tagfilter) and all of cmark-gfm's `test/extensions.txt`, parsed with
`ParseOptions::gfm()`, and compares the HTML with cmark-gfm's exactly.
All 52 pass. GFM's spec builds on CommonMark 0.29, so its core examples
aren't run: 0.31.2's are, by `commonmark_spec.rs`. (The spec's two task
list examples are marked disabled, as cmark-gfm's output differs from
them; `extensions.txt` tests task lists as cmark-gfm writes them.)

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
- **GFM's extensions** behave as cmark-gfm's (its C source, read
  alongside its tests): `![^` is `!` and a footnote reference; autolinks
  aren't made inside link text; a footnote definition goes on with four
  columns of indentation or an empty line; emphasis and host names see
  punctuation as each spec does (CommonMark 0.31.2's P and S categories
  for emphasis, GFM's P categories for autolink host names).
- **Front matter** isn't in either spec. It follows Jekyll and Hugo: at
  the very start (after a byte order mark), a line of exactly `---` or
  `+++` (spaces and tabs may follow), up to the first line that is the
  same (or `...` after `---`); without one, there is no front matter.
- **Heading ids** follow github-slugger (checked against its generated
  pattern for every code point): lowercase (Unicode's full mapping),
  keep Alphabetic, marks, decimal digits, connector punctuation, `-` and
  space, then spaces as `-`; a repeat gets `-1`, `-2`, ... skipping ids
  already given. Its tables are older than Unicode 16, so characters
  assigned since are kept here and dropped there. The text is the
  heading's as a browser shows it: images and raw HTML tags left out.
- **Safe URLs** are cmark's: `javascript:`, `vbscript:`, `file:` and
  `data:` (but `data:image/png`, `gif`, `jpeg` and `webp`), any case,
  checked after escapes and references are decoded; the `href` escaping
  percent-encodes spaces and control characters, so none can hide a
  scheme from a browser. Raw HTML left out is
  `<!-- raw HTML omitted -->`, as cmark writes it.
- **A thematic break** ends at its line. (The reference implementation
  keeps it open, so a blank line after one in a list item doesn't make
  the list loose; the spec's definition of a loose list says it does.)

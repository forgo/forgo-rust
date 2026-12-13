# Changelog

Notable changes to forgo_lib_markdown. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- `Document::parse`: CommonMark 0.31.2's blocks, parsed line by line as
  the reference implementation does: ATX and setext headings,
  paragraphs, block quotes, bullet and ordered lists (tight or loose),
  indented and fenced code blocks (info strings with escapes decoded),
  the seven kinds of HTML block, thematic breaks, and link reference
  definitions, with tabs, lazy continuation lines, and `\n`, `\r\n` and
  `\r` line endings. Every text parses. No recursion: deep nesting costs
  heap, not stack.
- `Block`: a block's `kind()`, `children()`, `parent()`, `span()` (its
  bytes in the text), `line()` and `content()`; `List` for a list's
  marker, start and tightness. `Document::definition` finds a link
  reference definition as links match labels; `definitions()` lists
  them. `{:?}` writes a document as an outline.
- `Document::to_html`: HTML as the CommonMark spec writes it (inline
  syntax still to come: a paragraph's and heading's text is written as
  escaped text).

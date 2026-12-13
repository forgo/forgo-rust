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
- Inlines, as the reference implementation parses them: emphasis and
  strong emphasis (the delimiter algorithm, Unicode punctuation as
  CommonMark 0.31 defines it), inline and reference links (full,
  collapsed, shortcut), images, code spans, URI and email autolinks, raw
  HTML, hard and soft line breaks, backslash escapes, and HTML5's
  character references. Every scan that could run to the end of a
  paragraph remembers when it found nothing, so no input is quadratic.
- `Block::inlines` and `Inline`: an inline's `kind()` (`InlineKind`:
  text, breaks, code, HTML, emphasis, `Link` with its destination, title
  and `LinkKind`, images), `children()`, `parent()` and `span()`.
- `Document::to_html`: HTML exactly as the CommonMark spec writes it;
  all 652 of its examples pass.
- GitHub Flavored Markdown's extensions, with `Document::parse_with` and
  `ParseOptions` (`gfm()` for all, or each on its own): tables
  (`BlockKind::Table`, `TableRow`, `TableCell` with its `Align`), task
  list items (`List::task`), strikethrough (`InlineKind::Strikethrough`),
  autolinks without `<>` (`www.`, `http://`, `https://`, `ftp://`,
  emails), footnotes (`BlockKind::FootnoteDefinition`,
  `InlineKind::FootnoteReference`, numbered by first reference and written
  at the end), and the tag filter; HTML as cmark-gfm writes it.
- Runs of text are one `InlineKind::Text`, escapes and references
  between them included.

# Changelog

Notable changes to forgo_lib_markdown. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- Link reference labels are indexed with forgo_lib_hash's `KeyIndex`,
  still hashed with std's SipHash.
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
- Front matter (`ParseOptions::front_matter`): YAML between `---` lines
  (or `---` and `...`) or TOML between `+++` lines at the start, as
  `Document::front_matter` and the first block
  (`BlockKind::FrontMatter`), left out of the HTML. With the `yaml` and
  `toml` features, `FrontMatter::yaml` and `toml` parse it with
  forgo_lib_yaml and forgo_lib_toml, errors positioned in the Markdown;
  `text_span` says where to write an edited one back.
- `Document::to_html_with` and `HtmlOptions`: raw HTML kept, escaped or
  left out (`RawHtml`); unsafe link and image destinations dropped
  (`javascript:`, `vbscript:`, `file:`, `data:` but for images);
  `HtmlOptions::safe()` for both; heading ids as GitHub makes them, with
  an optional prefix (`Slugger` for the same ids elsewhere); line endings
  as hard breaks; and a `Highlighter` hook (a closure will do) that
  writes code blocks, given a `CodeBlock`'s language, info string and
  text. `escape_html` for hooks to write text with. A `Urls` hook
  (a closure too) gives links and images other destinations.
- `Block::plain_text`: a heading's or paragraph's text as a browser
  shows it. `Block::content` borrows from the text when its lines are
  written in one piece.
- Speed: Markdown to HTML 1.5–2× faster than at first measure (more
  with GFM's extensions), with a few dozen allocations per document
  rather than one or more per paragraph, link or reference. The arrays
  grow to what the share parsed so far suggests (no doubling), text is
  scanned eight bytes at a time for what matters (line endings, HTML's
  special characters, link destinations, escapes), and top-level fenced
  code lines skip the block checks. See `forgo_lib_markdown_bench`.

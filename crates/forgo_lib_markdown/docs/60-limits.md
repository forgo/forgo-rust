# Limits and spec choices

- **Raw HTML is written as it is** by `to_html()`, as CommonMark says,
  and so is every link destination (`javascript:` included). For
  Markdown from people you don't trust, use `HtmlOptions::safe()`.
- **Line endings**: `\n`, `\r\n` and `\r`, mixed or not. HTML is
  written with `\n`.
- **A byte order mark** at the start is skipped.
- **NUL** (U+0000) is written as U+FFFD, as the spec asks for safety.
- **Tabs** count to the next multiple of four columns where they make
  block structure, as the spec says; a tab only partly taken by
  indentation leaves its other columns as spaces in code.
- **Nesting** has no limit, and costs heap, not stack: parsing, writing
  HTML and `{:?}` all walk the tree without recursion.
- **Hostile input**: 66,000 cut or altered documents parse without a panic,
  and 50 inputs built to be slow (unmatched link openers, unclosed
  comments and quotes, repeated) each parse in milliseconds.
- **Ordered list numbers** have at most nine digits, as the spec says.
- **Character references** are HTML5's 2,125 named ones written with a
  `;`, and numeric ones; an invalid code point is U+FFFD.
- **Unicode** punctuation and whitespace, for emphasis, and the letters,
  marks and digits heading ids keep, follow Unicode 16.0.
- **GFM** is GitHub's extensions on this crate's CommonMark 0.31.2 (GFM's
  spec builds on 0.29: where they differ, as in what counts as an HTML
  comment, 0.31.2 is followed).

## Threads

A `Document` is `Send` and `Sync`: parse once, read and write it from
any thread.

# forgo_lib_markdown

Markdown ([CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/)) for
Rust: a document's blocks as a tree that knows where each is written,
and HTML. No dependencies, no `unsafe`.

- **The spec's own algorithm.** Blocks are parsed line by line as the
  reference implementation does, tabs and all: every CommonMark example
  about block structure is written exactly as the spec writes it
  ([COMPLIANCE.md](COMPLIANCE.md)).
- **Where everything is.** Each block knows its byte range in the text
  and the line it starts on, for editors, linters and error messages.
- **Hardened.** 47,000 cut and changed versions of the spec's examples
  parse without a panic into well-formed trees, and inputs built to be
  slow (100,000 nested block quotes, 50,000 list markers on one line)
  parse in milliseconds. Deep nesting costs heap, not stack.

Status: blocks are complete (headings, paragraphs, block quotes, lists,
code blocks, HTML blocks, thematic breaks, link reference definitions).
Inline syntax (emphasis, links, code spans, escapes, entities, raw HTML,
line breaks) comes next; until then a paragraph's or heading's text is
written as escaped text. GitHub's extensions (tables, task lists,
strikethrough, autolinks, footnotes) follow.

## Install

```sh
cargo add forgo_lib_markdown
```

## Quick start

```rust
use forgo_lib_markdown::{BlockKind, Document};

let doc = Document::parse("# Notes\n\n- one\n- two\n");
assert_eq!(
    doc.to_html(),
    "<h1>Notes</h1>\n<ul>\n<li>one</li>\n<li>two</li>\n</ul>\n"
);

let heading = doc.root().children().next().unwrap();
assert_eq!(heading.kind(), BlockKind::Heading { level: 1, setext: false });
assert_eq!(&doc.text()[heading.span()], "# Notes");
```

## Read

`Document::parse` reads any text: every text is Markdown, so it doesn't
fail. The document's `root()` holds its blocks; each [`Block`] has a
`kind()`, its `children()`, its `parent()`, its `span()` (bytes of the
text) and `line()`, and a leaf's `content()`.

```rust
use forgo_lib_markdown::{BlockKind, Document};

let text = "> Quote\n>\n> ```rust\n> let x = 1;\n> ```\n\n1. first\n2. second\n";
let doc = Document::parse(text);
let blocks: Vec<_> = doc.root().children().collect();

// A block quote holding a paragraph and a code block.
assert_eq!(blocks[0].kind(), BlockKind::BlockQuote);
let inside: Vec<_> = blocks[0].children().collect();
assert_eq!(inside[0].content(), "Quote");
assert_eq!(inside[1].kind(), BlockKind::CodeBlock { fenced: true, info: "rust" });
assert_eq!(inside[1].content(), "let x = 1;\n");

// An ordered list, tight (no blank lines between its items).
let BlockKind::List(list) = blocks[1].kind() else { unreachable!() };
assert!(list.is_ordered() && list.is_tight() && list.start() == 1);
assert_eq!(blocks[1].line(), 7);
```

- **Kinds**: `BlockQuote`, `List` and `Item` (with the list's marker,
  start number and tightness), `Paragraph`, `Heading` (level, and
  whether underlined), `ThematicBreak`, `CodeBlock` (fenced or indented,
  and the info string with its escapes decoded), `HtmlBlock`.
- **Content** is a leaf's text: a code or HTML block's lines as they
  read (indentation and container markers taken off, `\n` after each), a
  paragraph's or heading's lines joined by `\n`.
- **Link reference definitions** aren't blocks: `definition(label)`
  finds one as links match labels (case and spacing don't matter), and
  `definitions()` lists them all.

`{:?}` writes a document as an outline of its blocks.

## Write

`to_html()` writes the document as HTML, exactly as the CommonMark spec's
examples do (`<p>` left out in tight lists, `class="language-rust"` on
code with an info string, HTML blocks as written).

## Threads

A `Document` is `Send` and `Sync`: parse once, read and write it from
any thread.

## Limits and spec choices

- **Line endings**: `\n`, `\r\n` and `\r`, mixed or not. HTML is
  written with `\n`.
- **A byte order mark** at the start is skipped.
- **NUL** (U+0000) is written as U+FFFD, as the spec asks for safety.
- **Tabs** count to the next multiple of four columns where they make
  block structure, as the spec says; a tab only partly taken by
  indentation leaves its other columns as spaces in code.
- **Nesting** has no limit, and costs heap, not stack: parsing, writing
  HTML and `{:?}` all walk the tree without recursion.
- **Ordered list numbers** have at most nine digits, as the spec says.

## MSRV and license

Rust 1.88 or newer. MIT license.

[`Block`]: https://docs.rs/forgo_lib_markdown/latest/forgo_lib_markdown/struct.Block.html

# Reading

`Document::parse` reads any text: every text is Markdown, so it doesn't
fail. The document's `root()` holds its blocks; each [`Block`] has a
`kind()`, its `children()`, its `parent()`, its `span()` (bytes of the
text) and `line()`, a leaf's `content()`, and a paragraph's or heading's
`inlines()`.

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

A paragraph's or heading's [`Inline`]s are text, line breaks, code,
raw HTML, emphasis, links and images, each with its `kind()`,
`children()`, `parent()` and `span()`:

```rust
use forgo_lib_markdown::{Document, InlineKind, LinkKind};

let text = "See [the docs](https://example.com \"Docs\") and `cargo doc`.\n";
let doc = Document::parse(text);
let paragraph = doc.root().children().next().unwrap();
let inlines: Vec<_> = paragraph.inlines().collect();

assert_eq!(inlines[0].kind(), InlineKind::Text("See "));
let InlineKind::Link(link) = inlines[1].kind() else { unreachable!() };
assert_eq!(link.destination(), "https://example.com");
assert_eq!(link.title(), Some("Docs"));
assert_eq!(link.kind(), LinkKind::Inline);
assert_eq!(&text[inlines[1].span()], "[the docs](https://example.com \"Docs\")");
assert_eq!(inlines[3].kind(), InlineKind::Code("cargo doc"));
```

- **Text** comes with its backslash escapes and character references
  decoded (`&copy;` is `©`); pieces next to each other in the text are
  one.
- **Links** say how they are written (`LinkKind`: inline, a reference
  in full, collapsed or shortcut, an autolink, an email): reference
  links carry their definition's destination and title.
- **Images**' descriptions are their children.

`{:?}` writes a document as an outline of its blocks.

[`Block`]: https://docs.rs/forgo_lib_markdown/latest/forgo_lib_markdown/struct.Block.html
[`Inline`]: https://docs.rs/forgo_lib_markdown/latest/forgo_lib_markdown/struct.Inline.html

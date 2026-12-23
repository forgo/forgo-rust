# GitHub Flavored Markdown

`Document::parse_with(text, &ParseOptions::gfm())` reads GitHub's
extensions; each can also be turned on alone (`with_tables`, ...).

```rust
use forgo_lib_markdown::{Align, BlockKind, Document, InlineKind, ParseOptions};

let text = "| Task | Done |\n| :--- | :--: |\n| ~~old~~ | yes |\n\n- [x] ship it[^1]\n\n[^1]: See www.example.com.\n";
let doc = Document::parse_with(text, &ParseOptions::gfm());
let blocks: Vec<_> = doc.root().children().collect();

let BlockKind::Table { columns } = blocks[0].kind() else { unreachable!() };
assert_eq!(columns, 2);
let header = blocks[0].children().next().unwrap();
let cells: Vec<_> = header.children().map(|c| c.kind()).collect();
assert_eq!(cells[1], BlockKind::TableCell { align: Align::Center });

let item = blocks[1].children().next().unwrap();
let BlockKind::Item(list) = item.kind() else { unreachable!() };
assert_eq!(list.task(), Some(true));

let html = doc.to_html();
assert!(html.contains("<td align=\"left\"><del>old</del></td>"));
assert!(html.contains("<a href=\"http://www.example.com\">www.example.com</a>"));
assert!(html.contains("<section class=\"footnotes\" data-footnotes>"));
```

- **Tables**: a header row, a delimiter row (`:--`, `:-:`, `--:` for
  alignment) and rows until a blank line or another block; cells hold
  inlines, and `\|` is a pipe in them, in code too.
- **Task lists**: `- [ ]` and `- [x]` items, with `List::task`.
- **Strikethrough**: `~one~` or `~~two~~` tildes (the same on both sides).
- **Autolinks**: `www.`, `http://`, `https://` and `ftp://` addresses and
  email addresses, without `<>`; trailing punctuation is left out, and
  parentheses balanced.
- **Footnotes**: `[^label]` refers to a `[^label]:` definition (its
  blocks indented by four); notes are numbered in the order first
  referred to and written in a section at the end, with links back to
  each reference.
- **The tag filter** escapes `<` before `title`, `textarea`, `style`,
  `xmp`, `iframe`, `noembed`, `noframes`, `script` and `plaintext` in
  raw HTML, as GitHub does.

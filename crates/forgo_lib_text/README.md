# forgo_lib_text

Text being edited, as an editor holds it: lines, places in them, and
edits. Safe Rust, no dependencies.

- **Lines, as an editor shows them.** Each line keeps its line break (`\n`
  or `\r\n`), so the text comes back byte for byte. A text that ends with
  a break has an empty last line.
- **Edits say what they touched.** `edit` replaces a range and returns
  which lines it replaced and how many there are now. A highlighter keeping
  state per line moves its own lines to match.
- **Columns two ways.** A `Position` is a line and a byte. `utf16_column`
  and `from_utf16` convert to and from columns in UTF-16 code units, as
  JavaScript strings and the DOM count them.

## Use

```rust
use forgo_lib_text::{Position, Text};

let mut text = Text::new("let s = \"é\";\nlet n = 1;\n");
assert_eq!(text.line(1), "let n = 1;");

// Typing a line break inside the string: line 0 became lines 0 and 1.
let at = Position::new(0, 11);
let change = text.edit(at, at, "\n");
assert_eq!((change.start, change.removed, change.inserted), (0, 1, 2));
assert_eq!(text.line(1), "\";");

// The browser's columns: `é` is two bytes, one UTF-16 code unit.
assert_eq!(text.utf16_column(Position::new(0, 11)), 10);
assert_eq!(text.from_utf16(0, 10), Ok(Position::new(0, 11)));
```

[forgo_lib_syntax_highlight](../forgo_lib_syntax_highlight)'s `Document`
keeps a `Text` highlighted as it's edited.

## Install

Not yet on crates.io: use it from this repository.

```toml
[dependencies]
forgo_lib_text = { git = "https://github.com/forgo/forgo-rust" }
```

## Licence

MIT.

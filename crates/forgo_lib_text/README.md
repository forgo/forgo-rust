# forgo_lib_text

Text being edited, as an editor holds it: lines, places in them, many
cursors, edits made at all of them at once, and undo. VS Code's rules
throughout, from its own code and tests. Safe Rust, no dependencies.

- **Lines, as an editor shows them.** Each line keeps its line break (`\n`
  or `\r\n`), so the text comes back byte for byte. A text that ends with
  a break has an empty last line.
- **Edits say what they touched.** `edit` replaces a range and returns
  which lines it replaced and how many there are now. A highlighter keeping
  state per line moves its own lines to match.
- **Columns two ways.** A `Position` is a line and a byte. `utf16_column`
  and `from_utf16` convert to and from columns in UTF-16 code units, as
  JavaScript strings and the DOM count them.
- **Many cursors, as VS Code keeps them.** `Cursors` are kept in the
  order they were added, the primary first. Overlapping cursors merge as
  VS Code merges them. A `Batch` makes every cursor's edits at once: when
  two cursors' edits overlap, the later cursor is dropped. It then says
  where each edit's text ended up.
- **Undo in steps.** `History` groups batches into steps. Undoing a step
  puts the cursors back as they were before it.
- **Characters as VS Code's cursor sees them** (`chars`):
  - grapheme clusters, by VS Code's table and rules;
  - Backspace's code point, or a whole emoji;
  - visible columns, with tabs, full-width characters and emoji.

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

Three cursors typing at once, as one step to undo:

```rust
use forgo_lib_text::{Batch, Cursors, History, Position, Selection, Text};

let mut text = Text::new("a\nb\nc");
let mut cursors = Cursors::default();
cursors.set_selections(&(0..3).map(|l| Selection::caret(Position::new(l, 1))).collect::<Vec<_>>());
let before = cursors.selections();

let mut batch = Batch::new();
for (i, s) in before.iter().enumerate() {
    batch.push(i, s.start(), s.end(), "!");
}
let made = batch.apply(&mut text);
let after: Vec<Selection> = (0..3).map(|i| Selection::caret(made.edits_of(i)[0].inserted_end)).collect();
cursors.set_selections(&after);
assert_eq!(text.to_string(), "a!\nb!\nc!");

let mut history = History::new();
history.record(made, &before, &after);
assert_eq!(history.undo(&mut text), Some(before));
assert_eq!(text.to_string(), "a\nb\nc");
```

[forgo_lib_code](../forgo_lib_code)'s editor runs VS Code's commands on
these.

## Install

Not yet on crates.io: use it from this repository.

```toml
[dependencies]
forgo_lib_text = { git = "https://github.com/forgo/forgo-rust" }
```

## Licence

MIT. VS Code's grapheme data: see [THIRD-PARTY.md](THIRD-PARTY.md).

# forgo_lib_code

A headless code editor core. A `Document` keeps an edited text
highlighted, exactly as VS Code highlights it, with what an editor draws
over it. An `Editor` edits it at many cursors, with VS Code's commands,
its editing rules for the language, and undo. It has no UI, so a
browser, a terminal or a native app can draw it. Safe Rust, no
dependencies outside this repository.

- **Highlighting kept up to date.** An edit highlights its own lines
  again, and the lines after only as far as their highlighting changes.
  A keystroke and its repaint take 26–46 µs (median) on files of 2,700
  to 4,800 lines. The rest highlights in slices of time.
- **Editing as VS Code edits the language.** From the language's
  `language-configuration.json`:
  - pairs close as they're typed, and are typed over;
  - selections wrap in pairs;
  - Enter indents, with on-enter rules;
  - Backspace deletes a pair;
  - line and block comments toggle.
- **VS Code's commands, at every cursor.** Cmd+D, column selection, moving
  and sorting lines, word moves, changing case, and the rest, by VS Code's
  own tests: 391 of them ported ([COMPLIANCE.md](COMPLIANCE.md)).
- **Brackets, folding, outline.** Brackets are coloured and matched as
  VS Code does it. Folding goes by indentation and markers. The outline
  comes from the names the grammar marks as defined.

## Use

```rust
use forgo_lib_code::{Command, Document, Editor, Language, Position, Selection};
use forgo_lib_syntax_highlight::html;

let mut doc = Document::new(Language::find("c").unwrap(), "/* a */\nint x;\n");

// Taking the comment's end away puts the next line in the comment.
doc.edit(Position::new(0, 5), Position::new(0, 7), "");
doc.highlight(usize::MAX);
assert_eq!(doc.take_changed(), Some(0..3));
let mut w = html::Writer::new(&html::Options::scopes().with_pre(false));
doc.render_line(1, &mut w);
assert!(w.finish().contains("hl-comment.block.c"));

// Enter inside braces, as VS Code does in C.
let mut editor = Editor::new(Language::find("c").unwrap(), "int f() {}");
editor.set_selections(&[Selection::caret(Position::new(0, 9))]);
editor.run(Command::Type("\n".into()));
assert_eq!(editor.text().to_string(), "int f() {\n    \n}");
```

It's built on [forgo_lib_text](../forgo_lib_text) (the text and its
edits), [forgo_lib_syntax_highlight](../forgo_lib_syntax_highlight) (the
highlighting), [forgo_lib_languages](../forgo_lib_languages) (the editing
rules) and [forgo_lib_regex](../forgo_lib_regex) (the case commands'
patterns). In the browser it runs as
[forgo_lib_code_wasm](../forgo_lib_code_wasm)'s `Engine`.

How it works: [DESIGN.md](DESIGN.md).

## Install

Not yet on crates.io: use it from this repository.

```toml
[dependencies]
forgo_lib_code = { git = "https://github.com/forgo/forgo-rust" }
```

## Licence

MIT.

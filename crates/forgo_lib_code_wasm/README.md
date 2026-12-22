# forgo_lib_code_wasm

[forgo_lib_code](../forgo_lib_code) in the browser: the engine an editor
in the page drives. A document is kept highlighted, exactly as VS Code
highlights it, as it's edited, with VS Code's editing rules, brackets,
folding and an outline. Columns are in UTF-16 code units, as JavaScript
counts them. It also has
[forgo_lib_syntax_highlight_wasm](../forgo_lib_syntax_highlight_wasm)'s
highlighting, in the same WebAssembly module: 1.69 MB, 556 KB gzipped.

- **A document a line at a time.** `Document` paints a line as HTML or as
  ranges for the CSS Custom Highlight API. An edit highlights its lines
  again, and those after only as far as their highlighting changes.
  `changed()` says which lines to paint again, and `highlight(n)` does the
  rest between frames.
- **An editor's core, by VS Code's commands.** `Engine` has many cursors,
  undo, and the language's editing rules. `command(id, args)` runs a
  command by VS Code's ID, and `setOptions` takes VS Code's settings.
  `takeEdits()` says what a command did to the text, for a view that moves
  what it shows. It draws nothing and binds no keys: those are the
  page's.
- **Editing at one cursor, without an `Engine`:** `Document`'s `typing` closes pairs and
  wraps selections, `enter` indents, `backspace` deletes pairs, and
  `toggleLineComment` comments lines. Each returns its edit and the
  selection after it.
- **An editor surface** (`editor.js`), in plain JavaScript:
  - only the lines on screen are in the page, however long the text;
  - a caret and a selection, by keyboard and mouse;
  - typing, IME, cut, copy, paste, undo and redo.

  It moves to forgo-ui's `<forgo-code-editor>`, which takes this package
  as its engine ([ARCHITECTURE.md](../../ARCHITECTURE.md)).

## Build

```sh
rustup target add wasm32-unknown-unknown
../forgo_lib_syntax_highlight_wasm/scripts/install-wasm-bindgen.sh
scripts/build.sh   # pkg/: the package
```

## Use

```js
import * as code from "./pkg/index.js";

await code.load();
const doc = new code.Document(text, "rust");
lineElement(0).innerHTML = doc.lineHtml(0);           // scope classes (with code.stylesheet())
doc.edit({ line: 0, column: 3 }, { line: 0, column: 3 }, "x");
doc.highlight(200);                                   // between frames: 200 lines at most
const changed = doc.changed();                        // { start, end }: the lines to paint again

const k = doc.typing({ line: 1, column: 4 }, { line: 1, column: 4 }, "(");
k.text;                                               // "()": the pair closed
doc.free();
```

Editing, with an engine:

```js
const engine = new code.Engine(text, "rust", { tabSize: 2, indentSize: 2 });
engine.selections = [{ anchor: { line: 0, column: 4 }, head: { line: 0, column: 4 } }];
engine.command("editor.action.addSelectionToNextFindMatch"); // Cmd+D
engine.command("type", { text: "x" });
engine.takeEdits();                                   // [{ from, to, text }], as they were made
engine.selections;                                    // [{ anchor, head }], the primary first
engine.command("undo");
navigator.clipboard.writeText(engine.copy().text);    // copy() is also what `paste` takes
```

The editor, over a document. Its parent sets its size.

```js
import { Editor } from "./pkg/editor.js";

const editor = new Editor(document.querySelector("#code"), { text, language: "rust", theme: "one-dark-pro" });
editor.setSelection({ line: 10, column: 0 }, { line: 12, column: 4 });
editor.element.addEventListener("selectionchange", (e) => console.log(e.detail.head));
editor.element.addEventListener("change", () => save(editor.text));
```

`index.d.ts`, `engine.d.ts`, `document.d.ts` and `editor.d.ts` have the
types: `CommandArguments` lists the commands that take arguments, and
`forgo_lib_code`'s `Command::ids` the others. Every
function of forgo_lib_syntax_highlight_wasm's wrapper (`highlight`,
`stylesheet`, `loadLanguage`, …) is here too.

The same document in Rust:

```rust
use forgo_lib_code_wasm::Document;

let mut doc = Document::new("[\"é\", 1]\n", "json").unwrap();
doc.edit(0, 3, 0, 3, "x").unwrap(); // after `["é`: 3 UTF-16 code units
assert_eq!(doc.line(0).unwrap(), "[\"éx\", 1]");
```

## Demo

`demo/` is a page with the editor:
- VS Code's 72 languages, fetched when picked;
- the seven themes, with the page taking the theme's colours;
- samples, a 20,000-line file, and opening a file of your own;
- what each edit costs.

```sh
scripts/build.sh
python3 -m http.server --directory . 8000   # then open http://localhost:8000/demo/
```

## Licence

MIT. The themes and grammars keep their own licences (all permissive):
see forgo_lib_syntax_highlight's and forgo_lib_languages' `THIRD-PARTY.md`,
and forgo_lib_languages' `grammars/NOTICES.md` (copied into
`pkg/grammars/`).

# forgo_lib_syntax_highlight_wasm

[forgo_lib_syntax_highlight](../forgo_lib_syntax_highlight) in the browser:
code coloured exactly as VS Code colours it, from WebAssembly, with a
small JavaScript wrapper.

- **HTML three ways:** inline styles (no stylesheet), scope classes with a
  stylesheet from any built-in theme, or Pygments' short classes; ANSI
  for terminals too.
- **No new elements at all,** with the CSS Custom Highlight API: the
  text stays as it is and ranges are painted over it (Chrome, Edge,
  Safari 17.2+, Firefox 140+; elsewhere it falls back to HTML).
- **Documents being edited,** for an editor in the page: `Document`
  keeps a text's highlighting up to date as it's edited, highlighting
  again only the lines an edit changes (columns in UTF-16 code units, as
  JavaScript counts), a line at a time as HTML or ranges.
- **An editor of its own** (`editor.js`), in plain JavaScript: a
  document's lines on screen only, however long the text, highlighted
  again as it's edited; a caret and a selection by keyboard and mouse;
  typing, IME, cut, copy, paste, undo and redo.
- **Grammars on demand.** The WebAssembly holds the engine, the seven
  themes, and the fast lexers (JSON, JSON with comments, JSON Lines,
  Rust): about 1 MB, 300 KB gzipped. Any other of VS Code's languages is
  fetched when first wanted, with the grammars it embeds (HTML's CSS and
  JavaScript), from the package's `grammars/`. The `languages` feature
  compiles them all in instead.

## Build

```sh
rustup target add wasm32-unknown-unknown
scripts/install-wasm-bindgen.sh   # wasm-bindgen's CLI, at Cargo.lock's version, into target/tools
scripts/build.sh                  # pkg/: the package
```

## Use

```js
import * as hl from "./pkg/index.js";

await hl.load();
hl.highlight("fn main() {}", "rust");                  // HTML, inline styles
hl.highlight("x = 1", "toml");                         // Error: no language named "toml"

await hl.loadLanguage("python");                       // fetches pkg/grammars/source.python.json
document.querySelector("code").innerHTML = hl.highlight("def f(): pass", "py", { pre: false });

hl.highlightAll();                                     // every <pre><code class="language-…">
hl.highlightAll(undefined, { mode: "ranges", theme: "one-dark-pro" });
```

With classes and a stylesheet, light and dark:

```js
const light = hl.stylesheet("github-light-default");
const dark = hl.stylesheet("github-dark-default");
style.textContent = `${light}@media (prefers-color-scheme: dark) {${dark}}`;
html = hl.highlight(code, "rust", { format: "classes" });
```

A document being edited, painted a line at a time:

```js
const doc = new hl.Document(text, "rust");
lineElement(0).innerHTML = doc.lineHtml(0);           // scope classes (with a stylesheet)
doc.edit({ line: 0, column: 3 }, { line: 0, column: 3 }, "x");
doc.highlight(200);                                   // between frames: 200 lines at most
const changed = doc.changed();                        // { start, end }: the lines to paint again
doc.free();
```

An editor over a document, in `editor.js`: only the lines on screen are
in the page, a caret and a selection moved by keyboard and mouse, typing
(and IME), cut, copy, paste, undo and redo. Its parent sets its size.

```js
import { Editor } from "./pkg/editor.js";

const editor = new Editor(document.querySelector("#code"), { text, language: "rust", theme: "one-dark-pro" });
editor.setSelection({ line: 10, column: 0 }, { line: 12, column: 4 });
editor.element.addEventListener("selectionchange", (e) => console.log(e.detail.head));
editor.element.addEventListener("change", () => save(editor.text));
```

`index.d.ts` and `editor.d.ts` have the types.

## Demo

`demo/` is a page with the editor: VS Code's 72 languages (fetched when
picked), the seven themes (the page takes the theme's colours), samples,
a 20,000-line file, opening a file of your own, and what each edit costs.

```sh
scripts/build.sh
python3 -m http.server --directory . 8000   # then open http://localhost:8000/demo/
``` In Node, load the bytes with `loadSync`, and
pass `loadLanguage` a `fetch` that reads files (see `tests/node.mjs`).

The same functions are Rust functions too:

```rust
use forgo_lib_syntax_highlight_wasm as hl;

let html = hl::highlight("true", "json", "inline", "one-dark-pro", false, false).unwrap();
assert_eq!(html, "<span style=\"color:#d19a66\">true</span>");
```

## Licence

MIT. The themes and grammars keep their own licences (all permissive):
see forgo_lib_syntax_highlight's and forgo_lib_languages' `THIRD-PARTY.md`,
and forgo_lib_languages' `grammars/NOTICES.md` (copied into
`pkg/grammars/`).

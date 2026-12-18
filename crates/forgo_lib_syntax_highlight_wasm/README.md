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
- **Grammars on demand.** The WebAssembly holds the engine, the seven
  themes, and the fast lexers (JSON, JSON with comments, JSON Lines,
  Rust): 1.15 MB, 372 KB gzipped, the whole program optimized as one
  (fat LTO). Any other of VS Code's languages is
  fetched when first wanted, with the grammars it embeds (HTML's CSS and
  JavaScript), from the package's `grammars/`. The `languages` feature
  compiles them all in instead.

For an editor in the page (a document kept highlighted as it's edited,
VS Code's editing rules, brackets, folding, an outline, and an editor
surface), use [forgo_lib_code_wasm](../forgo_lib_code_wasm). It has all of
this package's functions too, in one WebAssembly module.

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

`index.d.ts` has the types. In Node, load the bytes with `loadSync`, and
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

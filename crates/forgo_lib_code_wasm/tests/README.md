# forgo_lib_code_wasm tests

| Target | Runs | Checks |
|---|---|---|
| unit (`src/document.rs`) | `cargo test -p forgo_lib_code_wasm` | edits in UTF-16 columns; lines as HTML and ranges; outlines; brackets; grammars added at runtime |
| unit (`src/engine.rs`) | the same | every command by its ID, run and undone, and refused when read-only; arguments and options, and what's said of wrong ones; the edits told; another language; configurations added at runtime |
| `tests/node.mjs` | `scripts/build.sh && node tests/node.mjs` | the built package in Node: the highlighting's functions; a language loaded on demand editing as VS Code edits it; a document kept highlighted as it's edited |
| `tests/browser/document.html`, `editor.html`, `demo/` | `scripts/test-browser.sh` | the built package in a headless Chrome, over HTTP: a document painted line by line and edited; the editor (keys, IME, clipboard, selection, undo, folding, brackets, sticky scroll); the demo as a visitor uses it (samples, the outline, languages fetched on demand with their pairs, themes, a 20,000-line file with only a screen of it in the page) |

The browser tests are skipped without Chrome or Chromium (set `CHROME`),
unless `BROWSER_REQUIRED=1`, as in CI, where they fail instead.

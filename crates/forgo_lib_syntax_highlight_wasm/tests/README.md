# forgo_lib_syntax_highlight_wasm tests

| Target | Runs | Checks |
|---|---|---|
| unit (`src/lib.rs`) | `cargo test -p forgo_lib_syntax_highlight_wasm` | every format, errors for unknown languages, formats and themes; stylesheets; grammars added at runtime, found by name, with what they still need; ranges counted in UTF-16, the same style named the same; the lists |
| `tests/node.mjs` | `scripts/build.sh && node tests/node.mjs` | the built package in Node: each format through the wrapper, errors as `Error`s, languages loaded on demand with what they embed (Python; HTML with its CSS and JavaScript), a grammar of one's own |
| `tests/browser/index.html` | `scripts/test-browser.sh` | the built package in a headless Chrome, over HTTP: `highlightElement` writing HTML, and painting ranges with the CSS Custom Highlight API (no new elements, the text unchanged); Python fetched and highlighted |

The browser test is skipped without Chrome or Chromium (set `CHROME`),
unless `BROWSER_REQUIRED=1`, as in CI, where it fails instead.

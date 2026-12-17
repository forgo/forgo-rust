# Changelog

Notable changes to forgo_lib_syntax_highlight_wasm. Versions follow
[Semantic Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- The WebAssembly exports: `highlight` (inline styles, scope classes,
  Pygments' classes, ANSI), `stylesheet`, `languages`, `themes`,
  `colors`, `addGrammar` (with names to find it by), `missing` (the
  grammars a grammar still needs), and `ranges` (UTF-16 ranges and
  `::highlight()` rules for the CSS Custom Highlight API).
- A JavaScript wrapper (`js/index.js`, with types): `load`, `loadSync`,
  `highlight`, `stylesheet`, `loadGrammar` and `loadLanguage` (grammars
  fetched on demand, with the ones they include), `highlightElement` and
  `highlightAll` (HTML, or ranges where the browser has the API).
- `scripts/build.sh` makes `pkg/`: the WebAssembly and wasm-bindgen's
  glue, the wrapper, and the minified grammars with a languages manifest.
- `Document`: a text being edited, kept highlighted as it changes (the
  library's `Document`), with columns in UTF-16 code units: `edit`,
  `highlight` (a number of lines, for slices of time between frames),
  `takeChanged` (`changed()` in the wrapper), `lineHtml` (classes, short
  classes or inline styles) and `lineRanges` (for the CSS Custom Highlight
  API), `line`, `lineCount`, `text`. A language added at runtime is made
  once for the grammars added so far and kept, as documents hold it.
- Features: `fast-languages` (default: JSON and Rust compiled in),
  `languages` (every grammar compiled in).

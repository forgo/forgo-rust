# Changelog

Notable changes to forgo_lib_code_wasm. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- The editor's half of forgo_lib_syntax_highlight_wasm, as a package of
  its own: `Document` (forgo_lib_code's, in UTF-16 columns)
  and the outline, for JavaScript (`document.js`, `document.d.ts`), the
  editor surface (`editor.js`) and the demo. It's built on
  forgo_lib_syntax_highlight_wasm: one WebAssembly module with both
  packages' exports, and the highlighting's wrapper as `highlighting.js`.
- Built with fat LTO and one codegen unit (the workspace's `wasm`
  profile): the WebAssembly is 10% smaller (1.28 MB, 417 KB gzipped), and
  opens a document 3–9% faster; keystrokes take the same time.
- `Engine` (`engine.js`, `engine.d.ts`): forgo_lib_code's `Editor`, run by
  VS Code's command IDs (`command(id, args)`), with its selections, VS
  Code's settings by name (`setOptions`), `copy`, `replace`,
  `setLanguage`, `setHiddenLines`, `takeEdits`, and all that `Document` shows. The
  WebAssembly is 1.66 MB with it (544 KB gzipped).
- The editor surface (`editor.js`) over `Engine`: many cursors, VS Code's
  keys (`keys.js`: `keymap`, for macOS, Windows and Linux) and mouse, a
  clipboard piece for each cursor, `command`, `selections` and
  `setOptions`. `editor.engine` replaces `editor.document`, and `change`
  has every edit made (`detail.edits`).
- `lineTokens(i)` on `Engine` and `Document`: a line as `[{ t, v }]`, `t`
  its role, for a page's own palette.
- `theme` on `Engine` and `Document`: with a built-in VS Code theme,
  `lineTokens` gives each piece its exact style, bracket colours too, and
  `themeColors` the editor's colours (`line_styles` in Rust).
- `highlighter({ theme })`: code as nodes, for forgo-ui's `<forgo-code>`,
  by role or in a VS Code theme.

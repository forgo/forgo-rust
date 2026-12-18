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
- `Document`'s `lineHtml` and `lineRanges` leave the line break out: an
  editor puts each line in its own element.
- `editor.js`: `Editor`, an editor surface over a `Document` (read-only for
  now), in plain JavaScript. Only the lines on screen (and a few around)
  are in the page, as one element each, with a gutter of line numbers; the
  rest of the text is highlighted in slices of idle time. A caret and a
  selection: arrows (by word with Alt, or Ctrl elsewhere), Home (the
  first non-blank, then the start), End, Page Up and Down, the text's
  start and end, select all, Shift to extend; a click, a drag, a double
  click (a word), a triple click (a line). A hidden textarea follows the
  caret, holding the selected text selected, so copying is the browser's
  own. `colors(theme)` is exported by the wrapper.
- `Editor` edits: typing and IME composition (through the textarea's
  `beforeinput` and composition events), Enter keeping the line's
  indentation, Backspace and Delete (by character, word with Alt or Ctrl,
  or to the line's start), Tab (to the next stop, or the selected lines
  indented) and Shift+Tab, cut, copy and paste (with nothing selected, the
  caret's line), drops, undo and redo (typing within a second one step).
  Options `readOnly` and `indent`; `replaceSelection`, `setText`, `undo`,
  `redo`, and a `change` event. An edit moves the lines' HTML after it and
  makes only what changed again: a keystroke in 2,000 lines takes about
  2 ms in Firefox.
- `Editor.theme` and `Editor.language` can be set: another theme is a
  class and colours swapped (lines keep their HTML), another language a
  new document over the same text (the selection and history stay). The
  caret doesn't blink when reduced motion is asked for.
- `demo/`: a page with the editor, the languages (fetched when picked),
  themes (the page takes the theme's colours), samples, a 20,000-line
  file, a file of your own, the caret's place and what each edit costs.
  CI opens it in headless Chrome too.
- `Document.typing`, `enter`, `backspace` and `toggleLineComment`: the
  library's editing as VS Code edits the language, in UTF-16 columns,
  each making its edit and giving it back (with the text it removed) and
  the selection after it. The editor types, breaks lines and deletes
  through them, keeps the closings it put in (to type over and delete
  with their openings), and toggles line comments with Cmd or Ctrl + /.
  `addConfiguration(name, json)` gives a grammar added at runtime its
  configuration, and `loadLanguage` fetches it with the grammar (the
  package's `grammars/configurations/`, 55 files, 44 KB in all), so every
  language edits by its rules.
- The editor in its theme's colours, as VS Code draws it: the caret,
  selection, current line, line numbers, brackets coloured by depth (the
  theme's bracket colours in turn, VS Code's where it sets none, an
  unexpected closing in its own colour) and the bracket at the caret and
  its pair boxed. `editorColors(theme)`; `Document.lineHtml` with
  `brackets: true` marks brackets as `hl-editor.bracket.N`;
  `Document.matchingBracket(place)`.
- The editor folds: VS Code's ranges (`Document.foldingRanges`), found
  again when there's time after an edit; a chevron in the gutter for each
  (shown on hover, or folded), a `⋯` after a folded line that unfolds it,
  Cmd+Alt+[ and ] (Ctrl+Shift+[ and ] elsewhere) on the innermost range
  at the caret; `fold`, `unfold`, `foldAll`, `unfoldAll`, `folded`,
  `foldingRanges`. Lines folded away aren't rendered; up and down skip
  them; a caret put inside a fold unfolds it; folds move with their lines
  as the text is edited.
- Sticky scroll, as VS Code's from folding ranges: the first lines of
  the blocks around the top line (up to five, outermost first, each while
  its block goes on below the lines pinned above it) stay pinned at the
  top with their numbers, following the horizontal scroll; a click goes
  to one. Option `stickyScroll` (on by default), `stickyLines`.
- Outlines: `Document.symbols()` (`{ name, kind, line, column, end,
  depth }`), `Editor.symbols`; sticky scroll pins symbols when there are
  any (a function's own line), else folding ranges; the demo shows the
  outline beside the editor, a click going to a symbol.
- Features: `fast-languages` (default: JSON and Rust compiled in),
  `languages` (every grammar compiled in).
- The editor's half is a package of its own,
  [forgo_lib_code_wasm](../forgo_lib_code_wasm): `Document`, `Keystroke`
  and the outline (Rust, the exports and the JavaScript class), the
  editor surface (`editor.js`) and the demo move there, with their tests.
  This package keeps the highlighting, and its WebAssembly is 148 KB
  smaller (1.27 MB, 388 KB gzipped). For packages built on it, `language`,
  `theme`, `RangeRender` and the `js` module (`HighlightRanges`, `js`) are
  public.
- Built with fat LTO and one codegen unit (the workspace's `wasm`
  profile): the WebAssembly is 9% smaller (1.15 MB, 372 KB gzipped) and
  highlights TypeScript, CSS and Python 2–3% faster in Node.

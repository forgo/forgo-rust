# Architecture

forgo-rust is a set of small, exact, fast libraries to build software on:
formats, text, languages, highlighting and editing. Each does one thing,
depends only on the layers below it, and is usable on its own: in a CLI, a
server, a native app, a terminal or a browser.

This file is the map: what each crate is for, how they fit, and where the
work is going. Each crate's README is its front door.

## Principles

- **Vertically integrated.** No third-party dependencies at run time (serde
  is an option; wasm-bindgen is the one exception, in `_wasm` crates). Our
  own parsers, regex engine, tokenizer and editor.
- **Exact where a reference exists.** Official test suites at 100%; VS
  Code's own tests where we follow VS Code.
- **Measured.** Every library has a benchmark crate against the best
  alternatives, and a reason for every loss.
- **Layered.** A crate depends only on lower layers. Data doesn't depend on
  engines; bindings only on what they bind; UI never imports an engine (it
  is handed one).
- **Small surface, documented.** Every public item documented with an
  example that runs.

## Crates

| Layer | Crate | What it is |
|---|---|---|
| Formats | `forgo_lib_json` | JSON, JSONC, JSON Lines |
| | `forgo_lib_yaml` | YAML 1.2.2 |
| | `forgo_lib_toml` | TOML 1.1 and 1.0 |
| | `forgo_lib_markdown` | CommonMark and GFM |
| | `forgo_lib_semver` | Semantic versions and requirements |
| Foundations | `forgo_lib_regex` | Oniguruma-compatible regular expressions; pattern sets searched as one |
| | `forgo_lib_text` | Text being edited: lines, positions (bytes, UTF-16), edits, selections, undo |
| Languages | `forgo_lib_languages` | The language registry, and VS Code's grammars and configurations, one feature each |
| Engines | `forgo_lib_syntax_highlight` | Tokenizing (TextMate grammars and our fast lexers), themes, HTML, ANSI and tokens |
| | `forgo_lib_syntax` *(later)* | Syntax trees for chosen languages |
| Code | `forgo_lib_code` | A headless editor core: a document's highlighting and structure, VS Code's editing commands over many selections, search |
| Bindings | `forgo_lib_code_wasm` | `forgo_lib_code` in the browser: the engine a UI drives |
| | `forgo_lib_syntax_highlight_wasm` | Highlighting alone in the browser, for pages that only show code |
| Tools | `forgo` | The CLI: `forgo highlight`, `forgo markdown render` |
| | `forgo_dev` | `cargo x`: the workspace's own tool (new crates, versions, docs) |
| | `forgo_docs` | The documentation sites, which `cargo x docs` makes |

Every crate here exists; the splits of [the roadmap](#roadmap)'s step 2
are done.

```text
            forgo (CLI)        forgo-ui  <forgo-code-editor>, <forgo-code>
                 |                   :  (handed an engine, never imports it)
                 |          forgo_lib_code_wasm   forgo_lib_syntax_highlight_wasm
                 |                   |                    |
                 |             forgo_lib_code             |
                 |            /       |      \            |
   forgo_lib_markdown  forgo_lib_text |  forgo_lib_syntax_highlight
                                      |      /        \
                          forgo_lib_languages      forgo_lib_regex
                                      |
                               forgo_lib_json
```

**Naming.** `forgo_lib_<concern>`: named for what it does, not how. `_wasm`
for browser bindings, `_bench` for benchmarks. Docs live at
`<concern>.forgo.software` (`yaml.`, `toml.`, `highlight.`, `code.`), and
forgo-ui at `ui.forgo.software`.

## The editor

Three parts, each replaceable:

1. **The core, `forgo_lib_code` (Rust).** It holds the text, many
   selections, the undo history, highlighting by line, and structure
   (brackets, folding, outline). It runs VS Code's editing commands: typing
   with the language's pairs and on-enter rules, comments, Cmd+D (add the
   next occurrence), select all occurrences, cursors above and below, and
   moving lines. Each command acts on every selection at once, as one step
   to undo. It is headless, so a terminal, a native app or a language server
   can use it too.
2. **The engine, `forgo_lib_code_wasm`.** The core behind the protocol
   below, in UTF-16 columns.
3. **The view, `<forgo-code-editor>` in forgo-ui.** Visual only:
   - virtual lines, the caret, selections and decorations;
   - input (keys, IME, clipboard, pointer) and accessibility;
   - keybindings, native to each OS, mapped to command names;
   - forgo-ui's tenets: no dependencies, no build step, shadow DOM.

   It is handed an engine as a property. A plain-text engine ships with it,
   so it works on its own.

### The engine protocol

The view asks; the engine answers. Places are `{ line, column }`, both from
0, the column in UTF-16 code units.

| Call | Gives | For |
|---|---|---|
| `lineCount`, `line(i)`, `text` | the text | the scroll height, copying, measuring |
| `lineTokens(i)` | a line in pieces: `{ t: role, v: text }`, or with a theme `{ t, v, s: CSS }` | painting, with nodes the view makes itself |
| `theme` (read and set), `themeColors` | a VS Code theme's name, and its editor colours | the opt-in themes |
| `selections` (read and set) | `[{ anchor, head }]`, the primary first | the carets and selections |
| `command(id, args)` | whether the text changed | every edit and move, at every cursor, as one step to undo |
| `takeEdits()` | `[{ from, to, text }]` | moving what's shown after a command |
| `changed()` | the lines to paint again | highlighting that reached further |
| `matchingBracket(place)`, `foldingRanges()`, `symbols()` | brackets, ranges, outline | boxes, gutter, sticky scroll |
| `setHiddenLines(ranges)` | | moves that pass over folded lines |
| `copy()` | the text, and a piece for each cursor | the clipboard |
| `setOptions(options)`, `setLanguage(id)` | | VS Code's settings, by its names |
| `highlight(lines)` | `true` when all are | highlighting in idle time |
| `free()` | | |

`Engine` in `forgo_lib_code_wasm` is this protocol (`engine.d.ts` has its
types). It can also give a line as HTML or as ranges, for a page without a
view of its own.

- **Command names are VS Code's command IDs:** `type`, `deleteLeft`,
  `cursorDown`, `editor.action.addSelectionToNextFindMatch`,
  `editor.action.commentLine`. So VS Code keybindings carry over, and VS
  Code's tests describe the behaviour.
- **Cost.** One keystroke is one call and one transaction, and the view
  asks only for the lines on screen. In a 20,000-line file a keystroke
  takes about 1 ms with one cursor and 3 ms with 1,000 in
  `<forgo-code-editor>` in Chrome, the DOM included.
- **Theming, in `<forgo-code>` and `<forgo-code-editor>` only:**
  - *Default: forgo-ui's palette.* Each piece of a line has a role
    (`keyword`, `string`, `comment`, `function`, `type`, …), mapped to
    `--forgo-code-<role>`.
  - *Opt-in: a VS Code theme*, exact, by its name
    (`theme="one-dark-pro"`). Pieces come with their styles, and the
    component takes the theme's own background, caret, selection and
    brackets.

  The rest of forgo-ui keeps its own theme representation.

## Documentation

Two tiers, built by our own tools:

- **The front door: each crate's README.** One screen: what it is, why
  it's better (with numbers), and the three things most people do, as
  examples that run as tests.
- **The book:**
  - guides by task (`docs/`);
  - the API reference (rustdoc, every item with an example);
  - how it works (`docs/design.md`: current truth only, with the dated log
    of measurements and decisions kept apart);
  - `COMPLIANCE.md`, the benchmarks' `RESULTS.md` and `CHANGELOG.md`.

`cargo x docs` builds each crate's site from these with
`forgo_lib_markdown` and `forgo_lib_syntax_highlight`, so the docs dogfood
the libraries ([forgo_docs](crates/forgo_docs)). It follows every link, and
CI fails on one that leads nowhere. Each site will deploy to its subdomain.

## Roadmap

One PR per step, each measured. A split changes no behaviour; the
benchmarks prove it.

The shared foundation (rand, bits, state, data, num, hash, and next
collections, tree, ffi and parallel) and the pngcrypt port have their
own plan, with status and method: [FOUNDATION.md](FOUNDATION.md).

1. **This map**, and a root README that lists every library.
2. **Split** `forgo_lib_syntax_highlight`:
   1. `forgo_lib_regex` (done, #110), its Oniguruma conformance and oracle
      with it; a friendlier pattern-set API than `dfa` as more engines use
      one.
   2. `forgo_lib_languages` (done, #111): the registry, grammars and
      configurations.
   3. `forgo_lib_text` (done, #112): `Document`'s text, positions and
      edits.
   4. `forgo_lib_code` (done, #113): the document, editing rules,
      brackets, folding and outline.
   5. `forgo_lib_code_wasm` (done, #114), split from
      `forgo_lib_syntax_highlight_wasm`, which is 148 KB smaller for it.
3. **Many selections** (done, #116 to #131) in `forgo_lib_text` and
   `forgo_lib_code`, with VS Code's command set, 391 of VS Code's own tests
   as conformance, and the browser's `Engine` and page editor over them.
4. **forgo-ui** (done but for the demo):
   - `<forgo-code-editor>` and its plain-text engine (forgo-ui #2);
   - lines in pieces with their roles, and VS Code themes for them (#132,
     #133);
   - forgo-rust's highlighter for `<forgo-code>`, and both theming modes
     (forgo-ui #3).

   The demo still moves to forgo-ui's site.
5. **Docs:**
   - `cargo x docs`: the sites from the Markdown there is, with search and
     the API reference (done);
   - every README rewritten as a front door, the rest of it as guides;
   - the sites deployed.

**Alongside: beating tree-sitter.**

| Measure | Today | Next |
|---|---|---|
| Keystroke latency | Ahead: a median of 15–31 µs against 0.2–6.5 ms | |
| First screen | Ahead: 0.18–1.1 ms against 6–18 ms | |
| Memory per document | Ahead on most files | |
| VS Code's exact colours | Only us | |
| Long minified lines | Behind | Keep the tokenizer's state at points along a line, with how far each match looked ahead |
| Syntax trees and queries | Behind | A spike, then trees for TypeScript and JavaScript, then Python, behind the structure API the editor already uses |
| Cold starts for some languages, download size | Behind | Budgets per language |

**On hold: independence from VS Code.** The engines are ours; what
comes from VS Code is data and a yardstick: 83 grammars, 7 themes, the
real Oniguruma as the regex oracle (archived in April 2025), 391 ported
tests, its command IDs and setting names, and the promise to behave
"exactly as VS Code". A path to owning the editor's behaviour outright,
cheapest first:

1. **Editor behaviour as our own specification.** The 391 ported tests
   rewritten as documented behaviour of ours (cursor movement, word
   boundaries, indentation). VS Code's command IDs and keybindings stay as
   an optional keymap preset.
2. **Our own themes.** The role palette is already the default; add more of
   ours, and make VS Code's themes an import.
3. **Our own grammars.** Our own grammar format for the 15 to 20 most-used
   languages, and syntax trees for a few. TextMate grammars stay loadable,
   brought by users, but nothing derived from VS Code ships. Tests are our
   own fixtures and properties (incremental highlighting equals a full
   re-highlight). Until a language has its own grammar, it keeps the
   TextMate one, so nothing regresses meanwhile. Months, for broad
   coverage.
4. **A regex dialect of our own.** Once the grammars are ours, Oniguruma's
   meaning matters only for imported grammars. Specify the dialect, and
   check it against a reference matcher written from that specification,
   as `forgo_lib_crypto` checks its providers. Oniguruma moves to the
   weekly third-party audit.
5. **The claims, last.** "VS Code-compatible" becomes a feature, not the
   definition.

Whatever happens to this plan, two grammars ship without the licence texts
they cite (`text.tex.markdown_latex_combined` and
`source.cpp.embedded.latex`): add the texts or drop the grammars.

## Decisions

2026-12-24 (the user):
- CI's gating tests use only data this repository builds itself.
  Third-party suites run in a weekly, cached audit
  (`.github/workflows/suites.yaml`).
- Independence from VS Code is documented above and on hold, behind
  refining the libraries and adding new ones.

2026-12-17 (the user):
- The crate map and names above.
- The editor's view lives in forgo-ui, visual only, handed its engine.
  forgo-rust may open PRs there from step 4, following forgo-ui's tenets.
- VS Code themes only in the two code components; forgo-ui's palette is
  the default there.
- Our own docs generator.

2026-12-16:
- Highlighting and structure, for a live web editor that behaves like an
  IDE, without being one.
- No dependencies.
- Structure for every language before syntax trees.

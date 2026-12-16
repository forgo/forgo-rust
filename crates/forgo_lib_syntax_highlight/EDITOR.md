# From highlighter to live editor (proposed, for review)

What comes after the highlighter: structure, and a live code editor on
the web with the behavior of an IDE, built on what's here. A design to
review before code, as H0 and the generated-lexers design (#74) were.

## Goal

- **Showing code** on the web: as fast, portable and light as it can be.
  The highlighter does this now.
- **A live editor** on the web that behaves like an IDE's: folding,
  outlines, bracket matching, auto-indent, selection by structure,
  symbols, rename within a file, completion, syntax errors. Not an IDE,
  and not an integration with one.
- **Better than tree-sitter**, the tool to beat, by measures that matter
  in a web editor (below), building on what's here.

Principles:

- **Vertically integrated, no dependencies.** The editor surface is our
  own, and so are the parsers and their runtime. VS Code's grammars and
  language configurations are pinned data we ship and test against, as
  the grammars are now. Other tools appear in the bench, never in the
  product. The API stays editor-agnostic, so an adapter for another
  editor could live outside the core.
- **Exact where there's a reference.** Highlighting is VS Code's, token
  for token; editing behavior follows VS Code's language configurations.
- **Measured first.** Each layer gets its metrics in the bench before it
  is optimized, as every step so far has.

## What "better" means: the scorecard

The bench grows these, measured against web-tree-sitter, CodeMirror 6
(Lezer), Monaco (vscode-textmate and Oniguruma in wasm) and Shiki:

| Measure | How |
|---|---|
| Keystroke to repaint | an edit in a large file, until the visible lines' highlighting and structure are up to date: p50 and p99 |
| First paint | a large file opened: until the visible lines are highlighted |
| Download | wasm and JS for the runtime, and for each language, gzipped |
| Memory | per open document, for large files |
| Accuracy | highlighting against VS Code (the colorize tests); folding, outline and selection against references |
| Robustness | minified files (100 KB lines), huge files, deep nesting, code broken mid-edit: time stays near linear |
| Breadth | languages with each feature |

Today's highlighter scoreboard (RESULTS.md, a quick run) already wins on
throughput, threads, latency and most first highlights; it loses on
allocations, peak heap, binary size, and first highlights of CSS and JSON.

## What exists

- **Tokens:** an Oniguruma-compatible regex engine; VS Code's TextMate
  tokenizer, exact on its colorize tests; automata per context (D1-D3);
  fast lexers for Rust and JSON. 72 languages.
- **Line state:** `State` and `Highlighter::render_line` carry a line's
  rule stack to the next, and stacks compare (`stacks_equal`): what
  re-tokenizing only what an edit changed needs.
- **Parsers with spans** for JSON, YAML, TOML and Markdown
  (`forgo_lib_*`), with edits that keep layout: structure, errors and
  formatting for those languages.
- **wasm:** a package with a JS wrapper (whole texts to HTML, stylesheets,
  grammars loaded on demand), tested in headless Chrome in CI.

## Layers

Each layer is usable on its own in a page, and builds on the one below.

1. **Tokens** (exists).
2. **Live document** (new). A text, edits, and each line's state:
   - an edit re-tokenizes from its first line until a line's new end state
     equals its old one, as VS Code does;
   - the visible lines first, the rest in slices of time (wasm runs on the
     page's one thread);
   - long lines in pieces, under a time budget, never quadratic;
   - offsets in UTF-16 for JS, UTF-8 inside.
3. **Structure for every language** (new, no code per language):
   - *regions*: every begin/end rule the tokenizer enters is a region with
     its scopes (a function, a class, a block, a string, a comment);
     nested, a tree, for folding, selection by structure, sticky headers
     and bracket matching;
   - *outline*: names scoped `entity.name.*` inside their regions;
   - *editing*: VS Code's `language-configuration.json` for each language
     (in the extensions already pinned, not yet fetched): comments,
     brackets, auto-closing and surrounding pairs, indentation and on-enter
     rules, folding markers, word patterns.
4. **Syntax trees** for chosen languages (new, per language): lossless
   trees that recover from errors and reparse what an edit touched; for
   symbols, references, rename, smarter completion and syntax errors. The
   approach is chosen by a spike (below). JSON, YAML, TOML and Markdown
   use the parsers they have.
5. **Language services** (new): symbols, references and rename within a
   file, completion, diagnostics, formatting.
6. **Front ends:** the wasm package grows a document API; the editor
   surface (below); the highlighter's HTML for showing code.

## The editor surface

Our own, in plain JS over the wasm core (no npm dependencies). The
proposal, to be proven by a prototype:

- **Input** through a hidden textarea that follows the caret: typing, IME
  composition, clipboard, and the platform's keyboard handling come
  through it, as in Ace and Monaco. (`contenteditable` needs much
  normalizing across browsers; canvas loses text selection, search and
  accessibility.)
- **View:** only the visible lines are in the DOM, as spans with classes
  or inline styles; the caret and selections drawn over them.
- **State in wasm:** the text, line states, structure and undo history;
  the JS side renders and forwards input.
- **Accessibility:** the textarea and an ARIA live region give screen
  readers the line and selection, as Monaco does.

## Syntax trees: the spike

Before building per language, a spike compares three approaches on JSON
and part of TypeScript:

- **a. Tree-sitter's grammars on our own runtime:** their grammars
  (MIT, `grammar.json`) compiled to compact tables, a GLR runtime in Rust,
  and each grammar's hand-written C scanner ported. Their whole set of
  languages and queries becomes usable; it means rebuilding their core.
- **b. Hand-written parsers** that recover from errors and build lossless
  trees (rust-analyzer's way): the best errors and reparsing, the most
  work per language.
- **c. Parsers over our own tokens:** the tokens and their nesting are
  known already (layers 1 and 3), so only declarations and statements are
  left to parse. The smallest; maybe enough for symbols and navigation.

Measured on each: reparse after an edit in 10,000 lines, KB per language,
error recovery on a set of broken files, lines of code per language. The
results go in this document, and the choice is yours.

## Plan

One PR per step, measured as before.

- **A. The highlighter, finished.** A1 first highlights (D5, #91, merged).
  A2 long lines: minified and one-line inputs in the bench, then near
  linear. A3 memory: the rule stack's frames in an arena; scope lists.
  A4 the theme built faster. A5 strict runs on a quiet machine, sizes per
  language, the scoreboard published.
- **B. The live document.** B0 the editor's metrics in the bench (native,
  and in headless Chrome). B1 the document in Rust: edits, line states,
  re-tokenizing what changed, the visible lines first, time slices.
  B2 its wasm API. B3 the editor surface, read-only: virtual lines,
  caret, selection. B4 editing: input, IME, clipboard, undo. B5 a demo
  page.
- **C. Structure for every language.** C1 the language configurations,
  fetched and pinned. C2 editing by them: brackets, auto-closing,
  comments, indentation, on enter. C3 the region tree: folding, selection
  by structure, sticky headers, bracket matching. C4 outlines. C5 JSON,
  YAML, TOML and Markdown from their parsers.
- **S. The syntax-tree spike** (alongside C).
- **D. Syntax trees** for TypeScript and JavaScript, then Python, by the
  approach chosen.
- **E. Language services** on C and D.

Order: A (under way), B, C; S alongside C; then D and E.

## Decisions

Made (2026-12-16):

- Both the highlighter and structure; a live web editor with an IDE's
  behavior is the target; not an IDE.
- No dependencies: our own editor surface, parsers and runtime.
- Structure for every language before syntax trees; the parser approach
  chosen after the spike; TypeScript and JavaScript first, then Python.

Open, with what I'd suggest:

1. **Crates.** `forgo_lib_code` for the document, structure and services
   (Rust, no dependencies; the highlighter and the format libraries
   behind features), and `forgo_lib_code_wasm` for its wasm API and the
   editor surface's JS. *Suggested.*
2. **wasm-bindgen**, the one dependency left (allowed today for wasm
   crates). Our own glue would need `#[unsafe(no_mangle)]` exports in a
   small shim. *Suggested: keep it for now, replace it after B2, when the
   API has settled.*
3. **Long lines.** No cut-off (VS Code stops at 20,000 characters):
   tokenized in pieces under a time budget. *Suggested; to be measured.*
4. **Download budgets.** Set after B0 measures them. *A first guess: the
   runtime under 300 KB gzipped, a language under 100 KB.*

## Risks

- **Long lines** are where TextMate engines are weakest; the bench has no
  such input yet (A2).
- **The editor surface** is the largest piece of new work: input methods,
  selection and accessibility across browsers. The prototype (B3, B4)
  decides how far the plan above holds.
- **Syntax trees** for every language are months of work; the spike keeps
  that choice measured, and layer 3 gives every language structure
  without it.
- **Memory**: a scope list for every token and a rule stack for every
  line. A3 cuts it; a document of a million lines will show what's left.

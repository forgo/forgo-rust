# forgo_lib_highlight: design (H0, for review)

This document proposes the design of `forgo_lib_highlight`, the third library of the plan, so it can be reviewed before any code is written. Open questions are listed in [Decisions wanted](#decisions-wanted); the rest is a proposal to accept, change or reject.

## Goals

- **Correct.** It colours code as the editor people know does (VS Code), because it can run the same TextMate grammars.
- **Fast.**
  - The common languages get lexers of their own, faster than any regex-driven highlighter.
  - The TextMate engine is competitive with syntect and vscode-textmate.
- **Everywhere.**
  - Native, wasm and the browser, from one safe Rust crate with no dependencies (wasm-bindgen only in the wasm package).
  - Sizes small enough to ship to a browser per language.
- **Good output.**
  - HTML with classes or inline styles, ANSI for terminals, and tokens for anything else.
  - VS Code themes work as they are.
- **Incremental.** Line-by-line state, so an editor re-highlights only the lines an edit changes.
- **Held to the family's bar.** Safe Rust, conformance tests (here, against the grammars' own behaviour), a scoreboard with a reason for every tie and loss, and docs and examples that run as tests.

## Non-goals (for now)

- Precise, parser-based highlighting (tree-sitter style). The plan leaves this as a later `precise` backend.
- Semantic highlighting (types from a language server).
- Editing grammars at runtime: grammars are compiled ahead of time, though any VS Code grammar can be compiled.

## Architecture

```
            ┌──────────────── front ends ────────────────┐
            │ Rust API · wasm package (JS/TS) · CLI      │
            └──────────────────────┬─────────────────────┘
                                   │ tokens (ranges + scope stacks)
┌──────────────────────────────────┴───────────────────────────────┐
│ core: Language, Highlighter, line State, Scope, Theme, renderers │
│       (HTML classes / inline styles, ANSI, token iterator)       │
└───────────────┬───────────────────────────────┬──────────────────┘
                │ Grammar trait                 │
   ┌────────────┴────────────┐     ┌────────────┴─────────────────────┐
   │ `fast`: own lexers      │     │ `textmate`: TextMate engine      │
   │ table-driven state      │     │ compiled grammar blobs + our own │
   │ machines from a Rust DSL│     │ Oniguruma-compatible regex VM    │
   └─────────────────────────┘     └──────────────────────────────────┘
```

Both backends produce the same thing: for each line, tokens with a range and a scope stack. The core and the renderers don't know which backend made them.

## Core API (sketch)

```rust
use forgo_lib_highlight::{Highlighter, Language, Theme, html};

// One-shot: a language by name or file extension, a theme, HTML out.
let rust = Language::find("rust").unwrap();            // or Language::for_path("main.rs")
let theme = Theme::github_dark();                      // built in, or Theme::from_vscode_json(text)?
let out: String = Highlighter::new(&rust).to_html(code, &html::Options::classes());

// Line by line, keeping state (editors, streaming):
let mut state = rust.start();                          // State: Clone + Eq + Hash
for line in code.split_inclusive('\n') {
    for token in rust.tokens(&mut state, line) {       // Token { range, scopes: ScopeStack }
        // ...
    }
}

// Terminals:
let ansi = Highlighter::new(&rust).to_ansi(code, &theme, ansi::Colors::TrueColor);
```

- **`Language`**: a compiled grammar from either backend, plus its names, aliases, file extensions and first-line patterns. `Language::find` looks it up among the languages the build has (features).
- **`State`**: what a line leaves open, such as a block comment, a string, or a here-doc's terminator. It is small, `Clone`, `Eq` and `Hash`. An editor stores one per line and stops re-highlighting when a changed line ends in the same state as before.
- **Scopes**: TextMate scope names (`keyword.control.rust`, `string.quoted.double.json`):
  - interned to atoms and packed, like syntect's `u128` with up to 8 atoms;
  - a token carries the stack of scopes it is inside, so `source.rust meta.function.rust entity.name.function.rust` matches theme selectors as TextMate means them.
- **`Theme`**: VS Code theme JSON, read with `forgo_lib_json`.
  - Its `tokenColors` selectors (with descendant and exclusion syntax) are compiled into a matcher.
  - A scope stack's style is cached per stack, since stacks repeat a lot.
  - It ships with a few built-in themes; see the decisions below.
- **Renderers**:
  - **HTML with classes**: `<span class="…">`, plus a stylesheet generated from any theme. Page weight stays small, and light and dark themes switch with CSS alone.
  - **HTML with inline styles**: for email, feeds and anywhere without a stylesheet.
  - **ANSI**: truecolor, 256 or 16 colours; bold, italic and underline from the theme.
  - **Tokens**: for any other output, such as the browser's CSS Custom Highlight API (see the wasm package).
- **Errors**: there are none when highlighting. Every text highlights; a grammar that fails at runtime (a regex step limit, below) falls back to plain text for the rest of that line, and says so through a counter, not a panic.

## Backend 1: `fast` lexers

Hand-tuned lexers for the top languages, described in a small Rust DSL and compiled at build time (a `build.rs`, or `const` tables) into table-driven state machines:

```rust
// Sketch of the DSL: states, each a list of rules tried in order at a position.
lexer! {
    language: "rust",
    state Main {
        "//" line_comment            => scope "comment.line.double-slash.rust";
        "/*" push BlockComment       => scope "comment.block.rust";
        r#"r#*""# push RawString     => scope "string.quoted.double.raw.rust";
        '"' push String              => scope "string.quoted.double.rust";
        keyword["fn", "let", "match", ...] => scope "keyword.other.rust";
        ident                        => scope from_context;   // function call, type, macro...
        number                       => scope "constant.numeric.rust";
        ...
    }
    state BlockComment { "/*" push BlockComment; "*/" pop; ... }   // nesting
}
```

- **No regex engine.**
  - Rules are literals, byte classes, keyword sets (a perfect hash), and a few built-in recognizers: identifiers (Unicode XID), numbers per language, strings with escapes.
  - Byte classes are scanned eight bytes at a time (the `swar.rs` the other libraries share).
- **Scope names** are the TextMate grammar's own for each construct, so themes look the same with either backend.
- **First languages** (H2): Rust, JavaScript and TypeScript, Python, Go, JSON, YAML, TOML, Bash, HTML, CSS, Markdown. About 30 more come in H10.
- **Golden tests** (H5) keep them honest:
  - each fast lexer's tokens on a corpus are compared with the TextMate grammar's, through the `textmate` backend;
  - they are compared at the level a theme can see: the style each character gets under a reference theme, so harmless differences in nesting don't fail;
  - every difference is either fixed or listed, as with the Markdown spec's known failures.

## Backend 2: `textmate`

Runs real `.tmLanguage.json` grammars (VS Code's built-in ones, and others with permissive licenses), as vscode-textmate does:

- **Rules**: `match`; `begin`/`end` and `begin`/`while` with captures; `include` of `$self`, `$base`, repository items and other grammars (embedded languages, such as CSS in HTML or code blocks in Markdown); `injections`; `contentName`; backreferences from `begin` into `end`.
- **The engine**:
  - At each position, the rules of the current state are tried as one combined scan for the earliest match (an "OnigScanner").
  - Results are cached per line and rule set, as vscode-textmate does.
  - Each pattern has a required literal or first-byte set, computed at compile time, so positions that can't match are skipped.
- **Compiled grammars.** A build tool (a `cargo x` command in `forgo_dev`) compiles grammar JSON ahead of time into a compact binary blob:
  - the rule graph;
  - each regex parsed, checked and turned into bytecode;
  - the scope names interned.

  At runtime there is no JSON parsing and no regex compiling. Blobs are embedded per language behind features, or loaded at runtime (the wasm package fetches them on demand).

### The regex engine (H3)

A backtracking VM for the Oniguruma syntax that TextMate grammars use:
- **Syntax:**
  - lookahead and lookbehind;
  - backreferences, named groups, atomic groups and possessive quantifiers;
  - `\G` (where the last match ended);
  - `\A`, `\z` and `\Z`;
  - `\h`, `\p{…}` Unicode properties, POSIX classes;
  - `(?i)`, `(?x)` and `(?m)` with Oniguruma's meanings;
  - conditionals.
- **Matching:** on bytes of UTF-8 text, with character semantics where the syntax needs them.
- **Safety:** a step limit per match, so a pathological grammar or input can't hang (the line is left plain, as above); no recursion (the VM keeps its own stack); no `unsafe`.
- **Speed:** literal prefixes and required literals found at compile time; one-pass and DFA-like fast paths for the many simple patterns (keyword alternations, `\b(?:a|b|c)\b`).
- **Tests:** the Oniguruma test cases for the syntax we support (the `test_utf8.c` corpus, adapted), plus every regex of every bundled grammar compiled in CI.

## Front ends

- **Rust crate** features:
  - `fast` (default);
  - `textmate`;
  - one feature per language (`lang-rust`, ...) and a `langs-all`;
  - `html` and `ansi` renderers (default);
  - `themes` (the built-in ones).
- **wasm package** (H6), with wasm-bindgen, already allowed:
  - a JS/TS wrapper: `highlight(code, lang, { theme, format })` to an HTML string;
  - `highlightElement(el)` for the DOM;
  - a CSS Custom Highlight API mode, which paints ranges without changing the DOM (Chrome, Edge, Safari 17.2+, Firefox 140+), and falls back to spans elsewhere;
  - languages loaded on demand as blobs.
- **CLI** (H7):
  - `forgo highlight FILE [--lang L] [--theme T] [--format html|ansi|tokens]`;
  - `forgo markdown render FILE [--highlight]`;
  - `forgo highlight --list` for languages and themes.
- **Markdown** (H8): a `Highlighter` for `forgo_lib_markdown`'s hook. The code block's language goes to `Language::find`; unknown ones are left to Markdown's plain `<pre><code>`.

## Assets and licences

- **Grammars:**
  - VS Code's built-in grammars (MIT; some carry their upstream's licence, recorded in VS Code's `cgmanifest.json`);
  - the `tm-grammars` collection that Shiki uses, for breadth (each grammar's licence recorded);
  - only permissive licences (MIT, BSD, Apache-2.0, and similar).

  A manifest in the crate lists each grammar's source, commit, licence and SHA-256, and COMPLIANCE.md reproduces it.
- **Themes:** a small built-in set, with any VS Code theme JSON loadable at runtime.
- **Where the JSON lives:** fetched at a pinned commit by a script, like the spec suites of the other crates, and compiled into blobs that are committed (see the decisions below).

## Benchmarks (H9)

The same harness, saved runs and scoreboard as the other libraries:
- **Compared against:**
  - syntect (TextMate, Rust);
  - tree-sitter-highlight and inkjet (tree-sitter);
  - Shiki (vscode-textmate and Oniguruma, through the Node driver pattern of the YAML bench).
- **Measured:**
  - lines per second per language, for each backend;
  - cold start (loading a grammar);
  - memory;
  - wasm size per language;
  - HTML size;
  - agreement with VS Code's colours (the golden tests' numbers).

## PRs

As in the plan:
- H1: core, renderers and themes.
- H2: `fast` lexers for the first languages.
- H3: the regex engine.
- H4: the `textmate` backend and the grammar compiler.
- H5: golden tests.
- H6: wasm.
- H7: CLI.
- H8: Markdown.
- H9: bench crate.
- H10: more languages and performance.

H3 can start alongside H1 and H2, since it depends on nothing else.

## Decisions wanted

1. **HTML class names.** Pick one of:
   - (a) short classes from a fixed vocabulary (`hl-k` keyword, `hl-s` string, …, like Pygments), with a theme mapped onto them, which gives the smallest HTML;
   - (b) classes from the scope's first atoms (`hl-keyword hl-control`), which gives full theme fidelity and bigger HTML;
   - (c) both, by option.

   **Proposal: (c), defaulting to (b)**, so that VS Code themes look exactly right.
2. **Built-in themes.** Proposal: GitHub Light and Dark, One Dark, Solarized Light and Dark, and a high-contrast pair. All MIT; about 10 KB each, compiled.
3. **Grammar blobs: committed, or built?** Committed blobs make builds fast, offline and reproducible (the source JSON is fetched only to regenerate them, as `scripts/entities.py` does), at a cost of about 50–300 KB per language in the repository. Building from fetched JSON at build time needs network or vendored JSON. **Proposal: commit the compiled blobs**, regenerated by a script with pinned sources.
4. **Grammar sources.** Proposal: VS Code's built-in grammars first (the colours people expect), then `tm-grammars` for the rest.
5. **Markdown integration direction.** Pick one of:
   - (a) `forgo_lib_highlight` has an optional `markdown` feature that implements the Markdown crate's `Highlighter`;
   - (b) `forgo_lib_markdown` has an optional `highlight` feature.

   **Proposal: (a)**. The Markdown crate keeps no dependency at all, and the highlighter can depend on Markdown's small trait.
6. **First fast languages.** The plan's 11 (Rust, JS/TS, Python, Go, JSON, YAML, TOML, Bash, HTML, CSS, Markdown). Keep these, or swap some, for example C/C++, Java or SQL?
7. **The regex engine as its own crate?** It is useful beyond highlighting: an Oniguruma-compatible, safe, dependency-free engine. Proposal: start inside `forgo_lib_highlight` (`regex` module, not public), and split it into `forgo_lib_regex` if it proves itself.
8. **Name.** `forgo_lib_highlight` as planned, or `forgo_lib_syntax`?

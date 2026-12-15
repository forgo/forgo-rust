# forgo_lib_syntax_highlight: design (H0)

The design of `forgo_lib_syntax_highlight`, the third library of the plan, reviewed before any code was written. The questions it left open were settled on 2026-12-13; see [Decisions](#decisions). Later PRs update this document when the design changes.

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
use forgo_lib_syntax_highlight::{Highlighter, Language, Theme, html};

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
  - It ships with a few built-in themes (decision 2 below).
- **Renderers**:
  - **HTML with classes**: `<span class="…">`, plus a stylesheet generated from any theme. Light and dark themes switch with CSS alone.
    - Scope classes (the default): one `<span class="hl-SCOPE">` per scope, nested as scopes nest, written only around text. The stylesheet turns each rule of the theme's trie into `:where(:is([class="hl-a.b"],[class^="hl-a.b."]))`-style selectors of equal specificity, in VS Code's ranking order, with `inherit` for unset settings, so the cascade picks what vscode-textmate picks. A test runs a CSS cascade against `Theme::style` over every built-in theme: colours, italic and bold always agree. Underline and strikethrough can't be taken off inside a scope in CSS, so they differ rarely.
    - Short classes: Pygments' vocabulary (`k`, `s2`, `nf`, …), flat, so Pygments, Rouge, Chroma and Hugo stylesheets work as they are.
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

### What H2a settled

H2 comes in parts, one or a few languages each; H2a is the framework and
JSON (with JSONC and JSON Lines, whose grammars are JSON's under other
names).

- **Lexers are plain Rust, not a DSL.** The grammars give scopes by
  context (a function's name after `fn`, a key before `:`), which takes
  code more than token rules, and plain code over the line's bytes is the
  fastest there is. Each lexer (`src/fast/<language>.rs`) is a small
  state machine over a shared `Line`, which writes scopes straight to
  the renderer and keeps the line's `State` (the lexer's contexts and the
  scopes open). There are no regexes and no tables to load.
- **Exactly the grammar's scopes, not only its colours.** A lexer follows
  its grammar rule for rule (the earliest match, the rules' order,
  Unicode's `\w`, `\d` and `\s`, the line break's scopes), and the
  tests compare every character's scopes with the TextMate backend: on
  VS Code's fixtures, on random text, line by line. Comparing scopes, not
  styles, means every theme agrees, and the HTML is the same.
- **Choosing a backend:** with `fast` on, a built-in language that has a
  fast lexer uses it; `Grammars::builtin().language(scope)` gives the
  TextMate grammar. TextMate grammars that embed the language (JSON in a
  Markdown code block) embed its TextMate grammar.
- **Speed**, measured quickly on a busy machine: JSON tokenizes at
  roughly 150–350 MB/s, against 1.5–3.5 MB/s for its TextMate grammar.
  HTML output then bounds the speed (30–100 MB/s), for H9 and H10.

### What H2b settled

Rust's grammar is regexes, not a few contexts: about a hundred rules, with
look-arounds, `\b`, and backtracking that changes matches. The lexer
keeps one function per rule, named after the grammar's repository entry
and commented with its regex, and the contexts call them in the grammar's
order at every position (most rules have no `\b` at their start, so they
match inside words: `xmod a` holds a module). Each regex's backtracking
is worked out by hand where it can change the match (`1.5a` is the float
`1.`, as the grammar has it). The random tests and the repository's own
Rust (354 files) find no difference.

At about 50 MB/s of CPU time (quick measure, busy machine) it is some
60 times the TextMate grammar's speed. JSON's lexer, with few rules, runs
at several hundred. The rest is for H10: classifying a word once per
position instead of once per rule.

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

Built in H3 (`src/regex/`). The target is exactly what VS Code runs:
vscode-oniguruma bundles Oniguruma **6.9.8**, so its semantics and its
Unicode 14.0 tables, not the latest release's. The oracle is the real
thing: `scripts/build-oniguruma.sh` builds Oniguruma 6.9.8 from source in
CI, and a test compares compile errors and captures on every pattern of
VS Code's grammars. Oniguruma's own `test_utf8.c` runs too, with a ratchet
of known failures (features no grammar uses). What the sketch below
planned and what H3 settled differ in one place: a step limit counts
backtracks (Oniguruma's 10,000,000), and a search that reaches it finds
nothing.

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

### A first speed pass

After H2b the user chose exact lexers only, with the TextMate engine
made faster for every other language. The first pass works inside the
regex engine, checked by the oracle (no difference on any pattern):

- searches skip positions where a pattern can't match: the bytes every
  match needs (from its literals, small sets and look-aheads; for an
  alternation, one of each branch's) bound where it can start, through
  a table of each byte's last place on the line made once per line;
  a pattern starting with `^` is tried at line starts only, one starting
  with `\b` only at word boundaries;

- a greedy repeat of one character is one instruction, not a choice per
  character, and possessive when what follows can't start with one of
  its characters (the bytes what follows a node must start with are
  worked out while compiling);
- an alternation of literals (keyword lists) is one instruction that
  tries only the alternatives that can start with the byte at hand;
- case-insensitive sets find their case variants through an index,
  which halves the compile time of grammars written with `(?i)` (CSS);
- one- and two-byte literals are compared inline.

On a quick measure (CPU time, busy machine), TypeScript highlights 2.4
times as fast, Rust 2.2, Go 2, Python 1.65, CSS 1.4, Markdown 1.35.
TypeScript's grammar went from 29 VM runs per byte to 6, Rust's from
4.8 to 1. What remains is mostly scanning: each pattern of a context
searched along the line on its own (as vscode-oniguruma does). Bounding
each pattern's search by the best match found so far, and a DFA ahead
of the costliest patterns, are next.

### H10a: first highlights and allocations

The bench crate (H9) showed two costs beyond speed. A program's first
highlight read all 83 grammars' JSON (17 ms, even for a fast lexer), and
the TextMate path allocated about 3.5 times per byte of JavaScript. Now
the registry keeps the built-in grammars' JSON and reads each when first
wanted (Rust's first highlight: 1 ms), and allocations are down by about
three quarters (sampling showed where): captures of up to eight groups
kept in place, scope nodes shared through a small cache, rule names
borrowed, injection selectors matched once per stack, and frames whose
positions lapse at the next line (tagged with the line they were pushed
on) instead of a stack rebuilt for each line. Speed is about the same;
the oracle and golden tests find no difference.

### H10b: look-aheads as prefilters

CSS was the slowest language (0.6 MB/s): its selector rules begin with a
look-behind and a look-ahead and match nothing themselves, so no first
byte limited where they were tried, and each try paid for the
look-behind's alternatives. The bytes a leading positive look-ahead needs
now limit where a pattern starts too (intersected with what it matches
first, or alone for a pattern that matches nothing): bootstrap.css goes
from 0.63 to 1.0 MB/s, TypeScript and Python gain 7–11%. Then each
pattern of a context is searched only up to the best match the patterns
before it found (a later pattern wins only by matching earlier); the
scanner remembers "nothing before here" and searches on from there when
asked again. CSS gains another third, Python a fifth, TypeScript a
tenth.

### What H4a settled

The tokenizer is a port of vscode-textmate, so its output is VS Code's: the
colorize tests of VS Code are its golden tests (tokens and scopes of all
109 fixtures, and colours with VS Code's default themes). H4 comes in two
parts: H4a, the tokenizer (internal) and those tests; H4b, the public
`textmate` backend (built-in languages from compiled grammars, grammars
loaded at runtime, the `Highlighter` running them).

### What H4b settled

- **Grammars ship as minified JSON for now, not binary blobs.**
  `scripts/grammars.py` writes VS Code's grammars to `grammars/` (4.9 MB
  for all 83, committed, as decision 3 has it), and each is embedded with
  `include_str!` behind its features. A language's grammar is read and
  compiled on first use (a `OnceLock`), and its regexes are compiled as
  the tokenizer first needs them, so a program pays only for the
  languages it highlights. The binary form (the rule graph and compiled
  regexes) waits for measurements: H9's cold-start benchmark says whether
  it is worth its complexity, and the wasm package (H6) may want it for
  size.
- **Features:** `languages` (on by default) turns on every `lang-<id>`,
  one per VS Code language id. Grammars without a language of their own
  (embedded ones, injections) come with the languages that include them
  or that they're injected into.
- **Lookups:** `Language::find` (ids, aliases, extensions, and the names
  VS Code's Markdown grammar knows code blocks by), `for_path` and
  `for_first_line` (VS Code's guesses, checked on every colorize fixture).
- **Runtime grammars:** `Grammars`, a registry of grammars by scope, with
  or without the built-in ones; a `Language` made from it shares the
  registry, so its grammar can include any grammar added to it.
- **Line state:** `State` holds the TextMate rule stack. It compares and
  hashes by the stack's rules and scopes, so an editor can stop
  re-highlighting at the first line whose end state is unchanged.

## Generated lexers (proposed, for review)

After H2b the user chose exact lexers only, and hand ports where they're
reachable. Python's grammar turned out to need an exact port of some 4,000
to 6,000 lines (106 begin/end rules, against Rust's dozen), and the user
asked to reconsider generating lexers from the grammars instead. This
section proposes how, and asks for a decision before any code.

### What the numbers say

- **The grammars are big.** VS Code's 83 grammars hold 8,964 distinct
  regexes, which compile to 484,028 VM instructions. TypeScript alone has
  366 regexes and 43,802 instructions; C++ and JavaScript about as many.
- **Where the time goes** (TypeScript, after H10b): the regex VM about
  two thirds, the scanner (choosing among a context's patterns) about a
  quarter, the tokenizer and the output the rest.
- **Where a first highlight's time goes:** reading a grammar's JSON,
  building its rules, and compiling the regexes it reaches. TypeScript
  takes 80 ms, CSS 20, Markdown 53 (its embedded languages), against a
  millisecond for the fast lexers.

### Options

1. **Every regex as Rust code.** Exact by construction, but about a
   million lines of generated Rust for the 83 grammars, and over 100,000
   for TypeScript alone: build times and binary size out of reach.
2. **A different engine** (DFAs and the like): fast, but backtracking with
   captures, look-arounds and back references, as the grammars use them,
   can't be matched that way in general. It could serve as a prefilter.
3. **Precompiled grammars, and code for the hot patterns** (proposed):
   every grammar compiled ahead of time into static data, nothing parsed
   or compiled at runtime; and, for the languages that matter most, Rust
   code generated for the few dozen patterns that do most of the work,
   found by profiling real code.

### Proposed phases

- **G1: precompiled grammars.** A build tool (in `forgo_dev`, or the
  grammar script) writes each built-in grammar as static data: its rules
  and their scanners' pattern lists, and every regex's compiled program
  (instructions as compact words, sets as ranges, literal tables). The
  crate embeds that instead of the JSON. Expected: a first highlight in
  any language within a few milliseconds; no grammar memory on the heap.
  Checked by comparing every stored program with the one compiled from
  its source, and by the golden tests. Size: measured against the 4.9 MB
  of JSON, with a compact encoding to stay at or under it.
- **G2: generated code for hot patterns,** behind a measured gate.
  - For each chosen language, the patterns are profiled on a corpus
    (VS Code's fixtures, the bench inputs, real code): VM steps per pattern.
  - The ones that cover about 90% of the steps (expected: dozens per
    grammar, not hundreds) get a generated Rust function. It runs the same
    program, with its instructions inlined (threaded code), and with plain
    code for simple shapes (literals, keyword lists, character runs).
  - Exactness: generated against interpreted on every search the tests
    make, the Oniguruma oracle, and the golden tests.
  - **Gate:** a prototype on TypeScript first. Go on only if it at least
    halves the VM's share, and stays within a budget (proposed: under
    10% more build time, under 1 MB more binary for the 11 languages).
- **G3: generated scanners.** For each context of those languages, one
  table from first byte to the patterns that can start there, across all
  of them; the line is scanned once, trying candidates by position (the
  same earliest-then-first choice as now), instead of each pattern
  searching on its own.
- **G4: rollout.** The plan's 11 languages get G2 and G3; every other
  language gets G1. The fast lexers stay where they exist (JSON, Rust).

### What it should give

From the profile: G1 brings every language's first highlight close to
the fast lexers'. G2 and G3 aim at TypeScript and the rest of the 11
running about twice as fast as now, which is close to tree-sitter's
speed, while giving VS Code's scopes exactly. The fast lexers would remain
several times faster again.

### For decision

1. Go ahead with G1 (low risk, useful on its own)?
2. G2 and G3 behind the TypeScript prototype's gate, with the budgets
   above (or others)?
3. Which languages get generated code (proposed: the plan's 11)?

## Front ends

- **Rust crate** features:
  - `fast` (default);
  - `textmate`;
  - one feature per language (`lang-rust`, ...) and `languages` for all (H4b);
  - `themes` (the built-in ones, default).

  The renderers are not features: code a program doesn't call is left out of its binary anyway. Features gate data that lookups by name would otherwise pull in (themes, languages).
  - `markdown`, for `forgo_lib_markdown`'s highlighter hook (H8).
- **wasm package** (H6), with wasm-bindgen, already allowed:
  - a JS/TS wrapper: `highlight(code, lang, { theme, format })` to an HTML string;
  - `highlightElement(el)` for the DOM;
  - a CSS Custom Highlight API mode, which paints ranges without changing the DOM (Chrome, Edge, Safari 17.2+, Firefox 140+), and falls back to spans elsewhere;
  - languages loaded on demand as blobs.

  **What H6 settled:** the package is its own crate,
  `forgo_lib_syntax_highlight_wasm`, built by `scripts/build.sh` with
  wasm-bindgen's CLI (`--target web`) into `pkg/`. Its WebAssembly holds
  the engine, the themes and the fast lexers (about 1 MB, 300 KB
  gzipped; the data, not the code, makes most of it). Other grammars are
  the minified JSON of `grammars/`, fetched on demand: `Grammars::missing`
  says what a grammar still needs, and `grammars/languages.json` maps
  names to scopes. Ranges for the Custom Highlight API are UTF-16
  offsets with highlights named after their style (`hl-ff7b72`), so
  elements highlighted apart share them; the API paints colours and
  decorations, not italic or bold. Tests: in Rust, in Node, and in a
  headless Chrome in CI.
- **CLI** (H7). Settled: the commands live in the `forgo` binary, with
  its own small argument parser (no dependencies); output is ANSI for a
  terminal and HTML otherwise, and `tokens` prints each token's scopes
  (as VS Code's scope inspector does). `forgo markdown render
  --highlight` (or `--classes`) colours code blocks through H8's
  integration.
  - `forgo highlight FILE [--lang L] [--theme T] [--format html|ansi|tokens]`;
  - `forgo markdown render FILE [--highlight]`;
  - `forgo highlight --list` for languages and themes.
- **Markdown** (H8): a `Highlighter` for `forgo_lib_markdown`'s hook. The code block's language goes to `Language::find`; unknown ones are left to Markdown's plain `<pre><code>`. Settled: `html::Options` itself implements the trait (feature `markdown`), so the options that choose classes or inline styles, and the theme, are what's passed: `HtmlOptions::default().with_highlighter(&html::Options::scopes())`. The `<code>` keeps Markdown's `language-…` class.

## Assets and licences

- **Grammars:**
  - VS Code's built-in grammars (MIT; some carry their upstream's licence, recorded in VS Code's `cgmanifest.json`);
  - the `tm-grammars` collection that Shiki uses, for breadth (each grammar's licence recorded);
  - only permissive licences (MIT, BSD, Apache-2.0, and similar).

  A manifest in the crate lists each grammar's source, commit, licence and SHA-256, and COMPLIANCE.md reproduces it.
- **Themes:** a small built-in set, with any VS Code theme JSON loadable at runtime.
- **Where the JSON lives:** fetched at a pinned commit by a script, like the spec suites of the other crates, and compiled into blobs that are committed (decision 3 below).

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

H3 can start alongside H1 and H2, since it depends on nothing else. In practice H3 and H4 come before H2: with the TextMate backend in place, each fast lexer is checked against VS Code's grammar from its first commit.

## Decisions

Settled in review on 2026-12-13:

1. **HTML class names: both, by option, defaulting to scope classes.**
   - The default takes classes from the scope, so VS Code themes look exactly right. H1 settled the form: one class, the whole scope name (`hl-keyword.control.rust`), matched by prefix in the stylesheet, which keeps the match exact (`keyword.control` doesn't match `meta.keyword.control`).
   - The option is short classes from a fixed vocabulary for the smallest HTML. H1 uses Pygments' own (`k` keyword, `s2` string, …), with a theme mapped onto them, so existing stylesheets work too.
2. **Built-in themes:** GitHub Light and Dark, One Dark, Solarized Light and Dark, and a high-contrast pair. All are MIT, about 10 KB each compiled.
3. **Grammar blobs are committed.** A script regenerates them from sources at pinned commits, as `scripts/entities.py` does for Markdown's entities. Builds stay fast, offline and reproducible, at about 50–300 KB per language in the repository.
4. **Grammar sources:** VS Code's built-in grammars first, for the colours people expect, then `tm-grammars` for the rest.
5. **Markdown integration:** this crate has an optional `markdown` feature that implements `forgo_lib_markdown`'s `Highlighter`. The Markdown crate keeps no dependencies.
6. **First fast languages** (H2): the plan's 11. They are Rust, JavaScript and TypeScript, Python, Go, JSON, YAML, TOML, Bash, HTML, CSS and Markdown.
7. **The regex engine starts inside this crate** as a private `regex` module. It moves to its own crate (`forgo_lib_regex`) if it proves itself, since a safe, dependency-free, Oniguruma-compatible engine is useful beyond highlighting.
8. **Name:** `forgo_lib_syntax_highlight`.
   - "Syntax highlighting" is the standard term. Either word alone misleads: "highlight" can mean marking search hits, and "syntax" suggests syntax trees, which is also what `forgo_lib_yaml::syntax` means in this family.
   - The CLI command stays `forgo highlight`.
   - The token engine (languages, grammars, scopes, line state) can be split into a crate of its own later, if editors or tools need it without colours.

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

### G1a: each pattern compiled once

Each rule's scanner holds the patterns of everything it includes, and
grammars include the same rules in many places (`$self`, and repository
rules such as TypeScript's expressions). Each scanner compiled its own
copies: over scanner.ts, TypeScript's 312 distinct patterns were
compiled 5,613 times, 251 of the first pass's 360 ms; Go's 125, 6,832
times. A grammar now keeps its patterns compiled by source, and its
scanners share them (`Regexes`). The exception is an `end` or `while`
with a match's text filled in for its back references (a heredoc's
tag): it stays the scanner's own, since a grammar would otherwise keep
one for every text it met. The first highlight of 2 KB in a new process
goes from 88 to 14 ms in TypeScript, 135 to 16 in JavaScript, 14 to 2.9
in Go, 21 to 10.5 in CSS. A highlight after the first compiles nothing
either way.

### G1b: compiling a quarter faster

Before storing compiled programs (G1), the compiler itself was profiled
on every pattern of the 83 grammars (5,726, each case-sensitive and not).
A quarter of the time was sorting: classes were joined item by item, and
each join sorted both sets' ranges again (a Unicode class has hundreds),
and case folding added every member of every fold group a set touched,
`[\x{7f}-\x{10ffff}]` under `(?i)` some 2,900 characters it already held,
then sorted them all. Joins now merge the sorted ranges, and folding adds
only what's missing. Another seventh was working out what follows each
node of each sequence, at every depth, for the possessive runs of H10;
only the greedy repeats of one character use it, so it's worked out only
where one can. The programs are the same, each of them (a test compiles
every grammar's patterns both ways); compiling all of them takes 128 ms
instead of 168 (CPU time, the machine being busy).

### G1c: grammars read and built in half the time

What a first highlight pays before any pattern is compiled: reading a
grammar's JSON and building its rules, for every grammar it can include.
That's 30,311 rules from 95 grammars for Markdown, whose code blocks embed
every language, and 11,143 from 8 for C++. Profiled, the time went to
copies and lookups:

- each rule object's 14 keys were looked up one at a time, each a scan of
  its members; now one pass over the members (the last of a repeated key
  wins, as JavaScript's `JSON.parse` keeps);
- every pattern was copied character by character to rewrite `\z`, which
  few have; now a pass over the bytes finds `\z`, `\A` and `\G`, and
  only patterns with `\z` are rewritten;
- the builder cloned each raw rule (all its strings) and captures list
  before reading it, and remembered compiled rules in a hashed map; now
  it borrows them, and the memo is a table by grammar and rule;
- an included grammar's repository was made again at each include, and a
  rule with its own repository copied the whole repository it was in;
  now each grammar's is made once, and a rule's own one sits in front of
  the one it's in (as in vscode-textmate, only a rule without `begin`
  has one);
- scope names were checked for `$1` at every byte; now only at a `$`.

Every built-in grammar builds the same rules as before (compared rule
for rule). Building Markdown, C++, HTML, TypeScript and PHP takes half
the CPU time; Markdown's rules about a third. Built lazily, an embedded
grammar would cost nothing until a code block needs it, but every rule
lookup would pay a check; not done.

### H10c: alternations by first byte

Counting the VM's steps per pattern showed CSS's two longest patterns,
lists of 453 and 707 names under `(?i)`, taking about 220 steps at each
place they were tried. H10's literal alternations go straight to the
candidates for the byte at hand, but only when every alternative is a
literal; each list holds a few that aren't (`repeat-[xy]`,
`overflow-[xy]`), so each was tried name by name. Now `Inst::Literals`
also takes alternatives that aren't literals (`Literal::Code`, their code
after the instruction): candidates by first byte, in order, a literal
compared in place, any other jumped to, with the same frame to try the
next on backtracking. It's used where no alternative can match empty
(there's no byte to go by) and the byte narrows them down, to half on
average or fewer; Python's keyword groups qualify too. VM steps per
byte: CSS 115 to 56, Python 12.2 to 6.9, Markdown, JavaScript and
TypeScript 6–10% fewer. With fat LTO (the scoreboard's build): CSS 1.86
to 2.90 MB/s, Python +10%, JavaScript and Markdown +4%. Without LTO,
Markdown read 5% slower in two runs, then faster with LTO and in a
direct loop: the code's layout, as JSON's J6 found.

### H10d: look-behinds by length

After H10c, two patterns were two thirds of CSS's VM steps, at 108–125
steps each place they were tried. Both begin with a look-behind of six
alternatives, from zero characters (`^`) to seven (an escape,
`\\(?:[0-9a-fA-F]{1,6}|.)`): as one look-behind, each of its eight
starts ran all six alternatives, most of which couldn't end where the
look-behind stands. Oniguruma divides a look-behind into one per
alternative when their lengths are fixed; dividing is the same answer
for any lengths, as long as nothing is captured, and this one captures
(`(^|[^\:])\s`). So:

- alternatives of different, known lengths (at most 64 lengths in all)
  become look-behinds of their own where that's the same: a negative
  look-behind, or one without groups;
- otherwise the look-behind becomes an atomic alternation of look-behinds
  of one length each, nearest first, each holding the alternatives that
  can be that long, in order (`behind_by_length`). That's the order the
  single look-behind tries them in (each start, nearest first, then its
  alternatives), so the first to match, and what it captures, are the
  same; atomic, as a look-behind is never tried again. A test checks
  captures against Oniguruma's.

It's all in the compiler. A first version, an instruction choosing the
alternatives by length, took 2–4% from TypeScript's speed with no fewer
steps there: the VM's loop grew. CSS's steps per byte: 55.7 to 27.9.
With fat LTO, CSS 2.30 to 3.16 MB/s (+38%); nothing else moves.

Tried and dropped: giving a run back only to where what follows can
start (its follow set, as Oniguruma's `.*x` peeks). TypeScript took 13%
fewer steps and no less time (the steps saved were cheap), and Markdown
lost 4–6% to the check on every give-back.

Found, not changed: Oniguruma rejects groups in a negative look-behind
(`(?<!(a)b|c)`, error −122); this engine accepts them. No VS Code
grammar has one.

### H10e: where each branch can start

Markdown's hottest pattern, `((^|\G)([ ]{2,4}|\t))|(^[ \t]*$)`, ran
428,399 times on RELEASES.md, a fifth of Markdown's VM steps. Every
branch starts at a line's start or at `\G`, and vscode-textmate writes
`\G` as `\x{FFFF}` where a rule can't use it, so the pattern can start
only at a line's start or at that character. But the line-start anchor
counted only when every branch began with the same anchor, and the
second branch can match empty, so no first byte limited it either: it
was tried at every place in a line. `(^|\G)` begins dozens of VS Code's
patterns.

Now the compiler works out, branch by branch, where a match can start:
a line's start, the search's (`\G`), the text's (`\A`), or a byte (what
it matches first). Where an anchor is among them (`Prog::starts`), a
place is tried only if one of them holds there, as well as the first
byte. Markdown's VM steps per byte: 19.6 to 8.2. With fat LTO, Markdown
7.0 to 9.0 MB/s; nothing else moves.

### H10f: the byte before

Go's hottest pattern, a quarter of its VM steps, begins with a
look-behind of fifteen alternatives (`(?<=\brange\b|\;|\bif\b|\<|...)`)
and has no first byte to go by; Python's `(?<= \] | \) ) \s* (?=\()`,
TypeScript's `(?<=[(=,]|=>|^return|...)` are alike. A positive
look-behind says what comes just before where the match starts: one of
the bytes its alternatives can end with. The compiler works that out
(`last`, the mirror of `first`, conservative where case folding or a
character of several bytes leaves it unsure; `^` allows a line's start,
`\A` the text's), and where every way to start begins with one
(`Prog::before`), a place is tried only after such a byte. VM steps per
byte: Go 13.0 to 8.9, Python 6.9 to 6.1, JavaScript and TypeScript 4–6%
fewer. With fat LTO, Go 5.0 to 5.5 MB/s, JavaScript +2%; Python's saved
steps were cheap ones.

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

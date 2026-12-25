# forgo_lib_syntax_highlight: design (H0)

The design of `forgo_lib_syntax_highlight`, the third library of the plan, reviewed before any code was written. The questions it left open were settled on 2026-12-13; see [Decisions](#decisions). Later PRs update this document when the design changes.

What comes after the highlighter (structure, and a live editor on the web) is designed in [ARCHITECTURE.md](../../ARCHITECTURE.md#the-editor).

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
  - Byte classes are scanned eight bytes at a time (forgo_lib_bits' `swar`, which the other libraries share).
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

Built in H3 (`src/regex/`, now [forgo_lib_regex](../forgo_lib_regex)). The target is exactly what VS Code runs:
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

### C1: an automaton asked first

Option C (see "Generated lexers"). Most of the VM's work is saying no:
TypeScript's arrow-function look-ahead, a fifth of its VM steps, took
85 steps at each of 43,000 places and matched at almost none. Now a
pattern can have a DFA (`regex/dfa.rs`) that says whether a match can
start at a place; where it says no, the VM isn't run.

- **What it matches.** A Thompson NFA over bytes, built from the parsed
  pattern, matching more than the pattern wherever the pattern does what
  an automaton can't: look-behinds, negative look-aheads and assertions
  hold anywhere; a positive look-ahead's body must match where it stands
  (what follows it isn't looked at); back references and calls match
  anything; atomic groups and lazy repeats are plain; counted repeats
  loosen; a class takes every character of several bytes if it takes
  one (Unicode classes would cost hundreds of states each). It accepts
  as soon as a match could have been found. So it never says no where
  the VM would find a match, and every answer is still the VM's.
- **Made as needed.** The DFA's states are the NFA's sets, made as the
  text reaches them, over byte classes, per thread; a DFA that grows past
  2,000 states says maybe from then on. TypeScript's grow to about 30.
- **Only where it pays.** Building every pattern's NFA would cost more
  than compiling them all (and a check costs more than a cheap try), so
  each pattern is watched first: its first 1,024 tries of the VM (the
  first few of a file are unlike the rest: imports, comments; at 64, the
  arrow-function pattern looked cheap) and their steps, counted from the
  VM's budget. A pattern averaging 6 steps a try gets its NFA (parsed
  again from its source) and asks its DFA; every 512 questions a
  thread judges it, the steps each no saved (about 4 ns each, and 20 a
  try) against the bytes read (about 1.5 ns each, and 5 a question), and
  a DFA that didn't pay is asked no more. Patterns tried at one place
  only (`\G`, `\A`) aren't watched. The decision is the pattern's, on
  every thread (atomics); the DFAs are each thread's.
- **Checked** by searching every pattern of the built-in grammars (and
  each with `\G` disabled), from every place of the test lines, with
  the DFAs and without: the same results, captures and all, over six
  million searches. Dropping an alternative from the automaton, or the
  characters of several bytes from its classes, makes thousands differ.

VM steps per byte: TypeScript 75 to 36, JavaScript 47 to 20, CSS 28 to
20, Go 8.9 to 6.3, Markdown 8.2 to 7.2. With fat LTO: TypeScript 2.20 to
2.92 MB/s (+33%), JavaScript +29%, CSS +21%, Go +13% (and on 8 threads
+8%), Markdown +4%; first highlights unchanged. Patterns whose
look-aheads can match empty (`(?=^|;|...)`, TypeScript's const
declarations, a sixth of its steps) gain nothing: the automaton accepts
at once. C2 can look at what those leave.

### C2a: costs in instructions

C1 counted a try's cost from the VM's budget, which counts backtracks,
not instructions. TypeScript's `([_$[:alpha:]][_$[:alnum:]]*)(?=\s*\??\.\s*prototype\b(?!\$))`
takes 57 instructions a try but about 4 backtracks: it was taken for
cheap, never asked its automaton, and stayed a sixth of TypeScript's
VM steps. The VM now counts the instructions it runs (`Run::steps`, a
local in the loop added up as each try ends), and watching and judging
use them. VM steps per byte, after C1: TypeScript 36 to 26, JavaScript
20 to 15, CSS 20 to 15, Python 6.1 to 4.8, Markdown 7.2 to 6.5, Go 6.3
to 6.1. With fat LTO: TypeScript 2.98 to 3.42 MB/s (+15%), JavaScript
and CSS +6%, Python +3%; nothing slower for the count.

### C2b: anchors in the automaton

TypeScript's largest VM cost left after C2a was the `end` of its const
declarations, `(?!…)((?=^|;|}|…|^\s*$|…)|((?<!…)(?=\s*$)))`, a third of
its steps: every way to match starts with a look-ahead that can match
empty through `^` or `$`, which the automaton took as holding anywhere,
so it accepted at once. Now the NFA keeps `^`, `\A`, `\G`, `$`, `\z` and
`\Z` (word boundaries still hold anywhere):

- a DFA state knows what its place has before it (after a newline or at
  the text's start, at the text's start, at the search's start: start
  states by those, and after a byte, whether it was a newline), and `^`,
  `\A`, `\G` are followed only where they hold;
- `$`, `\z`, `\Z` wait in the state for the byte after: a newline
  settles `$` (and `\Z`, which may say more than holds, as it's allowed
  to), the text's end all three; the newline is a byte class of its own;
- a look-ahead whose body can match empty only where such an anchor
  holds keeps its body.

The soundness test (six million searches) is the same with and without;
making `^` never hold, or a newline not settle `$`, makes thousands
differ. VM steps per byte: TypeScript 25.6 to 9.1, JavaScript 14.9 to
8.9, Go 6.1 to 4.2, Python 4.8 to 3.8, CSS 15.0 to 11.8; Markdown the
same. CPU time on highlight loops (fat LTO): TypeScript −22%,
JavaScript −10%, CSS, Python, Go −7 to −8%, Markdown −4%.

### After C: one automaton per context goes to D

With C2b, the VM is no longer the half of the time it was: the scanner
asks each pattern of a context, about 35 short searches each time it's
called (1.49 million for 42,000 calls on scanner.ts, all of them needed:
a scanner that took its patterns from heaps, by where each one's next
match can start, made exactly the same searches, checked call by call on
every test, and was two to three times as slow). A cheaper memo and a
first-byte look at the stretch each search covers were no faster either.
One automaton per context, deciding for all its patterns in one pass,
would take those searches away; that's the core of D, which the user chose
to fold it into, built ahead of time there.

### G1d: patterns compiled ahead

What a first highlight spent after G1a–c (2 KB): TypeScript 7.3 of its
9.5 ms compiling patterns, CSS 7.0 of 7.8, C++ 21.6 of 28.8, HTML 12.7 of
15.2. Now each built-in grammar's patterns are stored compiled, in
`grammars/programs/<scope>.bin` (behind the grammar's features, as its
JSON): each pattern its scanners can ask for, in each form `\A` and `\G`
take (9,918 programs from 6,354 patterns). A grammar's scanners look a
pattern up there, by a 128-bit hash of its source, before compiling it;
only in the files of the grammars it's made of.

- **Format** (`regex/store.rs`): LEB128 numbers; every instruction, the
  literal tables (only bytes with candidates), what says where matches
  start; the character sets in a table the file's programs share (they
  were 52 of 55 MB written in each program: 989 distinct sets, half a
  megabyte). Each file: a sorted table of keys and where their programs
  are, then the rest compressed with a small LZ77 (`store::compress`, a
  few dozen lines to read back), decompressed when a pattern is first
  found in it (Markdown holds 95 grammars: decompressing them all to look
  cost more than it saved). 2.0 MB in all, against 4.9 MB of JSON.
- **Kept current:** a test (`stored_programs_are_current`) makes each file
  as the compiler now would and compares the bytes; another reads every
  stored program back and compares it, instruction for instruction, with
  what compiling gives. `write_stored_programs` (ignored) writes them
  again, after any change to the compiler.

First highlights of 2 KB (fat LTO): CSS 9.0 to 1.9 ms, TypeScript 9.9 to
4.5, JavaScript 11 to 5.6, Go 2.4 to 1.3, Python 1.9 to 1.2, Markdown 24 to
21; throughput the same. Against tree-sitter's: TypeScript (17.1),
JavaScript (12.0), Go (1.6) and Python (5.7) win; CSS (0.86) doesn't.
Markdown's rest is reading and building the 95 grammars its code blocks
can hold (G1e). A binary with every language grows by 1.8 MB.

### D1: one automaton per context

D (see "Generated lexers"), started with what C couldn't do pattern by
pattern: a scanner searched each of its patterns, about 35 short searches
every time it was asked. Now a scanner asked often (256 times) has one
automaton for its patterns:

- **Made from its patterns' own.** Each pattern's NFA (C1's, made once
  whatever scanners have it) is copied in, its `Match` tagged with its
  place (`Nfa::union`); a DFA state knows which patterns it holds the
  match of, and which it still has states of. A pattern of more than
  8,000 states stays out.
- **Asked once at each place.** From where the search starts, place by
  place, the DFA reads until no pattern it hasn't ruled out could still
  be told apart (or 256 bytes: then each it hasn't ruled out counts), and
  the patterns that could match there are tried by the VM in order, one
  try each, with their cheap checks first (first byte, what comes before,
  where a branch can start). The first that matches is the earliest at the
  first place, so as before.
- **In three steps.** A scanner's `end` and `while` patterns aren't in its
  automaton, so scanners that differ only in them share one (and its DFA,
  per thread): a grammar keeps automata by the patterns in them. They're
  searched first, as before and remembered (an `end` often matches far on:
  a long line of `]`, searched from each place up to the next, made a test
  of nesting take two minutes); the automaton is asked only up to where
  they match; the patterns too big for it are searched last, up to the
  best found.

In the tests every scanner has its automaton from the first time it's
asked, and every answer is checked against the patterns searched one by
one; dropping one candidate fails five tests. With fat LTO: TypeScript
4.2 to 9.3 MB/s, JavaScript 3.3 to 7.8, Python 6.3 to 14.2, Go 6.6 to 13.7,
CSS 5.4 to 9.3, Markdown 8.9 to 12.5, Go on 8 threads +46%; first
highlights the same, but Go's 4% slower (its many scanners each make an
automaton). Against tree-sitter's (the recorded quick run): TypeScript
8.2, JavaScript 6.1, Python 9.4, Go 10.9 and CSS 9.1 MB/s.

### D2: what the automata cost, and the tokenizer

After D1, a TypeScript profile: the automaton's reading 25%, the VM 19%
(nine tries in ten match), patterns searched on their own (`end`s, and
those too big for an automaton) 13%, the tokenizer and allocation the
rest. Counted per byte of text: 0.48 places asked (2.9 in Markdown, its
lines scanned by several contexts), 3.6 bytes read by the automaton.

- **The step inlined, the patterns as bits.** `Dfa::step` keeps the known
  transition inline and makes new states in a cold function (its samples
  were all prologue and epilogue); a state's patterns that could match,
  and those it still has states of, are bitmasks, so a step of
  `candidates` is a few word operations.
- **Places none can start at.** Each automaton keeps, for each byte that
  can come before a place, the bytes at it its patterns can start with,
  as their checks before running say (`Regex::starts_between`). The scan
  skips the places nothing can start at: 90% of Markdown's, 78% of CSS's,
  40% of Python's, 6% of TypeScript's (most of its automata have a pattern
  that can start almost anywhere, and keep no rows). The rows are made by
  the byte before's class and the patterns with a look-behind, in 5 to 12
  µs an automaton.
- **Negative look-behinds.** A pattern beginning with a negative
  look-behind of one character (`(?<![_$[:alnum:]])`, dozens of
  TypeScript's) says what can come before it: any byte but the ASCII
  characters it matches. The look-behinds and assertions a pattern begins
  with all hold at the same place, so their constraints are intersected.
- **A rule's scopes made once.** A name was split and each part looked up
  in the global scope table (a lock and SipHash) at every push; a rule now
  keeps its scopes, unless they have captures to fill in. 7-10% for every
  language.

Tried and dropped:

- *Remembering the automaton's scan* for a later start, as each pattern's
  search is: a scanner is never asked again from before what it found, so
  it was used 0 to 82 times a render, and cost its clones.
- *The big patterns in the automaton* (TypeScript's assignment of a
  function, CSS's 22,364-state list of values): 2-4% faster highlighting,
  2% slower first ones (their automata are bigger to make and warm).
- *Reading only until the first pattern not ruled out is known*: 3% fewer
  bytes read in TypeScript. The reads aren't long ones (those over 32 bytes
  are 11%): about 7 at each place, an identifier and what follows.
- *The reading loop by number of words* (1, 2 or any), with a state's
  bits together: as many instructions, CSS 1.5% slower.

Measured by cycles and instructions (`/usr/bin/time -l`), which a busy
machine doesn't change as it does time. Against D1, fat LTO: TypeScript
+14.5%, JavaScript +13.1%, CSS +16.6%, Python +18.9%, Go +19.4%, Markdown
+38.4%; one cold render of each whole file 5-26% faster.

### D3: the byte before, the `end`, and making states

- **The byte before.** Go's automata hold patterns beginning with
  look-behinds of a word, as `(?<=\bswitch\b)`, each with a long body. An
  automaton took look-behinds to hold anywhere, so these started at every
  place and read through every identifier, in DFA states of 150 to 400 NFA
  states. Now an automaton of several patterns keeps a gate (`Gate`): the
  bytes before a place in classes by which of those patterns they let
  start (as `Prog::before` says; only patterns few bytes can come before,
  and only when they're 1,000 NFA states in all), and a start state for
  each class. Go reads 43% fewer bytes and runs the VM 61% fewer times.
  TypeScript's patterns of that kind start with few bytes and end soon:
  gated, they gained nothing and cost about 1%, so the size rule.
- **The `end` in the automaton.** A scanner's `end` was searched on its
  own first, to the end of the line once what it found before was passed
  (40-65% of the time: 1.5 MB of searching for TypeScript's 219 KB). It's
  now a pattern of the automaton like the others, unless its back
  references were filled in from a match (compiled for one scanner).
  Scanners share an automaton only with the same `end`, so more are made.
  Searching the `end` after the automaton (up to what it found) gained
  less, and a test of deep nesting took 27 s instead of 3.5: unbounded,
  the automaton's scan reads on through a line of `]`.
- **Making states.** Most of a first render of Go was making DFA states.
  A new state's NFA states are put in order by marking them in a bitmap
  (not sorted), hashed once and eight bytes at a time (not SipHash, twice),
  and a transition reads its state's set where it is (not a copy).
- **Frames and lists.** A begin rule without a content name keeps its
  frame (it made a second, the same); the lists of capture scopes are
  reused.

Against D2, fat LTO, cycles: TypeScript +11.5%, JavaScript +9.2%, CSS
+13.7%, Python +15.1%, Go +28.5%, Markdown the same. Renders on a fresh
thread (each thread's DFAs start empty): Go 2.4 times as fast, CSS and
Python +14%, the others +3%; one cold render of each whole file: Go +71%,
CSS +8%, Python +6%, the others within 1%.

Still made at a fourth render of the same text: some transitions of
automata (TypeScript 33, Python 240, Go 295; none of one pattern's), why
not yet known: perhaps 3% of Go's render.

### D4: allocations

Counted by call site (a backtrace for one allocation in 64, in a second
highlight to HTML), what a highlight allocated beyond the rule stack's
frames was lists made again for every line or token: the line with its
newline, its tokens and its `while` rules; a token's scopes, where they
don't share the last token's; and, whenever the scopes change, the names
and flags for matching injections' selectors. Each is now kept and
emptied for the next, and a scanner whose patterns are all in its
automaton keeps no list of what each found. 30-79%
fewer allocations (jquery.js 208,885 to 64,880, RELEASES.md 247,152 to
52,101), and 6-14% faster.

What's left:

- **The rule stack's frames**, a few for every begin rule (half to two
  thirds of what's left). They could be kept when popped and used again.
- **Captures of more than eight groups**, which share an allocation.
- **Automata made during the measured highlight**: a context's is made
  at its 256th scan, so a second highlight still makes some. A third of
  scanner.ts peaks at 3.1 MB and allocates 41,642 times, where the second
  peaks at 6.5 MB and allocates 64,318 times.

### D5: first highlights

The bench's first-highlight rows (a new process finds the language, loads
the theme and highlights 2 KB) lost only on CSS and JSON. Measured by
parts:

- **Finding the language** (0.1 ms): `Language::find` made all 72 built-in
  languages, with their names as owned strings, and the registry of the 83
  built-in grammars, to return one. Now it looks in the languages'
  descriptions (plain text described as the others) and makes only the
  one found; a built-in language gets the registry when its grammar is
  first compiled, so a fast lexer's never does. The first lookup takes 12
  µs.
- **Case folding** (CSS): an automaton's patterns are parsed again and
  made into NFAs, and CSS's are case-insensitive lists of hundreds of
  words. Each letter had its case variants worked out again, the table of
  characters that fold to several scanned twice, and the bytes of any
  character of several made again; each class like `[\w-]` (759 ranges)
  was closed under case again, to no change. Now a character's variants
  and a big set's closure are kept (on each thread), and the characters
  that fold to two or three are looked up by the sequence. CSS's 175
  patterns parse and make their NFAs in 5.35 ms instead of 13.5.

A first highlight of 2 KB (new process, best of 15): Rust 0.217 to 0.138
ms, JSON 0.233 to 0.157, TypeScript, JavaScript and Go about 5% less. A
first render of a whole CSS file 19% faster; the second and third
highlights of 2 KB of CSS, when its contexts' automata are made, 6.0 ms
to 3.4 and 2.6 (the rest of it: one pattern parsed and built for 3.6 ms,
to be found too big for an automaton).

Left: the theme (0.08 ms, built as vscode-textmate does, rule by rule);
CSS's grammar read and its rules built.

### A2: long lines

A minified file is a few very long lines; a web editor meets them, and
TextMate engines are weakest there (VS Code stops tokenizing a line past
20,000 characters). Measured on stand-ins made here (the sandbox can't
fetch the real minified files): Bootstrap's CSS with its whitespace
collapsed (one line, 237 KB), jQuery without its comments on one line
(168 KB), and twitter.json compacted (403 KB), each highlighted from
growing prefixes. Twice the line took three to four times as long:

- **The byte table.** A scanner's memo keeps where each byte last occurs
  in the text being searched, for the required-byte prefilter. A capture
  tokenized again is a text of its own (the line up to it), so the table
  was made again over the whole line for each, and again on coming back.
  Now a table covers its text from where its first search started (the
  prefilter never asks about earlier places), and the memo keeps four,
  replacing the one longest unused. CSS 261 ms to 34, linear.
- **`.*` to the end of a line.** JavaScript's and TypeScript's grammars ask
  at every `=` whether an arrow ends the line, `(?!\s*.*=>\s*$)`: `.*` ran
  to the end a character at a time and gave back a character at a time,
  167,000 steps at each of 482 assignments. `Inst::Rest` is `.*` (or
  `[\s\S]*`) with no bound: it goes to the newline (or the end) at once,
  a word at a time, and gives back to each place with the byte what
  follows must start with, if the compiler's follow set has one. The new
  code stays out of the VM's loop: inline, it cost Go and Python 2-3%,
  through the loop's layout. JavaScript 455 ms to 68, near linear; CSS
  34 to 20.

JSON's fast lexer was linear already (400 MB/s). Left: JavaScript's
arrow-function look-ahead reads far on a long line (51 tries, 90,000 steps
each); a line of a megabyte will show more. Owed: the real minified files
in the bench (`jquery-3.7.1.min.js`, Bootstrap 5.3.3's
`bootstrap.min.css`), once they can be fetched.

### A3: the rule stack's frames

After D4, most of what a highlight allocated was the rule stack's frames:
one for every begin rule (an `Arc`, as vscode-textmate's `StateStack`),
freed when popped. A frame popped or replaced that nothing else holds is
now kept by the tokenizer (what it holds let go), and its allocation used
for the next frame pushed, up to 64. Frames still held (by the line's
state, or a capture's stack) are left alone.

Allocations of a second highlight to HTML: scanner.ts 64,318 to 31,408,
jquery.js 64,880 to 21,534, bootstrap.css 59,212 to 14,373, argparse.py
18,608 to 5,471, server.go 32,054 to 17,036, RELEASES.md 52,101 to
32,939. Instructions 1.7-3.2% fewer; cycles the same, the system
allocator being quick. What's left: captures of more than eight groups,
frames held by line states, and automata made during the measured
highlight.

### C1: language configurations

The first step of structure for every language (`EDITOR.md`, track C):
how VS Code edits each language, from its `language-configuration.json`.
The 56 files (for 68 languages with a grammar) come from the same pinned
extensions as the grammars, checked by SHA-256; `scripts/grammars.py`
(now in [forgo_lib_languages](../forgo_lib_languages), with the
configurations and their reader) reads them (JSON with comments and trailing commas), writes them minified
to `grammars/configurations/` (44 KB in all), and each built-in language
includes its own behind its feature. `Language::configuration` reads one
the first time it's wanted, as VS Code's shapes have it: a line comment as
a string or `{ "comment": … }`, pairs as arrays or `{ "open", "close" }`,
patterns as strings or `{ "pattern", "flags" }`. What isn't understood is
left out, as VS Code does. Using them (auto-closing, indentation on
Enter, folding) is for the editor (track C2).

### B1: the live document

`Document` is layer 2 of `EDITOR.md`: a text being edited, with each
line's text, the state at its end, and its highlighting recorded as
events (a scope opens, scopes close, text by its length), replayed to any
`Render`. An edit replaces its lines; the last new line keeps the old end
state of the last line replaced, to compare with. Highlighting goes on
from the first line out of date until a line ends in the state it ended in
before, as VS Code's tokenizer does, so typing inside a line highlights
that line.

Which lines a converged line vouches for takes care. A line that ends as
before vouches for the lines after it only if they were highlighted after
it, in that state, and not edited since. Highlighting can stop anywhere
(`highlight(n)` and `render_line` stop early), so the document keeps two
marks: `stale`, the last line that may not match the line before it (an
edited line, or the line after one whose end changed when highlighting
stopped), and `reached`, the first line not highlighted since an edit
before it. A line from `stale` on that ends as before makes everything up
to `reached` current. Random edits in eight languages, highlighted in
slices, line by line and whole, check every line against highlighting the
whole new text, and an editor painting only the lines `take_changed`
names; breaking either mark, or the jump, fails them.

Memory, measured on the bench inputs: events as 16-byte enums in growing
`Vec`s, and each line's end state cloned, held 15 to 32 times the text
(scanner.ts 5.35 MB for 219 KB). Events are now `u32`s (a kind in the low
bits; scopes by their interned number, kept in one table per document; a
run of closing scopes as one), in a boxed slice of the exact length; a
line's end state is an `Arc`, shared with the line before when they're
equal (lines inside one construct mostly end alike); and the state is
carried from line to line instead of cloned from the line before. A
document now holds 5 to 12 times its text (twitter.json 12.2 to 3.4 MB,
jquery.js 9.1 to 3.4, scanner.ts 5.4 to 2.7, of which 1.2 MB is the
tokenizer's scan memo, the same for any highlight). Highlighting a whole
document takes as long as `Highlighter::to_html` or less (it writes no
HTML): twitter.json 4.0 ms, jquery.js 24, scanner.ts 16.

A keystroke (an edit and 60 lines around it painted again as HTML)
takes a median of 26 to 50 µs and a 99th percentile of 40 to 230 µs on
the bench's files (2,700 to 16,600 lines; a quick run on a busy
machine), mostly writing the HTML. Opening or closing a block comment
mid-file and painting the view takes 30 to 150 µs; the rest of the file
follows in the background (`highlight(n)`), up to 17 ms (jquery.js).

Left for later: highlighting the visible lines of a file opened in the
middle before the lines above them (VS Code guesses their state); a long
line in pieces under a time budget; UTF-16 positions (the wasm API, B2);
comparisons with other editors' engines (B0).

### B0: the editor's measures

The bench (`forgo_lib_syntax_highlight_bench`, `src/editing.rs`) keeps a
document open in each highlighter as an editor would. It uses `Document`
here. For syntect, it keeps each line's start state and scope operations,
and parses again from an edit until a line ends as before. For
tree-sitter, it edits the tree, parses again incrementally, and runs the
highlight query over the lines on screen, as Helix, Zed and Neovim do. It
measures three things: a keystroke until the 60 lines around it are
painted again (p50 and p99), a file opened until its first 60 lines are
painted, and an open document's memory. tree-sitter's C allocations now go
through the counting allocator, so its trees count in every memory row
(before, its rows left them out).

The first quick run, at a load average of 23 to 37:
- **Keystrokes:** a median of 15 to 31 µs, against syntect's 48 to 157 and
  tree-sitter's 0.2 to 6.5 ms.
- **First screen:** 0.18 to 1.1 ms, against 6 to 18 ms for tree-sitter,
  which parses the whole file first.
- **Memory:** less than either on most files.

The losses are the long lines of minified files:
- A keystroke on a line of 87 KB highlights the whole line again (40 ms,
  against tree-sitter's 16).
- Their first screen holds the whole line.
- The VM's backtracking stack, grown on such a line, is kept (12.6 MB).

The way out is the line's own convergence: keep the tokenizer's state at
points along a long line, so that an edit is highlighted again from the
point before it until a point ends as before, and the screen is painted
from the points it shows.

The bench also found that tree-sitter-rust 0.24.2 reads all of vec.rs as
one ERROR node. The file has nightly syntax (`const impl`, `[const]`
bounds), so every reparse recovers the whole file (3 ms).

### A3b: working memory when idle

B0 showed what an open document holds besides its lines:
- **jquery.min.js:** the regex VM's backtracking stack, grown to 12.6 MB
  on its line of 87 KB, and the line's tokens (1.6 MB).
- **Go:** 1.7 MB of the tokenizer's own. Most of it is the memo: each
  scanner used gets a slot per pattern (the epoch, two positions, and up
  to eight groups' captures in place, about 170 bytes), and a memo slot is
  only good for the line it was found in.

Both are kept between lines so that lines don't allocate. Holding them
while a document waits idle buys nothing.

Now a `Document` that has highlighted every line has its highlighter let
go of them, each past a small size:
- the memo, if more than 32 scanners have slots (a keystroke's line uses
  a few, so typing doesn't free and make them again);
- the VM's stack, past 4,096 frames;
- the line buffer, past 4 KB;
- the token list, past 1,024 tokens.

After any line, the VM's stack is also let go of past 65,536 frames (2 MB).

The bench's document measure now warms up twice instead of once. A
context's automaton is made at its 256th scan and shared by every
highlighter of the grammar, so after one warm-up the measured document
still made some, and they were counted against it. syntect and
tree-sitter build nothing lazily, so their numbers don't move.

An open document, all highlighted, with the two warm-ups:

| File | Before | After |
|---|--:|--:|
| jquery.min.js | 16.9 MB | 1.06 MB |
| bootstrap.min.css | 4.35 MB | 1.10 MB |
| server.go | 2.82 MB | 1.60 MB |
| scanner.ts | 5.47 MB | 1.33 MB |
| jquery.js | 4.59 MB | 2.96 MB |

tree-sitter holds 2.5 to 9.2 MB.

Costs:
- **Keystrokes:** unchanged (the median within noise, load average 25).
- **Whole texts:** the same instructions, within 0.3%.

### C2a: editing as VS Code edits

`Document::typing`, `enter`, `backspace` and `toggle_line_comment` follow
VS Code's editor with its default settings. The sources are
`cursorTypeEditOperations.ts`, `onEnter.ts`, `enterAction.ts`,
`cursorDeleteOperations.ts` and `indentationLineProcessor.ts`, at the
pinned commit.

Each returns one edit and the selection after it, because every case is
one replacement:
- a pair closed is `()` put in;
- a closing typed over is `)` replacing `)`;
- a selection wrapped is `(x)` replacing `x`;
- Enter is a break and indentation;
- a pair deleted is `()` taken out.

Closings the editor put in are the caller's to keep and pass back, as
VS Code keeps them per cursor.

What the rules need from highlighting is a token's kind: string, comment,
regular expression or other. That is vscode-textmate's
`StandardTokenType`: the innermost scope whose name has
`\b(comment|string|regex|meta\.embedded)\b`. `Document` finds it from a
line's events, and also as it would be with a character typed:
`kind_if_typed` highlights the line again with the character in place.
VS Code types a neutral character this way to tell a quote that opens a
string from one that closes it.

The configurations' patterns are JavaScript's. Our engine reads them as
Oniguruma does, which agrees, except in character classes. Without the
`u` flag, JavaScript takes a `-` beside a class escape (`[\w-.]`) as
itself, and a `[` inside a class as itself, where Oniguruma reads a range
and a nested class. A small rewrite before compiling covers these, along
with `[^]` and `[]`. Every built-in configuration's patterns compile, and a
test keeps it so.

Not yet:
- **Indentation rules** (VS Code's "full" auto-indent): indenting after a
  line that `increaseIndentPattern` matches without a bracket (Ruby's
  `def`), and outdenting a line as `}` is typed.
- **The bracket-balance check** before closing a pair: it needs the
  bracket pairs of C3.
- **The embedded-language slicing** of the text around Enter.

### C3a: brackets, and the editor in its theme's colours

`Document::brackets` and `matching_bracket` follow VS Code's bracket pair
colorization:
- **What counts:** the language's `colorizedBracketPairs` (else its
  `brackets`), only in code. Text whose token kind is a string, comment
  or regular expression is skipped.
- **Depth:** one counter for every kind of bracket, as VS Code colours
  them by default. A closing that doesn't close the innermost opening is
  "unexpected".

The brackets open at each line's start are kept per line and found again
lazily from the first line edited or highlighted again. Opening a comment
re-highlights the lines after it, and so recounts their brackets too.

`matching_bracket` takes the bracket touching the caret, the one ending
there before the one starting there. It finds the pair by counting
brackets of the same kind, at most 2,000 lines away.

**Theme colours.** The built-in themes keep their `editor…` colours (about
40 each) for `Theme::color`. The wasm package's `editorColors` fills in
VS Code's defaults by light or dark where a theme sets none: GitHub Dark
has no selection colour, and Solarized none for brackets. Bracket colours
are taken in turn, skipping transparent ones, over VS Code's 30 levels.
So the editor draws its caret, selection, current line, line numbers,
bracket colours and the boxes around the pair at the caret as VS Code
draws them in that theme.

### C3b: folding

`Document::folding_ranges` ports VS Code's `computeRanges`
(`indentRangeProvider.ts`), which VS Code uses when no language server
gives ranges, as on the web. It's one pass from the last line up, keeping
a stack of open regions:
- **Indentation:** a line starts a range over the lines after it that are
  indented more, blank lines within. For an off-side language (Python,
  YAML), blank lines after a block go with the next.
- **Markers:** the configuration's folding markers make ranges that
  include their end line.

Indentation is counted in columns, a tab to its next stop. Ranges come
outermost first.

**In the editor.** Folding makes rows differ from lines. When something
is folded, the editor keeps the lines shown in order, and each line's row,
and places everything by row: lines, caret, selection, brackets, clicks.
With nothing folded, a row is its line. Ranges are found again when
there's time after an edit, as VS Code debounces them; at once when
something is folded, so the folds can move with their lines.

### C4: outlines

Without a language server, a grammar's scopes say where names are
defined: `entity.name.function`, `entity.name.type.class` (and
`.interface`, `.struct`, `.enum`, `.trait`, `.alias`), `entity.name.module`
and `entity.name.namespace`, and Markdown's `entity.name.section`.
`Document::symbols` takes those, and leaves out:
- names in a call (inside `meta.function-call`, `meta.function.call` or
  `meta.method-call`);
- `entity.name.function.support`;
- names in a `use` or an import;
- macros called, and the `macro_rules!` keyword (the macro it defines
  counts).

A type named without its kind (Rust's `entity.name.type.rust` in
`impl S`) is a use, not a definition. Go's grammar names a type the same
way where it's defined, so Go's outline has its functions but not its
types.

A symbol spans the folding range that starts on its line (or the next,
for a brace on its own line), and symbols nest by those ranges. The
editor's sticky scroll pins symbols when there are any (VS Code's
default outline model): a function's own line, even when its signature
runs on. Where a language has none, it pins folding ranges.

### What H4a settled

The tokenizer is a port of vscode-textmate, so its output is VS Code's: the
colorize tests of VS Code are its golden tests (tokens and scopes of all
109 fixtures, and colours with VS Code's default themes). H4 comes in two
parts: H4a, the tokenizer (internal) and those tests; H4b, the public
`textmate` backend (built-in languages from compiled grammars, grammars
loaded at runtime, the `Highlighter` running them).

### What H4b settled

- **Grammars ship as minified JSON for now, not binary blobs.**
  `scripts/grammars.py` writes VS Code's grammars to `grammars/` (now
  [forgo_lib_languages](../forgo_lib_languages)'; 4.9 MB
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

## Generated lexers

After H2b the user chose exact lexers only, and hand ports where they're
reachable. Python's grammar turned out to need an exact port of some 4,000
to 6,000 lines (106 begin/end rules, against Rust's dozen), and the user
asked to reconsider generating lexers from the grammars instead. This
section was proposed for review; the decisions are below it.

### What the numbers say

- **The grammars are big.** VS Code's 83 grammars hold 8,964 distinct
  regexes, which compile to 484,028 VM instructions. TypeScript alone has
  366 regexes and 43,802 instructions; C++ and JavaScript about as many.
- **Where the time goes** (TypeScript, after H10b): the regex VM about
  two thirds, the scanner (choosing among a context's patterns) about a
  quarter, the tokenizer and the output the rest.
- **Where a first highlight's time went** (before G1): reading a
  grammar's JSON, building its rules, and compiling the regexes it
  reaches. TypeScript took 80 ms, CSS 20, Markdown 53 (its embedded
  languages), against a millisecond for the fast lexers.
- **Where the VM's time goes** (instrumented, on the bench inputs):
  - most of it is saying no: only 2–16% of the VM's attempts match, and
    the failing ones take 66–95% of its steps (TypeScript 95%);
  - it's concentrated in count but not in code: in TypeScript, 10
    patterns take half the steps and 95 take 90%, but those 95 hold 58,000
    instructions; TypeScript's hottest, an arrow-function look-ahead of
    1,018 instructions, ran 19,107 times, matched never, and took 122
    steps each time to fail;
  - TextMate's own machinery caps a regex-only speed-up: Rust through
    TextMate needs 1.3 VM steps per byte yet runs at 8 MB/s, where the
    hand lexer gives the same scopes at 61 MB/s (JSON: 14 against 81).

### Decided (2026-12-15)

The user's answers: go ahead with G1; for the rest, the order A, C, D
below (replacing the G2 and G3 first proposed), with the plan's languages
getting generated lexers by default and the others by feature.

| Option | TypeScript (estimated) | Binary | Covers |
|---|--:|---|---|
| A. VM fixes for the shapes the step counts find | a little; CSS, Markdown, Go a lot | none | every language |
| B. Hot patterns as generated Rust (G2 as proposed) | about 1.8× | 2–3.5 MB for TypeScript alone | chosen languages |
| C. An automaton, built as it's needed, that rejects failing attempts cheaply; the VM confirms and captures | 2–3× | none (bounded memory) | every language, and added grammars |
| D. Generated lexers: C's automata ahead of time, and a generated tokenizer loop | 6–7.5× (the hand lexers' ratio) | to measure, perhaps 0.2–1 MB a language | chosen languages |

B is dominated: once C rejects the failing attempts, 5–14% of the VM's
work is left for generated code to speed up, at the most binary.

- **G1, faster first highlights.** Done: each pattern compiled once per
  grammar (G1a), the compiler a quarter faster (G1b), grammars read and
  built in half the time (G1c). What a first highlight of 2 KB still
  spends, after them:

  | Language | JSON | Rules | Compiling | Highlighting | In all |
  |---|--:|--:|--:|--:|--:|
  | TypeScript | 0.8 | 0.6 | 7.3 | 0.9 | 9.5 ms |
  | CSS | 0.2 | 0.1 | 7.0 | 0.4 | 7.8 ms |
  | C++ | 1.6 | 2.4 | 21.6 | 3.2 | 28.8 ms |
  | HTML (CSS and JavaScript in it) | 0.6 | 0.6 | 12.7 | 1.2 | 15.2 ms |
  | Markdown (TypeScript and Python blocks) | 8.2 | 7.1 | 10.0 | 0 | 24.9 ms |
  | Go | 0.2 | 0.1 | 1.1 | 0.3 | 1.7 ms |

  Storing compiled programs and rules would bring each to about 1–3 ms.
  The programs of all 83 grammars (6,297 with their `\A` and `\G`
  variants) encode to about 2.9 MB, of which about 1 MB is tables that
  can be built again on loading; in place of the patterns' sources, with
  the rules stored compactly, that's about today's 4.9 MB. They must
  match the compiler, which C will change, and may hold C's automata too:
  proposed after C, for the user to confirm.
- **A** is H10c–H10f: alternations by first byte, look-behinds by
  length, where each branch can start, the byte before. CSS about 2.1×,
  Markdown +33%, Python +10%, Go +8%, JavaScript +6%, TypeScript 1–2%.
  Tried and dropped: a run giving back only where what follows can start,
  and an instruction for look-behinds by length (both cost other
  languages 2–6%, through the VM loop's layout).
- **C** next: for each pattern, an automaton over what the pattern can
  match, made larger where it can't follow exactly (look-arounds it
  can't fold in, back references, calls: anything), built state by state
  as the text needs it, in a bounded cache. It answers whether a match
  can start at a place; where it says no, the VM isn't run, and where it
  says maybe, the VM decides and captures, so every answer is the VM's.
  Where states grow past the cache, that pattern goes back to the VM
  alone. TypeScript's arrow-function look-aheads are the first target.
- **D** after C, measured against the hand lexers: the plan's languages
  (JavaScript, TypeScript, Python, Go, YAML, shell, HTML, CSS, Markdown;
  Rust and JSON have hand lexers, and TOML no VS Code grammar) by
  default, each other language by a `compiled-<lang>` feature, so a wasm
  build takes only what it needs.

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

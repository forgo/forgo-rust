# Compliance

forgo_lib_syntax_highlight tokenizes and colours code as VS Code does: it
runs TextMate grammars as vscode-textmate runs them (on a regex engine with
Oniguruma's meaning), reads theme files as VS Code reads them, and matches
scopes against a theme as vscode-textmate does.

| Check | Inputs | Result |
|---|---|---|
| vscode-textmate's theme tests | its `themes.test.ts` (MIT), ported: matching, resolving, parent scopes, child combinators, the issues it records | all pass |
| VS Code's theme loading | the editor's colours as defaults (and VS Code's defaults by kind), scopeless and odd rules, invalid colours, `"default"`, includes, TextMate's form, the shapes VS Code refuses | as VS Code's `colorThemeData.ts` and `themeCompatibility.ts` |
| Built-in themes | the seven theme files, fetched at the pinned commit | loading each file gives the same theme as the built-in data, stylesheets compared byte for byte |
| Stylesheets for scope classes | every built-in theme, 4,000 random scope stacks each, through a CSS cascade that matches as browsers match | every colour, italic and bold as `Theme::style` has it; underlines and strikethroughs differ in about 1% of stacks, as CSS can't take a decoration off inside a scope |
| Renderers | 3,000 random sequences of scopes and text, balanced or not, through every HTML mode (with and without lines) and every ANSI colour depth | the text comes out whole; HTML spans balance and nest; ANSI codes strip away, every line ends reset |
| VS Code's colorize tests | the 109 fixtures of `extensions/vscode-colorize-tests` (VS Code 1.150.0), each tokenized with VS Code's grammars, its language guessed and its injections set up as VS Code's extensions contribute them | every token's text and scopes as VS Code records them, in all 109 |
| The built-in languages | the same 109 fixtures, through the public API: `Language::for_path` and `for_first_line`, and `Highlighter` with the built-in grammars (minified, as the crate embeds them) | each fixture's language as VS Code guesses it, and every token's text and scopes as VS Code records them, in all 109 |
| Fast lexers, against the TextMate backend | each fast lexer (JSON, JSONC, JSONL, Rust) and VS Code's grammar for its language, through the public `Highlighter`: VS Code's 109 colorize fixtures (whatever their language), this crate's own Rust sources, JSONTestSuite's 318 files where `forgo_lib_json` has fetched them, 3,000 random texts per lexer of its language's syntax and Unicode's edge characters, and text nested 100,000 deep | every character's scopes, the line breaks' included, the same; and the same again highlighted line by line from each line's `State` |
| Colours, against VS Code | the same tokens with VS Code's 10 default themes (Dark+, Light+, Visual Studio, Dark and Light Modern, 2026, both high contrasts), each read with its kind as its extension gives it | all 196,910 colours as VS Code records them |
| Regex engine against Oniguruma | every pattern of VS Code 1.150.0's 83 grammars (5,876 distinct; back references in `end` and `while` filled in), compiled by the real Oniguruma 6.9.8 (built from source as a test oracle) and by ours, then each searched over 14 lines of code from two positions | the same patterns compile, with the same groups; all 161,672 searches give the same captures |
| Oniguruma's own tests | `test/test_utf8.c` at 6.9.8: 1,443 cases | 1,328 pass; the 115 others are listed in `tests/oniguruma_known_failures.txt`, each with why (below) |

## Matching

`src/theme/mod.rs` follows vscode-textmate's `theme.ts` step by step:

- Rules are parsed as `parseTheme` parses them: a scope string split at
  commas (leading and trailing ones dropped), each selector trimmed as
  JavaScript trims and split at single spaces into the scope and its
  parent scopes; `fontStyle` read word by word; colours in the four hex
  forms, others ignored.
- They are sorted by scope, then parent scopes, then position, comparing
  strings by UTF-16 code units as JavaScript does, and merged into a trie
  of scope atoms. A new node copies its parent's rules, so a rule
  inherits what it leaves unset from broader ones; a rule with parent
  scopes takes what it doesn't set from its node's main rule.
- A scope ends at the longest prefix of its atoms in the trie; that
  node's rules are ranked by depth, then the length of each parent scope
  (nearest first, `>` not counted), then how many parent scopes, and the
  first whose parent scopes enclose the scope (in order, `>` for a direct
  parent) applies. The rank is not a total order in every case, so the
  rules are ranked with a stable insertion sort, which gives the same
  order as JavaScript's sort wherever the rank is consistent.
- A scope stack's style lays each scope's rule over the style of the
  scopes around it, starting from the theme's defaults, as
  `AttributedScopeStack` does.

## Theme files

`src/theme/vscode.rs` follows VS Code's `_loadColorTheme` and
`ColorThemeData.tokenColors`:

- The default style is `editor.foreground` and `editor.background` from
  `colors`, or VS Code's defaults for the theme's kind (`#bbbbbb` on
  `#1e1e1e` for dark, and so on); an editor colour VS Code can't read is
  red, as `Color.fromHex` makes it; `"default"` unsets one.
- Rules without a scope (or with an empty one) are dropped: the editor's
  colours stand. A scope that is neither a string nor a list applies to
  everything, as in vscode-textmate.
- Unless a theme sets `token.info-token`, VS Code's colours for log
  tokens (`token.info-token`, `token.warn-token`, `token.error-token`,
  `token.debug-token`) are added, by kind.
- `include` loads another file first; TextMate's form (a `settings`
  array, its scopeless entry holding the editor's colours) loads, and
  nothing else in such a file is read.
- What VS Code refuses is an error: a theme that isn't an object, a
  `colors` that isn't an object, `tokenColors` neither a list nor a path
  (a path names a TextMate `.tmTheme` file, which isn't read here).

The kind comes from `type` (`light`, `dark`, `hc-black`, `hc-light`, or
VS Code's `vs`, `vs-dark`); without one, from the background's
luminance. VS Code takes it from the extension that contributes the
theme, which the built-in themes record.

## Not supported

- `.tmTheme` (XML property list) files; convert them to JSON.
- `fontFamily`, `fontSize` and `lineHeight` settings, which VS Code
  reads but this crate doesn't draw.
- Semantic token colours (`semanticTokenColors`), which need a language
  server.

## The regex engine

TextMate grammars are written for Oniguruma, the regex engine VS Code
runs (through vscode-oniguruma 2.1.0, which bundles Oniguruma 6.9.8:
`ONIG_SYNTAX_ONIGURUMA`, UTF-8, with `ONIG_OPTION_CAPTURE_GROUP`). The
engine in `src/regex/` implements that syntax and its meaning, after
Oniguruma's `regparse.c`, `regcomp.c` and `regexec.c`:

- **Syntax:** look-ahead and look-behind (of any length, alternatives
  of different lengths tried in order, back references inside), atomic
  groups and possessive repeats, named groups (both named and unnamed ones
  capture), back references by number and name (`\k<name>`, relative
  `\k<-1>`), subexpression calls and recursion (`\g<name>`, `\g<0>`),
  conditionals on a group or on a pattern, the absent operator `(?~...)`,
  `\G`, `\A`, `\z`, `\Z`, `\K`, `\R`, `\N`, `\O`, `\h`, Unicode
  properties (`\p{...}`: general categories, scripts, blocks, binary
  properties, emoji), POSIX brackets, class intersection (`&&`), code point
  escapes (`\x{...}` and sequences of them, `\uHHHH`, octal, `\cX`), the
  options `i`, `m` (dot matches newline), `x`, `W`, `D`, `S`, `P` and `I`,
  and Oniguruma's quirks: `(?i)` takes the rest of the group with its
  alternatives, `{n,m}` with n > m is possessive, `{n}?` repeats `{n}`
  optionally, `^` doesn't match at the end after a newline, `\`` and
  `\'` are characters.
- **Meaning:** leftmost match, alternatives in order, greedy and lazy
  repeats; empty iterations stop a loop unless captures changed (as
  Oniguruma checks); groups re-entered by recursion pair each end with
  its own start; case-insensitive matching with full case folding (`ss`
  matches `ß`); Unicode 14.0 classes as Oniguruma 6.9.8 defines them
  (`[[:punct:]]` is punctuation only, as before 6.9.9).
- **Safety:** the VM keeps its own stack (no recursion), and a search
  stops after 10,000,000 backtracks (Oniguruma's own limit), reported as
  no match.
- **Speed, without changing a match:** a greedy repeat of one character
  takes its run at once and gives it back a character at a time, and none
  at all when what follows can't start with one of its characters (as
  Oniguruma makes such repeats possessive); an alternation of three or
  more literals tries only those that can start with the byte at hand, in
  their order. A search skips what can't match: a pattern that needs
  certain bytes (from its literals, sets and look-aheads) starts no later
  than the last of them on the line, and not at all without them; one
  that starts with `^` is tried at line starts, one that starts with `\b`
  only at word boundaries, and one that starts with look-aheads (even
  one that matches nothing, as CSS's selectors begin) only where they
  can match. A context's patterns are searched no further than the best
  match found so far (as vscode-oniguruma's scanner picks: the earliest,
  then the first pattern). The comparison with the real Oniguruma, on
  every pattern of VS Code's grammars, is what holds these to Oniguruma's
  meaning.

### Not supported

Oniguruma's features no VS Code grammar uses, each listed with its test
cases in `tests/oniguruma_known_failures.txt`: text segments (`\X`,
`\y`, `\Y`, `(?y{...})`), callouts, absent expressions and range cutters
(`(?~|...)`), find-longest matching (`(?L)`), back references with a
recursion level (`\k<n+1>`), ranges written with code point sequences in a
bracket expression, and case folding to several characters inside a
bracket expression (`[ß]` matching `ss`). Four cases differ in Oniguruma's
finer rules: an empty-loop check where a capture goes from one empty match
to another, a conditional among a look-behind's alternatives, nested
absent operators (which Oniguruma's own test calls strange), and one
pattern whose exponential backtracking Oniguruma's match cache avoids and
the limit here stops.

## The tokenizer

`src/textmate/` follows vscode-textmate (`rule.ts`, `grammar.ts`,
`tokenizeString.ts`, `matcher.ts`) step by step:

- **Rules** are compiled as `RuleFactory` compiles them: match,
  begin/end, begin/while and include-only rules; captures, with patterns
  tokenizing a capture's text again; repositories, merged where a rule has
  its own; includes of `$self`, `$base`, `#name`, other grammars and their
  repositories (each included grammar once, its `$base` the includer's);
  patterns whose includes all went missing skipped. Values count as
  JavaScript counts them (an empty `match` is no match, a present `begin`
  makes a begin rule, `applyEndPatternLast: 1` is true).
- **Patterns** are kept as `RegExpSource` keeps them: `\z` rewritten as
  `$(?!\n)(?<!\n)`, `\A` and `\G` disabled (replaced by U+FFFF) where they
  can't match, back references in `end` and `while` filled with the
  `begin` captures' text, escaped.
- **Scanning** searches every pattern of the current rule from the
  position and takes the earliest match, the first pattern on a tie (as
  vscode-oniguruma's scanner), remembering each pattern's last result on
  the line as vscode-oniguruma does.
- **Tokenizing** is `_tokenizeString`: the newline added to each line, the
  `while` conditions checked from the bottom of the stack first, end
  patterns, injections (with their `L:` and `R:` priorities, matched
  against the scopes with vscode-textmate's selector rules), the anchor
  position for `\G`, the guards against rules that push and pop without
  advancing, and the last token dropped when it holds only the newline.

Grammars in the property list form (`.tmLanguage`, such as VS Code's
regular expression grammar for JavaScript) are read too.

## The fast lexers

Each fast lexer (`src/fast/`) does what VS Code's grammar for its
language does, rule for rule: the line seen with a `\n` at its end, at
each position the rules of the innermost context tried in the grammar's
order and the earliest match taken, `\w`, `\d` and `\s` with Unicode's
meaning as Oniguruma's, and characters no rule matches given the scopes
open around them. Each file names the grammar it follows and lists its
rules. A grammar's quirks are kept: JSON's line comments are
`comment.line.double-slash.js`, as VS Code's JSON grammar names them;
Rust's grammar finds a module in `xmod a` and the float `1.` in `1.5a`,
and so does its lexer. Beyond the tests, the Rust lexer gives the
grammar's scopes on every Rust file of this repository (354 files,
4.1 MB) and on 50,000 random texts.

## The built-in languages

`scripts/grammars.py` makes them from VS Code 1.150.0's extensions
(fetched and checked against `scripts/vscode.sha256`):

- **Grammars:** every grammar an extension contributes, minified into
  `grammars/<scope>.json` (property lists turned into JSON; the
  `information_for_contributors`, `version` and `$schema` fields dropped,
  nothing else changed), with the scopes it is injected into.
- **Languages:** every language with a grammar, with the ids, aliases,
  extensions, file names, file name patterns and first-line patterns its
  extensions contribute. Each is a feature, `lang-<id>`, which also turns
  on the grammars it needs that have no language of their own (those it
  includes, and those injected into it).
- **Configurations:** each language's `language-configuration.json`
  (comments, brackets, auto-closing and surrounding pairs, indentation,
  on-enter and folding rules, the word pattern), minified into
  `grammars/configurations/` (comments and trailing commas dropped,
  nothing else changed), for the 68 languages with one. VS Code's own,
  MIT. `Language::configuration` reads one as VS Code's shapes have it,
  leaving out what it doesn't understand.
- **Lookups:** `Language::for_path` as VS Code guesses a language from a
  file: its whole name, then a name pattern, then its longest extension,
  ignoring case; `for_first_line` by the languages' first-line patterns.
  `Language::find` takes ids, aliases, extensions, and the names VS Code's
  Markdown grammar knows code blocks by (```` ```shell ````), each name
  for the first language that has it.
- **Licences:** each grammar's upstream project and licence, from VS
  Code's `cgmanifest.json` files, with those projects' notices from its
  `ThirdPartyNotices.txt`, in `grammars/NOTICES.md`. All are permissive:
  MIT, BSD, Apache-2.0, and TextMate's bundle licence.
- **Compiled ahead:** `grammars/programs/<scope>.bin` holds each
  grammar's patterns compiled by this crate's regex compiler, compressed
  (2.0 MB in all, against 4.9 MB of JSON), under the same licences as
  the grammars they come from. A test keeps them what the compiler makes.

VS Code's `source.c.platform` grammar, which no grammar includes, is left
out.

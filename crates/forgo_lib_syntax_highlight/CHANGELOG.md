# Changelog

Notable changes to forgo_lib_syntax_highlight. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- Scope nodes are hashed with forgo_lib_hash's `Fx` (a word a step,
  where the old hasher took a scope a byte at a time), and scanner ids
  with its `Identity`.
- `Scope`: TextMate scope names, interned (a pointer to copy, compare and
  hash), with `atoms()` and `is_prefix_of()`.
- `Theme`: VS Code colour themes. `from_vscode_json` (JSON with comments
  and trailing commas), `from_vscode_json_with` and `read` (following
  `include`s), TextMate's `settings` form. Matching follows
  vscode-textmate's `theme.ts` (the trie of scope atoms, rules inheriting
  from broader ones, parent scopes and the `>` child combinator, ranking
  by specificity), and files are read as VS Code's `ColorThemeData` reads
  them (the editor's colours as the defaults, scopeless rules dropped,
  invalid colours ignored, the rules for log tokens). `style()` gives a
  scope stack's `Style`; `kind()` light, dark or high contrast.
- Seven built-in themes (feature `themes`, on by default), generated from
  Shiki's tm-themes collection at a pinned commit: GitHub Light and Dark
  Default, GitHub Light and Dark High Contrast, One Dark Pro, Solarized
  Light and Dark. `Theme::builtin(name)` and `builtin_names()`.
- `Theme::css`: a stylesheet for HTML with scope classes that the CSS
  cascade resolves as VS Code matches (every colour, italic and bold, for
  every built-in theme, over thousands of scope stacks), or for Pygments'
  short classes. `CssOptions::with_selector` puts several themes on one
  page.
- `html::Writer`: scope classes (nested `<span class="hl-SCOPE">`, written
  only around text), Pygments' short classes, or inline styles; optional
  `<pre><code>` and a `<span class="line">` per line, with scopes closed
  and opened again across lines. Text and class names are escaped.
- `ansi::Writer`: 24-bit colour, the xterm 256-colour palette, or the 16
  basic colours (nearest by a perceptual distance); bold, italic,
  underline, strikethrough; the theme's background by option. Each line
  ends reset, and escape characters in the code are shown as `␛`.
- `Render`: the trait writers implement (`push`, `pop`, `text`), to draw
  scopes from anything or take them yourself.
- `Highlighter`, `Language`, `State`: highlighting whole texts or line by
  line, a state kept per line (comparable, hashable) so an edited line is
  highlighted again without the lines before it.
- VS Code's 72 built-in languages (feature `languages`, on by default;
  one `lang-<id>` feature each, with the grammars it includes): VS Code
  1.150.0's grammars, minified, with each grammar's source and licence in
  `grammars/NOTICES.md`. `Language::find` by id, alias, the names VS
  Code's Markdown knows code blocks by, or extension; `for_path` (file
  names, patterns, extensions) and `for_first_line` as VS Code guesses;
  `all()`. Plain text is `plaintext` (`text`, `txt`).
- Feature `markdown`: `html::Options` is a `forgo_lib_markdown::Highlighter`,
  so Markdown's code blocks come out highlighted (their language found
  by `Language::find`; unknown ones left to Markdown), the `<code>`
  keeping its `language-…` class.
- Fast lexers (feature `fast`, on by default): JSON, JSON with comments,
  JSON Lines and Rust, written in Rust without a regex engine, giving
  every character the scopes VS Code's grammars give. `Language::find("json")`
  uses it; `Grammars::builtin().language("source.json")` gives the
  TextMate grammar instead.
- `Grammars`: TextMate grammars loaded at runtime (JSON or property
  lists), with the built-in ones to include or without; `inject` for
  VS Code's `injectTo`; `language(scope)` makes a `Language` of one.
  `ErrorKind::Grammar` for a grammar that doesn't load. `contains` and
  `missing` (the grammars a grammar includes that aren't added yet), for
  fetching grammars on demand; `grammars/languages.json` lists the
  built-in languages' names, extensions and scopes for that.
- `Color` (`from_hex`, alpha, `over`, `luminance`), `FontStyle`,
  `Style`, and `Error` for loading themes.
- A regex engine for TextMate grammars (internal): Oniguruma 6.9.8's syntax and meaning, as VS Code
  runs it, on a backtracking VM with its own stack and a backtracking
  limit; Unicode 14.0 properties and full case folding. It agrees with the
  real Oniguruma on every pattern of VS Code's grammars, and passes
  Oniguruma's own tests but for features no grammar uses.
- A TextMate tokenizer, running the languages' grammars: a port of
  vscode-textmate (rules, includes across grammars, injections,
  begin/end/while, captures, back references), on the regex engine. It
  gives every token and scope VS Code gives in all 109 of VS Code's
  colorize tests, and with VS Code's default themes every colour.
- Patterns that start with look-aheads are only tried where those can
  match (the first byte a look-ahead needs), even when the pattern
  itself matches nothing; and a context's patterns are searched no
  further than the best match found so far (a later one wins only by
  matching earlier). CSS, whose selectors begin with look-aheads,
  highlights about twice as fast; Python 30%, TypeScript 15% faster.
- A built-in grammar is read when first wanted, not all 83 at the first
  lookup: a program's first highlight in Rust or JSON (fast lexers) takes
  about a millisecond instead of 17, and in a TextMate language as long
  as its own grammars take.
- A grammar's patterns are compiled once each, and shared by every
  context that holds them: over a long file, TypeScript's 312 patterns
  were compiled 5,613 times. A program's first highlight (2 KB) takes
  14 ms instead of 88 in TypeScript, 16 instead of 135 in JavaScript,
  2.9 instead of 14 in Go, and 10.5 instead of 21 in CSS.
- Patterns compile a quarter faster: sets are joined by merging their
  sorted ranges, case variants a set already holds aren't added again,
  and what follows a node is worked out only for the repeats that use
  it. Compiling every pattern of the 83 grammars takes 128 ms instead of
  168.
- A context's patterns share one automaton, asked once at each place for
  the patterns that could match there; only those are tried, in order.
  TypeScript, JavaScript, Python and Go highlight more than twice as
  fast (TypeScript 4.2 to 9.3 MB/s, Python 6.3 to 14), CSS 1.7 times,
  Markdown 1.4.
- An automaton isn't asked where none of its patterns can start (by the
  byte before and the byte there), a pattern beginning with a negative
  look-behind of one character says what can come before it, and a rule's
  scopes are made once: Markdown highlights 1.4 times as fast (12.8 to
  18.1 MB/s), Go and Python 1.2 (Python 15.4 to 18.3), TypeScript,
  JavaScript and CSS 1.13 to 1.16 (TypeScript 9.3 to 10.7).
- An automaton starts only the patterns the byte before lets start, holds
  a context's `end`, and makes its states faster: Go highlights 1.29
  times as fast (14.8 to 19.0 MB/s) and renders a whole file the first
  time 1.7 times as fast; TypeScript, JavaScript, CSS and Python 1.1 to
  1.15 times (TypeScript 9.9 to 11.1 MB/s, Python 17.2 to 19.7).
- Lists are kept from line to line and from token to token: a highlight
  to HTML allocates 30-79% less (jquery.js 208,885
  times to 64,880, RELEASES.md 247,152 to 52,101), and runs 6-14%
  faster.
- First highlights are shorter: a language is made when it's found (not
  all 72), and case folding is worked out once (CSS's case-insensitive
  lists of words were folded letter by letter, in every pattern). A first
  highlight of 2 KB of JSON or Rust: 0.23 to 0.16 ms and 0.22 to 0.14; of
  TypeScript, JavaScript and Go about 5% shorter. A first render of a whole
  CSS file is 19% faster, and the second and third highlights of a small
  one (when its automata are made) 6.0 ms to 3.4 and 2.6.
- Long lines (minified files) highlight in near linear time: a line of
  minified CSS (237 KB) in 20 ms instead of 261, of JavaScript (168 KB)
  in 68 ms instead of 455, as fast as the files' normal lines (CSS) or a
  third as fast (JavaScript).
- The rule stack's frames are used again once popped: a highlight
  allocates half as often (jquery.js 64,880 times to 21,534, argparse.py
  18,608 to 5,471).
- `Language::configuration`: how VS Code edits a language, from its
  `language-configuration.json` (comments, brackets, pairs closed as
  they're typed, indentation, on-enter and folding rules, the word
  pattern), for 68 built-in languages: `Configuration`, `Pattern`,
  `AutoClosingPair`, `IndentationRules`, `OnEnterRule`, `Indent`.
- `Document`: a text being edited, its highlighting kept up to date line
  by line, for a live editor. `edit` replaces text between two
  `Position`s; the lines it touches are highlighted again, and the lines
  after only until one ends as it did before. `render_line` gives a line
  (highlighting the lines before it first, if they aren't), `highlight(n)`
  highlights n more lines between frames, and `take_changed` says which
  lines to paint again. A keystroke and 60 lines painted again take 26 to
  50 µs (median) in files of 2,700 to 16,600 lines; a document holds 5 to
  12 times its text.
- Editing as VS Code edits a language, by its configuration and its
  highlighting (`Document::typing`, `enter`, `backspace`,
  `toggle_line_comment`, each giving an `Edit` and the selection after
  it, a `Typing`): pairs closed as they're typed (the longest opening,
  `/**` and `${` too; only before a character the language closes them
  before; not inside strings or comments the pair isn't closed in, nor a
  quote after a word character, telling a quote that opens a string from
  one that closes it as VS Code does, by highlighting the line with a
  neutral character typed there); closings the editor put in typed over,
  and deleted with their opening; selections wrapped in a pair; Enter by
  the on-enter rules (a doc comment's ` * `, Python's `:`), then `{|}`
  and `{|`, brackets in strings and comments not counted; Backspace in
  indentation back to the last stop; line comments toggled at the least
  indentation. Configurations' patterns, written for JavaScript, all
  compile: `[\w-.]` and `[` in a class are read as JavaScript reads them.
- `Theme::color(name)`: an editor colour the theme sets, by VS Code's name
  (`editorCursor.foreground`, `editor.selectionBackground`,
  `editorBracketHighlight.foreground1`). The built-in themes keep their
  `editor…` colours; a theme read from JSON keeps all of its `colors`.
- Brackets as VS Code colours and matches them: `Document::brackets(line)`
  gives each bracket in a line's code (not in strings, comments or regular
  expressions; the language's `colorizedBracketPairs`, else its
  `brackets`; a word-like bracket only as a whole word) with its depth,
  or none for a closing that closes no opening; `matching_bracket` the
  bracket touching a place and its pair. The brackets open at each line's
  start are kept, and found again from the first line edited or
  highlighted again.
- The regex engine is a crate of its own,
  [forgo_lib_regex](../forgo_lib_regex), with its Oniguruma conformance
  and oracle; this crate depends on it. No behaviour changes: the same
  instructions to within 0.8% on every bench language, with and without
  LTO.
- The languages, their grammars and their configurations are a crate of
  their own, [forgo_lib_languages](../forgo_lib_languages), with the
  scripts that fetch and make them. `Language` finds languages through it,
  and `Configuration` and its parts are its, re-exported here.
  `Configuration::from_json`'s error is forgo_lib_languages', and `?`
  turns it into this crate's (kind `Json`, same line and column). Nothing
  else changes. `Language::find` makes only the language it finds, so a
  first lookup is twice as fast (7 µs, from 16), and the WebAssembly is
  16 KB smaller.
- A document's text is [forgo_lib_text](../forgo_lib_text)'s `Text`;
  `Position` and `Edit` are its, re-exported here, with `Text`.
  `Document::as_text` gives the text's lines, and the wasm package's
  UTF-16 columns come from it. Nothing else changes: typing, first paint
  and whole documents take the same time, and a document holds up to 10%
  less memory (its lines' vector no longer over-allocates 48-byte
  entries: Rust's `vec.rs`, 0.84 MB to 0.76).
- The editor layer is a crate of its own,
  [forgo_lib_code](../forgo_lib_code): `Document`, its editing rules
  (`Typing`), brackets, folding and outlines (`Symbol`, `SymbolKind`) move
  there, with `Position`, `Edit` and `Text`. What it needed from here is
  public now: `Highlighter::render_inside` (a line inside the scopes its
  state has open), `Highlighter::trim` and `Scope::id`.
- `Document::symbols`: an outline, from the names a grammar marks as
  defined (`entity.name.function`, `entity.name.type.class`, `.interface`,
  `.struct`, `.enum`, `.trait`, modules, Markdown's headings), not names
  in calls, uses and imports, or macros called; each a `Symbol` with its
  `SymbolKind`, place, the lines it spans (its folding range) and depth.
- `Document::folding_ranges`: the ranges of lines that fold, as VS Code
  finds them without a language server (`indentRangeProvider.ts`): by
  indentation (blank lines within; after a block, in an off-side language
  as Python, with the next) and by the language's folding markers
  (`#region`, `#endregion`).
- `Language::with_configuration`: a language made from grammars added at
  runtime, with its configuration. `grammars/languages.json` names each
  language's configuration file (68 of 72 have one).
- A highlighter's working memory is let go of when it waits idle (a
  `Document` all highlighted): what the tokenizer remembers for each
  scanner (only good for the line it was found in), a long line's tokens
  and text, and the regex VM's backtracking stack. The stack is also let
  go of after any line that grew it past 2 MB. An open document, all
  highlighted: jquery.min.js 16.9 to 1.1 MB, bootstrap.min.css 4.4 to
  1.1, server.go 2.8 to 1.9.
- Built-in grammars' patterns are compiled ahead (`grammars/programs/`,
  2.0 MB compressed): a program's first highlight reads them instead of
  compiling. First highlights of 2 KB: CSS 9.0 to 1.9 ms, TypeScript 9.9
  to 4.5, JavaScript 11 to 5.6, Go 2.4 to 1.3, Python 1.9 to 1.2, Markdown
  24 to 21.
- Grammars are read and their rules built in half the time: a rule's
  keys are read in one pass, its patterns aren't copied character by
  character, raw rules aren't cloned, and repositories aren't copied
  into every rule that has its own. Markdown, whose code blocks can embed
  95 grammars, builds its 30,311 rules in about a third of the time.
- Alternations are tried by the byte at hand even when some of their
  alternatives aren't literals: CSS's lists of 450 and 700 names, each
  holding a `repeat-[xy]` or `overflow-[xy]`, were tried name by name.
  CSS highlights about 1.55 times as fast, Python 10% faster, JavaScript
  and Markdown 4%.
- Look-behinds whose alternatives differ in length try each alternative
  only at the starts it can have: CSS's selectors begin with one of zero
  to seven characters, whose six alternatives were all tried at each of
  eight starts. CSS highlights another third faster.
- A pattern is tried only where one of its ways to start allows: a
  line's start, the search's, the text's, or a byte. VS Code's grammars
  begin many patterns with `(^|\G)`, which becomes `(^|\x{FFFF})` where
  a rule can't use `\G`, and wasn't recognized as anchored: those were
  tried at every place in a line. Markdown highlights 28% faster.
- A pattern that begins with a look-behind (`(?<=\brange\b|;|<=)`) is
  tried only after a byte the look-behind can end with. Go highlights 8%
  faster, JavaScript 2%.
- Costly patterns ask an automaton first whether a match can start at a
  place, and the VM tries only where it says maybe: TypeScript highlights
  a third faster, JavaScript 29%, CSS 21%, Go 13%. The automaton (a DFA,
  made state by state as the text needs it) matches more than its
  pattern, never less, so every answer is still the VM's; it's used only
  for patterns whose tries turn out costly, and only while it saves more
  than it costs.
- What a pattern's tries cost is counted in the VM's instructions, not
  its backtracks: patterns that rarely backtrack but run long (an
  identifier, then a look-ahead) were taken for cheap and never asked
  their automaton. TypeScript highlights 15% faster, JavaScript and CSS
  6%, Python 3%.
- The automaton keeps `^`, `$`, `\A`, `\z`, `\Z` and `\G`: a look-ahead
  that can match empty only at a line's start or end (`(?=^|;|...)`,
  `(?=\s*$)`) no longer holds anywhere. TypeScript highlights another
  fifth faster, JavaScript 10%, CSS, Python and Go 7–8%.
- About a quarter of the allocations: matches of up to eight groups are
  kept in place, scope lists share their nodes as tokens repeat them,
  rule names are borrowed, injections' selectors are matched once per
  stack, and a frame's positions lapse at the next line instead of the
  stack being made again (vscode-textmate's `reset()`).
- The TextMate backend is about twice as fast: searches skip where a
  pattern can't match (the bytes it needs, `^`, a leading `\b`), greedy
  one-character repeats run at once (and give nothing back where that
  can't help), alternations of literals go straight to the candidates for
  the byte at hand, and case-insensitive patterns compile about twice as
  fast. On a quick measure: TypeScript 2.4 times as fast, Rust 2.2, Go 2,
  Python 1.65, CSS 1.4, Markdown 1.35.
- Text nested a hundred thousand deep highlights: the TextMate backend's
  stacks no longer recurse when dropped or reset, and a token's scopes are
  compared with the last token's only where they differ.
- `Theme::read_as`: a theme file read with the kind its extension gives
  it, as VS Code reads it.

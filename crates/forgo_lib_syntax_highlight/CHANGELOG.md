# Changelog

Notable changes to forgo_lib_syntax_highlight. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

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
  line. Plain text is the only language so far.
- `Color` (`from_hex`, alpha, `over`, `luminance`), `FontStyle`,
  `Style`, and `Error` for loading themes.
- A regex engine for TextMate grammars (internal, for the coming
  `textmate` backend): Oniguruma 6.9.8's syntax and meaning, as VS Code
  runs it, on a backtracking VM with its own stack and a backtracking
  limit; Unicode 14.0 properties and full case folding. It agrees with the
  real Oniguruma on every pattern of VS Code's grammars, and passes
  Oniguruma's own tests but for features no grammar uses.
- A TextMate tokenizer (internal, for the coming `textmate` backend): a
  port of vscode-textmate (rules, includes across grammars, injections,
  begin/end/while, captures, back references), on the regex engine. It
  gives every token and scope VS Code gives in all 109 of VS Code's
  colorize tests, and with VS Code's default themes every colour.
- `Theme::read_as`: a theme file read with the kind its extension gives
  it, as VS Code reads it.

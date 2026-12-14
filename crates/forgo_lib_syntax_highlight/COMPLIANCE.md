# Compliance

forgo_lib_syntax_highlight colours scopes as VS Code does: it reads theme
files as VS Code reads them, and matches scopes against a theme as
vscode-textmate does.

| Check | Inputs | Result |
|---|---|---|
| vscode-textmate's theme tests | its `themes.test.ts` (MIT), ported: matching, resolving, parent scopes, child combinators, the issues it records | all pass |
| VS Code's theme loading | the editor's colours as defaults (and VS Code's defaults by kind), scopeless and odd rules, invalid colours, `"default"`, includes, TextMate's form, the shapes VS Code refuses | as VS Code's `colorThemeData.ts` and `themeCompatibility.ts` |
| Built-in themes | the seven theme files, fetched at the pinned commit | loading each file gives the same theme as the built-in data, stylesheets compared byte for byte |
| Stylesheets for scope classes | every built-in theme, 4,000 random scope stacks each, through a CSS cascade that matches as browsers match | every colour, italic and bold as `Theme::style` has it; underlines and strikethroughs differ in about 1% of stacks, as CSS can't take a decoration off inside a scope |
| Renderers | 3,000 random sequences of scopes and text, balanced or not, through every HTML mode (with and without lines) and every ANSI colour depth | the text comes out whole; HTML spans balance and nest; ANSI codes strip away, every line ends reset |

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

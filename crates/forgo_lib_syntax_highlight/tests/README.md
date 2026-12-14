# forgo_lib_syntax_highlight tests

```bash
scripts/fetch-themes.sh    # once: the built-in themes' JSON, for `themes`
cargo test -p forgo_lib_syntax_highlight --all-features
```

| Target | Inputs | Checks |
|---|---|---|
| `css` | every built-in theme, 4,000 random scope stacks each; a theme of child combinators and specificity | a CSS cascade over nested spans (matching right to left, as browsers do) gives every colour, italic and bold that `Theme::style` gives; decorations differ only where CSS can't remove an ancestor's; stylesheet sizes |
| `render` | 3,000 random sequences of pushes, pops and text (escapes, line breaks, NUL, `\r\n`, non-ASCII, unbalanced) | every HTML mode, with and without lines and `<pre>`: the text whole, spans balanced and nested; every ANSI colour depth, with and without background: codes strip away to the text, escape characters shown, each line reset; the highlighter whole and line by line |
| `themes` | the built-in themes' JSON (fetched) | each file, loaded, gives the built-in theme: name, kind, defaults, and both stylesheets byte for byte |
| unit (`src/`) | | vscode-textmate's theme tests, ported; VS Code's theme loading (defaults by kind, dropped and odd rules, invalid colours, includes and cycles, TextMate's form, refused shapes); the built-in themes' colours; scope interning (across threads) and prefixes; colours, font styles, blending; the style cache against `Theme::style`; Pygments' classes; HTML output in each mode; ANSI palettes and escapes; HTML escaping; `swar.rs` identical to the other libraries' copies |
| doctests | README and API docs | the examples |

**`themes`** needs `theme-data/`, made by `scripts/fetch-themes.sh` (not
committed; the files are MIT). Without it the test is skipped, unless
`THEMES_REQUIRED=1` (as in CI), when it fails. The script fetches the
seven themes, tm-themes' `NOTICE`, `LICENSE` and `index.js` at the pinned
commit and checks each against `scripts/themes.sha256`.
`scripts/themes.py theme-data > src/theme/builtin.rs` generates the
built-in data from them.

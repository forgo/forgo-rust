# forgo_lib_syntax_highlight tests

```bash
scripts/fetch-themes.sh            # once: the built-in themes' JSON, for `themes`
scripts/fetch-vscode.sh            # once: VS Code's grammars, colorize tests and themes
scripts/fetch-oniguruma-tests.sh   # once: Oniguruma's tests
scripts/build-oniguruma.sh         # once: the real Oniguruma, as a test oracle (needs cc)
cargo test -p forgo_lib_syntax_highlight --all-features
```

| Target | Inputs | Checks |
|---|---|---|
| `css` | every built-in theme, 4,000 random scope stacks each; a theme of child combinators and specificity | a CSS cascade over nested spans (matching right to left, as browsers do) gives every colour, italic and bold that `Theme::style` gives; decorations differ only where CSS can't remove an ancestor's; stylesheet sizes |
| `render` | 3,000 random sequences of pushes, pops and text (escapes, line breaks, NUL, `\r\n`, non-ASCII, unbalanced) | every HTML mode, with and without lines and `<pre>`: the text whole, spans balanced and nested; every ANSI colour depth, with and without background: codes strip away to the text, escape characters shown, each line reset; the highlighter whole and line by line |
| `themes` | the built-in themes' JSON (fetched) | each file, loaded, gives the built-in theme: name, kind, defaults, and both stylesheets byte for byte |
| textmate (`src/textmate/golden.rs`) | VS Code's grammars, manifests, colorize tests and default themes (fetched) | every colorize fixture tokenized as VS Code does (its language guessed from its name or first line, injections from the manifests): the same tokens and scopes in all 109; and every token's colour with each of VS Code's 10 default themes as VS Code records it (196,910 colours); and through the public API (`Language::for_path`, `for_first_line`, `Highlighter` with the built-in grammars), each fixture's language and tokens as VS Code has them |
| fast (`src/fast/tests.rs`) | VS Code's colorize fixtures (fetched), this crate's Rust sources, JSONTestSuite's files (if `forgo_lib_json`'s script fetched them), 3,000 random texts, text nested 100,000 deep | each fast lexer against the TextMate backend running VS Code's grammar for its language: every character's scopes the same, whole and line by line; line states equal where the same things are open |
| textmate units (`src/textmate/`) | | begin/end with back references and content names, captures, while rules, includes across grammars, injections, rules that don't advance; grammar JSON and property lists; injection selectors; pattern sources (`\z`, anchors) and capture references in names |
| regex (`src/regex/tests.rs`) | VS Code's grammars, Oniguruma's tests, Oniguruma itself (fetched and built) | `same_as_oniguruma`: every distinct pattern of the grammars compiled by the real Oniguruma 6.9.8 and by ours, the same errors and groups, then each searched over 14 lines of code in many languages from two positions, the same captures (161,672 searches); `oniguruma`: Oniguruma's `test_utf8.c` cases, all passing but those in `tests/oniguruma_known_failures.txt` (the test fails if one of those passes); `vscode_grammars`: every pattern compiles and searches a line within the limit; recursion, captures with unnamed groups, `\G`, the limit |
| unit (`src/`) | | vscode-textmate's theme tests, ported; VS Code's theme loading (defaults by kind, dropped and odd rules, invalid colours, includes and cycles, TextMate's form, refused shapes); the built-in themes' colours; scope interning (across threads) and prefixes; colours, font styles, blending; the style cache against `Theme::style`; Pygments' classes; HTML output in each mode; ANSI palettes and escapes; HTML escaping; `swar.rs` identical to the other libraries' copies |
| markdown (`src/markdown.rs`) | | code blocks highlighted through forgo_lib_markdown in each HTML form, found by name, alias or extension, the `language-…` class kept; indented blocks and unknown languages left to Markdown |
| doctests | README and API docs | the examples |

**`themes`** needs `theme-data/`, made by `scripts/fetch-themes.sh` (not
committed; the files are MIT). Without it the test is skipped, unless
`THEMES_REQUIRED=1` (as in CI), when it fails. Likewise the regex tests
need `vscode-data/` (`scripts/fetch-vscode.sh`: VS Code 1.150.0's
grammars, extension manifests, colorize tests and default themes, MIT), `tests/oniguruma-data/`
(`scripts/fetch-oniguruma-tests.sh`, BSD-2-Clause) and the oracle
(`scripts/build-oniguruma.sh`, which builds Oniguruma 6.9.8 and
`scripts/oniguruma-oracle.c` into `target/`), and fail without them under
`VSCODE_DATA_REQUIRED`, `ONIGURUMA_TESTS_REQUIRED` and
`ONIGURUMA_ORACLE_REQUIRED`. The script fetches the
seven themes, tm-themes' `NOTICE`, `LICENSE` and `index.js` at the pinned
commit and checks each against `scripts/themes.sha256`.
`scripts/themes.py theme-data > src/theme/builtin.rs` generates the
built-in data from them. Likewise `python3 -I scripts/grammars.py vscode-data`
generates the built-in grammars (`grammars/`, with `grammars/NOTICES.md`)
and `src/textmate/builtin.rs` from VS Code's extensions, and prints the
`lang-*` features for `Cargo.toml`.

The grammars' patterns compiled ahead, `grammars/programs/<scope>.bin`,
are written by `cargo test -p forgo_lib_syntax_highlight --lib
write_stored_programs -- --ignored`: after the grammars change, and after
any change to the regex compiler. `stored_programs_are_current` fails
until they're written again (it makes each file as the compiler now would
and compares the bytes), and `stored_programs_read_back` checks that
every stored program reads back as what compiling its pattern gives.

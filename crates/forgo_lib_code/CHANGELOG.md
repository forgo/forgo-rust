# Changelog

Notable changes to forgo_lib_code. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- The editor layer of forgo_lib_syntax_highlight, as a crate of its own:
  `Document` (highlighting kept as the text is edited, `render_line`,
  `highlight` in slices, `take_changed`), VS Code's editing rules
  (`typing`, `enter`, `backspace`, `toggle_line_comment`, giving a
  `Typing`), brackets (`brackets`, `matching_bracket`, `Bracket`),
  folding (`folding_ranges`) and outlines (`symbols`, `Symbol`,
  `SymbolKind`). `Language`, `Render`, `Scope`, `Position`, `Edit` and
  `Text` are re-exported.

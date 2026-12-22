# Changelog

Notable changes to forgo_lib_languages. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- The languages, grammars and language configurations of
  forgo_lib_syntax_highlight, as a crate of their own: VS Code 1.150.0's
  72 languages and 83 grammars, one feature per language.
- `Language`: id, aliases, extensions, file names and patterns, first
  line, scope, `grammar()`, and `configuration()` (read on first use).
  `all`, `find`, `for_path` and `for_first_line` find languages as VS Code
  does; `grammars` and `grammar` give the grammars' JSON by scope.
- `Configuration` and its parts (`AutoClosingPair`, `Indent`,
  `IndentationRules`, `OnEnterRule`, `Pattern`), read from a
  `language-configuration.json`. `Error` gives where its JSON went wrong.
- `scripts/fetch-vscode.sh` and `scripts/grammars.py`, which make the data.
- Plain text has a configuration, VS Code's own: brackets, surrounding
  pairs, and folding by indentation off-side.
- `AutoClosingPair::before_text`: what must come before an opening for it
  to be closed.
- `Configuration::line_comment_no_indent`: whether line comments go at the
  line's start.

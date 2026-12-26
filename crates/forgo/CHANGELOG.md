# Changelog

Notable changes to forgo. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- Plugins: any program named `forgo-<name>`, in forgo's own `bin`
  directory or on `PATH`, runs as `forgo <name>`, with
  `FORGO_INVOKED_AS` set (replacing forgo's process on Unix).
  `forgo help <name>` is its help.
- `forgo plugin list` (`--paths`), `forgo plugin info NAME` and
  `forgo plugin doctor`, which check each plugin's protocol, name and
  forgo requirement, and report programs a plugin hides.
- `forgo --help` lists the plugins found, and shell completion completes
  their names, then asks each plugin for the rest of its command line.
- Built with forgo_lib_cli: help, man pages and completions for bash,
  zsh, fish and PowerShell come from one spec; `--theme` can be set in
  `config.toml` (`[forgo] theme`) or as `FORGO_THEME`; mistakes are
  reported with the usage and a suggestion.
- `forgo highlight`: code coloured as VS Code colours it, as ANSI, HTML
  (inline styles or scope classes), tokens or a stylesheet.
- `forgo markdown render`: CommonMark and GitHub's extensions to HTML,
  with highlighted code and a safe mode.

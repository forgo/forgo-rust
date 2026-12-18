# forgo_lib_languages tests

```bash
scripts/fetch-vscode.sh   # once: VS Code's extensions and colorize tests
cargo test -p forgo_lib_languages
```

| Test | Data | Checks |
|---|---|---|
| `vscode` (`tests/vscode.rs`) | VS Code's 109 colorize fixtures and their recorded tokens (fetched) | each fixture's language, from its file name or else its first line, has the scope VS Code coloured it with |
| unit (`src/`) | the built-in data | lookups by id, alias, extension, file name and pattern; every language has its grammar; configurations in each of VS Code's shapes; every built-in configuration reads, and every pattern in it compiles; TypeScript's, Python's, CSS's and Go's hold what VS Code's files say |
| doctests | README and API docs | the examples |

`vscode-data/` is made by `scripts/fetch-vscode.sh` (not committed; VS
Code 1.150.0's files, MIT, each checked against `scripts/vscode.sha256`).
Without it the test is skipped, unless `VSCODE_DATA_REQUIRED=1` (as in
CI), when it fails. forgo_lib_regex and forgo_lib_syntax_highlight test
against the same files.

`python3 -I scripts/grammars.py vscode-data` writes the built-in data from
them: `grammars/` (with `grammars/NOTICES.md` and `configurations/`),
`src/builtin.rs`, and forgo_lib_syntax_highlight's
`src/textmate/builtin.rs`. It prints the `lang-*` features of both crates'
`Cargo.toml`.

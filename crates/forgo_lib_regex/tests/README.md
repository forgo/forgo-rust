# forgo_lib_regex tests

The tests are in `src/tests.rs`, beside the engine. Set a suite's
`*_REQUIRED` variable to make it fail when its data is missing, instead of
skipping (as CI does).

| Test | Data | Variable |
|---|---|---|
| `oniguruma` | Oniguruma's `test/test_utf8.c`, in `tests/oniguruma-data/` (`scripts/fetch-oniguruma-tests.sh`); expected failures in `tests/oniguruma_known_failures.txt` | `ONIGURUMA_TESTS_REQUIRED` |
| `same_as_oniguruma` | the real Oniguruma 6.9.8 as an oracle (`scripts/build-oniguruma.sh`), and VS Code's grammars (forgo_lib_languages' `scripts/fetch-vscode.sh`) | `ONIGURUMA_ORACLE_REQUIRED`, `VSCODE_DATA_REQUIRED` |
| `ascii_options_ignoring_case` | the real Oniguruma, as above (a few cases run without it) | `ONIGURUMA_ORACLE_REQUIRED` |
| `vscode_grammars` | VS Code's grammars, as above | `VSCODE_DATA_REQUIRED` |
| `dfas_change_no_search`, `follows_only_where_used` | the built-in grammars, committed in forgo_lib_languages' `grammars/` | |

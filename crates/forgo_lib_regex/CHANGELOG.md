# Changelog

Notable changes to forgo_lib_regex. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- The DFA's state sets and the per-pattern DFAs are hashed with
  forgo_lib_hash's `Fx` and `Spread`.
- `Regex::starts_between` and `Regex::before_bits` give the bytes as a
  `ByteSet` (forgo_lib_bits', re-exported here).
- The regex engine of forgo_lib_syntax_highlight, as a crate of its own:
  Oniguruma 6.9.8's syntax and meaning (`ONIG_SYNTAX_ONIGURUMA` with
  `ONIG_OPTION_CAPTURE_GROUP`, UTF-8, Unicode 14.0), a backtracking VM
  with its own stack and Oniguruma's limit on backtracking, lazy DFAs that
  skip places a pattern can't match, one automaton over many patterns
  (`dfa::Nfa::union`), and compiled patterns as bytes (`store`).
- `Regex`, `Options`, `Captures`, `Cache`, `Error`, `ErrorKind`, `Limit`;
  `is_word`, `is_digit` and `is_space` as Oniguruma has them.

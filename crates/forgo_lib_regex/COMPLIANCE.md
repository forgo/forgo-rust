# Compliance

forgo_lib_regex gives patterns Oniguruma's syntax and meaning, as VS Code
runs them for TextMate grammars. Two checks hold it there:

| Check | Inputs | Result |
|---|---|---|
| Regex engine against Oniguruma | every pattern of VS Code 1.150.0's 83 grammars (5,876 distinct; back references in `end` and `while` filled in), compiled by the real Oniguruma 6.9.8 (built from source as a test oracle) and by ours, then each searched over 14 lines of code from two positions | the same patterns compile, with the same groups; all 161,672 searches give the same captures |
| Oniguruma's own tests | `test/test_utf8.c` at 6.9.8: 1,443 cases | 1,328 pass; the 115 others are listed in `tests/oniguruma_known_failures.txt`, each with why (below) |

The first needs VS Code's grammars, fetched by forgo_lib_languages'
`scripts/fetch-vscode.sh` (the corpus), and the real Oniguruma, built by
`scripts/build-oniguruma.sh` (the oracle); the second, Oniguruma's tests,
fetched by `scripts/fetch-oniguruma-tests.sh`. Set `VSCODE_DATA_REQUIRED`,
`ONIGURUMA_ORACLE_REQUIRED` and `ONIGURUMA_TESTS_REQUIRED` to make a
missing one fail instead of skip, as CI does.

## What it implements

TextMate grammars are written for Oniguruma, the regex engine VS Code
runs (through vscode-oniguruma 2.1.0, which bundles Oniguruma 6.9.8:
`ONIG_SYNTAX_ONIGURUMA`, UTF-8, with `ONIG_OPTION_CAPTURE_GROUP`). The
engine implements that syntax and its meaning, after
Oniguruma's `regparse.c`, `regcomp.c` and `regexec.c`:

- **Syntax:** look-ahead and look-behind (of any length, alternatives
  of different lengths tried in order, back references inside), atomic
  groups and possessive repeats, named groups (both named and unnamed ones
  capture), back references by number and name (`\k<name>`, relative
  `\k<-1>`), subexpression calls and recursion (`\g<name>`, `\g<0>`),
  conditionals on a group or on a pattern, the absent operator `(?~...)`,
  `\G`, `\A`, `\z`, `\Z`, `\K`, `\R`, `\N`, `\O`, `\h`, Unicode
  properties (`\p{...}`: general categories, scripts, blocks, binary
  properties, emoji), POSIX brackets, class intersection (`&&`), code point
  escapes (`\x{...}` and sequences of them, `\uHHHH`, octal, `\cX`), the
  options `i`, `m` (dot matches newline), `x`, `W`, `D`, `S`, `P` and `I`,
  and Oniguruma's quirks: `(?i)` takes the rest of the group with its
  alternatives, `{n,m}` with n > m is possessive, `{n}?` repeats `{n}`
  optionally, `^` doesn't match at the end after a newline, `\`` and
  `\'` are characters.
- **Meaning:** leftmost match, alternatives in order, greedy and lazy
  repeats; empty iterations stop a loop unless captures changed (as
  Oniguruma checks); groups re-entered by recursion pair each end with
  its own start; case-insensitive matching with full case folding (`ss`
  matches `ß`); Unicode 14.0 classes as Oniguruma 6.9.8 defines them
  (`[[:punct:]]` is punctuation only, as before 6.9.9).
- **Safety:** the VM keeps its own stack (no recursion), and a search
  stops after 10,000,000 backtracks (Oniguruma's own limit), reported as
  no match.
- **Speed, without changing a match:** a greedy repeat of one character
  takes its run at once and gives it back a character at a time, and none
  at all when what follows can't start with one of its characters (as
  Oniguruma makes such repeats possessive); an alternation of three or
  more literals tries only those that can start with the byte at hand, in
  their order. A search skips what can't match: a pattern that needs
  certain bytes (from its literals, sets and look-aheads) starts no later
  than the last of them on the line, and not at all without them; one
  that starts with `^` is tried at line starts, one that starts with `\b`
  only at word boundaries, and one that starts with look-aheads (even
  one that matches nothing, as CSS's selectors begin) only where they
  can match. A context's patterns are searched no further than the best
  match found so far (as vscode-oniguruma's scanner picks: the earliest,
  then the first pattern). The comparison with the real Oniguruma, on
  every pattern of VS Code's grammars, is what holds these to Oniguruma's
  meaning.

## Oniguruma's end, and a quirk kept

Oniguruma was archived in April 2025. None of its code is here: the real
one is only built by the tests, as the oracle. What this engine follows is
the version VS Code runs, 6.9.8, so the archiving changes nothing until VS
Code changes engine.

Its author ended it over [a fault in the ASCII
options](https://github.com/kkos/oniguruma/issues/349): under `(?i)`, a
bracket expression is folded as a whole, so `(?iW)[\W]` matches `s` (`\W`
has `ſ`, whose case variants include `s`), though `(?iW)\W` doesn't. This
engine does the same on purpose, as grammars are written for Oniguruma as
it is. No built-in grammar uses the ASCII options. The test
`ascii_options_ignoring_case` compares both engines on them.

## Not supported

Oniguruma's features no VS Code grammar uses, each listed with its test
cases in `tests/oniguruma_known_failures.txt`: text segments (`\X`,
`\y`, `\Y`, `(?y{...})`), callouts, absent expressions and range cutters
(`(?~|...)`), find-longest matching (`(?L)`), back references with a
recursion level (`\k<n+1>`), ranges written with code point sequences in a
bracket expression, and case folding to several characters inside a
bracket expression (`[ß]` matching `ss`). Four cases differ in Oniguruma's
finer rules: an empty-loop check where a capture goes from one empty match
to another, a conditional among a look-behind's alternatives, nested
absent operators (which Oniguruma's own test calls strange), and one
pattern whose exponential backtracking Oniguruma's match cache avoids and
the limit here stops.

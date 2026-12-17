# forgo_lib_regex

Regular expressions with [Oniguruma](https://github.com/kkos/oniguruma)'s
syntax and meaning, in safe Rust with no dependencies: look-ahead and
look-behind of any length, back references, atomic groups and possessive
repeats, subexpression calls, Unicode classes and full case folding. The
dialect VS Code's TextMate grammars are written in, run as VS Code runs it.

- **Exactly Oniguruma.** Every pattern of VS Code's 83 grammars (5,876),
  compiled by the real Oniguruma 6.9.8 and by this crate, then searched:
  all 161,672 searches give the same captures. Oniguruma's own tests:
  1,328 of 1,443 pass, and each of the rest is a feature no grammar uses
  ([COMPLIANCE.md](COMPLIANCE.md)).
- **Safe on any input.** The VM keeps its own stack, so no pattern or text
  overflows the call stack, and a search gives up past Oniguruma's limit on
  backtracking instead of hanging.
- **Fast where it counts.** A lazy DFA over each pattern skips the places it
  can't match, and one automaton over many patterns finds the places any of
  them could: what lets [forgo_lib_syntax_highlight](../forgo_lib_syntax_highlight)
  tokenize ahead of tree-sitter.

## Use

```rust
use forgo_lib_regex::{Cache, Regex};

// A Cache holds a search's memory: keep one to search without allocating.
let mut cache = Cache::default();

// Look-behind, and a group.
let re = Regex::new(r"(?<=\bfn )(\w+)\(").unwrap();
let m = re.search("pub fn main() {}", 0, &mut cache).unwrap().unwrap();
assert_eq!(m.get(1), Some((7, 11)));

// Named groups, back references, Unicode.
let re = Regex::new(r#"(?<q>["'])\p{L}+\k<q>"#).unwrap();
let m = re.search("say 'héllo'", 0, &mut cache).unwrap().unwrap();
assert_eq!(m.get(re.named("q")[0]), Some((4, 5)));

// No match; and a search that would backtrack for ages gives up instead.
assert!(re.search("say hi", 0, &mut cache).unwrap().is_none());
let slow = Regex::new(r"^(a|a)*$").unwrap();
let text = format!("{}b", "a".repeat(64));
assert!(slow.search_with_limit(&text, 0, &mut cache, 100_000).is_err());
```

Searches report byte offsets; `start` is where the search begins (and where
`\G` matches).

## For engines

Tokenizers that ask, at each place in a line, which of many patterns
matches first (as TextMate grammars do) can use what
forgo_lib_syntax_highlight does:

- [`dfa`](src/dfa.rs): a lazy DFA, and one automaton made of many patterns
  (`Nfa::union`) that says where any of them could start;
- [`store`](src/store.rs): compiled patterns as bytes and back
  (`Regex::encoded`, `Regex::stored`), to ship grammars precompiled.

## Install

Not yet on crates.io: use it from this repository.

```toml
[dependencies]
forgo_lib_regex = { git = "https://github.com/forgo/forgo-rust" }
```

## Licence

MIT. Unicode's data: see [THIRD-PARTY.md](THIRD-PARTY.md).

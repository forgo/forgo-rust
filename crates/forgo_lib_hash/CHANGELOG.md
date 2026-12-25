# Changelog

Notable changes to forgo_lib_hash. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- `Seed`: a keyed hash for keys from input. `Seed::random` gives one
  random seed per process; `Seed::hash` hashes in one call, and `Keyed`,
  `SeededHashMap` and `SeededHashSet` hash through std's maps. It folds
  16 bytes at a time into a 128-bit multiply, with the seed in both
  factors.
- `Fx`, `Identity`, `Spread` and `Fnv1a` hashers, with their
  `BuildHasherDefault` aliases, `FxHashMap` and `FxHashSet`; `fnv1a` (a
  `const fn`) and `splitmix64`.
- `KeyIndex`, and `index::find`, `index::place` and
  `index::place_or_replace` over slices: the open-addressing index over
  entries kept elsewhere.
- A written policy on which hash to use for which keys (README).
- From forgo_lib_json, forgo_lib_toml, forgo_lib_markdown,
  forgo_lib_regex and forgo_lib_syntax_highlight, which now use it.

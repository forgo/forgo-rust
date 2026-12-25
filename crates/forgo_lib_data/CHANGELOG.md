# Changelog

Notable changes to forgo_lib_data. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published), made from what forgo_lib_json,
forgo_lib_toml and forgo_lib_yaml each had a copy of: `Path`, `Seg`,
`IntoPath` and `PathError`; `Error<K>` with the `Kind` trait, positions
that never panic inside a character, and serde's error traits (feature
`serde`); and `fs::write_atomically` and `fs::create_atomically`.

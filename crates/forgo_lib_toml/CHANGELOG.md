# Changelog

Notable changes to forgo_lib_toml. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- `Document`: TOML 1.1 (the default) and 1.0, read through borrowed
  `Table`, `Array` and `Value` views. Passes every case of toml-test for
  both versions, and toml-test's own runner.
- Reading by path: `Document::get`, `get_as` (into Rust types: strings,
  numbers with range checks, booleans, date-times, views, `Item`, and
  `Option`, `Vec` and maps of these, through `FromValue`), `contains`,
  and `select`, which gives every match of a path with wildcards.
- Paths (`Path`, `Seg`, `IntoPath`): a string in TOML's key syntax
  (`package.version`, `bin[0].name`, `target.*.dependencies`), keys as
  they are (`["package", "version"]`), or steps built in code.
- One error type, `Error`, for everything: a kind, a message, and where
  (the line and column in the text, the path of a value, the file), with
  an I/O error as its source. `Document::read` and `edit_file_in_place`
  name the file in every error.
- `Item`: values built in code, encoded as TOML 1.0 (`to_toml_string`),
  displayed as inline TOML, and read from TOML (`FromStr`); the same
  scalar accessors as `Value` (`as_str`, `as_i64`, `as_u64`, `as_f64`,
  `as_bool`); `Document::try_from(Item)`. `Datetime` and `Document` read
  from text (`FromStr`).
- Editing that keeps a file's layout: `Document::set`, `insert` (only
  where there is no value), `remove`, `edit_array` and
  `edit_string_set`; with a wildcard, every match is edited, or none.
  `edit_file_in_place` replaces the file atomically (a temporary file,
  flushed to disk, renamed over it). `ParseOptions::for_editing` records
  positions while parsing. Each edit is checked, and an edit that can't
  keep the layout is refused.
- Every type is `Send` and `Sync` (checked at compile time).
- serde (the optional `serde` feature, which adds only `serde_core`):
  `from_str`, `from_slice`, `from_document` and `from_value` (which can
  lend the document's strings), `to_string` and `to_item`; `Serialize`
  for documents, values, items and date-times, `Deserialize` for items
  and date-times. Errors name the value's path.
- No required dependencies, no `unsafe`. Minimum supported Rust version:
  1.88.

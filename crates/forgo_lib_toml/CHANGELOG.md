# Changelog

Notable changes to forgo_lib_toml. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- Large tables' keys are indexed with forgo_lib_hash, a new dependency
  published before this crate. Its seeded hash spreads keys evenly in a
  table's low bits, where the old one clumped keys that differ only near
  their ends (`dep-1`, `dep-2`). Parsing is 4–9% faster on files with
  large tables.
- Floats and integers are written, and floats parsed, by forgo_lib_num,
  a new dependency shared with forgo_lib_json and forgo_lib_yaml and published
  before this crate: the same text as before (`{:?}`'s shortest floats)
  and the same values (std's correctly rounded parsing), without std's
  formatting machinery.
- `Path`, `Seg`, `IntoPath` and `Error` come from forgo_lib_data, a new
  dependency shared with forgo_lib_json and forgo_lib_yaml and published
  first. `Error` is `forgo_lib_data::Error<ErrorKind>`, with the same
  methods; `Path::parse` returns a `PathError`, which `?` turns into an
  `Error` of kind `Path`. Positions in errors never panic on an offset
  inside a character. serde's unknown fields and variants are `Type`
  errors that list what was expected, as forgo_lib_json's are.
- `Document`: TOML 1.1 (the default) and 1.0, read through borrowed
  `Table`, `Array` and `Value` views. Passes every case of toml-test for
  both versions, and toml-test's own runner.
- Reading by path: `Document::get`, `get_as` (into Rust types: strings,
  numbers with range checks, booleans, date-times, views, `Item`, and
  `Option`, `Vec` and maps of these, through `FromValue`), `contains`,
  and `select`, which gives every match of a path with wildcards. A
  `Value` reads below itself the same way (`get`, `get_as`, `select`),
  and tables and arrays iterate in `for` loops.
- Paths (`Path`, `Seg`, `IntoPath`): a string in TOML's key syntax
  (`package.version`, `bin[0].name`, `target.*.dependencies`), keys as
  they are (`["package", "version"]`), or steps built in code.
  `Path::last_key` names what a wildcard matched.
- One error type, `Error`, for everything: a kind, a message, and where
  (the line and column in the text; the path of a value, and where it is
  written; the file), with an I/O error as its source.
  `Error::embedded_at` counts the position in a bigger text the document
  is part of (Markdown front matter, say). `Document::read` and
  `edit_file_in_place` name the file in every error. A key or table
  defined twice says where the first is, a `[` or `{` that isn't closed
  says where it opens, a bare word or a version where a value goes says
  to quote it, and a dotted key read without quotes says how to quote it.
- `Item`: values built in code, encoded as TOML 1.0 (`to_toml_string`),
  displayed as inline TOML, and read from TOML (`FromStr`); the same
  scalar accessors as `Value` (`as_str`, `as_i64`, `as_u64`, `as_f64`,
  `as_bool`); `Document::try_from(Item)`. `Datetime` and `Document` read
  from text (`FromStr`).
- Editing that keeps a file's layout: `Document::set`, `insert` (only
  where there is no value), `remove`, `edit_array` and
  `edit_string_set`; with a wildcard, every match is edited, or none. A
  new table under the root is written as a `[section]` at the end, a new
  array of tables as `[[sections]]`, and `edit_array` adds tables to an
  array of tables at its end. `Document::new()` (and `Default`) is an
  empty document to fill.
  `edit_file_in_place` replaces the file atomically (a temporary file,
  flushed to disk, renamed over it), through a symbolic link to the file
  it points to. `ParseOptions::for_editing` records positions while
  parsing. Each edit is checked, and an edit that can't keep the layout
  is refused.
- A document is its text and a few arrays of small records (a value
  takes 12 bytes, a key 16), sized for what real files hold; an array
  that fills up grows by what the text parsed so far needed. zed's 500
  KB `Cargo.lock` parses into 1.0 MB in 9 allocations. A document must
  be smaller than 2 GiB.
- Every type is `Send` and `Sync` (checked at compile time).
- serde (the optional `serde` feature, which adds only `serde_core`):
  `from_str`, `from_slice`, `from_document` and `from_value` (which can
  lend the document's strings), `to_string` and `to_item`; `Serialize`
  for documents, values, items and date-times, `Deserialize` for items
  and date-times. Errors name the value's path, and say where it is
  written.
- No required dependencies, no `unsafe`. Minimum supported Rust version:
  1.88.

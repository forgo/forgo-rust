# Changelog

Notable changes to forgo_lib_json. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- `Document`: JSON as RFC 8259 specifies it, parsed in one pass without
  recursion, and read through borrowed `Value`, `Object`, `Array` and
  `Number` views. Accepts and rejects every JSONTestSuite case as the
  suite requires. Parse text (`parse`, `FromStr`), bytes (`from_slice`:
  UTF-8 with an optional byte order mark) or a file (`read`), with a
  nesting limit (`ParseOptions`, 512 by default).
- Numbers kept as written: read as any integer type (range-checked),
  `f64` or `f32`, or as text; compared by value.
- Repeated keys kept in order; reads find the last. Objects of more than
  16 members get a hash index on the first lookup that needs it.
- Reading by path, the same as forgo_lib_toml and forgo_lib_yaml:
  `Document::get`, `get_as` (into strings, numbers, booleans, views, and
  `Option`, `Vec` and maps of these, through `FromValue`; `Option` reads
  `null` and missing values as `None`), `contains`, and `select`, which
  gives every match of a path with wildcards. A `Value` reads below
  itself the same way.
- One `Error` type: a kind, a message, and where (the line and column;
  the path of a value and where it is written; the file). Parse errors
  name the usual mistakes: a trailing comma, an unquoted key, single
  quotes, a comment, `None`, `True` or `NaN`, an unclosed bracket (and
  where it opens), UTF-16 text.
- Compact output (`to_string`), which escapes what JSON requires and
  writes numbers as they were written.

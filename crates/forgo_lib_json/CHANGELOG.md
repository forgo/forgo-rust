# Changelog

Notable changes to forgo_lib_json. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- Large objects' keys are indexed with forgo_lib_hash's seeded hash,
  keyed at random once per process, instead of unseeded FNV-1a. Anyone
  can compute FNV-1a collisions, so a document with one large object of
  colliding keys made every lookup in it walk the whole object.
- `Path`, `Seg`, `IntoPath` and `Error` come from forgo_lib_data, a new
  dependency shared with forgo_lib_toml and forgo_lib_yaml and published
  first. `Error` is `forgo_lib_data::Error<ErrorKind>`, with the same
  methods; `Path::parse` returns a `PathError`, which `?` turns into an
  `Error` of kind `Path`. Positions in errors never panic on an offset
  inside a character.
- Numbers are read and written by forgo_lib_num, a new dependency
  holding this crate's float parsing (Eisel-Lemire), shortest float
  printing (Schubfach) and integer code, shared with forgo_lib_toml and
  forgo_lib_yaml. The same results, at the same speed.
- `Document`: JSON as RFC 8259 specifies it, parsed in one pass without
  recursion, and read through borrowed `Value`, `Object`, `Array` and
  `Number` views. Accepts and rejects every JSONTestSuite case as the
  suite requires. Parse text (`parse`, `FromStr`), bytes (`from_slice`:
  UTF-8 with an optional byte order mark) or a file (`read`), with a
  nesting limit (`ParseOptions`, 512 by default).
- A document's arrays start small and grow to what the share of the
  text parsed so far suggests the whole needs, and an eighth more, so a
  parsed document keeps little unused room, in few allocations.
- Numbers kept as written: read as any integer type (range-checked),
  `f64` or `f32`, or as text; compared by value. Integers read in one
  pass, eight digits at a time; floats correctly rounded without std's
  parser for all but the hardest few (Clinger's fast path, then the
  Eisel-Lemire algorithm).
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
- JSONC (`Document::parse_jsonc`, `ParseOptions::jsonc`): `//` and
  `/* */` comments and trailing commas, as VS Code reads `settings.json`
  and `tsconfig.json`; each can be allowed on its own. Plain JSON points
  a comment to `parse_jsonc`.
- Editing that keeps the text: `set` (replacing in place, or adding at
  the end of an object, making objects on the way), `insert`, `remove`
  (with the member's comma, line and the comment lines above it),
  `edit_array` (kept items keep their text and comments),
  `edit_string_set`, and wildcards (every match, or none). New values
  are written in the document's style: indentation, line endings,
  spacing, one per line or inline, trailing commas. Each edit is checked
  by parsing the text again; one that doesn't hold exactly the change
  fails with `ErrorKind::Verify` and changes nothing.
- `edit_file_in_place` and `edit_file_in_place_with`: edit a file and
  write it back atomically, only if it changed.
- `Item`: JSON built in code, from Rust values with `.into()`;
  `Value::to_item` and `Document::to_item`. `NumberBuf`: an owned
  number, kept as text.
- JSON Lines (JSONL, NDJSON): `Lines` parses one value per line into
  shared arenas, read in place (`get`, `iter`, `text` for a line as
  written); on several threads (`ParseOptions::with_threads`), cut at
  line breaks, with the same values and errors as one thread.
  `Lines::reader` streams a `BufRead` line by line, one `Document` per
  line, with errors at the line and column in the whole stream; reading
  goes on after a bad line. Blank lines are skipped, `\r\n` is allowed,
  and a value must be on one line.
- `Document::parse_many` and `parse_many_with`: JSON values one after
  another, over any number of lines (concatenated JSON, as `jq` writes
  it), a document for each; errors and later reads give positions in the
  whole text.
- serde (feature `serde`): `from_str` deserializes straight from the
  text, with no tree, lending strings without escapes; invalid text gets
  `Document::parse`'s error, and a value that doesn't fit gets its path
  and position, found after the fact; each number is checked, measured
  and read in one pass. `from_str_with` (JSONC),
  `from_slice`, `from_document` and `from_value` (lending any string),
  `to_string`, `to_string_pretty` and `to_item`. serde reads nest at
  most 128 levels (they recurse), an error past that. `Serialize` for
  documents, values, items and numbers; `Deserialize` for `Item` and
  `NumberBuf`, which keep numbers' text through this crate.
- Output: a document writes its text (`to_string`), with its edits; a
  value or item writes compact JSON (`to_string`), or pretty (`{:#}`).
  Strings are escaped as JSON requires, numbers written as they were.
  An `f64` from Rust (through serde, or `NumberBuf::from_f64`) is
  written as briefly as reads back the same, the text `{:?}` writes, by
  Raffaello Giulietti's Schubfach algorithm in safe Rust rather than
  through `{:?}`. serde's `to_string` gathers what is ASCII (punctuation,
  numbers, strings of ASCII alone) as bytes, and checks it as UTF-8 in
  one piece when a string of other characters comes and at the end,
  rather than a number or character at a time. A document's strings
  without escapes are written as they are written in its text (JSON's
  rules leave them nothing to escape), and a document's compact JSON is
  written by a walk of its own.

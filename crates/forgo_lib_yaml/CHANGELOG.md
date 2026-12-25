# Changelog

Notable changes to forgo_lib_yaml. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- Floats and integers are written, and floats parsed, by forgo_lib_num,
  a new dependency shared with forgo_lib_json and forgo_lib_toml and published
  before this crate: the same text as before (`{:?}`'s shortest floats)
  and the same values (std's correctly rounded parsing), without std's
  formatting machinery.
- `Path`, `Seg`, `IntoPath` and `Error` come from forgo_lib_data, a new
  dependency shared with forgo_lib_json and forgo_lib_toml and published
  first. `Error` is `forgo_lib_data::Error<ErrorKind>`, with the same
  methods; `Path::parse` returns a `PathError`, which `?` turns into an
  `Error` of kind `Path`. serde's unknown fields and variants are `Type`
  errors that list what was expected, as forgo_lib_json's are.
- Its eight-byte scans come from forgo_lib_bits, a new dependency, which is
  published first.
- A YAML 1.2.2 parser that passes all 402 cases of the official
  yaml-test-suite with exact results, plus the YAML 1.2.2 rules the suite
  skips.
- `Document`: one YAML document (`Document::parse`, `parse_with`,
  `from_slice`, `read`, `FromStr`). Text with more than one document is an
  error (`MultipleDocuments`), so a multi-document file can't lose its
  other documents by being read and written as one.
- `Stream`: every document of a text or file, a slice of `Document`s;
  documents that don't change are written back byte for byte. With
  `ParseOptions::with_threads`, a large stream's documents are parsed on
  several threads, with the same result as on one.
- Reading by path, as in forgo_lib_toml: `get`, `get_as` (into Rust
  types: strings, numbers with range checks, booleans, the tree's own
  types, and `Option`, `Vec` and maps of these, through `FromValue`),
  `contains`, and `select`, which gives every match of a path with
  wildcards. `get_mut` and `select_mut` hand out elements to change.
- Views that read values as YAML means them: `Value`, `Map` and `Seq`
  (from `Document::get`, `select` and `root`), which read below
  themselves by path and iterate in `for` loops. An alias reads as the
  node it names, and a `<<` merge key adds its mappings' entries (the
  mapping's own keys win; with a list, an earlier mapping). Reading into
  a Rust type copies at most a million nodes through aliases
  (`ErrorKind::Alias` beyond, and for an alias inside the node it
  names). Edits never go through aliases or merge keys.
- Paths (`Path`, `Seg`, `IntoPath`): a string (`spec.replicas`,
  `steps[0].uses`, `jobs.*.runs-on`; the same syntax as forgo_lib_toml),
  keys as they are (`["metadata", "labels"]`), or steps built in code.
  `Path::last_key` names what a wildcard matched.
- Editing by path that keeps a file's layout: `set` (keeping the entry's
  comments, anchor and quoting), `insert` (only where there is no value),
  `remove`, `edit_array` and `edit_string_set`; with a wildcard, every
  match is edited, or none; a failed edit changes nothing. Comments,
  blank lines, indentation and quoting stay where nothing changed.
- Writing an edited document back costs about a third of a parse after
  values changed in place, and about one parse after other edits (both
  cost two before): the document as parsed is kept when it is first
  changed, a value replaced in place is checked on its own, and in a
  stream only the changed documents are read again (editing one
  document of an 800-document manifest and writing it takes half the
  time it did).
- `edit_file_in_place` and `edit_stream_in_place` replace a file
  atomically (a temporary file with the file's permissions, flushed to
  disk, renamed over it, through a symbolic link to the file it points
  to), only when it changed, and refuse an edit that can't keep the
  file's layout. `Document::to_string_preserving` and
  `Stream::to_string_preserving` likewise return an error rather than
  re-render.
- One error type, `Error`, for everything: a kind, a message, and where
  (the line and column in the text; the path of a value, and where it is
  written; the file), with an I/O error as its source.
  `Error::embedded_at` counts the position in a bigger text the document
  is part of (Markdown front matter, say). `Document::read` names the
  file in every later error. An unclosed quote, `[` or `{` says where it
  opens, tabs used to indent say so, common slips
  (`key:value`, `-item`, a line indented unlike its neighbours) get a
  hint, and a dotted key read without quotes says how to quote it.
  Reading below a null (`key:` with nothing after it) finds nothing.
- The tree: `Elem` (a `Node` and its `Meta`: comments, anchor, tag,
  style), `Node`, `Mapping` (entries in order, looked up by key),
  `MapKey` and `Scalar`, with accessors (`as_str`, `as_i64`, `as_u64`,
  `as_f64`, `as_bool`, `as_map`, `as_seq`, `type_name`), `From`
  conversions and builders (`with_trailing_comment`, `with_anchor`,
  `prefer_flow`...).
- Strings, numbers as written, plain keys and alias names are `Text`: a
  `str` that is cheap to clone, and shares the document's source where a
  value is written as it reads. Parsing copies the source once, not once
  per value: a stream of 800 Kubernetes manifests loads 15% faster, with
  72% fewer allocations and 11% less memory kept. `get_as::<Text>` reads
  a value without copying it.
- The scanner reads text, comments and indentation eight bytes at a
  time, and a space between two words no longer ends a run of a plain
  scalar: long scalars parse half again as fast, and deeply indented text
  20% faster. `Node::float` writes the shortest text that reads
  back as the same float; `Display` writes a value as flow YAML. New
  strings that YAML 1.1 readers would read as booleans or numbers (`no`,
  `on`, `12:30`) are quoted.
- `syntax`: a streaming event parser with source spans; an event
  displays in the yaml-test-suite notation.
- Every type is `Send` and `Sync` (checked at compile time).
- serde (the optional `serde` feature, which adds only `serde_core`):
  `from_str` and `from_str_all` deserialize straight from the parser's
  events (no tree), lending strings without escapes; `from_str_all`
  skips documents with no content, as kubectl does; `from_slice`;
  `from_document` and `from_value` read what is parsed, lending its
  strings. Aliases expand (at most a million nodes copied), merge keys
  apply, enums read from strings, one-key mappings or `!Variant` tags,
  and errors carry the path and position. `to_string` and `to_elem`
  write exact floats and quote strings that would read as another type.
  `Serialize` for documents, streams, values and the tree;
  `Deserialize` for `Elem` and `Node`.
- No required dependencies, no `unsafe`. Minimum supported Rust version:
  1.88.

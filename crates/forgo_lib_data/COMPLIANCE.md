# Compliance

forgo_lib_data has no specification of its own: it holds what forgo's
formats share. What it promises, and how each promise is checked:

| Promise | Checked by |
|---|---|
| Every path prints in a form that reads back as the same path: 20,000 random paths of keys built from quotes, backslashes, dots, spaces, control characters, non-ASCII and empty keys, indexes and wildcards | `tests/path.rs` |
| The path syntax: bare and quoted keys, the escapes `\b \t \n \f \r \e \" \\ \xHH \uHHHH \UHHHHHHHH`, indexes, wildcards, spaces around dots; errors give the column | `tests/path.rs` |
| An error's line and column (the column in characters) match a count one character at a time, at every byte offset of 2,000 random strings, inside characters and past the end too, never panicking | `tests/error.rs` |
| What errors print, with and without a file, a path or the root; positions shifted into a larger text; paths nested under a base | `tests/error.rs` |
| serde's error messages, as forgo_lib_json words them | `tests/error.rs` (with `serde`) |
| A file is replaced whole: its permissions kept, a link followed and kept, no temporary file left on failure, directories made when creating | `tests/fs.rs` |
| The formats behave as before: forgo_lib_json's, forgo_lib_toml's and forgo_lib_yaml's full test suites, conformance suites included, unchanged but for the error type of `Path::parse` | their tests |
| No cost to the formats: the A/B runs in the PR that made this crate, of parsing, typed reads and edits on every bench input | json, toml and yaml within ±1% (noise); toml's parsing 1–2% slower at 16 codegen units without LTO, and −0.7% to +0.6% with one codegen unit and LTO: code layout, not the shared code |

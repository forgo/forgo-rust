# forgo_lib_json

[JSON](https://www.rfc-editor.org/rfc/rfc8259), JSONC and JSON Lines for
Rust: read documents, edit them in place, build them in code, and write
them; with serde, straight into your types. No required dependencies, no
`unsafe`.

- **Complete.** Accepts and rejects every document
  [JSONTestSuite](https://github.com/nst/JSONTestSuite) says a parser must
  ([COMPLIANCE.md](COMPLIANCE.md)).
- **Edits keep the file.** An edit changes only the text it must: comments,
  blank lines, indentation and key order all stay.
- **Nothing lost.** Numbers are kept as written and read as the type you ask
  for, never rounded on the way in.
- **Fast.** Reads 1.1 to 3.1 times as fast as serde_json. Only sonic-rs,
  which uses `unsafe` and SIMD, is faster on every input
  ([comparison](docs/70-comparison.md)).
- **Errors say what and where:** a kind, a message, a line and column, and a
  hint for the usual mistakes.

## Install

```sh
cargo add forgo_lib_json                    # documents, paths, editing, JSON Lines
cargo add forgo_lib_json --features serde   # and Rust types through serde
```

## Quick start

```rust
use forgo_lib_json::Document;

// Read a value.
let doc = Document::parse(r#"{"name": "demo", "port": 8080}"#)?;
let port: u16 = doc.get_as("port")?;
assert_eq!(port, 8080);

// Edit and write: only the edited text changes.
let mut doc = Document::parse_jsonc("{\n  \"version\": \"0.1.0\" // bump\n}")?;
doc.set("version", "0.2.0")?;
assert_eq!(doc.to_string(), "{\n  \"version\": \"0.2.0\" // bump\n}");
# Ok::<(), forgo_lib_json::Error>(())
```

With `serde`, `forgo_lib_json::from_str::<YourType>(text)` reads straight
into your types; `edit_file_in_place(path, |doc| ...)` edits a file on disk.

## Guides

| Guide | What it covers |
|---|---|
| [Reading](docs/10-reading.md) | paths, types, numbers, JSONC |
| [Editing](docs/20-editing.md) | changing values, arrays and files, and how edits are checked |
| [Writing](docs/30-writing.md) | compact and pretty JSON, and building it in code |
| [JSON Lines](docs/35-lines.md) | logs and data sets, on every core or line by line |
| [serde](docs/40-serde.md) | your own types |
| [Errors](docs/50-errors.md) | every kind, and when |
| [Limits and spec choices](docs/60-limits.md) | what RFC 8259 leaves open, nesting, size, threads |
| [How it compares](docs/70-comparison.md) | compliance and speed against the other crates |
| [Coming from other crates](docs/80-migrating.md) | `serde_json` and `jsonc-parser`, call by call |

## MSRV and license

Rust 1.88 or newer. MIT license.

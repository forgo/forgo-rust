# forgo_lib_toml

[TOML](https://toml.io) 1.1 and 1.0 for Rust: read documents, edit them
in place, build them in code, and write them; with serde, straight into
your types. No required dependencies, no `unsafe`.

- **Complete.** Passes every case of
  [toml-test](https://github.com/toml-lang/toml-test), TOML's official
  suite, for both versions: reading, rejecting and writing
  ([COMPLIANCE.md](COMPLIANCE.md)).
- **Edits keep the file.** An edit changes only the text it must: comments,
  blank lines, key order and quoting all stay. One that can't keep the
  layout is refused, not re-rendered.
- **Fast.** Reads at least 3 times as fast as the `toml` crate and 7 times as
  fast as `toml_edit`. Only toml-spanner, which uses `unsafe`, reads
  faster, by 3 to 23% ([comparison](docs/70-comparison.md)).
- **Errors say what and where:** a kind, a message, and a line and column.

## Install

```sh
cargo add forgo_lib_toml                    # documents, paths, editing
cargo add forgo_lib_toml --features serde   # and Rust types through serde
```

## Quick start

```rust
use forgo_lib_toml::Document;

// Read a value.
let doc = Document::parse("[package]\nname = \"demo\"\nversion = \"0.1.0\"\n")?;
let version: &str = doc.get_as("package.version")?;
assert_eq!(version, "0.1.0");

// Edit and write: only the edited text changes.
let mut doc = Document::parse("[package]\nversion = \"0.1.0\" # bump\n")?;
doc.set("package.version", "0.2.0")?;
assert_eq!(doc.to_string(), "[package]\nversion = \"0.2.0\" # bump\n");
# Ok::<(), forgo_lib_toml::Error>(())
```

With `serde`, `forgo_lib_toml::from_str::<YourType>(text)` reads straight
into your types; `edit_file_in_place(path, |doc| ...)` edits a file on disk.

## Guides

| Guide | What it covers |
|---|---|
| [Reading](docs/10-reading.md) | paths, types, tables, date-times |
| [Editing](docs/20-editing.md) | changing values, lists and files, and how edits are checked |
| [Writing](docs/30-writing.md) | building TOML in code |
| [serde](docs/40-serde.md) | your own types |
| [Errors](docs/50-errors.md) | every kind, and when |
| [Limits and spec choices](docs/60-limits.md) | numbers, nesting, TOML 1.0 and 1.1, threads |
| [How it compares](docs/70-comparison.md) | compliance and speed against the other crates |
| [Coming from other crates](docs/80-migrating.md) | `toml` and `toml_edit`, call by call |

## MSRV and license

Rust 1.88 or newer. MIT license.

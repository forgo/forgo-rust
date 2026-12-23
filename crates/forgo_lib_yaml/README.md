# forgo_lib_yaml

YAML 1.2.2 for Rust: read documents by path, edit them in place keeping
every comment, build them in code, and write them; with serde, straight
into your types. No required dependencies, no `unsafe`.

- **Complete.** Passes all 402 cases of the official
  [yaml-test-suite](https://github.com/yaml/yaml-test-suite) with exact
  results, and the rules of YAML 1.2.2 the suite skips
  ([COMPLIANCE.md](COMPLIANCE.md)).
- **Edits keep the file.** An edit rewrites only what changed: comments,
  blank lines, indentation and quoting everywhere else stay as they were.
- **Fast.** Of the Rust YAML libraries measured, it loads fastest on five of
  six inputs, and is level with the fastest on the sixth
  ([comparison](docs/70-comparison.md)).
- **Errors say what and where:** a kind, a message, and a line and column,
  or the path of the value.

## Install

```sh
cargo add forgo_lib_yaml                    # documents, paths, editing
cargo add forgo_lib_yaml --features serde   # and Rust types through serde
```

## Quick start

```rust
use forgo_lib_yaml::Document;

// Read a value.
let doc = Document::parse("spec:\n  replicas: 3\n")?;
let replicas: u32 = doc.get_as("spec.replicas")?;
assert_eq!(replicas, 3);

// Edit and write: only the edited text changes.
let mut doc = Document::parse("image: app:1.0   # pinned by CD\n")?;
doc.set("image", "app:1.1")?;
assert_eq!(doc.to_string(), "image: app:1.1   # pinned by CD\n");
# Ok::<(), forgo_lib_yaml::Error>(())
```

With `serde`, `forgo_lib_yaml::from_str::<YourType>(text)` reads straight
into your types; `edit_file_in_place(path, |doc| ...)` edits a file on disk.

## Guides

| Guide | What it covers |
|---|---|
| [Reading](docs/10-reading.md) | paths, types, aliases and merge keys |
| [Editing](docs/20-editing.md) | changing values, lists and files, keeping the layout |
| [Writing](docs/30-writing.md) | building YAML in code, and what is written how |
| [Streams and events](docs/35-streams.md) | several documents in a file, threads, parsing without a tree |
| [serde](docs/40-serde.md) | your own types |
| [Errors](docs/50-errors.md) | every kind, and when |
| [Limits and spec choices](docs/60-limits.md) | encodings, nesting, threads |
| [How it compares](docs/70-comparison.md) | compliance and speed against the other libraries |
| [Coming from other crates](docs/80-migrating.md) | `serde_yaml` and `yaml-rust2`, call by call |

## MSRV and license

Rust 1.88 or newer. MIT license.

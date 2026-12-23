# Reading

Parse a document, then read values by path, as the Rust types you want.

```rust
use forgo_lib_toml::Document;

let doc = Document::parse(r#"
[package]
name = "demo"
version = "0.4.2"
keywords = ["toml", "parser"]

[dependencies]
serde = { version = "1", features = ["derive"] }
anyhow = "1"
"#)?;

// Values by path, as TOML writes keys: dotted, with [N] for an item.
assert_eq!(doc.get("package.name").and_then(|v| v.as_str()), Some("demo"));
assert_eq!(doc.get("package.keywords[1]").and_then(|v| v.as_str()), Some("parser"));

// Read straight into Rust types; `Option` for what may be missing.
let version: &str = doc.get_as("package.version")?;
let keywords: Vec<String> = doc.get_as("package.keywords")?;
let edition: Option<String> = doc.get_as("package.edition")?;
assert_eq!((version, keywords.len(), edition), ("0.4.2", 2, None));

// `*` matches every value of a table (or item of an array).
let deps: Vec<String> = doc.select("dependencies.*").map(|(path, _)| path.to_string()).collect();
assert_eq!(deps, ["dependencies.serde", "dependencies.anyhow"]);
# Ok::<(), forgo_lib_toml::Error>(())
```

- A path is a string in TOML's key syntax (`package.version`,
  `dependencies."my.crate".features[0]`, `target.*.dependencies`), keys
  as they are with no syntax (`["package", "version"]`, so a key may hold
  a dot), or a [`Path`] built in code.
- `get` on a document or a value takes a path; a `Table`'s `get` takes
  one key, as a map does (`deps.get("my.crate")`).
- A typed read that fails says which value, why, and where it is
  written: ``"`package.version`: expected an integer, found a string at
  line 3, column 11"``.

Tables and arrays iterate in order, and values read by path from where
they are:

```rust
use forgo_lib_toml::{Document, Value};

let doc = Document::parse(r#"
[dependencies]
anyhow = "1"
serde = { version = "1", features = ["derive"] }
"#)?;
let deps = doc.get("dependencies").and_then(|v| v.as_table()).unwrap();
for (name, dep) in deps {
    // A dependency is a version, or a table with one.
    let version: &str = match dep {
        Value::String(v) => v,
        _ => dep.get_as("version")?,
    };
    println!("{name} {version}");
}
// With a wildcard, each match comes with its path.
let names: Vec<String> = doc
    .select("dependencies.*")
    .filter_map(|(path, _)| path.last_key().map(str::to_string))
    .collect();
assert_eq!(names, ["anyhow", "serde"]);
# Ok::<(), forgo_lib_toml::Error>(())
```

A [`Document`] owns its data; [`Table`], [`Array`] and [`Value`] are
borrowed views of it, so reading allocates nothing. Strings without
escapes point into the document's copy of the source text.

```rust
use forgo_lib_toml::{Datetime, Document, Offset, Value};

let doc = Document::parse("
released = 1979-05-27T07:32:00.5-07:00
ratio = 0.25
sizes = [1, 2, 3]
")?;

let released: Datetime = doc.get_as("released")?;
assert_eq!(released.date.unwrap().year, 1979);
assert_eq!(released.time.unwrap().nanosecond, 500_000_000);
assert_eq!(released.offset, Some(Offset::Minutes(-420)));
assert_eq!(released.to_string(), "1979-05-27T07:32:00.5-07:00");

let total: i64 = doc.get_as::<Vec<i64>>("sizes")?.iter().sum();
assert_eq!(total, 6);

// Tables keep their keys in the order they were defined.
for (key, value) in doc.root().iter() {
    match value {
        Value::Float(f) => assert_eq!((key, f), ("ratio", 0.25)),
        other => assert!(["released", "sizes"].contains(&key), "{}", other.type_name()),
    }
}
# Ok::<(), forgo_lib_toml::Error>(())
```

[`Document`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Document.html
[`Table`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Table.html
[`Array`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Array.html
[`Value`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/enum.Value.html
[`Path`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Path.html

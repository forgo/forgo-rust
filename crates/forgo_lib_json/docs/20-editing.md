# Editing

Every edit keeps the rest of the text byte for byte. New values are
written the way the document writes its own: its indentation (spaces or
tabs, and how many), line endings, spacing after colons and commas, one
member per line or all on one, trailing commas or not.

```rust
use forgo_lib_json::{Document, Item};

let mut doc = Document::parse_jsonc(r#"{
  "name": "demo",
  "version": "0.1.0", // bumped by CI
  "scripts": {
    "build": "tsc"
  },
  // Published files.
  "files": [
    "dist",
    "src"
  ]
}"#)?;
doc.set("version", "0.2.0")?;                         // replaced where it is
doc.set("scripts.test", "vitest")?;                   // added after the last member
doc.set("engines.node", ">=20")?;                     // objects made on the way
doc.edit_array("files", |files| {
    files.retain(|f| f.as_str() != Some("src"));
    files.push(Item::from("README.md"));
})?;
assert_eq!(doc.to_string(), r#"{
  "name": "demo",
  "version": "0.2.0", // bumped by CI
  "scripts": {
    "build": "tsc",
    "test": "vitest"
  },
  // Published files.
  "files": [
    "dist",
    "README.md"
  ],
  "engines": {
    "node": ">=20"
  }
}"#);
assert!(doc.remove("files")?);                        // with its comment line
assert!(!doc.contains("files"));
# Ok::<(), forgo_lib_json::Error>(())
```

| Method | Does |
|---|---|
| [`Document::set`] | replace a value where it is, or add a member at the end of its object (making objects on the way) |
| [`Document::insert`] | set only if nothing is there; returns whether it did |
| [`Document::remove`] | remove a member or item: its comma, and its line with the comment lines above it when it has a line of its own |
| [`Document::edit_array`] | change an array as a `Vec<Item>`: items that stay keep their text and comments |
| [`Document::edit_string_set`] | change an array of strings as a sorted set |
| [`edit_file_in_place`] | read a file, edit it, write it back atomically if it changed |

Paths with `*` edit every match, or none: `doc.set("dependencies.*",
"latest")`. Each edit parses the new text again and checks that it holds
exactly the change asked for and nothing else; if not (a bug), the edit
fails with `ErrorKind::Verify` and the document is left as it was.

[`Document::set`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.set
[`Document::insert`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.insert
[`Document::remove`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.remove
[`Document::edit_array`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.edit_array
[`Document::edit_string_set`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.edit_string_set
[`edit_file_in_place`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.edit_file_in_place.html

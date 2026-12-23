# Editing

Change a document where it is written; everything else in it stays.

```rust
use forgo_lib_toml::{Document, Item};

let mut doc = Document::parse("\
[package]
name = \"demo\"
version = \"0.1.0\"   # bumped by CI

[dependencies]
serde = { version = \"1\", features = [\"derive\"] }
tokio = \"1\"

[features]
default = [
    \"std\",
]
")?;

doc.set("package.version", "0.2.0")?;
doc.set("dependencies.serde.version", "1.0.219")?;
doc.insert("dependencies.anyhow", "1")?;
doc.remove("dependencies.tokio")?;
doc.edit_array("features.default", |items| items.push(Item::from("serde")))?;

assert_eq!(doc.to_string(), "\
[package]
name = \"demo\"
version = \"0.2.0\"   # bumped by CI

[dependencies]
serde = { version = \"1.0.219\", features = [\"derive\"] }
anyhow = \"1\"

[features]
default = [
    \"std\",
    \"serde\",
]
");
# Ok::<(), forgo_lib_toml::Error>(())
```

- [`Document::set`] replaces a value where it is written, or adds a key
  after the last line of its table's section (indented like it), or into
  its inline table. Missing tables are made with dotted keys in the
  nearest table that exists, or as a new `[section]` under the root. So
  to add a dependency with features, set it as one table (`Item::table`
  writes `clap = { version = "4", features = ["derive"] }`): setting its
  keys one at a time writes `clap.version = "4"`. A new table under the
  root is a `[section]` at the end, and a new array of tables one
  `[[section]]` per table.
- [`Document::remove`] removes the key/value line and the comment lines
  directly above it, a table's `[sections]`, or an item of a list.
- [`Document::edit_array`] changes an array as a list of items: the items
  that stay keep their text, and in an array written one item per line,
  their comments move with them. An array of tables (`[[bin]]`) can have
  tables added at the end. [`Document::edit_string_set`] keeps an
  array of strings sorted and without duplicates, as for
  `[workspace].members`.
- [`Document::insert`] sets a value only where there is none.
- To change only some matches, read first, then edit: collect the paths
  `select` gives (a document can't be edited while it's being read), and
  `set` each.
- Paths reach into arrays of tables: `package[3].version` is the version
  of the fourth `[[package]]`. A **wildcard** edits every match, or none:
  `doc.edit_array("package[*].dependencies", ...)` edits every package's
  list, and if one edit fails, the document is left as it was.
- [`edit_file_in_place`] reads a file, edits it, and replaces it
  atomically (a temporary file, flushed to disk and renamed over it), only
  if it changed.

**How edits are checked.** The new text of a value, or a new line in its
section, is parsed where it is, in its context, by the same parser:
syntax, duplicate keys and TOML's rules on tables are all enforced, and
the value must read back as the one set. Removing lines or sections,
and adding a section for a table that so far exists only as part of a
longer `[header]`, re-parse the whole document and compare it with the
old one: exactly the change, nothing else. An edit that fails leaves the document as it
was. An edit that can't keep the layout fails with
`ErrorKind::Unsupported`: for example replacing a table written as a
`[section]` with a value, or a removal from a list that would delete a
comment.

Parse with `ParseOptions::default().for_editing()` when you'll edit: it
records where things are while parsing (5 to 15% slower), so the first
edit doesn't parse again. `edit_file_in_place` does this.

[`Document::set`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Document.html#method.set
[`Document::remove`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Document.html#method.remove
[`Document::edit_array`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Document.html#method.edit_array
[`Document::edit_string_set`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Document.html#method.edit_string_set
[`edit_file_in_place`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/fn.edit_file_in_place.html
[`Document::insert`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Document.html#method.insert

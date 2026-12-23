# serde

With the `serde` feature (`cargo add forgo_lib_toml --features serde`),
TOML reads into your types and back:

```rust
# #[cfg(feature = "serde")] {
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize, Serialize)]
struct Manifest {
    package: Package,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
}

#[derive(Deserialize, Serialize)]
struct Package {
    name: String,
    version: String,
    edition: Option<String>,
}

let m: Manifest = forgo_lib_toml::from_str("\
[package]
name = \"demo\"
version = \"0.1.0\"

[dependencies]
anyhow = \"1\"
")?;
assert_eq!((m.package.name.as_str(), m.package.edition.as_deref()), ("demo", None));

// `None` fields are left out; tables become sections.
assert_eq!(forgo_lib_toml::to_string(&m)?, "\
[package]
name = \"demo\"
version = \"0.1.0\"

[dependencies]
anyhow = \"1\"
");
# }
# Ok::<(), forgo_lib_toml::Error>(())
```

- `from_str` and `from_slice` parse and deserialize into types that own
  their data. `from_document` and `from_value` deserialize what is
  already parsed, and can lend `&str`s from the document to your types.
- `to_string` writes a document, `to_item` builds an [`Item`].
  `Document`, `Value`, `Item` and `Datetime` are `Serialize`; `Item` and
  `Datetime` are `Deserialize`.
- A date-time reads as its RFC 3339 text into a `String`, and typed into a
  `Datetime`. An enum reads from a string, or from a table with one key.
- An error names the value, and says where it is: ``"`package.version`:
  invalid type: integer `1`, expected a string at line 3, column 11"``.
- The feature depends on `serde_core` only (serde's traits); your
  `#[derive]`s use the same traits.

[`Item`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/enum.Item.html

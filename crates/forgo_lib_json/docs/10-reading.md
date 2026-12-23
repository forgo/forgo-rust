# Reading

Parse a document, then read values by path, as the Rust types you want.

```rust
use forgo_lib_json::Document;
use std::collections::BTreeMap;

let doc = Document::parse(r#"{
  "name": "checkout",
  "scripts": {"build": "tsc", "test": "vitest"},
  "dependencies": {"@types/node": "^22.0.0"},
  "contributors": [{"name": "Ada"}, {"name": "Grace", "email": "grace@example.com"}],
  "workspaces": null
}"#)?;

// By path, as the type you need. Strings borrow from the document.
let name: &str = doc.get_as("name")?;
let scripts: BTreeMap<String, String> = doc.get_as("scripts")?;
assert_eq!((name, scripts["test"].as_str()), ("checkout", "vitest"));

// Keys with dots or slashes are quoted, or given as they are.
let types: &str = doc.get_as(r#"dependencies."@types/node""#)?;
assert_eq!(types, doc.get_as::<&str>(["dependencies", "@types/node"])?);

// `Option` reads a missing value, or `null`, as `None`.
let license: Option<&str> = doc.get_as("license")?;
let workspaces: Option<Vec<String>> = doc.get_as("workspaces")?;
assert_eq!((license, workspaces), (None, None));

// `get` gives a value to look at, or `None` when nothing is there.
assert_eq!(doc.get("contributors[1].name").and_then(|v| v.as_str()), Some("Grace"));
assert!(doc.get("contributors[0].email").is_none());

// `*` matches every member or item, with its path.
let emails: Vec<String> = doc
    .select("contributors[*].email")
    .map(|(path, value)| format!("{path} = {value}"))
    .collect();
assert_eq!(emails, [r#"contributors[1].email = "grace@example.com""#]);
# Ok::<(), forgo_lib_json::Error>(())
```

A path is a string (`scripts.build`, `items[0].name`, `items[*].id`,
`"a.b".c`), keys as they are (`["a.b", "c"]`), an index, or a [`Path`].
It is the same syntax as forgo_lib_toml's and forgo_lib_yaml's.

[`Value`], [`Object`], [`Array`] and [`Number`] are views into the
document: no copies. They iterate in `for` loops, in the order written,
and read below themselves the way the document does (`get`, `get_as`,
`select`).

## Numbers

A [`Number`] is kept as it is written. Read it as the type you need:

```rust
use forgo_lib_json::Document;

let doc = Document::parse("[18446744073709551615, -1, 2.5, 1e400]")?;
let n = |i| doc.root().as_array().unwrap().get(i).unwrap().as_number().unwrap();
assert_eq!(n(0).as_u64(), Some(u64::MAX));
assert_eq!(n(0).as_i64(), None);              // too big: not rounded
assert_eq!(n(1).as_i64(), Some(-1));
assert_eq!(n(2).as_f64(), 2.5);
assert!(n(3).as_f64().is_infinite());
assert_eq!(n(3).as_str(), "1e400");            // as written
assert_eq!(doc.get_as::<u8>("[0]").unwrap_err().to_string(),
    "`[0]`: 18446744073709551615 is out of range for u8 (from 0 to 255) at line 1, column 2");
# Ok::<(), forgo_lib_json::Error>(())
```

`get_as` reads integers into every integer type with a range check, and
a number with a fraction or an exponent is not an integer. `==` compares
numbers by value: `1`, `1.0` and `1e0` are equal.

## JSONC

JSONC is JSON with `//` and `/* */` comments and trailing commas, as VS
Code reads its settings and `tsconfig.json`. Parse it with
`Document::parse_jsonc`, or choose each with `ParseOptions`:

```rust
use forgo_lib_json::{Document, ParseOptions};

let doc = Document::parse_jsonc("{\n  // Strict.\n  \"strict\": true,\n}")?;
assert!(doc.get_as::<bool>("strict")?);

let comments_only = ParseOptions::default().with_comments(true);
assert!(Document::parse_with("[1] // one", &comments_only).is_ok());
assert!(Document::parse_with("[1,]", &comments_only).is_err());
# Ok::<(), forgo_lib_json::Error>(())
```

The comments stay in the text through every edit, but can't be read or
added through the API. Plain JSON rejects them, and says to use
`parse_jsonc`.

[`Path`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Path.html
[`Value`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.Value.html
[`Object`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Object.html
[`Array`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Array.html
[`Number`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Number.html

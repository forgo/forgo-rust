# forgo_lib_json

[JSON](https://www.rfc-editor.org/rfc/rfc8259) for Rust: parse documents,
read them by path or as the Rust types you need, and get errors that say
what is wrong and where. No dependencies, no `unsafe`.

- **Complete.** Accepts every document
  [JSONTestSuite](https://github.com/nst/JSONTestSuite) says a parser must
  accept, and rejects every one it must reject. A second parser
  (forgo_lib_yaml, as JSON is YAML 1.2) reads the same values from every
  accepted document ([COMPLIANCE.md](COMPLIANCE.md)).
- **Nothing lost.** Numbers are kept as written and read as the type you
  ask for: integers past `i64` and floats past `f64`'s precision are not
  rounded on the way in. Repeated keys are kept, and the last one wins
  when read.
- **Errors say what to fix:** a kind, a message and a line and column,
  with a hint for the usual mistakes (a trailing comma, an unquoted key,
  single quotes, a comment, `None` or `True`).
- **Hardened.** 200,000 mutated documents parse without a panic or a
  hang. Nesting is limited, and deep input costs heap, not stack: a
  million nested arrays parse, write and compare without recursion.

Status: reading is complete. JSONC (comments and trailing commas), JSON
Lines, layout-keeping edits and serde come next.

## Install

```sh
cargo add forgo_lib_json
```

## Quick start

```rust
use forgo_lib_json::Document;

let doc = Document::parse(r#"{"name": "demo", "version": "0.1.0", "port": 8080}"#)?;
let name: &str = doc.get_as("name")?;
let port: u16 = doc.get_as("port")?;
assert_eq!((name, port), ("demo", 8080));
# Ok::<(), forgo_lib_json::Error>(())
```

`Document::read("package.json")` reads a file, and every error it gives
later names the file.

## Read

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

### Numbers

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

## Write

`to_string()` writes compact JSON: no whitespace, numbers as written,
strings escaped as JSON requires.

```rust
use forgo_lib_json::Document;

let doc = Document::parse("{\n  \"a\": [1, 2.50],\n  \"b\": \"tab\\there\"\n}")?;
assert_eq!(doc.to_string(), r#"{"a":[1,2.50],"b":"tab\there"}"#);
assert_eq!(doc.get("a").unwrap().to_string(), "[1,2.50]");
# Ok::<(), forgo_lib_json::Error>(())
```

## Threads

Every type is `Send` and `Sync`: a parsed `Document` can be read from many
threads at once, without locks. Large objects (more than 16 members) get
a hash index on the first lookup that needs it, built once.

## Errors

One [`Error`] type for everything: a kind ([`ErrorKind`]), a message, and
where. In a document's text, the line and column; about a value, its
path, and the line and column where it is written; from a file, the
file.

```rust
use forgo_lib_json::{Document, ErrorKind};

let err = Document::parse("{\n  \"port\": 8080,\n}").unwrap_err();
assert_eq!(err.kind(), ErrorKind::Syntax);
assert_eq!((err.line(), err.column()), (Some(3), Some(1)));
assert_eq!(
    err.to_string(),
    "expected a key (a string), found `}` (a trailing comma isn't allowed) at line 3, column 1"
);

let doc = Document::parse(r#"{"port": "8080"}"#)?;
let err = doc.get_as::<u16>("port").unwrap_err();
assert_eq!(err.kind(), ErrorKind::Type);
assert_eq!(err.to_string(), "`port`: expected an integer, found a string at line 1, column 10");
# Ok::<(), forgo_lib_json::Error>(())
```

| Kinds | When |
|---|---|
| `Syntax`, `String` (a bad escape, an unescaped control character, a lone surrogate, no end), `Number`, `Depth`, `TooLarge`, `Encoding` (not UTF-8) | parsing |
| `Path` (not a path), `NotFound`, `Type` (a value of another type, there or on the way) | reading by path |
| `Io`, `Custom` | files; your own (`Error::custom`) |

## Limits and spec choices

RFC 8259 leaves these to each parser:

- **Numbers** have no size or precision limit: they are kept as written.
  `f64` reads round to the nearest value (`1e400` is infinite).
- **Repeated keys** are all kept, in order. A read finds the last one,
  as JavaScript does.
- **Strings** are UTF-8. A `\u` escape of a lone surrogate (`"\uD800"`)
  is an error, since no UTF-8 text can hold it.
- **Encoding**: UTF-8 only, with or without a byte order mark. UTF-16 is
  an error that says so.
- **Nesting**: arrays and objects nest at most 512 deep
  (`ParseOptions::with_max_depth` changes it). Deeper input is an error,
  not a stack overflow.
- **Size**: a document must be smaller than 2 GiB.

[COMPLIANCE.md](COMPLIANCE.md) lists what this crate does with each case
JSONTestSuite leaves open.

## MSRV and license

Rust 1.88 or newer. MIT license.

[`Path`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Path.html
[`Value`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.Value.html
[`Object`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Object.html
[`Array`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Array.html
[`Number`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Number.html
[`Error`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Error.html
[`ErrorKind`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.ErrorKind.html

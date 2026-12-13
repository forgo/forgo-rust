# forgo_lib_json

[JSON](https://www.rfc-editor.org/rfc/rfc8259), JSONC and JSON Lines for
Rust: read documents by path or as the Rust types you need, edit them in
place keeping their layout and comments, read JSON Lines logs on every
core or line by line, build JSON in code, and, with serde, read straight
into your types. Errors say what is wrong and where. No required
dependencies (serde is optional), no `unsafe`.

- **Complete.** Accepts every document
  [JSONTestSuite](https://github.com/nst/JSONTestSuite) says a parser must
  accept, and rejects every one it must reject. A second parser
  (forgo_lib_yaml, as JSON is YAML 1.2) reads the same values from every
  accepted document ([COMPLIANCE.md](COMPLIANCE.md)).
- **Edits keep the file.** An edit changes only the text it must:
  comments, blank lines, indentation, key order, line endings and a byte
  order mark all stay, and new values are written in the document's own
  style. Each edit is checked by reading the text back; one that doesn't
  read back as asked fails and changes nothing.
- **JSONC** as VS Code reads `settings.json` and `tsconfig.json`: `//`
  and `/* */` comments and trailing commas, kept through every edit.
- **JSON Lines** (JSONL, NDJSON): parsed on every core at about 5 times
  the speed of one, with the same values and errors; or streamed line by
  line from any reader, for files of any size. Values one after another
  over several lines (concatenated JSON) are read too.
- **Nothing lost.** Numbers are kept as written and read as the type you
  ask for: integers past `i64` and floats past `f64`'s precision are not
  rounded on the way in. Repeated keys are kept, and the last one wins
  when read.
- **Errors say what to fix:** a kind, a message and a line and column,
  with a hint for the usual mistakes (a trailing comma, an unquoted key,
  single quotes, a comment, `None` or `True`).
- **Hardened.** 440,000 mutated documents parse, as JSON and as JSONC,
  without a panic or a hang, and 12,000 edits at every path of the
  JSONTestSuite documents are each made correctly or refused cleanly.
  Nesting is limited, and deep input costs heap, not stack.

Status: reading, JSONC, editing, JSON Lines and serde are complete.
Benchmarks against other crates come next.

## Install

```sh
cargo add forgo_lib_json                    # documents, paths, editing, JSON Lines
cargo add forgo_lib_json --features serde   # and Rust types through serde
```

## Quick start

```rust
use forgo_lib_json::Document;

// Read a value.
let doc = Document::parse(r#"{"name": "demo", "version": "0.1.0", "port": 8080}"#)?;
let name: &str = doc.get_as("name")?;
let port: u16 = doc.get_as("port")?;
assert_eq!((name, port), ("demo", 8080));

// Edit and write: only the edited text changes.
let mut doc = Document::parse_jsonc("{\n  \"version\": \"0.1.0\" // bump\n}")?;
doc.set("version", "0.2.0")?;
assert_eq!(doc.to_string(), "{\n  \"version\": \"0.2.0\" // bump\n}");
# Ok::<(), forgo_lib_json::Error>(())
```

`Document::read("package.json")` reads a file, and every error it gives
later names the file; `edit_file_in_place(path, |doc| ...)` edits a file
on disk ([Edit](#edit)).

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

## Edit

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

## JSON Lines

[`Lines`] reads JSON Lines (JSONL, NDJSON): one JSON value per line, as
logs and data sets are written. The values are read in place, and every
error names its line.

```rust
use forgo_lib_json::{Lines, ParseOptions};

let log = r#"{"level": "info", "msg": "started"}
{"level": "error", "msg": "disk full", "code": 28}
{"level": "info", "msg": "stopped"}
"#;
let lines = Lines::parse_with(log, &ParseOptions::default().with_threads(0))?;
let errors: Vec<&str> = lines
    .iter()
    .filter(|l| l.get("level").and_then(|v| v.as_str()) == Some("error"))
    .filter_map(|l| l.get("msg").and_then(|v| v.as_str()))
    .collect();
assert_eq!(errors, ["disk full"]);
assert_eq!(lines.text(1), Some(r#"{"level": "error", "msg": "disk full", "code": 28}"#));

// Line by line, from any `BufRead`: a file of any size, a socket, stdin.
let mut codes = 0;
for line in Lines::reader(log.as_bytes()) {
    codes += line?.get_as::<Option<u32>>("code")?.unwrap_or(0);
}
assert_eq!(codes, 28);
# Ok::<(), forgo_lib_json::Error>(())
```

- **Every core.** With `ParseOptions::with_threads`, a large text is
  cut at line breaks and its pieces parsed at once: about 5 times one
  thread's speed on a 12-core laptop. The values and errors are exactly
  those of one thread.
- **Streaming.** `Lines::reader` parses one line at a time into a
  [`Document`] whose errors give the line and column in the whole
  stream. A bad line is an error, and reading goes on.
- **Lines** may end with `\r\n`; blank lines are skipped; the last line
  break is optional; a byte order mark may start the text. A value must
  be on one line.
- **Writing**: compact JSON (`to_string()` of a value or [`Item`]) is
  always one line; add a line break. `Lines::text` gives a line as
  written, to copy it through unchanged.

Values written one after another over any number of lines (concatenated
JSON, as `jq` writes it) are read with `Document::parse_many`: a
document for each, with errors placed in the whole text.

```rust
use forgo_lib_json::Document;

let docs = Document::parse_many("{\n  \"name\": \"a\"\n}\n{\n  \"name\": \"b\"\n}\n")?;
let names = docs.iter().map(|d| d.get_as("name")).collect::<Result<Vec<&str>, _>>()?;
assert_eq!(names, ["a", "b"]);
# Ok::<(), forgo_lib_json::Error>(())
```

## Write

A document writes its own text (`to_string()`), with any edits. A value
writes compact JSON (`to_string()`) or pretty JSON (`{:#}`): numbers as
written, strings escaped as JSON requires. [`Item`] builds JSON in code,
and writes the same way.

```rust
use forgo_lib_json::{Document, Item};

let doc = Document::parse("{\n  \"a\": [1, 2.50],\n  \"b\": \"tab\\there\"\n}")?;
assert_eq!(doc.to_string(), "{\n  \"a\": [1, 2.50],\n  \"b\": \"tab\\there\"\n}");
assert_eq!(doc.root().to_string(), r#"{"a":[1,2.50],"b":"tab\there"}"#);
assert_eq!(format!("{:#}", doc.get("a").unwrap()), "[\n  1,\n  2.50\n]");

let item = Item::object([
    ("name", Item::from("demo")),
    ("keywords", Item::array(["json", "jsonc"])),
    ("license", Item::from(None::<&str>)),
]);
assert_eq!(item.to_string(), r#"{"name":"demo","keywords":["json","jsonc"],"license":null}"#);
assert_eq!(doc.get("a").unwrap().to_item(), Item::array([1.0, 2.5]));
# Ok::<(), forgo_lib_json::Error>(())
```

## serde

With the `serde` feature, [`from_str`] deserializes straight from the
text, with no tree in between, and lends strings without escapes to the
result. [`to_string`] and [`to_string_pretty`] write JSON, and
[`to_item`] builds an [`Item`] to put into a document.

```rust
# #[cfg(feature = "serde")] {
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
struct Package<'a> {
    name: &'a str,
    version: String,
    #[serde(default)]
    keywords: Vec<String>,
    license: Option<String>,
}

let p: Package = forgo_lib_json::from_str(r#"{"name": "demo", "version": "0.1.0", "license": null}"#)?;
assert_eq!((p.name, p.version.as_str(), p.license.as_deref()), ("demo", "0.1.0", None));
assert_eq!(
    forgo_lib_json::to_string(&p)?,
    r#"{"name":"demo","version":"0.1.0","keywords":[],"license":null}"#
);

// A value that doesn't fit says its path and where it is.
let err = forgo_lib_json::from_str::<Package>(r#"{"name": "demo", "version": 1}"#).unwrap_err();
assert_eq!(err.to_string(), "`version`: invalid type: integer `1`, expected a string at line 1, column 29");
# }
# Ok::<(), forgo_lib_json::Error>(())
```

- **Errors.** For text that isn't JSON, `from_str` gives the same error
  as `Document::parse`, hints and all. For a value that doesn't fit, it
  gives the value's path and position, found after the fact, so reading
  pays nothing for it.
- **Documents.** `from_document` and `from_value` read what is already
  parsed (a value of a `Lines`, for example), and can lend any string.
  `from_str_with` reads JSONC.
- **Exact numbers.** `Item` and `NumberBuf` keep numbers as written
  (`1.50`, integers past 64 bits) when read through this crate.
- **The crate's types.** `Document`, `Value`, `Item` and `NumberBuf`
  implement `Serialize`; `Item` and `NumberBuf` implement `Deserialize`.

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
| `Path` (not a path), `NotFound`, `Type` (a value of another type, there or on the way) | reading and editing by path |
| `Verify` (an edit that didn't read back as intended: a bug) | editing |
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
  not a stack overflow. serde reads recurse, so they stop at 128 levels,
  as serde_json's do: safe on a thread's 2 MiB stack, even in a debug
  build.
- **Size**: a document, or a JSON Lines text parsed whole, must be
  smaller than 2 GiB; `Lines::reader` reads streams of any size.
- **Comments** (JSONC) are kept where they are written, through every
  edit, but can't be read or added through the API.

[COMPLIANCE.md](COMPLIANCE.md) lists what this crate does with each case
JSONTestSuite leaves open.

## MSRV and license

Rust 1.88 or newer. MIT license.

[`Path`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Path.html
[`Value`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.Value.html
[`Object`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Object.html
[`Array`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Array.html
[`Number`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Number.html
[`Item`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.Item.html
[`Lines`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Lines.html
[`from_str`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.from_str.html
[`to_string`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.to_string.html
[`to_string_pretty`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.to_string_pretty.html
[`to_item`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.to_item.html
[`Document`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html
[`Document::set`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.set
[`Document::insert`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.insert
[`Document::remove`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.remove
[`Document::edit_array`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.edit_array
[`Document::edit_string_set`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Document.html#method.edit_string_set
[`edit_file_in_place`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/fn.edit_file_in_place.html
[`Error`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Error.html
[`ErrorKind`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.ErrorKind.html

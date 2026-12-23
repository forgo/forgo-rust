# Errors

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

[`Error`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/struct.Error.html
[`ErrorKind`]: https://docs.rs/forgo_lib_json/latest/forgo_lib_json/enum.ErrorKind.html

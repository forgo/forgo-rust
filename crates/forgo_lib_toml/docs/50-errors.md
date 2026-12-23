# Errors

One [`Error`] type for everything: a kind ([`ErrorKind`]), a message, and
where. In a document's text, the line and column; about a value, its
path, and the line and column where it is written; from a file, the
file.

```rust
use forgo_lib_toml::{Document, ErrorKind};

let err = Document::parse("[server]\nport = 8080\nport = 8081\n").unwrap_err();
assert_eq!(err.kind(), ErrorKind::Duplicate);
assert_eq!((err.line(), err.column()), (Some(3), Some(1)));
assert_eq!(err.to_string(), "the key `port` is defined twice (first on line 2) at line 3, column 1");
assert_eq!(
    err.with_file("server.toml").to_string(),
    "server.toml:3:1: the key `port` is defined twice (first on line 2)"
);

let doc = Document::parse("[server]\nport = \"8080\"\n")?;
let err = doc.get_as::<u16>("server.port").unwrap_err();
assert_eq!(err.kind(), ErrorKind::Type);
assert_eq!(err.to_string(), "`server.port`: expected an integer, found a string at line 2, column 8");
# Ok::<(), forgo_lib_toml::Error>(())
```

[`Document::read`] and [`edit_file_in_place`] add the file to every
error, and an I/O error is the `source()` of an `ErrorKind::Io` error.

| Kinds | When |
|---|---|
| `Syntax`, `String`, `Number`, `Datetime`, `Duplicate`, `Table` (defined twice, or extended where TOML doesn't allow it), `Depth`, `TooLarge`, `Encoding` (not UTF-8) | parsing |
| `Path` (not a path), `NotFound`, `Type` (a value of another type, there or on the way) | reading and editing by path |
| `Unsupported` (an edit that can't keep the layout), `Verify` (an edit that didn't read back as intended: a bug) | editing |
| `Io`, `Custom` | files; your own (`Error::custom`) |

[`edit_file_in_place`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/fn.edit_file_in_place.html
[`Document::read`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Document.html#method.read
[`Error`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/struct.Error.html
[`ErrorKind`]: https://docs.rs/forgo_lib_toml/latest/forgo_lib_toml/enum.ErrorKind.html

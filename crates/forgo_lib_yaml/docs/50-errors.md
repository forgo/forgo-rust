# Errors

One [`Error`] type for everything: a kind ([`ErrorKind`]), a message, and
where. In a document's text, the line and column; about a value, its
path, and the line and column where it is written; from a file, the
file.

```rust
use forgo_lib_yaml::{Document, ErrorKind};

let err = Document::parse("labels: {app: web\nimage: nginx\n").unwrap_err();
assert_eq!(err.kind(), ErrorKind::Syntax);
assert_eq!((err.line(), err.column()), (Some(2), Some(1)));
assert_eq!(
    err.with_file("deploy.yaml").to_string(),
    "deploy.yaml:2:1: a line inside the `{` at line 1, column 9 must be indented more than the block around it (is its closing `}` missing?)"
);

let doc = Document::parse("replicas: three\n")?;
let err = doc.get_as::<u32>("replicas").unwrap_err();
assert_eq!(err.kind(), ErrorKind::Type);
assert_eq!(err.to_string(), "`replicas`: expected an integer, found a string at line 1, column 11");
# Ok::<(), forgo_lib_yaml::Error>(())
```

`Document::read`, `Stream::read`, `edit_file_in_place` and
`edit_stream_in_place` add the file to every error, and an I/O error is
the `source()` of an `ErrorKind::Io` error.

| Kinds | When |
|---|---|
| `Syntax`, `Encoding` (not UTF-8, UTF-16 or UTF-32), `Depth`, `Alias` (an alias without its anchor), `MultipleDocuments` (more than one document where one is expected) | parsing |
| `Path` (not a path), `NotFound`, `Type` (a value of another type, there or on the way), `Alias` (copying more than a million nodes through aliases) | reading and editing by path |
| `Duplicate` | `Document::check_unique_keys` |
| `Unsupported` (an edit that can't keep the layout, where it must), `Verify` (an edit that didn't read back as intended: a bug) | editing |
| `Io`, `Custom` | files; your own (`Error::custom`) |

[`Error`]: https://docs.rs/forgo_lib_yaml/latest/forgo_lib_yaml/struct.Error.html
[`ErrorKind`]: https://docs.rs/forgo_lib_yaml/latest/forgo_lib_yaml/enum.ErrorKind.html

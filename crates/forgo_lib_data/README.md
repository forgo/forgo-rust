# forgo_lib_data

What forgo's data formats share, so a path, an error or an edit means the
same in each: [forgo_lib_json](../forgo_lib_json),
[forgo_lib_toml](../forgo_lib_toml) and [forgo_lib_yaml](../forgo_lib_yaml)
are built on it. No dependencies (serde's traits with the `serde`
feature), no `unsafe`.

- **Paths:** `Path`, `Seg` and `IntoPath`, the syntax every format takes:
  `package.version`, `dependencies."@types/node"`, `bin[0].name`,
  `jobs.*.runs-on`. Keys are bare or quoted (`"basic"` with escapes, or
  `'literal'`), and a printed path always reads back as itself.
- **Errors:** `Error<K>`, generic over each format's `ErrorKind` (the
  `Kind` trait). An error knows its line and column (from a byte offset,
  never panicking on one inside a character), the path to the value it's
  about, and the file, and prints as `file:line:column: message` or
  `` `path`: message at line L, column C ``. With `serde`, it is serde's
  error type too.
- **Files:** `fs::write_atomically` and `fs::create_atomically` replace a
  file so a reader sees the old one or the new one, never half, keeping
  its permissions and following links.

## Install

Usually through a format. On its own:

```sh
cargo add forgo_lib_data
```

## Quick start

```rust
use forgo_lib_data::{Error, IntoPath, Kind, Path, Seg};

let path = Path::parse(r#"dependencies."@types/node".version"#)?;
assert_eq!(path.segments()[1], Seg::key("@types/node"));
assert_eq!(path.to_string(), r#"dependencies."@types/node".version"#);
// Keys as they are, dots and all.
assert_eq!(["a.b", "c"].into_path()?.to_string(), r#""a.b".c"#);

// A format's errors: its own kinds, the shared type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MyKind { Syntax, Path, Io, Custom, Type, NotFound }
impl Kind for MyKind {
    const PATH: MyKind = MyKind::Path;
    const IO: MyKind = MyKind::Io;
    const CUSTOM: MyKind = MyKind::Custom;
    const TYPE: MyKind = MyKind::Type;
    const NOT_FOUND: MyKind = MyKind::NotFound;
    const DUPLICATE: MyKind = MyKind::Type;
}
let src = "name = \"é\nage = ";
let err = Error::at(src, src.len(), MyKind::Syntax, "expected a value");
assert_eq!(err.to_string(), "expected a value at line 2, column 7");
assert_eq!(err.with_file("a.toml").to_string(), "a.toml:2:7: expected a value");
// An offset inside `é` is its start, not a panic.
assert_eq!(Error::at(src, 9, MyKind::Syntax, "x").column(), Some(9));
# Ok::<(), forgo_lib_data::PathError>(())
```

## Not yet

From the plan, as the formats need them: splicing an edit into the text
and reading it back to check it, and detecting a file's indentation and
line endings.

## MSRV and license

Rust 1.88 or newer. MIT license.

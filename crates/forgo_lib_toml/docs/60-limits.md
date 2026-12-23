# Limits and spec choices

- **Integers** are 64-bit. A value out of range is an error, never a
  rounded number.
- **Floats** are 64-bit. `-0.0` and the sign of `nan` are kept.
- **Date-times**: years 0000 to 9999, offsets up to ±23:59, seconds up to
  60 (a leap second). Fractions of a second keep nine digits; the rest
  are dropped, not rounded, as TOML requires.
- **Nesting**: arrays and inline tables nest at most 128 deep
  (`ParseOptions::with_max_depth` changes it). Deeper input is an error,
  not a stack overflow.
- **Size**: a document must be smaller than 2 GiB.
- **Hostile input**: large tables are indexed with a hash seeded per
  process, so crafted keys can't slow lookups down. 1.8 million truncated or
  altered documents parse without a panic or a hang.
- **Comments** are kept where they are written, through every edit, but
  can't be read or added through the API.

## Versions

TOML 1.1 is the default. TOML 1.0 is an option:

```rust
use forgo_lib_toml::{Document, ParseOptions, TomlVersion};

let v1_0 = ParseOptions::default().with_version(TomlVersion::V1_0);
assert!(Document::parse_with("point = { x = 1, y = 2, }", &v1_0).is_err());
assert!(Document::parse("point = { x = 1, y = 2, }").is_ok());
```

| | TOML 1.0 | TOML 1.1 |
|---|---|---|
| inline tables over several lines, with comments and a trailing comma | error | allowed |
| the `\e` and `\xHH` escapes | error | allowed |
| times without seconds (`07:32`) | error | allowed (`07:32:00`) |

## Threads

Every type is `Send` and `Sync`: a parsed `Document` can be read from many
threads at once, without locks. The only shared state is the hash seed of
large tables' indexes, made once per process. Parsing one document runs on
the calling thread.

# Limits and spec choices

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
- **Hostile input**: 440,000 truncated or altered documents parse, as JSON
  and as JSONC, without a panic or a hang.
- **Comments** (JSONC) are kept where they are written, through every
  edit, but can't be read or added through the API.

[COMPLIANCE.md](../COMPLIANCE.md) lists what this crate does with each case
JSONTestSuite leaves open.

## Threads

Every type is `Send` and `Sync`: a parsed `Document` can be read from many
threads at once, without locks. Large objects (more than 16 members) get
a hash index on the first lookup that needs it, built once.

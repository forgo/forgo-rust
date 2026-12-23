# Limits and spec choices

- `Document::from_slice` and `syntax::events_from_bytes` read UTF-8,
  UTF-16 or UTF-32, with or without a byte order mark (spec §5.2).
- `ParseOptions::with_max_depth(n)` (512 by default) turns hostile
  nesting into an error instead of a stack overflow.
- Reading into Rust types copies at most a million nodes through aliases,
  so a few lines can't expand into a huge value.

## Threads

Every type is `Send` and `Sync`: a parsed `Document` can be read from many
threads at once, without locks; nothing is shared between documents.

A large stream can also be [parsed on several
threads](35-streams.md#large-streams-on-several-threads).

# Changelog

Notable changes to forgo_lib_deflate. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- Raw DEFLATE (RFC 1951): `compress` at levels 0 to 10. Level 10
  (`Level::OPTIMAL`) parses optimally, after zopfli. Levels 1 to 3 match
  greedily from a bucketed hash table; 4 to 9 use zlib's match-finding
  settings over four-byte hash chains (and near three-byte matches where
  they save bits). Each block is written in the smallest of its stored,
  fixed and dynamic forms; `decompress`, which reads every stream zlib
  writes and rejects malformed ones as zlib does.
- zlib (RFC 1950) and gzip (RFC 1952), gzip with every optional header
  field and with several members in a row.
- `Limits`: a cap on output, for input from others, and the output's
  expected size (`expect_output`), so room for it is made at once.
- CRC-32 and Adler-32, whole or running, and resumable.
- No dependencies, no `unsafe`, `no_std` with `alloc`. Minimum supported
  Rust version: 1.88.

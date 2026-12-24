# forgo_lib_deflate

DEFLATE compression for Rust ([RFC 1951](https://www.rfc-editor.org/rfc/rfc1951)),
with its [zlib](https://www.rfc-editor.org/rfc/rfc1950) and
[gzip](https://www.rfc-editor.org/rfc/rfc1952) formats and the CRC-32 and
Adler-32 checksums they use. No dependencies, no `unsafe`, `no_std` (with
`alloc`).

- **Reads what zlib writes.** Checked against streams made by zlib itself, at
  every level and strategy ([COMPLIANCE.md](COMPLIANCE.md)), and rejects
  malformed streams as zlib does.
- **Safe on untrusted input.** Never panics on any input, and `Limits` caps
  the output against decompression bombs.
- **zlib's levels, and an optimal one.** 0 (stored) to 9: 1 to 3 from a
  bucketed hash table, 4 to 9 with zlib's match-finding settings, each block
  written in the smallest of its three forms, and as small as zlib's output
  or smaller at every level. 10 (`Level::OPTIMAL`) parses optimally, as
  zopfli does: 1-7% smaller than level 9.

## Install

```sh
cargo add forgo_lib_deflate
```

## Quick start

```rust
use forgo_lib_deflate::{Level, Limits, gzip, zlib};

let text = b"to be, or not to be: that is the question. ".repeat(20);

// zlib, as PNG holds it.
let packed = zlib::compress(&text, Level::BEST);
assert!(packed.len() < text.len() / 5);
assert_eq!(zlib::decompress(&packed)?, text);

// gzip, as `gzip -d` reads it.
let packed = gzip::compress(&text, Level::DEFAULT);
assert_eq!(gzip::decompress(&packed)?, text);

// Untrusted input: at most 1 MiB out.
let packed = zlib::compress(&text, Level::FASTEST);
let d = zlib::decompress_with(&packed, Limits::new().max_output(1 << 20))?;
assert_eq!(d.data, text);

assert_eq!(forgo_lib_deflate::crc32(b"123456789"), 0xCBF4_3926);
# Ok::<(), forgo_lib_deflate::Error>(())
```

## Not yet

- Streaming: input and output are whole buffers.
- Preset dictionaries (zlib's `FDICT`), which PNG and gzip don't use.

## MSRV and license

Rust 1.88 or newer. MIT license.

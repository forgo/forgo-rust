# forgo_lib_bits

Bits and bytes for Rust, fast. Searches text eight bytes at a time, keeps
sets of bytes in 32 bytes, and reads and writes LEB128 numbers. No
dependencies, no `unsafe`, `no_std` (with `alloc`).

The kernels are the ones forgo's parsers use (JSON, YAML, TOML, Markdown,
regular expressions, highlighting). Each existed in several copies; now
all of them share this crate.

- **`swar`: SIMD within a register.** For the eight bytes of a `u64`,
  flags those equal to a byte (`eq`), below a bound (`less_than`), control
  characters (`control`), non-ASCII (`non_ascii`) or UTF-8 continuations
  (`continuation`), with a few integer operations. The fast tests are
  exact for the lowest flag (`first`), which is all a forward search
  needs. `zero_exact` and `eq_exact` flag every byte exactly, for
  backward searches (`last`). `find` and `rfind` search a slice.
- **`ByteSet`.** A set of the 256 byte values, built in `const` (`of`,
  `range`, `from_table`, `with`, `union`), with `contains` in two
  instructions, the set operations as `|`, `&`, `-` and `!`, and
  iteration in increasing order.
- **`varint`.** Unsigned LEB128: `push` and `len`, and `read`, which
  rejects numbers that run past the input or past 64 bits.

## Install

```sh
cargo add forgo_lib_bits
```

## Quick start

```rust
use forgo_lib_bits::{ByteSet, swar, varint};

// Where a JSON string's body stops: a quote, a backslash or a control
// character, eight bytes at a time.
fn stop(b: &[u8], mut i: usize) -> usize {
    while let Some(x) = swar::word(b, i) {
        let m = swar::eq(x, b'"') | swar::eq(x, b'\\') | swar::less_than(x, 0x20);
        if m != 0 {
            return i + swar::first(m);
        }
        i += 8;
    }
    b[i..].iter().position(|&c| c == b'"' || c == b'\\' || c < 0x20).map_or(b.len(), |k| i + k)
}
assert_eq!(stop(b"a long string body\" then more", 0), 18);

assert_eq!(swar::rfind(b"a/b/c/d.txt", b'/'), Some(5));

const HEX: ByteSet = ByteSet::range(b'0', b'9')
    .union(ByteSet::range(b'a', b'f'))
    .union(ByteSet::range(b'A', b'F'));
assert_eq!(HEX.len(), 22);
assert!(b"c0ffee".iter().all(|&b| HEX.contains(b)));

let mut out = Vec::new();
varint::push(&mut out, 624_485);
assert_eq!(out, [0xe5, 0x8e, 0x26]);
assert_eq!(varint::read(&out), Some((624_485, 3)));
```

## Speed

Moving the parsers onto these kernels cost them nothing. Before-and-after
runs on each library's benchmark inputs (`ab`, interleaved, medians of 7
to 21 rounds) were all within 3%: parsing JSON, TOML and YAML, Markdown
to HTML, highlighting, and a highlighter's cold start. The cold start
loads every stored grammar's numbers, and it first measured 3–14% slower.
`varint::read` then gained a one-byte fast path and `ByteSet::from_table`
lost its branches, which brought it back within noise.

## Not yet

- Bit readers and writers (forgo_lib_deflate's), moving here once
  benchmarks show the shared version is as fast.
- Bitsets of any size, with rank and select; Morton and Gray codes. These
  will be added when a library needs them.

## MSRV and license

Rust 1.88 or newer. MIT license.

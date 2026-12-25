# forgo_lib_num

Numbers to and from decimal text, fast and exact. Floats read correctly
rounded and are written as the shortest text that reads back the same,
the text Rust's `{:?}` writes. Integers are read and written eight digits
at a time. [forgo_lib_json](../forgo_lib_json),
[forgo_lib_toml](../forgo_lib_toml) and [forgo_lib_yaml](../forgo_lib_yaml)
use it. No dependencies outside this repository, no `unsafe`, `no_std`
(with `alloc`).

- **Reading floats:** `parse_f64` reads any decimal number
  (`[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?`) to the nearest
  `f64`, as `str::parse` does, faster. Most numbers are exact in one
  operation (Clinger's fast path), the rest go through the Eisel-Lemire
  algorithm, and the few it can't decide go to std. `parse_json_f64` is
  for text whose grammar a parser has checked already, and `from_parts`
  for a parser that read the digits itself.
- **Writing floats:** `write_f64` and `write_f64_bytes` write Raffaello
  Giulietti's Schubfach shortest digits, laid out exactly as `{:?}` lays
  them out (`1.0`, `0.1`, `1e-7`, `1e16`), twice as fast.
- **Integers:** `integer` reads `-?[0-9]+` to a sign and a `u64` in one
  pass. `write_u64`, `write_i64`, `write_u128` and `write_i128` write onto
  a `String`, and `write_u64_bytes` onto a `Vec<u8>`, eight digits at a
  time.
- **Kernels**, for parsers with loops of their own: `is_8digits`,
  `parse_8digits` and `read_digits` (eight digits in one word, with
  [forgo_lib_bits](../forgo_lib_bits)'s SWAR), `eight` (a number below
  10⁸ as eight ASCII digits) and `PAIRS`.

## Install

```sh
cargo add forgo_lib_num
```

## Quick start

```rust
use forgo_lib_num::{integer, parse_f64, write_f64, write_i64};

// Any decimal number, correctly rounded; `None` for anything else.
assert_eq!(parse_f64("6.02214076e23"), Some(6.02214076e23));
assert_eq!(parse_f64("-.5"), Some(-0.5));
assert_eq!(parse_f64("1e"), None);
assert_eq!(parse_f64("0.1").map(f64::to_bits), Some(0.1f64.to_bits()));

// The shortest text that reads back the same, as `{:?}` writes it.
let mut out = String::new();
for x in [0.1 + 0.2, 1.0, 1e-7, 1e16] {
    write_f64(x, &mut out);
    out.push(' ');
}
assert_eq!(out, "0.30000000000000004 1.0 1e-7 1e16 ");

// Integers.
out.clear();
write_i64(i64::MIN, &mut out);
assert_eq!(out, "-9223372036854775808");
assert_eq!(integer(b"-42"), Some((true, 42)));
assert_eq!(integer(b"18446744073709551616"), None);
```

## Speed

Against ryu, zmij, lexical-core, itoa and std, from
[forgo_lib_num_bench](../forgo_lib_num_bench) (`cargo run --release --bin
quick`, one machine, a first look): millions of numbers per second.

| Task | forgo_lib_num | ryu | zmij | lexical-core | itoa | std |
|---|--:|--:|--:|--:|--:|--:|
| write f64 onto `String` | 32 | 31 | 45 | 42 | — | 16 |
| write f64 onto `Vec<u8>` | 43 | 31 | 45 | 36 | — | — |
| parse f64 | 75 | — | — | 60 | — | 59 |
| parse short f64 | 92 | — | — | 74 | — | 76 |
| write u64 onto `String` | 55 | — | — | 101 | 74 | 48 |
| write u64 onto `Vec<u8>` | 103 | — | — | 77 | 74 | — |
| parse u64 | 82 | — | — | 79 | — | 76 |

Writing onto a `String` costs more than onto bytes: safe Rust checks that
the digits are UTF-8 before they join a `String`, and on text this short
the check is a large share of the work. Serializers that write bytes
(forgo_lib_json's does) use the `_bytes` writers.

## Not yet

From the plan, when a second library needs them: big integers (from
forgo_lib_semver), fixed point, and the special functions and statistics
forgo_lib_stego uses (`ln_gamma`, the regularized gamma, median by
selection). An `f32` writer. A faster `String` path.

## MSRV and license

Rust 1.88 or newer. MIT license.

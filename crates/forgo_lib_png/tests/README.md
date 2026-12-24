# forgo_lib_png tests

What each test file covers, and the data it needs (conformance suites
are fetched by `scripts/`; set the suite's `*_REQUIRED` variable to make
a missing suite fail instead of skip).

| File | Covers | Needs |
|---|---|---|
| `pngsuite.rs` | every PngSuite image: valid ones decode with the header their names give, and interlaced, IDAT-split and compression-level variants match; broken ones are rejected for their reason; all survive re-encoding with their chunks | PngSuite (`scripts/fetch-pngsuite.sh`; `PNGSUITE_REQUIRED`) |
| `png.rs` | round trips in every format, size, level and interlacing; chunks kept in place; the encoder's options; limits; malformed files rejected for their reason; damaged and random files never panic | nothing |

Pixels are compared with the `png` crate's in
[`forgo_lib_png_bench`](../../forgo_lib_png_bench).

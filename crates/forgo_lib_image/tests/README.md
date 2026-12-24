# forgo_lib_image tests

What each test file covers, and the data it needs (conformance suites
are fetched by `scripts/`; set the suite's `*_REQUIRED` variable to make
a missing suite fail instead of skip).

| File | Covers | Needs |
|---|---|---|
| `image.rs` | construction, pixel access and its bounds, depth scaling on every 16-bit value, channel conversions, and every conversion between the eight formats | nothing |

# forgo_lib_stego tests

What each test file covers, and the data it needs (conformance suites
are fetched by `scripts/`; set the suite's `*_REQUIRED` variable to make
a missing suite fail instead of skip).

| File | Covers | Needs |
|---|---|---|
| `embed.rs` | every format and code size; what changes and by how much; alpha; prefixes; keys; capacity | nothing |
| `detect.rs` | the detectors on clean, replaced and embedded Kodak photos; the cover checks on them, on JPEG round trips, and on flat and palette images | the Kodak photos (`scripts/fetch-kodak.sh`; `KODAK_REQUIRED`) |

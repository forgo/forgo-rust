# forgo_lib_stego tests

What each test file covers, and the data it needs. Third-party suites
are fetched by `scripts/`, and CI's gating tests use none of them; set
the suite's `*_REQUIRED` variable to make a missing suite fail instead
of skip.

| File | Covers | Needs |
|---|---|---|
| `embed.rs` | every format and code size; what changes and by how much; alpha; prefixes; keys; capacity | nothing |
| `detect.rs` | the detectors on clean, replaced and embedded photos simulated by `camera/` (a sensor's noise, demosaicing, gamma); the cover checks on them, on JPEG round trips, and on flat and palette images; that the simulated photos are like real ones | nothing |
| `kodak.rs` | the same checks (`common/`) on the 24 Kodak photographs: an audit against real photos, run weekly by `.github/workflows/suites.yaml` | the Kodak photos (`scripts/fetch-kodak.sh`; `KODAK_REQUIRED`) |

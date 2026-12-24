# forgo_lib_crypto tests

What each test file covers, and the data it needs (conformance suites
are fetched by `scripts/`; set the suite's `*_REQUIRED` variable to make
a missing suite fail instead of skip).

| File | Covers | Needs |
|---|---|---|
| `vectors.rs` | the XChaCha draft's HChaCha20 and AEAD vectors, RFC 8439's ChaCha20 keystream, authentication of every bit, failed opens, hex keys, subkeys, `Stream`'s uniformity, the system's random numbers | nothing |
| `wycheproof.rs` | Wycheproof's 315 XChaCha20-Poly1305 vectors | the vectors (`scripts/fetch-wycheproof.sh`; `WYCHEPROOF_REQUIRED`) |

# forgo_lib_crypto tests

What each test file covers, and the data it needs. Third-party suites
are fetched by `scripts/`, and CI's gating tests use none of them; set
the suite's `*_REQUIRED` variable to make a missing suite fail instead
of skip.

| File | Covers | Needs |
|---|---|---|
| `vectors.rs` | the XChaCha draft's HChaCha20 and AEAD vectors, RFC 8439's ChaCha20 keystream, authentication of every bit, failed opens, hex keys, subkeys, `Stream`'s uniformity, the system's random numbers | nothing |
| `reference.rs` | the facade against ChaCha20, HChaCha20, Poly1305 and XChaCha20-Poly1305 written out from RFC 8439 and the XChaCha draft: every length to 300 bytes, extreme keys and messages, subkeys, `Stream`; any changed byte fails to open | nothing |
| `wycheproof.rs` | Wycheproof's 315 XChaCha20-Poly1305 vectors | the vectors (`scripts/fetch-wycheproof.sh`; `WYCHEPROOF_REQUIRED`, set by the weekly audit) |

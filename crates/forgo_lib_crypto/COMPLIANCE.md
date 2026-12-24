# Compliance

This crate implements no cryptography. What it checks is that the facade
calls its providers correctly, against the specifications' own vectors:

| Check | Against | Result |
|---|---|---|
| XChaCha20-Poly1305 | [Wycheproof](https://github.com/C2SP/wycheproof)'s `xchacha20_poly1305_test.json` (315 tests, at a pinned commit; `scripts/fetch-wycheproof.sh`, `WYCHEPROOF_REQUIRED` in CI) | all 246 valid vectors seal to their ciphertext and tag and open; all 69 invalid ones fail to open (60), or have nonces of a length the API can't take (9) |
| XChaCha20-Poly1305 | draft-irtf-cfrg-xchacha-03 §A.3.1 | identical |
| HChaCha20 (`Key::subkey`) | draft-irtf-cfrg-xchacha-03 §2.2.1 | identical |
| ChaCha20 keystream (`Stream`) | RFC 8439 §A.1, vectors 1 and 2, drawn in uneven pieces across the block boundary | identical |
| Authentication | every flipped bit of a sealed message, every truncation, the wrong associated data, nonce or key | none opens |
| Failed opens | `open_in_place` with a wrong tag | the buffer is left as the ciphertext |
| `Stream::below` | 60,000 draws in 6 buckets | uniform within 5% (Lemire's method with rejection: no bias) |
| Random numbers | the operating system's generator, through `getrandom`, on Linux and Windows CI | 4,096 bytes take all 256 values |

## The providers

| Crate | Version | What it does here |
|---|---|---|
| chacha20poly1305 | 0.11.0 | XChaCha20-Poly1305 (RustCrypto; audited by NCC Group) |
| chacha20 | 0.10.2 | HChaCha20 for subkeys, and ChaCha20 for `Stream` |
| getrandom | 0.4.3 | the system's random numbers: `getrandom` on Linux, `getentropy` on macOS, `ProcessPrng` on Windows |
| zeroize | 1.9.1 | clearing key bytes in a way the compiler can't remove |

These are bowline's versions, transitive crates included. The list of
allowed dependencies marks each of them `only: forgo_lib_crypto`, so
`cargo x deps check` fails if any other crate in the workspace depends on
one directly. The repository's daily `cargo audit` covers them.

## Limits

- **One nonce, one message.** With random nonces from `Nonce::generate`,
  the chance of a repeat after 2³² messages under one key is about 2⁻¹²⁹.
- **At most 256 GiB a message**, and at most 256 GiB drawn from a `Stream`.
  Past either, it panics rather than reuse keystream.
- **Subkeys** assume a uniformly random key, as every key here is: from
  `Key::generate`, or 32 random bytes in hex. HChaCha20 is not a password
  hash.

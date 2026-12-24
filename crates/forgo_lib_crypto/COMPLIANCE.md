# Compliance

This crate implements no cryptography. What it checks is that the facade
calls its providers correctly. CI checks it against reference
implementations written in `tests/reference.rs` from the specifications:
ChaCha20, HChaCha20, Poly1305 and both AEADs, plain and slow, with
Poly1305's arithmetic on whole numbers. They share nothing with the
providers' optimized code, and nothing in them ships. CI also checks the
specifications' own vectors.
[Wycheproof](https://github.com/C2SP/wycheproof) is checked weekly by the
third-party audit (`.github/workflows/suites.yaml`).

| Check | Against | Result |
|---|---|---|
| XChaCha20-Poly1305 `seal` and `open` | the reference, on random keys, nonces and associated data, at every message length from 0 to 300 bytes (each block boundary of ChaCha20 and Poly1305), and on all-zero and all-ones keys and messages | identical |
| HChaCha20 (`Key::subkey`) | the reference, on 200 random keys and inputs | identical |
| ChaCha20 keystream (`Stream`) | the reference, 1,000 bytes from each of 20 keys, drawn in pieces of random size | identical |
| The reference itself | RFC 8439 §2.3.2 (the block function) and §2.5.2 (Poly1305), and §A.3's Poly1305 edge vectors 5, 6 and 7, built to hit rare carries | identical |
| XChaCha20-Poly1305 (weekly) | Wycheproof's `xchacha20_poly1305_test.json` (315 tests, at a pinned commit; `scripts/fetch-wycheproof.sh`, `WYCHEPROOF_REQUIRED`) | all 246 valid vectors seal to their ciphertext and tag and open; all 69 invalid ones fail to open (60), or have nonces of a length the API can't take (9) |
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

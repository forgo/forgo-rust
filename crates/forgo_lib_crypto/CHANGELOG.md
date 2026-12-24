# Changelog

Notable changes to forgo_lib_crypto. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published): XChaCha20-Poly1305 `seal` and
`open`, in place or not; `Key` (cleared on drop, hex, HChaCha20 subkeys);
`Nonce`; `Stream`, ChaCha20's keystream as random numbers (it implements
`forgo_lib_rand::Rng`); `fill_random`.

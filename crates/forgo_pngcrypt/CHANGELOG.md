# Changelog

Notable changes to forgo-pngcrypt. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published): format version 2 (compressed,
sealed with XChaCha20-Poly1305, ±1 Hamming embedding scattered by the
key), and the `encrypt`, `decrypt`, `capacity`, `analyze` and `keygen`
commands, as a forgo plugin or a program of its own.

- It requires forgo 0.0, the version forgo has until its first release;
  it said `^0.1`, which no forgo yet is, so `forgo plugin doctor` flagged
  it.

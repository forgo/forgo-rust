# Compliance

## The format, version 2

```text
frame  = nonce (24) ‖ seal(Kh, nonce, header; aad = "") ‖ seal(Kb, nonce, body; aad = sealed header)
header = version (1) = 2 ‖ suite (1) = 1 ‖ method (1) ‖ flags (1)
       ‖ body length (4, LE) ‖ file length (4, LE) ‖ name length (2, LE) ‖ zero (2)
body   = name (UTF-8) ‖ file (stored, method 0, or raw DEFLATE, method 1)
```

- `seal` is XChaCha20-Poly1305 (draft-irtf-cfrg-xchacha, RFC 8439's
  AEAD), through [forgo_lib_crypto](../forgo_lib_crypto); suite 1 names it.
- `Kh = subkey(K, "pngcrypt2 header")`, `Kb = subkey(K, "pngcrypt2
  body\0\0")`, and the order key `Ko = subkey(K, "pngcrypt2 order\0")`,
  where `subkey` is HChaCha20 of the key and the 16-byte domain. Separate
  keys mean the one nonce is never used twice with a key.
- Flag 1: a name is stored. Other flags, methods, versions, suites and
  non-zero reserved bytes are refused.
- The frame's bits, most significant first, go into the color samples
  (never alpha, never a fully transparent pixel's) with ±1 embedding and
  Hamming code `k`, visited in the order of ChaCha20's keystream under
  `Ko` ([forgo_lib_stego](../forgo_lib_stego)). `k` is the largest that
  holds the frame. The reader tries every `k` from 24 down; a header
  opens only at the right one.
- Names are a file's name only: no `/`, `\`, control characters, `.` or
  `..`, at most 255 bytes.

## Checks

| Check | Result | Test |
|---|---|---|
| Round trips: empty, one byte, compressible, random, exactly the most at the rate, long and Unicode names | the same file and name back; one byte more is refused | `tests/format.rs` |
| Every kind of cover: RGB, gray, 16-bit RGB, 16-bit gray and alpha, RGBA with transparent pixels, interlaced, with gAMA and tEXt | the same header and chunks, in place; every sample within one of the cover's; alpha unchanged; the count of changed samples as reported | `tests/format.rs` |
| Another key, an empty cover, not a PNG | not found, never a wrong file | `tests/format.rs` |
| 40 pictures with 200 random samples flipped | every one an error, or (if no flip touched the frame) the right file | `tests/format.rs` |
| Poor covers (flat, few colors, palette), rates over 0.5, names with directories | refused, with the reason; `--force` lets covers and rates through, with warnings | `tests/format.rs`, `tests/cli.rs` |
| Detection at the default 0.15 bits per pixel, on [simulated camera photos](../forgo_lib_stego/tests/camera/mod.rs) | RS moves by 0.0016 and −0.0012, sample pairs by 0.0015 and −0.0005 (under 0.02 required); chi-square 0.000 | `tests/format.rs` |
| The program: keys on stdin, names restored, standard output, refusing to overwrite, the cover as OUT, a wrong key, bad options, the config file's rate, the plugin manifest | the messages and exit codes in the README | `tests/cli.rs` |

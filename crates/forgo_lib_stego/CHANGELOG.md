# Changelog

Notable changes to forgo_lib_stego. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published): ±1 matrix embedding (Hamming codes)
scattered by a keyed permutation, `Capacity`, and `analysis`: chi-square,
RS and sample pair analysis (in its full form, summed over every
difference: the form for pairs differing by one alone fails on noisy
images), noise, JPEG history, and cover checks. Its randomness is any
`forgo_lib_rand::Rng`, and its keyed order is `forgo_lib_rand::Permutation`.

# Changelog

Notable changes to forgo_lib_bits. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published): `swar` (byte tests eight at a time,
exact ones for backward search, `find` and `rfind`), `ByteSet`, and
`varint` (LEB128). These are the kernels that json, markdown, regex,
syntax_highlight, toml and yaml each had a copy of.

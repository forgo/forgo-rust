# Changelog

Notable changes to forgo_lib_num. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- `parse_f64`: any decimal number, correctly rounded (Clinger's fast
  path, Eisel-Lemire, std for the rest), bit for bit as std's parser.
  `parse_json_f64` for checked JSON text, `from_parts` for digits already
  read.
- `write_f64` and `write_f64_bytes`: Schubfach's shortest digits, written
  exactly as `{:?}` writes them.
- `integer`, `write_u64`, `write_i64`, `write_u128`, `write_i128`,
  `write_u64_bytes`, and the kernels `is_8digits`, `parse_8digits`,
  `read_digits`, `too_many_digits`, `eight` and `PAIRS`.
- From forgo_lib_json, which now uses it, as do forgo_lib_toml and
  forgo_lib_yaml. `integer` now returns `None` for text with no digits
  (`""`, `"-"`), where forgo_lib_json's copy returned zero; json never
  called it with such text.

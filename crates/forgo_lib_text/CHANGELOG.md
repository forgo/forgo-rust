# Changelog

Notable changes to forgo_lib_text. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- The text of forgo_lib_syntax_highlight's `Document`, as a crate of its
  own: `Text` (lines kept with their breaks, `edit` and `apply` returning
  the `Change` in lines), `Position` (a line and a byte), `Edit`, and
  conversions to and from columns in UTF-16 code units (`utf16_column`,
  `from_utf16`, `Utf16Error`).

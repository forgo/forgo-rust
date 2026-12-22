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
- Many cursors, as VS Code's editor keeps them: `Selection`, `Cursor`
  (with the column it wants to come back to) and `Cursors` (in the order
  they were added, merged as VS Code merges them; `order` and `in_order`
  give the text's order). A cursor remembers the word or line it started
  from (`Origin`, `Whole`, `Cursor::whole`, `extended`).
- `Batch`: edits from many cursors made at once, the later of two
  overlapping cursors dropped, each edit's new place told back (`Applied`,
  `Made`, `carry`, `inverse`). `Editable`, for anything that keeps a
  `Text`. `Text::slice`.
- `Applied::track` and `Stickiness`: a range carried through a batch as
  VS Code's tracked ranges are.
- `History`: undo and redo in steps, putting the selections back, and
  giving the batches made (`undoing`, `redoing`).
- `chars`: grapheme clusters by VS Code's table and rules, Backspace's
  code point or emoji, visible columns with tabs, full-width characters
  and emoji, and tab stops.

# forgo_lib_text tests

The tests are in `src/lib.rs`, beside the code. They need no data.

| Test | Checks |
|---|---|
| `lines` | texts split into lines and joined back byte for byte: empty, final breaks, `\r\n`, a lone `\r` |
| `edits_as_whole_texts` | 6,000 random edits (line breaks, `\r\n`, characters of two and four bytes), each the same as replacing that part of the whole text, and the change it reports matching the lines it replaced |
| `utf16` | columns to and from UTF-16 code units, characters of one to four bytes, every place round trip, and the errors |
| `apply`, `edit_inside_a_character` | edits as values; an edit inside a character panics |
| doctests | README and API docs |

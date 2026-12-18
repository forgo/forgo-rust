# forgo_lib_text tests

The tests are in `src/`, beside the code. They need no data.

| Test | Checks |
|---|---|
| `lines` | texts split into lines and joined back byte for byte: empty, final breaks, `\r\n`, a lone `\r` |
| `edits_as_whole_texts` | 6,000 random edits (line breaks, `\r\n`, characters of two and four bytes), each the same as replacing that part of the whole text, and the change it reports matching the lines it replaced |
| `utf16` | columns to and from UTF-16 code units, characters of one to four bytes, every place round trip, and the errors |
| `apply`, `edit_inside_a_character` | edits as values; an edit inside a character panics |
| `chars`: `visible_columns`, `columns_from_visible`, `tab_stops` | VS Code's `cursorColumns.test.ts` |
| `chars`: `clusters`, `deleting_left` | VS Code's grapheme break type test; clusters stepped forwards and backwards (accents, `\r\n`, ZWJ sequences, flags, skin tones, Hangul, Thai); Backspace by code point or whole emoji |
| `selection` | VS Code's merging: carets touching merge, selections touching don't, the primary survives, the direction of the cursor added last, cascades, columns forgotten, Escape's primary |
| `batch` | many cursors' edits at once; two inserts at one place; the later of two overlapping cursors dropped (all of the first's: none made); places carried; inverses; 500 random batches against string edits |
| `history` | steps, undo and redo with selections, a new edit dropping what was undone, many cursors as one step; 100 random runs undone and redone |
| doctests | README and API docs |

`python3 -I scripts/graphemes.py strings.ts > src/chars/graphemes.rs`
makes the grapheme table from VS Code's `strings.ts`, checked against its
SHA-256 (the URL is in the script).

# Compliance

forgo_lib_code's `Editor` runs VS Code's editing commands at every cursor,
as VS Code 1.150.0 does. Its own tests are the specification, ported case
by case into `tests/vscode/` and read the way VS Code writes them: 1-based
places, UTF-16 columns, and selections printed as `[anchor -> head]`. The
rules behind the cursors, batches and undo are forgo_lib_text's (see
[its COMPLIANCE.md](../forgo_lib_text/COMPLIANCE.md)).

| VS Code's tests | Ported | Left out |
|---|---|---|
| `cursor.test.ts`, "Editor Controller - Cursor" | 59 of 72 cases: moves to a place, left and right (graphemes, surrogate pairs, across lines), up and down keeping the visible column (tabs, short lines, first and last lines, #44465), Home's toggle and End, with selections (#15401, #17011), the text's ends, select all, saving and restoring selections, an edit from outside carrying the cursors, grapheme clusters | 13: word wrap (#144041, #140195), change events (3), column selection (6), `setSelection` with a source (1); column selection comes with the multi-cursor commands |
| `cursorMoveCommand.test.ts`, "Cursor move command test" | all 39: left and right by n columns and by half a line, the line's start, first and last non-blank characters, center and end, up and down by lines, and the viewport moves with the lines on screen given | |
| `cursorMoveCommand.test.ts`, "Cursor move by blankline test" | all 8 | |
| `cursorMoveCommand.test.ts`, "foldedLine unit" | | 8: they need folded lines |

## The commands so far

| Command | VS Code's ID | Rules |
|---|---|---|
| `MoveTo` | `_moveTo`, `_moveToSelect` | One cursor, at the place made valid: a line past the last is the text's end, a column past a line's end the end. Selecting moves the primary's head. |
| `Left`, `Right` | `cursorLeft`, `cursorRight` (and `Select`) | A grapheme cluster at a time, across line ends. A selection collapses to its start or end. |
| `Up`, `Down`, `PageUp`, `PageDown` | `cursorUp`, `cursorDown`, `cursorPageUp`, `cursorPageDown` | The visible column the cursor wants is kept (tabs, full-width characters, emoji), and the excess is remembered over short lines. Past the first or last line, to its start or end. A selection moves from its start (up) or end (down). |
| `Home` | `cursorHome` | From the caret's line: to the first non-blank character, or the line's start if already there. |
| `End`, `Top`, `Bottom` | `cursorEnd`, `cursorTop`, `cursorBottom` | |
| `CursorMove` | `cursorMove` | `to`, `by` and `value` as VS Code takes them. By n columns: n − 1 UTF-16 columns, clipped to the line, then one character. |
| `SelectAll`, `CancelSelection`, `RemoveSecondaryCursors` | `editor.action.selectAll`, `cancelSelection`, `removeSecondaryCursors` | Removing secondary cursors keeps the primary's selection. |
| `Undo`, `Redo` | `undo`, `redo` | The selections come back as they were before the step, or after it. |

Every move ends the undo step being made, as VS Code's do.
`Editor::replace` is an edit from outside the commands. It carries the
cursors as VS Code's tracked ranges carry them: a caret it puts text in
front of moves along.

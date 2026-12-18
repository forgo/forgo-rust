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
| `cursor.test.ts`, "Undo stops" | 10 of 11: steps between typing and deleting either way, between deleting left and right, a space after a word starting one, consecutive spaces, many cursors undone together (#93585) | 1: it changes the text's line breaks |
| `cursor.test.ts`, "Editor Controller", editing without a language | 30 cases: undo with empty selections (#46208), cutting carets' lines (#16740, #128602), Backspace over a selection (#1140), by code point (Thai, #84897, #122914), by emoji (#99629, two), to tab stops (and with them off), pasting whole lines (#10212, #74722, #85712, #40695), pasting one piece per cursor (#4996, #16155, #43722, #46440 twice, #256039), typing an emoji (#12950), outside edits and undo (#15761, #42783), Enter's indentation (insertSpaces, #148256 twice), the indentation Enter leaves taken out (off, on, with a paste: #15118) | Tab and Shift+Tab come with the line commands; a language's rules (pairs, surrounding, indentation, on-enter) with step 3e; IME composition, word wrap, two views, read-only and change events need a view |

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
| `Type` | `type` | A character (grapheme cluster) at a time, each at every cursor, replacing its selection. A line break is Enter: the line's indentation before the caret, in the editor's indent units. |
| `DeleteLeft` | `deleteLeft` | A selection; else in the indentation, back to the last indent stop; else one code point, or an emoji with its modifiers; else the line break. |
| `DeleteRight` | `deleteRight` | A selection, the next character (grapheme cluster), or the line break. |
| `Cut` | `editor.action.clipboardCutAction` | Each selection, or a caret's whole line (the last line's with the break before it); the cursors after it in the text's order. `Editor::copy` gives the clipboard as VS Code's `getPlainTextToCopy` does: one piece per cursor, carets' whole lines. |
| `Paste` | `editor.action.clipboardPasteAction` | With several cursors, one piece at each (in the text's order) when the copy had one per cursor, or the text has a line per cursor; else the whole text at each. A single caret's line copied goes in above the caret's line, the caret moving with its line. |
| `Undo`, `Redo` | `undo`, `redo` | The selections come back as they were before the step, or after it. |

Every move ends the undo step being made, as VS Code's do. Typing joins
the step being made, but a space after a word starts one (which the next
word joins), and so does typing after deleting. Deleting joins the step
of the same direction's deleting unless it takes a line break. Enter
starts a step. Cut and paste are steps of their own.

Line breaks the commands put in are the text's own, its most common
(`Editor::eol`), as VS Code's model makes every line break its one.
With `trim_auto_whitespace` (VS Code's default), the indentation Enter
puts on a line is taken out by the next edit near the cursors, if the
line is still only that (`_pushEditOperations`,
`trimAutoWhitespaceLineNumbers`).
`Editor::replace` is an edit from outside the commands. It carries the
cursors as VS Code's tracked ranges carry them: a caret it puts text in
front of moves along.

# Compliance

forgo_lib_code's `Editor` runs VS Code's editing commands at every cursor,
as VS Code 1.150.0 does. Its own tests are the specification, ported case
by case into `tests/vscode/` and read the way VS Code writes them: 1-based
places, UTF-16 columns, and selections printed as `[anchor -> head]`. The
rules behind the cursors, batches and undo are forgo_lib_text's (see
[its COMPLIANCE.md](../forgo_lib_text/COMPLIANCE.md)).

| VS Code's tests | Ported | Left out |
|---|---|---|
| `cursor.test.ts`, "Editor Controller - Cursor" | 65 of 72 cases: moves to a place, left and right (graphemes, surrogate pairs, across lines), up and down keeping the visible column (tabs, short lines, first and last lines, #44465), Home's toggle and End, with selections (#15401, #17011), the text's ends, select all, saving and restoring selections, an edit from outside carrying the cursors, grapheme clusters, column selection by mouse and keyboard (#4905, #20087, #118062) | 7: word wrap (#144041, #140195), change events (3), `setSelection` with a source (1) |
| `cursorMoveCommand.test.ts`, "Cursor move command test" | all 39: left and right by n columns and by half a line, the line's start, first and last non-blank characters, center and end, up and down by lines, and the viewport moves with the lines on screen given | |
| `cursorMoveCommand.test.ts`, "Cursor move by blankline test" | all 8 | |
| `cursorMoveCommand.test.ts`, "foldedLine unit" | all 8: up and down over folded lines, each fold one step | |
| `multicursor.test.ts`, "Multicursor" | 2 of 3: cursors above (#2205, with a paste spread over them), and none below the last line (#1336) | 1: word wrap (#26393) |
| `multicursor.test.ts`, "Multicursor selection" | 10 of 11: Cmd+D from carets, from selections, from mixes of both (expanding carets to their words), across lines and in CRLF text (#23541), touching matches (#6661), ignoring case by default (#20651); Cmd+Shift+L with the primary kept (#8817) | 1: #5400 searches with the Find widget's regex |
| `multicursor.test.ts`, "Selected text occurrence matching" | 36 of 51: every one of the five commands (next, previous, move next, move previous, select all) from a selection with case and without, and from a caret (whole word, case, whatever the setting); the find options' four combinations; #18239; replacing every match; mixed-case selections; multi-line CRLF selections | 15: the Find widget's focus, option changes, regex and highlights, and replacing the editor's model |
| `wordOperations.test.ts`, "WordOperations" | 54 of 56: every word move (to starts, fast starts, ends, and the accessibility moves with VS Code's own separators), with selections and many cursors (#169904), as one undo step (#51275); deleting words left and right, with and without the blank-run rule, across line ends (#3882, #24947); `deleteInsideWord`, with and without the blanks; a pair deleted whole (#91855) | 2 segment Japanese words with `Intl.Segmenter`'s locale data (`wordSegmenterLocales`) |
| `cursor.test.ts`, "Undo stops" | 10 of 11: steps between typing and deleting either way, between deleting left and right, a space after a word starting one, consecutive spaces, many cursors undone together (#93585) | 1: it changes the text's line breaks |
| `cursor.test.ts`, "Editor Controller", editing without a language | 42 cases: undo with empty selections (#46208), cutting carets' lines (#16740, #128602), Backspace over a selection (#1140), by code point (Thai, #84897, #122914), by emoji (#99629, two), to tab stops (and with them off), pasting whole lines (#10212, #74722, #85712, #40695), pasting one piece per cursor (#4996, #16155, #43722, #46440 twice, #256039), typing an emoji (#12950), outside edits and undo (#15761, #42783), Enter's indentation (insertSpaces, #148256 twice), the indentation Enter leaves taken out (off, on twice, with a paste: #15118, after Tab: "test 1"); Tab and Shift+Tab: to the next stop in spaces (13 columns) and over spaces (#3463, #4312), a blank line given its indent (#16657), a line selected whole (monaco-editor#443), outdenting to a stop (#16815, #18293, #95591), and undo after Tab and Enter (9121, #5423) | what a language's rules do is in the next row; #3071 types from inside a change listener; IME composition, word wrap, two views, read-only and change events need a view |
| `cursor.test.ts`, "Editor Controller", Enter and Tab by a language's rules | 31 cases: Enter by increase, unindented-line and next-line patterns, intentional indentation, over a selection, in the middle of a line (3) and of its indentation (5), in tabs and in spaces, at two cursors (#111128), after a selection made either way (monaco-editor#108, two); on-enter rules with appended text (#115033) and around a pair (#6862); Tab giving a blank line its indentation at once (#16543, #2938 four times, #31015, #38261) | |
| `cursor.test.ts`, "Editor Controller", typing by a language's rules | 63 cases: pairs closed by the character after, the option and the language's set, at every column of eight lines of code; quotes (#25658, #55314, #61070, #78527, #85983, #132912), openings of several characters (#72177, #338693 twice, `beforeText`), only where a closing isn't waiting (#6841); typed over (#37315 four times, #53357, #78833, #84998); Backspace (#118270); selections surrounded (#11476, #41825, #47733, #206774); every cursor alike (#20891); closing brackets lined up (14 "ElectricCharacter" cases, #125261 six times); lines indented as they're typed (Ruby's `end`, #29972, #57197, JSON) | input methods (8: accents and composition); listeners that edit (3); pairs a snippet or a suggestion puts in (#78975, #315131); #122714, which expects a brace closed that its language doesn't pair |
| `cursor.test.ts`, "Editor Controller", selecting with the mouse | 7 cases: a word dragged to each of a line's 50 columns (#832), double-clicks on words, by blanks and on punctuation (#33788, #12887), a drag from a line's end (#7100), a shift-click after a double-click (#112039) and on a line's number (#158236) | |
| `shiftCommand.test.ts`, "Editor Commands - ShiftCommand" | all 25: indenting and outdenting with tab stops and without, a caret, a selection within a line, across lines and at the text's end, empty lines left alone in a selection of many (#1120), the selection's start kept at the line's start, leading blanks out of line (#1620, four), and #16815's 50 indentations each outdented and indented, in spaces and in tabs, and doc comments kept in line by on-enter rules (#348, #1609) | |
| `copyLinesCommand.test.ts`, "Copy Lines Command" and "Duplicate Selection" | all 10: the first and last lines copied up and down (#1322), many lines, a selection ending at a line's start; carets' lines and selections duplicated at two cursors | |
| `moveLinesCommand.test.ts`, "Move Lines Command" and its indentation suites | all 16: the first line up and the last down doing nothing, lines moved up and down (#1322 three times), many lines, a selection ending at a line's start, moving with no indentation rules, and lines re-indented by indentation rules and on-enter rules, the selections kept (#117255, #28552 twice, #54829) | |
| `linesOperations.test.ts`, "Editor Contrib - Line Operations" | all 55: sorting up and down (6) and the whole text from a one-line selection, removing duplicates (4), reversing (12), deleting to a line's start (5, #36234) and end (6), joining lines (4, #50471), transposing (#16633), changing case (upper, lower, title, snake, camel, Pascal and kebab, 71 changes), inserting lines above and below, indenting lines (18276, #80736, an empty line), deleting lines (10, #62112) | |
| `sortLinesCommand.test.ts`, "Editor Contrib - Sort Lines Command" | 6 of 7: two lines and more, up and down, the whole text, a selection ending at a line's start | 1 runs VS Code's command on one line, which the action makes the whole text (covered by the action's own case) |
| `lineCommentCommand.test.ts` | 36 of 39: lines commented at their least indentation, uncommented when all are, the token's case aside; blank lines (left alone, or not), a comment kept in the first column, with a space or without (#2837, #5964, #35673, #47004); block comments where there's no line comment (#993, 9513, 9691) | 2 comment a language embedded in another (#24047, #36173); `_analyzeLines` tests a step ours doesn't have |
| `blockCommentCommand.test.ts` | all 12: at a caret, on a line, over lines, taken out from in and around the comment, next to other comments (#30358, #34618), with a space or without | |
| `trimTrailingWhitespaceCommand.test.ts` | 1 of 2: tabs and spaces at lines' ends, blank lines, and the blanks before cursors kept (VS Code's auto-save) | 1 keeps the blanks in strings and regexes by a language's tokens (step 3e) |

## The commands so far

| Command | VS Code's ID | Rules |
|---|---|---|
| `MoveTo` | `_moveTo`, `_moveToSelect` | One cursor, at the place made valid: a line past the last is the text's end, a column past a line's end the end. Selecting moves the primary's head, by words or lines if it started as one. |
| `CreateCursor`, `LastCursorMoveToSelect` | `createCursor`, `_lastCursorMoveToSelect` | Another cursor at a place (or its line); with several, the first that's there already is taken away instead. A drag moves the cursor added last. |
| `WordSelect`, `LastCursorWordSelect` | `_wordSelect`, `_wordSelectDrag`, `lastCursorWordSelect` | The word the place touches, else the separators it's in, else the blanks between words. Dragged, the selection goes to the far end of a word it's inside, and the word it started from stays whole, by keyboard too. |
| `LineSelect`, `LastCursorLineSelect` | `_lineSelect`, `_lineSelectDrag`, `lastCursorLineSelect`, `lastCursorLineSelectDrag` | The line with its break; dragged, whole lines either way. |
| `Left`, `Right` | `cursorLeft`, `cursorRight` (and `Select`) | A grapheme cluster at a time, across line ends. A selection collapses to its start or end. |
| `Up`, `Down`, `PageUp`, `PageDown` | `cursorUp`, `cursorDown`, `cursorPageUp`, `cursorPageDown` | The visible column the cursor wants is kept (tabs, full-width characters, emoji), and the excess is remembered over short lines. Past the first or last line, to its start or end. A selection moves from its start (up) or end (down). Lines folded away (`Editor::set_hidden`) are passed over, here and in `CursorMove`, `ColumnSelect` and `InsertCursorAbove` and `…Below`. |
| `Home` | `cursorHome` | From the caret's line: to the first non-blank character, or the line's start if already there. |
| `End`, `Top`, `Bottom` | `cursorEnd`, `cursorTop`, `cursorBottom` | |
| `CursorMove` | `cursorMove` | `to`, `by` and `value` as VS Code takes them. By n columns: n − 1 UTF-16 columns, clipped to the line, then one character. |
| `SelectAll`, `CancelSelection`, `RemoveSecondaryCursors` | `editor.action.selectAll`, `cancelSelection`, `removeSecondaryCursors` | Removing secondary cursors keeps the primary's selection. |
| `Type` | `type` | A character (grapheme cluster) at a time, each at every cursor, by the first of VS Code's rules that applies at all of them: the line indented by the indentation rules; a closing character the editor put in typed over; an opening closed; the selections surrounded; a closing bracket lined up with its opening (one cursor). Else it replaces the selections. A line break is Enter: indentation by the language's on-enter rules, brackets and indentation rules, or else the line's before the caret, in the editor's indent units. |
| `Tab` | `tab` | At a caret, spaces to the next indent stop, or a tab. A caret on a blank line not starting with the indentation the language's rules want there (one indent without rules) gives it that, the indentation taken out again as Enter's is. A selection within a line is replaced the same way. A selection of whole lines, or of more than one line, indents them as `IndentLines`. |
| `Outdent`, `IndentLines` | `outdent` (Shift+Tab) and `editor.action.outdentLines`, `editor.action.indentLines` | `ShiftCommand`: each line of each selection, but one ended at its start, to the indent stop before or after its text's start (or by one indent, `use_tab_stops` off). Empty lines are indented only by a one-line selection. A caret on a blank line goes to the end of its indentation. The selections move as VS Code's tracked ranges do, a start at or in the indentation staying put. |
| `CopyLinesUp`, `CopyLinesDown` | `editor.action.copyLinesUpAction`, `…Down…` | `CopyLinesCommand`: each cursor's lines (but a later line a selection ends at the start of) copied above or below, the cursor on the upper copy or the lower. Of two cursors whose lines meet, the one added first copies. The cursors end up in the text's order. |
| `DuplicateSelection` | `editor.action.duplicateSelection` | A selection copied after itself and the copy selected; a caret's line copied below. |
| `MoveLinesUp`, `MoveLinesDown` | `editor.action.moveLinesUpAction`, `…Down…` | Each cursor's lines past the line above or below, the cursors moving with them; none past the text's ends. Cursors on touching or neighbouring lines move theirs as one block. The moved lines and the line passed take the indentation the language's rules want there. |
| `DeleteLines` | `editor.action.deleteLines` | Each cursor's lines; touching or neighbouring ones as one. A caret where each was, at the head's column of the first cursor there. |
| `InsertLineBefore`, `InsertLineAfter` | `editor.action.insertLineBefore`, `…After` | Enter at the end of the line above the head's, or of the head's line, the caret on the new line; on the first line, a line break before it. |
| `DeleteAllLeft`, `DeleteAllRight` | `deleteAllLeft`, `deleteAllRight` | A caret's line before or after it, or the line break at its start or end; a selection (left: with the rest of its first line). Ranges that meet as one, a caret at each, the primary's first. |
| `JoinLines` | `editor.action.joinLines` | A caret's line and the next, or a selection's lines, the next line's indentation giving way to one space (none after blanks, or to an empty line). Carets on one line, and selections on lines next to each other, as one. |
| `Transpose` | `editor.action.transpose` | The characters before and after a caret swapped, the caret after them; at a line's end, its last character and the line break. Selections are left alone. |
| `SortLinesAscending`, `SortLinesDescending` | `editor.action.sortLinesAscending`, `…Descending` | Each selection's lines (but a last one it ends at the start of), or the whole text's with one cursor on one line, in `Intl.Collator`'s order. Nothing happens if any selection has fewer than two lines or is sorted already. The selections tracked. |
| `DeleteDuplicateLines` | `editor.action.removeDuplicateLines` | Each selection's lines, or the whole text's, with only the first of lines the same; each selection then the lines kept. |
| `ReverseLines` | `editor.action.reverseLines` | Each selection's lines, or the whole text's but an empty last line, in reverse order; the cursors with their lines. |
| `TrimTrailingWhitespace` | `editor.action.trimTrailingWhitespace` | Spaces and tabs at every line's end; with `keep_at_cursors` (auto-save), not before the last cursor on a line. |
| `TransformCase` | `editor.action.transformToUppercase`, `…Lowercase`, `…Titlecase`, `…Snakecase`, `…Camelcase`, `…Pascalcase`, `…Kebabcase` | Each selection, or the word at each caret, by VS Code's patterns: letters and numbers by Unicode's categories, JavaScript's `replace` and `split`, full case mappings. The cursors carried as VS Code's markers carry them. |
| `ToggleLineComment`, `AddLineComment`, `RemoveLineComment` | `editor.action.commentLine` (Cmd+/), `…addCommentLine`, `…removeCommentLine` | `LineCommentCommand`: each cursor's lines (but a later line it ends at the start of), the comments lined up at the least indentation, back to an indent stop. A language with no line comment has the lines put in a block comment. `comment_space` and `comment_skips_blank_lines` are VS Code's `editor.comments`. The cursors end up in the text's order. |
| `ToggleBlockComment` | `editor.action.blockComment` (Shift+Alt+A) | `BlockCommentCommand`: each selection put in a comment, what's inside selected; taken out of one that starts before it and ends after. |
| `DeleteLeft` | `deleteLeft` | At carets all between pairs the editor closed, both sides. A selection; else in the indentation, back to the last indent stop; else one code point, or an emoji with its modifiers; else the line break. |
| `DeleteRight` | `deleteRight` | A selection, the next character (grapheme cluster), or the line break. |
| `Cut` | `editor.action.clipboardCutAction` | Each selection, or a caret's whole line (the last line's with the break before it); the cursors after it in the text's order. `Editor::copy` gives the clipboard as VS Code's `getPlainTextToCopy` does: one piece per cursor, carets' whole lines. |
| `Paste` | `editor.action.clipboardPasteAction` | With several cursors, one piece at each (in the text's order) when the copy had one per cursor, or the text has a line per cursor; else the whole text at each. A single caret's line copied goes in above the caret's line, the caret moving with its line. |
| `WordLeft`, `WordRight` | `cursorWordLeft` and the `Start`, `End` and `Accessibility` moves, with `Select` | From the caret. Words are runs of regular characters or of `word_separators`, between spaces and tabs (`cursorWordOperations.ts`). `cursorWordLeft` takes a single separator before a word with it when there's one cursor; `cursorWordRight` stops at words' ends, taking a single separator after them with the next word. The accessibility moves skip separators and use VS Code's default separators. |
| `DeleteWordLeft`, `DeleteWordRight` | `deleteWordLeft`, `deleteWordRight`, and the `Start` and `End` deletes | A selection, or to where the move stops. `deleteWordLeft` deletes a pair the editor closed whole, and a run of two or more blanks before the caret alone, and `deleteWordRight` any blanks after it. At a line's end, `deleteWordRight` takes the break and the next line's blanks. A step of its own. |
| `DeleteInsideWord` | `deleteInsideWord` | The blanks the caret is in, or the word it touches with the blanks after it (or before it, if none after), or what's between the words around it; `only_word` leaves the blanks. |
| `AddSelectionToNextFindMatch` (and `Previous`), `MoveSelectionToNextFindMatch` (and `Previous`), `SelectHighlights` | `editor.action.addSelectionToNextFindMatch` (Cmd+D), `…Previous…`, `editor.action.moveSelectionToNextFindMatch` (Cmd+K Cmd+D), `…Previous…`, `editor.action.selectHighlights` (Cmd+Shift+L) | VS Code's `MultiCursorSession`. From a single caret, its word, selected first, then found whole and with case. From a selection, its text found as `find_match_case` and `find_whole_word` say (VS Code's find options, default neither). The search starts after the selection added last and wraps around (`textModelSearch.ts`); a match not a whole word is skipped. Many cursors not on the same text have their carets' words selected instead. The run ends when anything else changes the selections or the text. Select all keeps the match at the primary selection primary. |
| `InsertCursorAbove`, `InsertCursorBelow` | `editor.action.insertCursorAbove`, `…Below` | A cursor above or below each, anchor and head moved a line keeping the visible columns they want; none past the first or last line. |
| `InsertCursorAtEndOfEachLineSelected` | `editor.action.insertCursorAtEndOfEachLineSelected` | A caret at the end of each line of each selection and at its end; a selection ending at a line's start leaves that line out. |
| `ColumnSelect`, `ColumnSelectMove` | `columnSelect`, `cursorColumnSelectLeft` (`Right`, `Up`, `Down`, `PageUp`, `PageDown`) | One selection per line between two visible columns; lines ending before the rectangle left out, unless all do. The column selection in progress goes on only through these commands. |
| `Undo`, `Redo` | `undo`, `redo` | The selections come back as they were before the step, or after it. |

Every move ends the undo step being made, as VS Code's do. Typing joins
the step being made, but a space after a word starts one (which the next
word joins), and so does typing after deleting. Deleting joins the step
of the same direction's deleting unless it takes a line break. Enter
starts a step. Cut, paste, Tab, Shift+Tab and the line commands are
steps of their own.

Line breaks the commands put in are the text's own, its most common
(`Editor::eol`), as VS Code's model makes every line break its one.
With `trim_auto_whitespace` (VS Code's default), the indentation Enter
puts on a line is taken out by the next edit near the cursors, if the
line is still only that (`_pushEditOperations`,
`trimAutoWhitespaceLineNumbers`).
Tab's spaces at a caret, and the indent it gives a blank line, are
taken out the same way.
`Editor::replace` is an edit from outside the commands. It carries the
cursors as VS Code's tracked ranges carry them: a caret it puts text in
front of moves along.

## Where we differ from VS Code

Behaviours of VS Code's that no test covers and that are evidently
accidents (DESIGN.md):

- After a batch, a cursor whose own command made no edit keeps its place
  in VS Code even when other cursors' edits moved the text under it. Here
  it moves with the text.
- Two cursors on a line, or two selections sharing one: where the indent
  goes in at the line's start (a line not yet indented, or tab stops off),
  VS Code indents it twice; otherwise their edits overlap and VS Code
  drops the later cursor. Here the line is shifted once and both cursors
  stay.
- Moving lines with cursors on neighbouring lines makes overlapping edits,
  and VS Code drops all but one cursor. Here the lines move as one block
  and every cursor stays.
- Copying lines, VS Code checks each cursor against the first one, not the
  one before it, so two cursors on a line both copy it when a cursor comes
  before them. Here one copies.
- Deleting to a line's start or end, VS Code places the carets by line
  numbers from before the edit, which its clipping to the text often
  happens to put right. Here each caret is carried through the deletions.
- Transposing with a selection among the cursors, VS Code hands each
  cursor from the selection on the next cursor's result. Here each caret
  transposes its own place, and a selection stays.
- Commenting lines, when two selections share one, VS Code has one of them
  skip its first line, even when it's the last that's shared. Here the
  shared line is the first added cursor's, and no other is skipped.
- A caret at its line's end goes after a comment put in there. For a
  selection, VS Code moves both ends so. Here they stay with their text.
- Taking out a comment of only a space (`/* */`), VS Code reads the space
  as part of both ends, and its edits cross. Here the comment goes.

- Selecting a line whose next lines are folded away takes them with it.
  VS Code selects to the start of the first of them.
- `cursorMove` up and down by `line` passes over folded lines, as by
  `wrappedLine` and `foldedLine`. VS Code counts the text's lines.

Sorting follows `Intl.Collator` (ICU's root collation) exactly for ASCII:
whitespace, punctuation and symbols in its order, digits, then letters,
with case weighed only after every letter. Characters past ASCII sort
after those by code point, where the collator puts accented letters with
their base letters. The case commands' letter and number categories are
Unicode 14's, forgo_lib_regex's.

Pairs follow VS Code's settings: `auto_closing_brackets`, `…_quotes`,
`…_comments`, `…_overtype`, `…_delete` and `auto_surround`. A bracket isn't
closed when a closing after it closes nothing; as in VS Code, that's only
looked for once all the text is highlighted. A keystroke reads the
brackets of at most 10,000 lines for the first time, and a closing bracket
those of 100,000 to find its opening; the next goes on from there. Where
the caret is in a line's indentation, VS Code repeats the blanks after it
when a rule changes the indentation. Here it doesn't.

Enter, Tab and indenting follow the language's on-enter rules, brackets
and indentation rules, as far as `auto_indent` goes (VS Code's
`editor.autoIndent`), and moved lines are re-indented by them. Two things
differ from VS Code:

- The document's language's rules apply everywhere. VS Code applies an
  embedded language's inside it (a script in HTML).
- VS Code leaves the rules out on a line it hasn't tokenized up to and
  that would take long. Here the text up to the line is highlighted first.

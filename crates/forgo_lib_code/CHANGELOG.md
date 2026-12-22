# Changelog

Notable changes to forgo_lib_code. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published).

- The editor layer of forgo_lib_syntax_highlight, as a crate of its own:
  `Document` (highlighting kept as the text is edited, `render_line`,
  `highlight` in slices, `take_changed`), brackets (`brackets`, `matching_bracket`, `Bracket`),
  folding (`folding_ranges`) and outlines (`symbols`, `Symbol`,
  `SymbolKind`). `Language`, `Render`, `Scope`, `Position`, `Edit` and
  `Text` are re-exported.
- `Editor`: a document with many cursors (`Cursors`) and an undo history,
  running VS Code's commands (`Command`) at every cursor. So far: moving
  (to a place, by characters, lines and pages keeping the visible column,
  Home's toggle, End, the text's ends, VS Code's `cursorMove` with every
  `to` and `by`), select all, Escape's two commands, undo and redo, and
  edits from outside that carry the cursors (`replace`). `Options` are VS
  Code's settings, with its defaults. VS Code's cursor and cursor-move
  tests are ported (`tests/vscode/`).
- Editing at every cursor, as VS Code does: typing a character at a time
  and Enter with the line's indentation (`Type`), Backspace to tab stops,
  by code point or whole emoji (`DeleteLeft`), `DeleteRight`, `Cut` and
  `Paste` (one piece per cursor, whole lines above the caret), and
  `Editor::copy`; undo steps by VS Code's rules, the text's own line
  break (`Editor::eol`), and Enter's indentation taken out again
  (`Options::trim_auto_whitespace`). `Editor::set_options`. VS Code's
  "Undo stops" suite and 30 of its editing cases are ported.
- Word moves and deletes at every cursor, as VS Code's: `WordLeft` and
  `WordRight` (stopping at starts, fast starts, ends, or as the
  accessibility moves do), `DeleteWordLeft` and `DeleteWordRight` (with
  VS Code's blank-run rules) and `DeleteInsideWord`, by `Stop`. VS Code's
  word-operation tests are ported (53 of 56).
- VS Code's multi-cursor commands: Cmd+D and its relatives
  (`AddSelectionToNextFindMatch`, `…Previous…`,
  `MoveSelectionToNextFindMatch`, `…Previous…`), select all occurrences
  (`SelectHighlights`), cursors above and below, cursors at selected
  lines' ends, and column selection by mouse and keyboard (`ColumnSelect`,
  `ColumnSelectMove`, `ColumnMove`); the find options
  (`Options::find_match_case`, `find_whole_word`). VS Code's multicursor
  tests and its column-select cases are ported.
- Tab, Shift+Tab and indenting lines at every cursor, as VS Code's: `Tab`,
  `Outdent` and `IndentLines`, with tab stops or without, the cursors
  moved as VS Code's tracked ranges move. VS Code's `ShiftCommand` tests
  (23 of 25), 12 of its Tab and Shift+Tab editing cases, and its
  line-operation cases for indenting are ported.
- VS Code's line commands at every cursor: `CopyLinesUp`, `CopyLinesDown`,
  `DuplicateSelection`, `MoveLinesUp`, `MoveLinesDown` (neighbouring
  cursors' lines moving as one block), `DeleteLines`, `InsertLineBefore`,
  `InsertLineAfter`, `DeleteAllLeft`, `DeleteAllRight`, `JoinLines` and
  `Transpose`. VS Code's copy-lines tests, 11 of its 16 move-lines tests
  and 29 more of its line-operation cases are ported.
- Sorting and the other whole-line commands: `SortLinesAscending`,
  `SortLinesDescending` (in `Intl.Collator`'s order), `DeleteDuplicateLines`,
  `ReverseLines`, `TrimTrailingWhitespace` and `TransformCase` with `Case`
  (upper, lower, title, snake, camel, Pascal and kebab, by VS Code's own
  patterns). All 55 of VS Code's line-operation cases are ported, and its
  sort-lines and trim-whitespace tests.
- Enter, Tab and indenting lines by the language's rules at every cursor,
  as VS Code applies them: on-enter rules, brackets and indentation
  rules, read with the brackets in strings, comments and regexes left
  out; `Options::auto_indent` (`AutoIndent`). 31 of VS Code's cases for
  them are ported, and the last two of its `ShiftCommand` tests.
- Moved lines, and the line they pass, re-indented by the language's rules
  (`MoveLinesUp`, `MoveLinesDown`). The last 5 of VS Code's move-lines
  tests are ported.
- Typing by the language's rules at every cursor, as VS Code does: pairs
  closed (`AutoClosing`), typed over and deleted (`AutoClosed`),
  selections surrounded (`AutoSurround`), closing brackets lined up with
  their openings, and lines indented as they're typed. 63 of VS Code's
  cases are ported.
- Plain text has VS Code's brackets and surrounding pairs, so Enter after
  `{` indents there too.
- What a line's text is (code, comment, string) is found about twelve
  times faster, and so are its brackets.
- Comments at every cursor, as VS Code's: `ToggleLineComment`,
  `AddLineComment`, `RemoveLineComment` and `ToggleBlockComment`, with
  `Options::comment_space` and `comment_skips_blank_lines`. 48 of the 51
  tests of VS Code's comment commands are ported.
- For a protocol: commands by VS Code's IDs (`Command::from_id`,
  `Command::ids`), the edits made, in UTF-16, for a view to follow
  (`Document::keep_edits`, `take_edits`, `Edited`), and another language
  for the same text and history (`Editor::set_language`).
- What the mouse does, as VS Code's commands: `CreateCursor`,
  `LastCursorMoveToSelect`, `WordSelect`, `LastCursorWordSelect`,
  `LineSelect` and `LastCursorLineSelect`. A word or a line selected first
  stays whole as the selection is extended. 7 of VS Code's cases are
  ported.
- Lines folded away are passed over by the moves up and down
  (`Editor::set_hidden`). VS Code's 8 "foldedLine" cases are ported.
- `Options::read_only`: no command edits or undoes (`Command::edits`).
- `Document::tokens`: a line in pieces, each with its `Role` (keyword,
  string, function, …), for a view with a palette of its own.

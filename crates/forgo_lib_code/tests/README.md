# forgo_lib_code tests

The tests are beside the code, in `src/`. They use the highlighter's
built-in languages (the default `languages` feature).

| Test | Checks |
|---|---|
| `document.rs`: `lines_and_text`, `edits_as_whole_texts` | random edits (line breaks, `\r\n`, characters of several bytes) each the same as the whole text edited and highlighted afresh, line by line, after every step and with lines painted in between |
| `document.rs`: `edits_highlight_what_changed` | an edit highlights its lines again, and those after only until one ends as before; the lines whose highlighting changed are the ones reported |
| `document.rs`: `brackets_and_their_depths`, `folding_by_indentation_and_markers` | brackets as VS Code colours and matches them (not in strings or comments, depths across lines); folding ranges by indentation and by a language's markers |
| `tests/editing.rs` | VS Code's editing rules in its own languages: pairs closed as typed and typed over, Python's prefixed strings, selections wrapped, Backspace between a pair, Enter with on-enter rules and brackets, line comments toggled |
| `outline.rs` | outlines of TypeScript, Rust and Markdown: kinds, names, nesting and the lines each spans; `use` paths and macro calls left out |
| `tests/vscode/` | VS Code's editor tests, ported case by case with VS Code's helpers (`harness.rs`: 1-based places, UTF-16 columns, `[anchor -> head]`): "Editor Controller - Cursor" (`cursor.rs`), the cursor-move command and blank-line suites (`cursor_move.rs`), "Undo stops" (`undo_stops.rs`), "Editor Controller"'s editing without a language (`editing.rs`), its Enter, Tab and typing by a language's rules (`indentation.rs`, `pairs.rs`), the word operations (`words.rs`, with VS Code's `|` stop markers), the multi-cursor commands (`multicursor.rs`), indenting and outdenting (`shift_command.rs`), selecting with the mouse (`mouse.rs`), comments (`comments.rs`), copying, duplicating and moving lines (`copy_lines.rs`, `move_lines.rs`), sorting (`sort_lines.rs`), trimming whitespace (`trim_trailing_whitespace.rs`), and the line operations (`lines.rs`); which cases are left out, and why, is in COMPLIANCE.md |
| doctests | README and API docs |

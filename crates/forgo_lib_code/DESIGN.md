# forgo_lib_code: design

How the editor core works. This file describes the current design; the
dated decisions that led to it are at the end.

## Many selections and VS Code's commands

An editor holds a document, its cursors and its undo history. It runs VS
Code's editing commands by their command IDs (`type`, `deleteLeft`,
`cursorDown`, `editor.action.addSelectionToNextFindMatch`), the same way
at every cursor. VS Code's own tests are the specification. They were read
from VS Code 1.150.0 (`src/vs/editor/common/cursor/`,
`contrib/multicursor`, `contrib/linesOperations`, `contrib/wordOperations`)
and are ported case by case.

### Layers

| Crate | Holds |
|---|---|
| `forgo_lib_text` | The language-free parts. `Text`. Characters as VS Code steps over them: grapheme clusters by VS Code's table and rules, a left delete by code point or emoji component. Visible columns: tabs, full-width characters and emoji. Word classes under `wordSeparators`. `Selection`, `Cursor` (a selection and the column it wants to return to), and `Cursors` (VS Code's `CursorCollection`). Edits made as one batch, with positions carried through them, and the undo `History`. |
| `forgo_lib_code` | `Editor`: a `Document` (highlighting, brackets, folding, outline, the language's editing rules) with `Cursors` and a `History`. The commands themselves, and a `Command` named as VS Code names it, for the wasm protocol. |

### Rules taken from VS Code

- **Cursors** are kept in the order they were added, the primary first;
  they are never sorted. After every command, overlapping cursors merge.
  Touching ones merge only when one is empty. The cursor added earlier
  survives, so the primary always does. The merged selection points the
  way the most recently added cursor pointed.
- **One command, one batch.** Each cursor gives its edits. They are sorted
  and checked for overlap; when two cursors' edits overlap, the later
  cursor's edits are dropped, with that cursor. The rest are made at once,
  as one undo step. Each cursor then finds its new place from where its
  own edits ended up.
- **Undo steps** follow VS Code's rules:
  - any cursor move ends a step;
  - a run of typed characters is one step;
  - a space typed after a word starts a new step, which the next word
    joins;
  - deleting starts a step, and so does switching between deleting left
    and deleting right;
  - paste, cut and every line command are steps of their own.

  Undo puts back every cursor as it was before the step, and redo as it
  was after.
- **Moving.**
  - Left and Right step by grapheme; with a selection, they collapse it to
    its start or end.
  - Home, End and the word moves act from the caret. Home toggles between
    the first non-blank character and the line start.
  - Up and Down keep the visible column the cursor wants, across short
    lines and tabs.
  - Backspace deletes a code point, or a whole emoji with its modifiers.
- **Cmd+D** (`editor.action.addSelectionToNextFindMatch`):
  - With an empty caret, it first selects the word there, then finds that
    word whole and case-sensitive.
  - With a selection, it finds the selected text anywhere, ignoring case.
  - It searches from the selection added last, wraps around, and does
    nothing once every occurrence is selected.
- **Escape** with several cursors keeps only the primary, selection and
  all; the next Escape collapses it.

### Where we differ from VS Code

Our principle is VS Code's behaviour, with its tests as the specification.
Some of VS Code's behaviours are accidents that no test covers. We do what
was evidently meant, and list each in `COMPLIANCE.md`. The larger ones:

- After a batch, a cursor whose own command made no edit keeps its old
  position in VS Code, even when other cursors' edits moved the text under
  it. Here, its position moves with the text.
- Moving lines with cursors on adjacent lines makes overlapping edits, and
  VS Code drops all but one cursor. Here, the lines move as one block.
- Two cursors on one line, indenting it, indent it twice in VS Code, or
  lose the later cursor. Here it is indented once, and both stay.

### Coordinates

A `Position` is a line and a byte, from 0. The wasm protocol speaks UTF-16
columns, as JavaScript does. The test harness reads VS Code's 1-based UTF-16
places (`[1,1 -> 1,5]`, as VS Code's `assertCursor` prints them), so
ported cases read as they do in VS Code.

### Steps

1. **`forgo_lib_text`**: characters, visible columns and words as VS Code
   has them; cursors and merging; edit batches; undo history.
2. **`Editor`**:
   - the cursor moves and undo (done). Ported: VS Code's cursor and
     cursor-move tests;
   - typing, deleting, cutting and pasting at every cursor (done). Ported:
     VS Code's undo-stop tests and its editing tests that need no
     language;
   - the word moves and deletes (done). Ported: VS Code's
     word-operation tests.
3. **Many cursors** (done): Cmd+D and its relatives, select all
   occurrences, cursors above and below and at lines' ends, column
   selection, Escape. Ported: VS Code's multicursor tests.
4. **Lines**:
   - Tab, Shift+Tab and indenting lines (done). Ported: VS Code's
     `ShiftCommand` tests and its Tab cases;
   - copy, duplicate, move, delete, insert and join lines, transpose,
     and delete to a line's start or end (done). Ported: VS Code's
     copy-lines and move-lines tests, and its line-operation tests for
     these;
   - sort, reverse, remove duplicates, trim trailing whitespace and change
     case (done). Ported: the rest of the line-operation tests, and VS
     Code's sort-lines and trim-whitespace tests.
5. **The language's rules at every cursor** (see below):
   - the rules' sources, and indentation (done): Enter by on-enter and
     indentation rules, Tab's indentation for a blank line, the shift
     command's lines out of line;
   - moved lines re-indented (done);
   - pairs: closing, typing over, surrounding, deleting a pair, electric
     characters and indenting as one types, with VS Code's all-or-nothing
     rule across cursors (done);
   - comments: toggling line and block comments (done).

   Ported: the tests that need a language configuration.
6. **The protocol**:
   - `Engine` in `forgo_lib_code_wasm` (done): `command(id, args)` by VS
     Code's IDs, with the arguments and the options as JSON under VS
     Code's names. After a command the page asks for the edits made, the
     lines to paint again and the selections;
   - the mouse's commands, and moves over folded lines (done);
   - the page's editor moved onto it, with every cursor drawn, its own undo
     and selection code dropped (done).

### The language's rules

VS Code's editing rules for a language come from two places. An
`Editor` takes both from its document's `Language`:

- **The configuration**, VS Code's `language-configuration.json`
  (`forgo_lib_languages::Configuration`): brackets, pairs to close and to
  surround with, where pairs close, on-enter rules, indentation rules and
  comments. `Language::with_configuration` gives a language another one.
  That's how VS Code's tests, ported, register languages of their own,
  and how an embedder brings a language the registry doesn't have.
- **What each part of a line is:** code, a comment, a string or a regex
  (VS Code's `StandardTokenType`). It comes from the highlighting: the
  grammar's scope names, classed as vscode-textmate classes them. VS
  Code's tests use small tokenizers of their own. The ported tests use the
  same ones written as TextMate grammars (`Grammars::add_json`).

Rules that read a line read it as VS Code's `IndentationLineProcessor`
does: with the brackets inside strings, comments and regexes taken out.
`Options::auto_indent` is VS Code's `editor.autoIndent`: none, keep,
brackets, advanced, or full (the default).

A rule that changes what typing does applies only when it applies at
every cursor (VS Code's interceptors in `cursorTypeOperations.ts`).
Otherwise every cursor types plainly.

The single-cursor functions on `Document` (`typing`, `enter`,
`backspace`, `toggle_line_comment`) serve the page's editor until it moves
onto the protocol (step 6). Then the `Editor`'s commands replace them.

## Decisions

- **2026-12-17.**
  - The cursor model follows VS Code's `CursorCollection` and command
    executor.
  - Positions stay in bytes, with UTF-16 at the boundary.
  - VS Code's tests are ported as conformance.
  - The three accidental behaviours above are fixed, and listed.

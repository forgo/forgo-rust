# Compliance

forgo_lib_text keeps cursors, characters and undo as VS Code's editor does
(release 1.150.0). Where VS Code has tests, they are ported. Where it
doesn't, the code is followed rule by rule, and each rule is cited below.

| Check | Inputs | Result |
|---|---|---|
| VS Code's `cursorColumns.test.ts` | its cases for visible columns from columns, columns from visible columns, and the tab stops before and after | all pass; the 2 cases with a column inside a surrogate pair are left out, as a byte column can't be there |
| VS Code's `strings.test.ts`, `getGraphemeBreakType` | its case | passes |
| Clusters | combining accents, `\r\n`, emoji joined with ZWJ, flags, skin tones, Hangul jamo, Thai's spacing marks | stepped over whole, forwards and backwards alike |
| Batches | 500 random batches of edits at up to 6 cursors (line breaks, characters of 2 and 4 bytes), touching where they meet | the same as each edit made on the whole string; each edit's text where it says; the inverse puts the text back |
| Undo | 100 random runs of 20 edits in random steps | undone to the start, the text at the end of every step; redone, the text at the end |
| Tracked ranges | 3,000 random ranges, each with one of the four stickinesses, through random batches at up to 4 cursors | where VS Code's `nodeAcceptEdit`, as written, puts them on offsets |

## Characters (`chars`)

- **Grapheme clusters** come from VS Code's own table (`strings.ts`,
  `getGraphemeBreakRawData`: 1,878 ranges, made into `src/chars/graphemes.rs`
  by `scripts/graphemes.py`) and its rules (`breakBetweenGraphemeBreakType`).
  Those rules are Unicode's, except that GB11 and GB12/13 look at the pair
  alone. So a run of regional indicators is one cluster, as it is in VS
  Code.
- **Backspace** (`left_delete_offset`) is `getLeftDeleteOffset`. It deletes
  an emoji with its modifiers (skin tones, U+FE0F, a keycap) and the joiner
  before it. Otherwise it deletes one code point, not a whole cluster.
- **Visible columns** are `CursorColumns`. Each cluster counts by its first
  character: a tab goes to the next stop, full-width characters and emoji
  take 2 columns, anything else 1. `isFullWidthCharacter` and
  `isEmojiImprecise` are copied range for range.

## Cursors (`Cursors`)

`CursorCollection`, rule for rule:
- the primary comes first, then the rest in the order they were added,
  never sorted;
- `set` counts cursors beyond those there were as added, the last one last;
- `normalize` sorts by start, then end. A pair merges when the next starts
  before the first ends, or where it ends if either is a caret. The cursor
  added earlier wins, with both ranges. The merged range points as the
  cursor added last pointed, else as the winner pointed. A merged cursor
  wants no other column. Merges cascade.

## Batches (`Batch`)

VS Code's `CommandExecutor` and `PieceTreeTextBuffer.applyEdits`:
- edits that replace nothing with nothing are left out;
- by their ends, last first, an edit that starts before the next one ends
  makes the later cursor of the two lose all its edits. If the first
  cursor would lose, nothing is made;
- the rest are made from the last to the first. Two at one place go in in
  the order they were pushed;
- each edit's new range is worked out as `_getInverseEditRanges` does.
  The inverse batch puts back what each edit replaced.

`Applied::carry` carries a place through the edits, as VS Code's markers
are carried (`intervalTree.ts`, `nodeAcceptEdit`): a place at a
replacement's start stays at its start, and one at its end goes to the new
end. Where text is put in at the place, it is left before or after it, as
asked. A place inside a replacement goes to its start or its end, where VS
Code keeps its offset into the new text up to the new text's length.

`Applied::track` is `nodeAcceptEdit` itself, for a range's two ends:
- each edit is taken from the last to the first, as the model makes them;
- a place before an edit stays, and one after it moves with the text;
- a place at the start of text replaced stays;
- a place inside the replaced text keeps its offset into the new text, in
  UTF-16 code units, up to the length the two texts share;
- past that, it goes to the new text's end;
- at a place where text is put in, or at the end of the shared length
  when the new text is longer, it stays before the new text or goes past
  it, as `Stickiness` says for that end.

A range whose start passes its end is closed up at the start.

## Undo (`History`)

`EditStack`: a batch joins the step being made until `stop`, which is VS
Code's `pushStackElement`. Undo puts back each batch's text, last first,
and gives the selections from before the step. Redo does the edits again
and gives the selections from after it. A new edit after an undo drops what
was undone. Which commands end a step is the editor's to decide
([forgo_lib_code](../forgo_lib_code)).

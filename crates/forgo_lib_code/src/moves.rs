//! Where VS Code's cursor moves go (`cursorMoveOperations.ts`,
//! `cursorMoveCommands.ts`): by character (grapheme cluster), up and down
//! keeping the visible column a cursor wants, to a line's ends, to the
//! text's ends.

use forgo_lib_text::chars::{column_from_visible, next_char_len, prev_char_len, visible_column};
use forgo_lib_text::{Cursor, Position, Text};

/// The place before `p`: a character to the left, or the end of the line
/// above.
pub(crate) fn left(text: &Text, p: Position) -> Position {
    if p.column > 0 {
        let line = text.line(p.line);
        Position::new(p.line, p.column - prev_char_len(line, p.column))
    } else if p.line > 0 {
        Position::new(p.line - 1, text.line(p.line - 1).len())
    } else {
        p
    }
}

/// The place after `p`: a character to the right, or the start of the line
/// below.
pub(crate) fn right(text: &Text, p: Position) -> Position {
    let line = text.line(p.line);
    if p.column < line.len() {
        Position::new(p.line, p.column + next_char_len(line, p.column))
    } else if p.line + 1 < text.line_count() {
        Position::new(p.line + 1, 0)
    } else {
        p
    }
}

/// The end of the text.
pub(crate) fn end_of_text(text: &Text) -> Position {
    let last = text.line_count() - 1;
    Position::new(last, text.line(last).len())
}

/// `p` made a place in `text`, as VS Code validates one: a line past the
/// last is the end of the text, a column past its line's end the end, one
/// inside a character the character's start.
pub(crate) fn valid(text: &Text, p: Position) -> Position {
    if p.line >= text.line_count() {
        return end_of_text(text);
    }
    let line = text.line(p.line);
    let mut column = p.column.min(line.len());
    while !line.is_char_boundary(column) {
        column -= 1;
    }
    Position::new(p.line, column)
}

/// The lines shown, as rows: those not folded away.
#[derive(Clone, Copy)]
pub(crate) struct Rows<'a> {
    pub text: &'a Text,
    /// Ranges of hidden lines, first and last, in order and apart.
    pub hidden: &'a [(usize, usize)],
}

impl Rows<'_> {
    /// The row line `line` is on; of a hidden line, the row it's folded
    /// into (the one above).
    pub(crate) fn row(&self, line: usize) -> usize {
        let mut gone = 0;
        for &(first, last) in self.hidden {
            if line < first {
                break;
            }
            if line <= last {
                return (first - gone).saturating_sub(1);
            }
            gone += last - first + 1;
        }
        line - gone
    }

    /// The line on row `row`: the last one shown, past them all.
    pub(crate) fn line(&self, row: usize) -> usize {
        let mut line = row;
        for &(first, last) in self.hidden {
            if line < first {
                break;
            }
            line += last - first + 1;
        }
        let last = self.text.line_count() - 1;
        if line <= last {
            return line;
        }
        // The text's last lines may be hidden.
        let tail = self.hidden.iter().rev().find(|h| h.0 <= last);
        match tail {
            Some(&(first, end)) if end >= last => first.saturating_sub(1),
            _ => last,
        }
    }

    pub(crate) fn is_hidden(&self, line: usize) -> bool {
        self.hidden.iter().any(|h| h.0 <= line && line <= h.1)
    }
}

/// VS Code's `MoveOperations.vertical`: `count` rows up (`up`) or down
/// from `p`, keeping visible column `visible(p) + leftover`; past the first
/// or last line, to its start or end (`edge_moves`), or at most `p`'s
/// column. The place, and the leftover it now wants.
pub(crate) fn vertical(
    rows: Rows<'_>,
    p: Position,
    leftover: usize,
    count: usize,
    up: bool,
    edge_moves: bool,
    tab_size: usize,
) -> (Position, usize) {
    let text = rows.text;
    let want = visible_column(text.line(p.line), p.column, tab_size) + leftover;
    let last = rows.line(usize::MAX / 2);
    let (row, last_row) = (rows.row(p.line), rows.row(last));
    let was_at_edge = if up {
        p == Position::new(0, 0)
    } else {
        p == Position::new(last, text.line(last).len())
    };
    let at = if up && count > row {
        let column = if edge_moves {
            0
        } else {
            p.column.min(text.line(0).len())
        };
        Position::new(0, column)
    } else if !up && row + count > last_row {
        let len = text.line(last).len();
        let column = if edge_moves { len } else { p.column.min(len) };
        valid(text, Position::new(last, column))
    } else {
        let line = rows.line(if up { row - count } else { row + count });
        Position::new(line, column_from_visible(text.line(line), want, tab_size))
    };
    let leftover = if was_at_edge {
        0
    } else {
        want.saturating_sub(visible_column(text.line(at.line), at.column, tab_size))
    };
    (at, leftover)
}

/// The column of line `line`'s first character that isn't a space or a
/// tab; 0 when there's none.
pub(crate) fn first_non_blank(text: &Text, line: usize) -> usize {
    let l = text.line(line);
    let blank = l.len() - l.trim_start_matches([' ', '\t']).len();
    if blank == l.len() { 0 } else { blank }
}

/// `cursor` with its head at `head`: selecting from its anchor, or a caret
/// there; wanting `leftover` more columns.
pub(crate) fn moved(cursor: Cursor, head: Position, select: bool, leftover: usize) -> Cursor {
    if select {
        Cursor {
            leftover,
            ..cursor.extended(head)
        }
    } else {
        Cursor {
            leftover,
            anchor_leftover: leftover,
            ..Cursor::caret(head)
        }
    }
}

/// The byte of `line` at UTF-16 column `units` (clipped to the line), a
/// column inside a character going to its start, or with `after` its end
/// (VS Code's `normalizePosition`).
pub(crate) fn at_utf16(line: &str, units: usize, after: bool) -> usize {
    let mut count = 0;
    for (i, c) in line.char_indices() {
        if count >= units {
            return i;
        }
        count += c.len_utf16();
        if count > units {
            return if after { i + c.len_utf8() } else { i };
        }
    }
    line.len()
}

/// The UTF-16 length of `line`.
pub(crate) fn len_utf16(line: &str) -> usize {
    line.encode_utf16().count()
}

/// VS Code's `moveLeft` by `count` columns: `count - 1` UTF-16 columns
/// left, clipped to the line, then a character left.
pub(crate) fn left_by(text: &Text, p: Position, count: usize) -> Position {
    let line = text.line(p.line);
    let units = len_utf16(&line[..p.column]).saturating_sub(count.saturating_sub(1));
    left(text, Position::new(p.line, at_utf16(line, units, false)))
}

/// VS Code's `moveRight` by `count` columns.
pub(crate) fn right_by(text: &Text, p: Position, count: usize) -> Position {
    let line = text.line(p.line);
    let units = (len_utf16(&line[..p.column]) + count.saturating_sub(1)).min(len_utf16(line));
    right(text, Position::new(p.line, at_utf16(line, units, true)))
}

/// Whether line `line` is empty or only spaces and tabs.
pub(crate) fn is_blank(text: &Text, line: usize) -> bool {
    text.line(line).trim_start_matches([' ', '\t']).is_empty()
}

/// The column after line `line`'s last character that isn't a space or a
/// tab; 0 when there's none (VS Code's `getLineLastNonWhitespaceColumn`).
pub(crate) fn after_last_non_blank(text: &Text, line: usize) -> usize {
    text.line(line).trim_end_matches([' ', '\t']).len()
}

/// Whether `c` is whitespace as JavaScript's `\s` has it.
pub(crate) fn is_js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

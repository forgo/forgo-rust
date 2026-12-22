//! What the mouse does (`coreCommands.ts`, `CursorMoveCommands.word` and
//! `line`, `WordOperations.word`): cursors added and taken away by a click,
//! words and lines selected and extended whole.

use crate::Editor;
use crate::moves;
use crate::words::{self, Kind, Word};
use forgo_lib_text::{Cursor, Position, Whole};

impl Editor<'_> {
    /// Only `cursor`.
    pub(crate) fn one_cursor(&mut self, cursor: Cursor) -> bool {
        self.history.stop();
        self.cursors.set(vec![cursor]);
        false
    }

    /// The cursor added last (the primary, when none was) made what `f`
    /// makes of it.
    pub(crate) fn last_cursor(&mut self, f: impl Fn(&Self, Cursor) -> Cursor) -> bool {
        let last = self.cursors.last_added().unwrap_or(0);
        let mut all = self.cursors.all().to_vec();
        all[last] = f(self, all[last]);
        self.history.stop();
        self.cursors.set(all);
        false
    }

    /// `cursor` extended to `position`: by words or lines if it started as
    /// one (VS Code's `CursorMoveCommands.moveTo`).
    pub(crate) fn extended_to(&self, cursor: Cursor, position: Position) -> Cursor {
        match cursor.origin.map(|o| o.of) {
            Some(Whole::Word) => self.word_select(cursor, position, true),
            Some(Whole::Line) => self.line_select(cursor, position, true),
            None => cursor.extended(moves::valid(self.text(), position)),
        }
    }

    /// A cursor at `position`, or its whole line; or the first cursor there
    /// already taken away, unless it's the only one.
    pub(crate) fn create_cursor(&mut self, position: Position, whole_line: bool) -> bool {
        let new = if whole_line {
            self.line_select(*self.cursors.primary(), position, false)
        } else {
            Cursor::caret(moves::valid(self.text(), position))
        };
        let mut all = self.cursors.all().to_vec();
        let there = |c: &Cursor| c.selection.contains(new.selection.head);
        match all.iter().position(there) {
            Some(i) if all.len() > 1 => {
                all.remove(i);
            }
            _ => all.push(new),
        }
        self.history.stop();
        self.cursors.set(all);
        false
    }

    /// The word at `position` (a word it touches, else a run of separators
    /// it's in, else the blanks between words), or with `drag`, `cursor`
    /// extended there: to the far end of a word it's inside, else just
    /// there.
    pub(crate) fn word_select(&self, cursor: Cursor, position: Position, drag: bool) -> Cursor {
        let text = self.text();
        let p = moves::valid(text, position);
        let line = text.line(p.line);
        let separators = &self.options.word_separators;
        let before = words::previous(line, p.column, separators);
        let after = words::next(line, p.column, separators);
        let place = |column| Position::new(p.line, column);
        if !drag {
            let touches = |w: &Word| {
                w.start <= p.column
                    && (p.column < w.end || w.kind == Kind::Regular && p.column == w.end)
            };
            let (start, end) = match before.filter(touches).or_else(|| after.filter(touches)) {
                Some(w) => (w.start, w.end),
                None => (
                    before.map_or(0, |w| w.end),
                    after.map_or(line.len(), |w| w.start),
                ),
            };
            return Cursor::whole(place(start), place(end), Whole::Word);
        }
        let inside = |w: &Word| w.kind == Kind::Regular && w.start < p.column && p.column < w.end;
        let (start, end) = match before.filter(inside).or_else(|| after.filter(inside)) {
            Some(w) => (place(w.start), place(w.end)),
            None => (p, p),
        };
        let anchor = cursor.selection.anchor;
        let (from, to) = cursor.origin.map_or((anchor, anchor), |o| (o.from, o.to));
        let first = |q: Position| from <= q && q <= to;
        // (The columns of what was selected first are on its own line, but
        // VS Code takes them on this one.)
        let head = if first(p) || (p <= from && first(start)) {
            place(to.column)
        } else if p <= from {
            start
        } else if first(end) {
            place(from.column)
        } else {
            end
        };
        cursor.extended(moves::valid(text, head))
    }

    /// The line at `position` with its break, or with `drag`, `cursor`
    /// extended to it. Lines folded into it are taken with it.
    pub(crate) fn line_select(&self, cursor: Cursor, position: Position, drag: bool) -> Cursor {
        let text = self.text();
        let rows = self.rows();
        let line = moves::valid(text, position).line;
        let next = rows.line(rows.row(line) + 1);
        let end = if next > line {
            Position::new(next, 0)
        } else {
            moves::end_of_text(text)
        };
        if !drag {
            return Cursor::whole(Position::new(line, 0), end, Whole::Line);
        }
        let anchor = cursor.selection.anchor;
        let (from, to) = cursor.origin.map_or((anchor, anchor), |o| (o.from, o.to));
        cursor.extended(if line < from.line {
            Position::new(line, 0)
        } else if line > from.line {
            end
        } else {
            to
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{Command, Editor, Language, Position, Selection};

    fn p(line: usize, column: usize) -> Position {
        Position::new(line, column)
    }

    fn sel(a: (usize, usize), h: (usize, usize)) -> Selection {
        Selection::new(p(a.0, a.1), p(h.0, h.1))
    }

    fn editor(text: &str) -> Editor<'static> {
        Editor::new(Language::plain_text(), text)
    }

    #[test]
    fn cursors_by_clicks() {
        let mut e = editor("one two\nthree\nfour");
        let click = |e: &mut Editor, line, column| {
            e.run(Command::CreateCursor {
                position: p(line, column),
                whole_line: false,
            });
        };
        click(&mut e, 1, 2);
        click(&mut e, 2, 1);
        let caret = |l, c| Selection::caret(p(l, c));
        assert_eq!(e.selections(), [caret(0, 0), caret(1, 2), caret(2, 1)]);
        // The one added last, dragged.
        e.run(Command::LastCursorMoveToSelect { position: p(2, 3) });
        assert_eq!(e.selections()[2], sel((2, 1), (2, 3)));
        // A click in a cursor takes it away, but not the last one.
        click(&mut e, 2, 2);
        click(&mut e, 0, 0);
        assert_eq!(e.selections(), [caret(1, 2)]);
        click(&mut e, 1, 2);
        assert_eq!(e.selections(), [caret(1, 2)]);
        // A word, extended since it's a selection.
        click(&mut e, 0, 1);
        e.run(Command::LastCursorWordSelect { position: p(0, 1) });
        e.run(Command::LastCursorWordSelect { position: p(0, 5) });
        assert_eq!(e.selections(), [caret(1, 2), sel((0, 0), (0, 7))]);
        e.run(Command::CreateCursor {
            position: p(2, 2),
            whole_line: true,
        });
        assert_eq!(e.selections()[2], sel((2, 0), (2, 4)));
    }

    #[test]
    fn a_word_or_line_stays_whole() {
        let mut e = editor("one two three\nfour\nfive");
        let word = |position, drag| Command::WordSelect { position, drag };
        e.run(word(p(0, 5), false));
        assert_eq!(e.selections(), [sel((0, 4), (0, 7))]);
        e.run(word(p(0, 1), true));
        assert_eq!(e.selections(), [sel((0, 7), (0, 0))]);
        e.run(word(p(0, 9), true));
        assert_eq!(e.selections(), [sel((0, 4), (0, 13))]);
        // By keyboard too.
        e.run(word(p(0, 5), false));
        e.run(Command::Home { select: true });
        assert_eq!(e.selections(), [sel((0, 7), (0, 0))]);
        e.run(Command::End { select: true });
        assert_eq!(e.selections(), [sel((0, 4), (0, 13))]);
        let line = |line, drag| Command::LineSelect {
            position: p(line, 2),
            drag,
        };
        e.run(line(1, false));
        assert_eq!(e.selections(), [sel((1, 0), (2, 0))]);
        e.run(line(0, true));
        assert_eq!(e.selections(), [sel((2, 0), (0, 0))]);
        e.run(line(2, true));
        assert_eq!(e.selections(), [sel((1, 0), (2, 4))]);
        e.run(line(1, true));
        assert_eq!(e.selections(), [sel((1, 0), (2, 0))]);
    }

    #[test]
    fn hidden_lines_are_passed_over() {
        let mut e = editor("abc\n1\n2\nabcd\n3\n4");
        e.set_hidden(vec![(4, 5), (2, 2), (1, 1)]);
        e.set_selections(&[Selection::caret(p(0, 3))]);
        e.run(Command::InsertCursorBelow);
        assert_eq!(e.selections()[1], Selection::caret(p(3, 3)));
        e.run(Command::RemoveSecondaryCursors);
        e.run(Command::Down { select: false });
        assert_eq!(e.selections(), [Selection::caret(p(3, 3))]);
        // Past the last line shown: its end.
        e.run(Command::Down { select: false });
        assert_eq!(e.selections(), [Selection::caret(p(3, 4))]);
        e.run(Command::Up { select: false });
        assert_eq!(e.selections(), [Selection::caret(p(0, 3))]);
        // A folded line's number: what's folded into it too.
        e.run(Command::LineSelect {
            position: p(0, 0),
            drag: false,
        });
        assert_eq!(e.selections(), [sel((0, 0), (3, 0))]);
        e.run(Command::ColumnSelect {
            line: 0,
            column: 1,
            extend: false,
        });
        e.run(Command::ColumnSelect {
            line: 3,
            column: 2,
            extend: true,
        });
        assert_eq!(e.selections(), [sel((0, 1), (0, 2)), sel((3, 1), (3, 2))]);
        // From inside what's hidden.
        e.set_selections(&[Selection::caret(p(2, 0))]);
        e.run(Command::Down { select: false });
        assert_eq!(e.selections(), [Selection::caret(p(3, 0))]);
        // Ranges past the text.
        e.set_hidden(vec![(1, 2), (9, 12)]);
        e.run(Command::PageDown { select: false });
        assert_eq!(e.selections(), [Selection::caret(p(5, 1))]);
    }
}

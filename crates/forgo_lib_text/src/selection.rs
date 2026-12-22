//! [`Selection`], [`Cursor`] and [`Cursors`]: an editor's cursors, kept and
//! merged as VS Code keeps them (`selection.ts`, `cursorCommon.ts`,
//! `cursorCollection.ts`).

use crate::Position;

/// A selection: from `anchor`, where it started, to `head`, where the caret
/// is. Empty when they're the same place (a caret).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Selection {
    /// Where it started: what selecting more keeps.
    pub anchor: Position,
    /// Where the caret is: what moving moves.
    pub head: Position,
}

impl Selection {
    /// From `anchor` to `head`.
    pub const fn new(anchor: Position, head: Position) -> Selection {
        Selection { anchor, head }
    }

    /// A caret at `at`.
    pub const fn caret(at: Position) -> Selection {
        Selection {
            anchor: at,
            head: at,
        }
    }

    /// From `start` to `end`, the head at the end, or at the start if
    /// `reversed`.
    pub fn spanning(start: Position, end: Position, reversed: bool) -> Selection {
        if reversed {
            Selection::new(end, start)
        } else {
            Selection::new(start, end)
        }
    }

    /// Whether it's a caret.
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Its first place.
    pub fn start(&self) -> Position {
        self.anchor.min(self.head)
    }

    /// Its last place.
    pub fn end(&self) -> Position {
        self.anchor.max(self.head)
    }

    /// Whether the caret is at its start (it was made from right to left).
    /// A caret isn't.
    pub fn is_reversed(&self) -> bool {
        self.head < self.anchor
    }

    /// Whether `p` is in it, its ends included.
    pub fn contains(&self, p: Position) -> bool {
        self.start() <= p && p <= self.end()
    }
}

/// A cursor: its selection, and how many visible columns past where it is
/// it wants to be (VS Code's leftover visible columns: moving up and down
/// past a shorter line, it comes back to its column on a longer one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cursor {
    /// Its selection.
    pub selection: Selection,
    /// The head's leftover visible columns.
    pub leftover: usize,
    /// The anchor's (for adding cursors above and below).
    pub anchor_leftover: usize,
    /// What was selected first, when that's a word or a line.
    pub origin: Option<Origin>,
}

/// What a selection started as (VS Code's `selectionStart` and its kind):
/// it stays whole as the selection is extended either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Origin {
    /// Where it starts.
    pub from: Position,
    /// Where it ends.
    pub to: Position,
    /// What it is.
    pub of: Whole,
}

/// What's selected whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Whole {
    /// A word (a double-click).
    Word,
    /// A line (a triple-click).
    Line,
}

impl Cursor {
    /// A cursor with `selection`, wanting no other column.
    pub const fn new(selection: Selection) -> Cursor {
        Cursor {
            selection,
            leftover: 0,
            anchor_leftover: 0,
            origin: None,
        }
    }

    /// A caret at `at`.
    pub const fn caret(at: Position) -> Cursor {
        Cursor::new(Selection::caret(at))
    }

    /// `from` to `to` selected at once, to stay whole when extended.
    pub const fn whole(from: Position, to: Position, of: Whole) -> Cursor {
        Cursor {
            origin: Some(Origin { from, to, of }),
            ..Cursor::new(Selection::new(from, to))
        }
    }

    /// Extended to `head`: from its anchor, or from the far end of what was
    /// selected first.
    pub fn extended(self, head: Position) -> Cursor {
        let anchor = match self.origin {
            Some(Origin { from, to, .. }) => {
                if head <= from {
                    to
                } else {
                    from
                }
            }
            None => self.selection.anchor,
        };
        Cursor {
            selection: Selection::new(anchor, head),
            leftover: 0,
            ..self
        }
    }
}

/// An editor's cursors, as VS Code's `CursorCollection` keeps them: in the
/// order they were added, the primary first, never sorted; overlapping
/// ones merged after every change ([`Cursors::normalize`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursors {
    list: Vec<Cursor>,
    /// The index of the cursor added last (0 when none was).
    last_added: usize,
}

impl Default for Cursors {
    /// One caret at the start.
    fn default() -> Cursors {
        Cursors::new(Cursor::default())
    }
}

impl Cursors {
    /// Just `primary`.
    pub fn new(primary: Cursor) -> Cursors {
        Cursors {
            list: vec![primary],
            last_added: 0,
        }
    }

    /// The primary cursor.
    pub fn primary(&self) -> &Cursor {
        &self.list[0]
    }

    /// Every cursor, the primary first, the others in the order they were
    /// added.
    pub fn all(&self) -> &[Cursor] {
        &self.list
    }

    /// Every cursor's selection, in the same order.
    pub fn selections(&self) -> Vec<Selection> {
        self.list.iter().map(|c| c.selection).collect()
    }

    /// The indices of the cursors in the text's order, by where their
    /// selections start, then end.
    pub fn order(&self) -> Vec<usize> {
        let place = |(i, c): (usize, &Cursor)| (c.selection.start(), c.selection.end(), i);
        let mut order: Vec<_> = self.list.iter().enumerate().map(place).collect();
        order.sort_unstable();
        order.into_iter().map(|(_, _, i)| i).collect()
    }

    /// The selections in the text's order.
    pub fn in_order(&self) -> Vec<Selection> {
        let order = self.order().into_iter();
        order.map(|i| self.list[i].selection).collect()
    }

    /// How many there are (at least one).
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Always false: there's always a primary.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The index of the cursor added last, if one was (VS Code's
    /// `getLastAddedCursorIndex`).
    pub fn last_added(&self) -> Option<usize> {
        (self.list.len() > 1 && self.last_added > 0).then_some(self.last_added)
    }

    /// Makes the cursors `cursors` (the first the primary), as VS Code's
    /// `setStates`: cursors beyond those there were count as added, the
    /// last of them last; then merges them. Nothing changes if `cursors`
    /// is empty.
    pub fn set(&mut self, cursors: Vec<Cursor>) {
        if cursors.is_empty() {
            return;
        }
        let before = self.list.len();
        if cursors.len() > before {
            self.last_added = cursors.len() - 1;
        } else {
            for removed in (cursors.len()..before).rev() {
                if self.last_added >= removed {
                    self.last_added -= 1;
                }
            }
        }
        self.list = cursors;
        self.normalize();
    }

    /// Makes the cursors carets or selections `selections`, wanting no
    /// other columns (VS Code's `setSelections`).
    pub fn set_selections(&mut self, selections: &[Selection]) {
        self.set(selections.iter().map(|&s| Cursor::new(s)).collect());
    }

    /// Adds `cursor` after the others, as the one added last; then merges.
    pub fn add(&mut self, cursor: Cursor) {
        self.list.push(cursor);
        self.last_added = self.list.len() - 1;
        self.normalize();
    }

    /// Keeps only the primary cursor, as it is (VS Code's Escape with many
    /// cursors).
    pub fn keep_primary(&mut self) {
        self.list.truncate(1);
        self.last_added = 0;
    }

    /// Merges cursors that overlap, as VS Code's `normalize`: in order of
    /// their starts, a cursor and the next merge if the next starts before
    /// the first ends, or where it ends when either is a caret. The one
    /// added earlier survives (the primary always does), with both ranges,
    /// pointing as the one added last pointed; and it wants no other
    /// column. Equal selections merge into the earlier cursor as it is.
    pub fn normalize(&mut self) {
        if self.list.len() == 1 {
            return;
        }
        // (index in `list`, selection), by start then end.
        let order = self.order().into_iter();
        let mut sorted: Vec<(usize, Selection)> =
            order.map(|i| (i, self.list[i].selection)).collect();
        let mut k = 0;
        while k + 1 < sorted.len() {
            let (current, next) = (sorted[k].1, sorted[k + 1].1);
            let merge = if current.is_empty() || next.is_empty() {
                next.start() <= current.end()
            } else {
                next.start() < current.end()
            };
            if !merge {
                k += 1;
                continue;
            }
            let (winner_k, loser_k) = if sorted[k].0 < sorted[k + 1].0 {
                (k, k + 1)
            } else {
                (k + 1, k)
            };
            let (winner, loser) = (sorted[winner_k].0, sorted[loser_k].0);
            let (won, lost) = (sorted[winner_k].1, sorted[loser_k].1);
            if won != lost {
                let start = won.start().min(lost.start());
                let end = won.end().max(lost.end());
                let reversed = if loser == self.last_added {
                    self.last_added = winner;
                    lost.is_reversed()
                } else {
                    won.is_reversed()
                };
                let merged = Selection::spanning(start, end, reversed);
                sorted[winner_k].1 = merged;
                self.list[winner] = Cursor::new(merged);
            }
            for s in &mut sorted {
                if s.0 > loser {
                    s.0 -= 1;
                }
            }
            self.list.remove(loser);
            if self.last_added >= loser {
                self.last_added -= 1;
            }
            sorted.remove(loser_k);
            // The merged cursor against its new neighbour.
            k = k.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(line: usize, column: usize) -> Position {
        Position::new(line, column)
    }

    fn sel(a: (usize, usize), h: (usize, usize)) -> Selection {
        Selection::new(p(a.0, a.1), p(h.0, h.1))
    }

    #[test]
    fn selections() {
        let s = sel((0, 5), (0, 2));
        assert!(s.is_reversed() && !s.is_empty());
        assert_eq!((s.start(), s.end()), (p(0, 2), p(0, 5)));
        assert!(s.contains(p(0, 2)) && s.contains(p(0, 5)) && !s.contains(p(0, 6)));
        assert!(!Selection::caret(p(1, 1)).is_reversed());
        assert_eq!(
            Selection::spanning(p(0, 1), p(0, 3), true),
            sel((0, 3), (0, 1))
        );
    }

    #[test]
    fn carets_touching_merge() {
        let mut c = Cursors::new(Cursor::caret(p(0, 3)));
        c.add(Cursor::caret(p(0, 3)));
        assert_eq!(c.selections(), [Selection::caret(p(0, 3))]);
        // A caret at a selection's end merges into it.
        let mut c = Cursors::new(Cursor::new(sel((0, 0), (0, 3))));
        c.add(Cursor::caret(p(0, 3)));
        assert_eq!(c.selections(), [sel((0, 0), (0, 3))]);
    }

    #[test]
    fn selections_touching_stay_apart() {
        let mut c = Cursors::new(Cursor::new(sel((0, 0), (0, 3))));
        c.add(Cursor::new(sel((0, 3), (0, 5))));
        assert_eq!(c.len(), 2);
        c.add(Cursor::new(sel((0, 4), (0, 8))));
        // The third overlaps the second: the second (added earlier) keeps
        // both, pointing as the third (added last) did.
        assert_eq!(c.selections(), [sel((0, 0), (0, 3)), sel((0, 3), (0, 8))]);
        assert_eq!(c.last_added(), Some(1));
    }

    #[test]
    fn the_primary_survives() {
        let mut c = Cursors::new(Cursor::new(sel((0, 6), (0, 4))));
        c.add(Cursor::new(sel((0, 2), (0, 5))));
        // The secondary (added last, left to right) merges into the primary.
        assert_eq!(c.selections(), [sel((0, 2), (0, 6))]);
        assert_eq!(c.last_added(), None);
        // Not added last: the survivor's direction stands.
        let mut c = Cursors::new(Cursor::new(sel((0, 6), (0, 4))));
        c.add(Cursor::caret(p(2, 0)));
        c.set(vec![
            Cursor::new(sel((0, 6), (0, 4))),
            Cursor::new(sel((0, 2), (0, 5))),
            Cursor::caret(p(2, 0)),
        ]);
        assert_eq!(
            c.selections(),
            [sel((0, 6), (0, 2)), Selection::caret(p(2, 0))]
        );
    }

    #[test]
    fn cascading_merges() {
        let mut c = Cursors::new(Cursor::caret(p(0, 0)));
        c.set(vec![
            Cursor::caret(p(0, 0)),
            Cursor::new(sel((0, 1), (0, 4))),
            Cursor::new(sel((0, 3), (0, 6))),
            Cursor::new(sel((0, 5), (0, 9))),
            Cursor::caret(p(1, 0)),
        ]);
        assert_eq!(
            c.selections(),
            [
                Selection::caret(p(0, 0)),
                sel((0, 1), (0, 9)),
                Selection::caret(p(1, 0))
            ]
        );
    }

    #[test]
    fn merging_forgets_columns() {
        let mut c = Cursors::new(Cursor {
            selection: sel((0, 0), (0, 4)),
            leftover: 3,
            ..Cursor::default()
        });
        c.add(Cursor::new(sel((0, 2), (0, 7))));
        assert_eq!(c.primary().leftover, 0);
        // An equal one: the survivor stays as it is.
        let mut c = Cursors::new(Cursor {
            selection: Selection::caret(p(0, 4)),
            leftover: 3,
            ..Cursor::default()
        });
        c.add(Cursor::caret(p(0, 4)));
        assert_eq!(c.primary().leftover, 3);
    }

    #[test]
    fn keeping_the_primary() {
        let mut c = Cursors::new(Cursor::new(sel((0, 0), (0, 2))));
        c.add(Cursor::caret(p(3, 0)));
        c.keep_primary();
        assert_eq!(c.selections(), [sel((0, 0), (0, 2))]);
        assert_eq!(c.last_added(), None);
    }
}

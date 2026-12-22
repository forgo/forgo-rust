//! [`History`]: edits to undo and redo, in steps, each putting the
//! selections back as they were (VS Code's `EditStack`).

use crate::Selection;
use crate::batch::{Applied, Editable};

/// A step: the batches it's made of, in order, and the selections before
/// and after it.
#[derive(Clone, Debug)]
struct Step {
    batches: Vec<Applied>,
    before: Vec<Selection>,
    after: Vec<Selection>,
}

/// Edits to undo and redo, in steps (VS Code's `EditStack`): each batch made
/// joins the step being made, until [`History::stop`] ends it. Undoing a
/// step puts back the selections from before it; redoing, those after.
///
/// ```
/// use forgo_lib_text::{Batch, History, Position, Selection, Text};
///
/// let mut text = Text::new("ab");
/// let mut history = History::new();
/// let caret = |c| vec![Selection::caret(Position::new(0, c))];
/// // Two characters typed: one step.
/// for (at, ch) in [(1, "x"), (2, "y")] {
///     let mut batch = Batch::new();
///     batch.push(0, Position::new(0, at), Position::new(0, at), ch);
///     let made = batch.apply(&mut text);
///     history.record(made, &caret(at), &caret(at + 1));
/// }
/// assert_eq!(text.to_string(), "axyb");
/// assert_eq!(history.undo(&mut text), Some(caret(1)));
/// assert_eq!(text.to_string(), "ab");
/// assert_eq!(history.redo(&mut text), Some(caret(3)));
/// assert_eq!(text.to_string(), "axyb");
/// ```
#[derive(Clone, Debug, Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
    /// Whether the last step done takes more batches.
    open: bool,
}

impl History {
    /// Nothing to undo or redo.
    pub fn new() -> History {
        History::default()
    }

    /// Records a batch made, with the selections before and after it: it
    /// joins the step being made, or starts one (from `before`). Nothing is
    /// recorded for a batch that edited nothing. Whatever was undone can't
    /// be redone after it.
    pub fn record(&mut self, made: Applied, before: &[Selection], after: &[Selection]) {
        if made.is_empty() {
            return;
        }
        self.undone.clear();
        match self.done.last_mut() {
            Some(step) if self.open => {
                step.batches.push(made);
                step.after = after.to_vec();
            }
            _ => {
                self.done.push(Step {
                    batches: vec![made],
                    before: before.to_vec(),
                    after: after.to_vec(),
                });
                self.open = true;
            }
        }
    }

    /// Ends the step being made: the next batch starts another (VS Code's
    /// `pushStackElement`).
    pub fn stop(&mut self) {
        self.open = false;
    }

    /// Whether there's a step to undo.
    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    /// Whether there's a step to redo.
    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Undoes the last step on `target`, giving the selections from before
    /// it; `None` if there's nothing to undo.
    pub fn undo(&mut self, target: &mut impl Editable) -> Option<Vec<Selection>> {
        let mut step = self.done.pop()?;
        self.open = false;
        let mut redo = Vec::with_capacity(step.batches.len());
        for made in step.batches.iter().rev() {
            redo.push(Applied::make(made.inverse(), target));
        }
        redo.reverse();
        step.batches = redo;
        let before = step.before.clone();
        self.undone.push(step);
        Some(before)
    }

    /// Redoes the last step undone on `target`, giving the selections from
    /// after it; `None` if there's nothing to redo.
    pub fn redo(&mut self, target: &mut impl Editable) -> Option<Vec<Selection>> {
        let mut step = self.undone.pop()?;
        self.open = false;
        // Each batch's record holds its undoing: its inverse does it again.
        let mut again = Vec::with_capacity(step.batches.len());
        for undoing in &step.batches {
            again.push(Applied::make(undoing.inverse(), target));
        }
        step.batches = again;
        let after = step.after.clone();
        self.done.push(step);
        Some(after)
    }

    /// The batches the last [`undo`](History::undo) made, in the order it
    /// made them, for carrying other places through them.
    pub fn undoing(&self) -> impl Iterator<Item = &Applied> {
        self.undone
            .last()
            .into_iter()
            .flat_map(|s| s.batches.iter().rev())
    }

    /// The batches the last [`redo`](History::redo) made, in the order it
    /// made them.
    pub fn redoing(&self) -> impl Iterator<Item = &Applied> {
        self.done.last().into_iter().flat_map(|s| s.batches.iter())
    }

    /// Forgets every step.
    pub fn clear(&mut self) {
        self.done.clear();
        self.undone.clear();
        self.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Batch, Position, Text};

    fn caret(line: usize, column: usize) -> Vec<Selection> {
        vec![Selection::caret(Position::new(line, column))]
    }

    fn insert(text: &mut Text, h: &mut History, at: (usize, usize), s: &str) {
        let p = Position::new(at.0, at.1);
        let mut b = Batch::new();
        b.push(0, p, p, s);
        let made = b.apply(text);
        let end = made.edits[0].inserted_end;
        h.record(made, &caret(at.0, at.1), &caret(end.line, end.column));
    }

    #[test]
    fn steps() {
        let mut t = Text::new("");
        let mut h = History::new();
        insert(&mut t, &mut h, (0, 0), "a");
        insert(&mut t, &mut h, (0, 1), "b");
        h.stop();
        insert(&mut t, &mut h, (0, 2), "\nc");
        assert_eq!(t.to_string(), "ab\nc");
        assert_eq!(h.undo(&mut t), Some(caret(0, 2)));
        assert_eq!(t.to_string(), "ab");
        assert_eq!(h.undo(&mut t), Some(caret(0, 0)));
        assert_eq!(t.to_string(), "");
        assert_eq!(h.undo(&mut t), None);
        assert_eq!(h.redo(&mut t), Some(caret(0, 2)));
        assert_eq!(h.redo(&mut t), Some(caret(1, 1)));
        assert_eq!(t.to_string(), "ab\nc");
        assert!(!h.can_redo());
        // Undo, then an edit: what was undone is gone.
        h.undo(&mut t);
        insert(&mut t, &mut h, (0, 2), "!");
        assert!(!h.can_redo());
        assert_eq!(t.to_string(), "ab!");
    }

    #[test]
    fn many_cursors_one_step() {
        let mut t = Text::new("a\nb\nc");
        let mut h = History::new();
        let before: Vec<Selection> = (0..3)
            .map(|l| Selection::caret(Position::new(l, 1)))
            .collect();
        let mut b = Batch::new();
        for l in 0..3 {
            b.push(l, Position::new(l, 1), Position::new(l, 1), "x");
        }
        let made = b.apply(&mut t);
        let after: Vec<Selection> = (0..3)
            .map(|l| Selection::caret(Position::new(l, 2)))
            .collect();
        h.record(made, &before, &after);
        assert_eq!(t.to_string(), "ax\nbx\ncx");
        assert_eq!(h.undo(&mut t), Some(before));
        assert_eq!(t.to_string(), "a\nb\nc");
        assert_eq!(h.redo(&mut t), Some(after));
        assert_eq!(t.to_string(), "ax\nbx\ncx");
    }

    /// Random edits in random steps, undone to the start and redone to the
    /// end: the text as it was at every step.
    #[test]
    fn random_undo_and_redo() {
        let pieces = ["", "a", "é", "\n", "xy\nz", "😀"];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for _ in 0..100 {
            let mut t = Text::new("ab\ncd");
            let mut h = History::new();
            let mut states = vec![t.to_string()];
            let mut pending = false;
            for _ in 0..20 {
                let whole = t.to_string();
                let places: Vec<usize> = (0..=whole.len())
                    .filter(|&i| whole.is_char_boundary(i))
                    .collect();
                let (mut x, mut y) = (places[next(places.len())], places[next(places.len())]);
                if x > y {
                    std::mem::swap(&mut x, &mut y);
                }
                let at = |i: usize| {
                    let line = whole[..i].matches('\n').count();
                    let s = whole[..i].rfind('\n').map_or(0, |s| s + 1);
                    Position::new(line, i - s)
                };
                let mut b = Batch::new();
                b.push(0, at(x), at(y), pieces[next(pieces.len())]);
                let made = b.apply(&mut t);
                // Whether the step being made has edits.
                pending |= !made.is_empty();
                h.record(made, &[], &[]);
                if next(3) == 0 {
                    h.stop();
                    if pending {
                        states.push(t.to_string());
                        pending = false;
                    }
                }
            }
            if pending {
                states.push(t.to_string());
            }
            let mut back = vec![t.to_string()];
            while h.undo(&mut t).is_some() {
                back.push(t.to_string());
            }
            back.reverse();
            assert_eq!(back, states);
            while h.redo(&mut t).is_some() {}
            assert_eq!(t.to_string(), *states.last().unwrap());
        }
    }
}

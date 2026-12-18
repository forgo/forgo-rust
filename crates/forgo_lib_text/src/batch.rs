//! [`Batch`]: edits from many cursors made at once, as VS Code's command
//! executor makes them (`cursor.ts`, `CommandExecutor`): overlapping
//! cursors' edits dropped, the rest made together, and where each one's
//! text ended up told back.

use crate::{Position, Text};

/// What edits are made to: a [`Text`], or something that keeps one (an
/// editor's document, which highlights what changed).
pub trait Editable {
    /// The text as it is.
    fn text(&self) -> &Text;
    /// Replaces `from`..`to` with `text`.
    fn replace(&mut self, from: Position, to: Position, text: &str);
}

impl Editable for Text {
    fn text(&self) -> &Text {
        self
    }

    fn replace(&mut self, from: Position, to: Position, text: &str) {
        self.edit(from, to, text);
    }
}

#[derive(Clone, Debug)]
struct Op {
    cursor: usize,
    /// The order it was pushed in.
    order: usize,
    from: Position,
    to: Position,
    text: String,
}

/// Edits from many cursors, to make at once: one command at every cursor
/// (VS Code's command executor).
///
/// ```
/// use forgo_lib_text::{Batch, Position, Text};
///
/// let mut text = Text::new("a b c");
/// let mut batch = Batch::new();
/// // Cursor 0 replaces `a`, cursor 1 inserts before `c`.
/// batch.push(0, Position::new(0, 0), Position::new(0, 1), "x");
/// batch.push(1, Position::new(0, 4), Position::new(0, 4), "y");
/// let made = batch.apply(&mut text);
/// assert_eq!(text.to_string(), "x b yc");
/// // Where cursor 1's text is now.
/// assert_eq!(made.edits_of(1)[0].inserted_end, Position::new(0, 5));
/// ```
#[derive(Clone, Debug, Default)]
pub struct Batch {
    ops: Vec<Op>,
}

/// An edit made: where its text is now, and what it replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    /// The cursor it was for.
    pub cursor: usize,
    /// Where it started, before (and still: edits before it are carried).
    pub inserted_start: Position,
    /// Where the text it put in ends now.
    pub inserted_end: Position,
    /// Where the replaced text ended, before any edit was made.
    pub replaced_end: Position,
    /// Where it started, before any edit was made.
    pub replaced_start: Position,
    /// The text it replaced.
    pub removed: String,
    /// The text it put in.
    pub inserted: String,
}

/// A batch made ([`Batch::apply`]).
#[derive(Clone, Debug, Default)]
pub struct Applied {
    /// The edits made, by where they were (two at one place in the order
    /// they were pushed).
    pub edits: Vec<Made>,
    /// The cursors whose edits were dropped, overlapping an earlier
    /// cursor's (ascending).
    pub dropped: Vec<usize>,
}

impl Batch {
    /// No edits yet.
    pub fn new() -> Batch {
        Batch::default()
    }

    /// Adds an edit for cursor `cursor`: `from`..`to` replaced with `text`.
    /// Nothing replaced with nothing is left out.
    pub fn push(&mut self, cursor: usize, from: Position, to: Position, text: impl Into<String>) {
        let text = text.into();
        if from == to && text.is_empty() {
            return;
        }
        let (from, to) = if to < from { (to, from) } else { (from, to) };
        let order = self.ops.len();
        self.ops.push(Op {
            cursor,
            order,
            from,
            to,
            text,
        });
    }

    /// Whether it has no edits.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Makes the edits on `target`, as VS Code does: where two cursors'
    /// edits overlap (touching is fine), all of the later cursor's are
    /// dropped; if the first cursor's would be, none is made. The rest are
    /// made together, each where it was given, two at the same place in
    /// the order they were pushed.
    ///
    /// # Panics
    ///
    /// If an edit is outside the text or not at characters' starts.
    pub fn apply(self, target: &mut impl Editable) -> Applied {
        let mut ops = self.ops;
        let dropped = drop_overlapping(&mut ops);
        if dropped.first() == Some(&0) {
            return Applied {
                edits: Vec::new(),
                dropped: Vec::new(),
            };
        }
        let edits = make(ops, target);
        Applied { edits, dropped }
    }
}

/// VS Code's `_getLoserCursorMap`: by their ends, last first; where an edit
/// starts before the next one ends, the later cursor of the two loses all
/// its edits.
fn drop_overlapping(ops: &mut Vec<Op>) -> Vec<usize> {
    ops.sort_by_key(|o| std::cmp::Reverse((o.to, o.from)));
    let mut losers = Vec::new();
    let mut i = 1;
    while i < ops.len() {
        let (prev, cur) = (&ops[i - 1], &ops[i]);
        if prev.from < cur.to {
            let loser = prev.cursor.max(cur.cursor);
            losers.push(loser);
            let mut j = 0;
            while j < ops.len() {
                if ops[j].cursor == loser {
                    ops.remove(j);
                    if j < i {
                        i -= 1;
                    }
                } else {
                    j += 1;
                }
            }
            // The pair at `i` again, as it is now.
            i = i.max(1);
            continue;
        }
        i += 1;
    }
    losers.sort_unstable();
    losers.dedup();
    losers
}

/// Makes `ops` (not overlapping) on `target`: where each one's text will be
/// worked out first, then the edits made from the last to the first.
fn make(mut ops: Vec<Op>, target: &mut impl Editable) -> Vec<Made> {
    ops.sort_by_key(|o| (o.to, o.from, o.order));
    let mut made = Vec::with_capacity(ops.len());
    // Where the last edit ended, before and now.
    let (mut before, mut now) = (Position::new(0, 0), Position::new(0, 0));
    let mut shift: isize = 0;
    for op in &ops {
        let start = carried(op.from, before, now, shift);
        let end = advance(start, &op.text);
        made.push(Made {
            cursor: op.cursor,
            inserted_start: start,
            inserted_end: end,
            replaced_start: op.from,
            replaced_end: op.to,
            removed: target.text().slice(op.from, op.to),
            inserted: op.text.clone(),
        });
        shift = end.line as isize - op.to.line as isize;
        before = op.to;
        now = end;
    }
    for op in ops.iter().rev() {
        target.replace(op.from, op.to, &op.text);
    }
    made
}

/// Where `p` (after every edit before it, the last ending at `before`, now
/// at `now`) is now.
fn carried(p: Position, before: Position, now: Position, shift: isize) -> Position {
    if p.line == before.line {
        Position::new(now.line, now.column + (p.column - before.column))
    } else {
        Position::new((p.line as isize + shift) as usize, p.column)
    }
}

/// Where `text` ends, put in at `at`.
fn advance(at: Position, text: &str) -> Position {
    match text.rfind('\n') {
        Some(i) => Position::new(at.line + text.matches('\n').count(), text.len() - i - 1),
        None => Position::new(at.line, at.column + text.len()),
    }
}

/// How a tracked range's ends move when text goes in right at them (VS
/// Code's `TrackedRangeStickiness`), for [`Applied::track`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stickiness {
    /// Text put in at either end goes inside the range.
    AlwaysGrows,
    /// Text put in at either end stays outside it.
    NeverGrows,
    /// Text put in at the start goes inside, at the end outside.
    GrowsBefore,
    /// Text put in at the end goes inside, at the start outside.
    GrowsAfter,
}

/// UTF-16 code units in `s`, as VS Code counts offsets.
fn units(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

impl Made {
    /// Where a range's end at `p` goes when this edit is made, `stays`
    /// before text put in right at it (VS Code's `nodeAcceptEdit`, for one
    /// end; offsets in UTF-16 code units as VS Code's).
    fn track(&self, p: Position, stays: bool) -> Position {
        let (from, to) = (self.replaced_start, self.replaced_end);
        let end = advance(from, &self.inserted);
        if p < from {
            return p;
        }
        if p > to {
            return carried(p, to, end, end.line as isize - to.line as isize);
        }
        // How far into the replaced text `p` is.
        let byte = if p.line == from.line {
            p.column - from.column
        } else {
            let breaks = self.removed.match_indices('\n').nth(p.line - from.line - 1);
            breaks.expect("a line the edit replaced").0 + 1 + p.column
        };
        let into = units(&self.removed[..byte]);
        let (removed, inserted) = (units(&self.removed), units(&self.inserted));
        let common = removed.min(inserted);
        // As far into the new text: the place ending `into` code units of
        // it (a character's start; not between `\r` and `\n`).
        let at = |into: usize| {
            let mut i = 0;
            let mut n = 0;
            for c in self.inserted.chars() {
                if n + c.len_utf16() > into {
                    break;
                }
                n += c.len_utf16();
                i += c.len_utf8();
            }
            if self.inserted[..i].ends_with('\r') && self.inserted[i..].starts_with('\n') {
                i -= 1;
            }
            advance(from, &self.inserted[..i])
        };
        if into == 0 {
            // At the start of text replaced it stays; at text put in, as
            // it sticks.
            if removed > 0 || stays { from } else { end }
        } else if into < common || (into == common && (removed > inserted || stays)) {
            // In the text both have, or at its end when the edit takes
            // text out or the end sticks.
            at(into)
        } else {
            end
        }
    }
}

impl Applied {
    /// Cursor `cursor`'s edits, by where they were.
    pub fn edits_of(&self, cursor: usize) -> Vec<&Made> {
        self.edits.iter().filter(|e| e.cursor == cursor).collect()
    }

    /// Whether nothing was edited.
    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    /// Where `p`, a place in the text before the edits, is now. A place an
    /// edit replaced, or where one put text in, goes to the edit's start,
    /// or with `after` to the end of what it put in.
    pub fn carry(&self, p: Position, after: bool) -> Position {
        let mut found: Option<Position> = None;
        let mut last: Option<&Made> = None;
        for e in &self.edits {
            if p < e.replaced_start {
                break;
            }
            if p > e.replaced_end {
                last = Some(e);
                found = None;
                continue;
            }
            found = Some(if e.replaced_start == e.replaced_end {
                // Text put in at `p`: before it, or after it.
                match found {
                    Some(f) if !after => f,
                    _ if after => e.inserted_end,
                    _ => e.inserted_start,
                }
            } else if p == e.replaced_start {
                found.unwrap_or(e.inserted_start)
            } else if p == e.replaced_end || after {
                e.inserted_end
            } else {
                e.inserted_start
            });
            last = Some(e);
        }
        if let Some(f) = found {
            return f;
        }
        match last {
            None => p,
            Some(e) => {
                let shift = e.inserted_end.line as isize - e.replaced_end.line as isize;
                carried(p, e.replaced_end, e.inserted_end, shift)
            }
        }
    }

    /// Where the range `start`..`end` of the text before the edits is now,
    /// as VS Code moves a tracked range (`intervalTree.ts`,
    /// `nodeAcceptEdit`). An end in text an edit replaced keeps its place
    /// in the new text, up to the length the two texts share, and goes to
    /// the new text's end past that. Text put in right at an end goes
    /// inside the range or outside, as `stickiness` says.
    ///
    /// ```
    /// use forgo_lib_text::{Batch, Position, Stickiness, Text};
    ///
    /// let mut text = Text::new("    x");
    /// let mut batch = Batch::new();
    /// batch.push(0, Position::new(0, 0), Position::new(0, 4), "\t");
    /// let made = batch.apply(&mut text);
    /// // A caret two spaces in is one character into the tab now.
    /// let at = Position::new(0, 2);
    /// let (start, _) = made.track(at, at, Stickiness::GrowsAfter);
    /// assert_eq!(start, Position::new(0, 1));
    /// ```
    pub fn track(
        &self,
        start: Position,
        end: Position,
        stickiness: Stickiness,
    ) -> (Position, Position) {
        use Stickiness::*;
        let start_stays = matches!(stickiness, AlwaysGrows | GrowsBefore);
        let end_stays = matches!(stickiness, NeverGrows | GrowsBefore);
        let (mut start, mut end) = (start, end);
        // From the last edit to the first, as VS Code makes them: an
        // edit's places are the same before and after the edits after it.
        for e in self.edits.iter().rev() {
            start = e.track(start, start_stays);
            end = e.track(end, end_stays).max(start);
        }
        (start, end)
    }

    /// The edits that undo these: each one's text put back where its
    /// replacement is now.
    pub fn inverse(&self) -> Batch {
        let mut batch = Batch::new();
        for e in &self.edits {
            batch.ops.push(Op {
                cursor: 0,
                order: batch.ops.len(),
                from: e.inserted_start,
                to: e.inserted_end,
                text: e.removed.clone(),
            });
        }
        batch
    }

    /// Makes the edits of a batch that can't overlap (an inverse), keeping
    /// them all.
    pub(crate) fn make(batch: Batch, target: &mut impl Editable) -> Applied {
        let edits = make(batch.ops, target);
        Applied {
            edits,
            dropped: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(line: usize, column: usize) -> Position {
        Position::new(line, column)
    }

    #[test]
    fn edits_at_many_cursors() {
        let mut text = Text::new("ab\ncd\nef");
        let mut b = Batch::new();
        b.push(0, p(0, 1), p(0, 1), "X\nY");
        b.push(1, p(1, 0), p(1, 2), "");
        b.push(2, p(2, 2), p(2, 2), "!");
        let made = b.apply(&mut text);
        assert_eq!(text.to_string(), "aX\nYb\n\nef!");
        assert_eq!(made.edits_of(0)[0].inserted_end, p(1, 1));
        assert_eq!(made.edits_of(1)[0].inserted_start, p(2, 0));
        assert_eq!(made.edits_of(2)[0].inserted_end, p(3, 3));
        assert!(made.dropped.is_empty());
    }

    #[test]
    fn two_inserts_at_one_place_both_go_in() {
        let mut text = Text::new("ab");
        let mut b = Batch::new();
        b.push(0, p(0, 1), p(0, 1), "x");
        b.push(1, p(0, 1), p(0, 1), "y");
        let made = b.apply(&mut text);
        assert_eq!(text.to_string(), "axyb");
        assert_eq!(made.edits_of(1)[0].inserted_end, p(0, 3));
    }

    #[test]
    fn overlapping_cursors_lose() {
        let mut text = Text::new("abcdef");
        let mut b = Batch::new();
        b.push(0, p(0, 0), p(0, 3), "X");
        b.push(1, p(0, 2), p(0, 4), "Y");
        b.push(1, p(0, 5), p(0, 6), "Z");
        b.push(2, p(0, 4), p(0, 4), "W"); // touching cursor 1's: fine
        let made = b.apply(&mut text);
        assert_eq!(made.dropped, [1]);
        assert_eq!(text.to_string(), "XdWef");
        // The first cursor's edits overlapping each other: nothing is made.
        let mut text = Text::new("abcdef");
        let mut b = Batch::new();
        b.push(0, p(0, 0), p(0, 3), "X");
        b.push(0, p(0, 2), p(0, 4), "Y");
        assert!(b.apply(&mut text).is_empty());
        assert_eq!(text.to_string(), "abcdef");
    }

    #[test]
    fn carrying_places() {
        let mut text = Text::new("one two\nthree");
        let mut b = Batch::new();
        b.push(0, p(0, 0), p(0, 3), "1\n1");
        let made = b.apply(&mut text);
        assert_eq!(text.to_string(), "1\n1 two\nthree");
        assert_eq!(made.carry(p(0, 4), false), p(1, 2)); // after it, on its line
        assert_eq!(made.carry(p(1, 2), false), p(2, 2)); // a later line
        assert_eq!(made.carry(p(0, 1), false), p(0, 0)); // inside: its start
        assert_eq!(made.carry(p(0, 1), true), p(1, 1)); // or its end
        assert_eq!(made.carry(p(0, 3), false), p(1, 1)); // its end: the new end
    }

    #[test]
    fn inverses_undo() {
        let mut text = Text::new("ab\ncd");
        let mut b = Batch::new();
        b.push(0, p(0, 1), p(1, 1), "XY\nZ");
        b.push(1, p(1, 2), p(1, 2), "!");
        let made = b.apply(&mut text);
        assert_eq!(text.to_string(), "aXY\nZd!");
        let undone = Applied::make(made.inverse(), &mut text);
        assert_eq!(text.to_string(), "ab\ncd");
        Applied::make(undone.inverse(), &mut text);
        assert_eq!(text.to_string(), "aXY\nZd!");
    }

    #[test]
    fn tracking_ranges() {
        let mut text = Text::new("éab\ncd");
        let mut b = Batch::new();
        b.push(0, p(0, 0), p(0, 3), "xyz");
        b.push(1, p(1, 1), p(1, 1), "!");
        let made = b.apply(&mut text);
        assert_eq!(text.to_string(), "xyzb\nc!d");
        // Into the replaced text by code units, not bytes: after `é` is one
        // unit in.
        let at = p(0, 2);
        assert_eq!(
            made.track(at, at, Stickiness::NeverGrows),
            (p(0, 1), p(0, 1))
        );
        // At text put in: outside the range or inside.
        let (s, e) = (p(1, 0), p(1, 1));
        assert_eq!(made.track(s, e, Stickiness::NeverGrows), (p(1, 0), p(1, 1)));
        assert_eq!(
            made.track(s, e, Stickiness::AlwaysGrows),
            (p(1, 0), p(1, 2))
        );
        let caret = p(1, 1);
        assert_eq!(made.track(caret, caret, Stickiness::GrowsBefore).0, p(1, 1));
        assert_eq!(made.track(caret, caret, Stickiness::GrowsAfter).0, p(1, 2));
    }

    /// VS Code's `nodeAcceptEdit` as written, on offsets: the range
    /// `node` after `start..end` is replaced with `len` characters.
    fn accept(
        node: (usize, usize),
        (start, end, len): (usize, usize, usize),
        (start_stays, end_stays): (bool, bool),
    ) -> (usize, usize) {
        // `adjustMarkerBeforeColumn`; `force` is `ForceStay`.
        let before = |m: usize, stays: bool, check: usize, force: bool| {
            m < check || (m == check && (force || stays))
        };
        let deleting = end - start;
        let common = deleting.min(len);
        let (mut s, mut e) = node;
        let (mut s_done, mut e_done) = (false, false);
        s_done |= before(node.0, start_stays, start, deleting > 0);
        e_done |= before(node.1, end_stays, start, deleting > 0);
        if common > 0 {
            let force = deleting > len;
            s_done |= before(node.0, start_stays, start + common, force);
            e_done |= before(node.1, end_stays, start + common, force);
        }
        if !s_done && before(node.0, start_stays, end, false) {
            s = start + len;
            s_done = true;
        }
        if !e_done && before(node.1, end_stays, end, false) {
            e = start + len;
            e_done = true;
        }
        if !s_done {
            s = node.0 + len - deleting;
        }
        if !e_done {
            e = node.1 + len - deleting;
        }
        (s, e.max(s))
    }

    /// Random ranges tracked through random batches: where VS Code's
    /// interval tree puts them, each edit made from the last to the first.
    #[test]
    fn tracking_as_vscode() {
        let pieces = ["", "a", "\n", "xy\nz", "abc"];
        let sticky = [
            Stickiness::AlwaysGrows,
            Stickiness::NeverGrows,
            Stickiness::GrowsBefore,
            Stickiness::GrowsAfter,
        ];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let at = |s: &str, i: usize| {
            let line = s[..i].matches('\n').count();
            let start = s[..i].rfind('\n').map_or(0, |s| s + 1);
            Position::new(line, i - start)
        };
        for _ in 0..3000 {
            let start = "ab\ncd\n\nefgh\nij";
            let mut text = Text::new(start);
            let mut cuts: Vec<usize> = (0..next(5) * 2).map(|_| next(start.len() + 1)).collect();
            cuts.sort_unstable();
            let mut b = Batch::new();
            let mut ranges = Vec::new();
            for (k, pair) in cuts.chunks(2).enumerate() {
                let piece = pieces[next(pieces.len())];
                ranges.push((pair[0], pair[1], piece));
                b.push(k, at(start, pair[0]), at(start, pair[1]), piece);
            }
            let made = b.apply(&mut text);
            let mut after = start.to_string();
            for &(x, y, piece) in ranges.iter().rev() {
                after.replace_range(x..y, piece);
            }
            assert_eq!(text.to_string(), after);
            let mut node = (next(start.len() + 1), next(start.len() + 1));
            if node.0 > node.1 {
                node = (node.1, node.0);
            }
            let stickiness = sticky[next(4)];
            let stays = match stickiness {
                Stickiness::AlwaysGrows => (true, false),
                Stickiness::NeverGrows => (false, true),
                Stickiness::GrowsBefore => (true, true),
                Stickiness::GrowsAfter => (false, false),
            };
            let mut expected = node;
            for &(x, y, piece) in ranges.iter().rev() {
                expected = accept(expected, (x, y, piece.len()), stays);
            }
            let got = made.track(at(start, node.0), at(start, node.1), stickiness);
            assert_eq!(
                got,
                (at(&after, expected.0), at(&after, expected.1)),
                "{ranges:?} {node:?} {stickiness:?}"
            );
        }
    }

    /// Random batches: the same as each edit made on the whole string, from
    /// the last to the first; and the inverse puts the text back.
    #[test]
    fn random_batches() {
        let pieces = ["", "a", "é", "\n", "xy\nz", "😀"];
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for _ in 0..500 {
            let start = "ab\ncdé\n\nfg😀h\nij";
            let mut text = Text::new(start);
            let places: Vec<usize> = (0..=start.len())
                .filter(|&i| start.is_char_boundary(i))
                .collect();
            let at = |i: usize| {
                let line = start[..i].matches('\n').count();
                let s = start[..i].rfind('\n').map_or(0, |s| s + 1);
                Position::new(line, i - s)
            };
            // Ranges not overlapping (touching allowed), each a cursor's.
            let mut cuts: Vec<usize> = (0..next(6) * 2)
                .map(|_| places[next(places.len())])
                .collect();
            cuts.sort_unstable();
            let mut b = Batch::new();
            let mut expected = start.to_string();
            let mut ranges = Vec::new();
            for (k, pair) in cuts.chunks(2).enumerate() {
                let piece = pieces[next(pieces.len())];
                ranges.push((pair[0], pair[1], piece));
                b.push(k, at(pair[0]), at(pair[1]), piece);
            }
            for &(x, y, piece) in ranges.iter().rev() {
                expected.replace_range(x..y, piece);
            }
            let made = b.apply(&mut text);
            assert_eq!(text.to_string(), expected, "{ranges:?}");
            for e in &made.edits {
                assert_eq!(text.slice(e.inserted_start, e.inserted_end), e.inserted);
            }
            Applied::make(made.inverse(), &mut text);
            assert_eq!(text.to_string(), start);
        }
    }
}

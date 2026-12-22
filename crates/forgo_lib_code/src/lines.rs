//! VS Code's line commands at every cursor (`linesOperations.ts`,
//! `copyLinesCommand.ts`, `moveLinesCommand.ts`, `sortLinesCommand.ts`,
//! `trimTrailingWhitespaceCommand.ts`): copying, duplicating, moving,
//! deleting and inserting lines, joining them, transposing characters,
//! deleting to a line's start or end, sorting and reversing lines,
//! removing duplicates and trailing whitespace, and changing case.

use crate::case::{Case, transform};
use crate::editor::Editor;
use crate::edits::{After, Kind, Plan, Track, enter_at};
use crate::moves::{at_utf16, is_js_space};
use crate::rules::{Lines, leading, moved, offset_by};
use crate::words;
use forgo_lib_text::{Position, Selection, Text};
use std::cmp::Ordering;
use std::collections::HashSet;

/// The lines `s` covers: from its start's to its end's, but not a later
/// line it ends at the start of.
pub(crate) fn lines_of(s: Selection) -> (usize, usize) {
    let (start, end) = (s.start(), s.end());
    if start.line < end.line && end.column == 0 {
        (start.line, end.line - 1)
    } else {
        (start.line, end.line)
    }
}

/// `s` with its end at `end`, pointing as it did (VS Code's
/// `setEndPosition`).
pub(crate) fn with_end(s: Selection, end: Position) -> Selection {
    if s.is_reversed() {
        Selection::new(end, s.start())
    } else {
        Selection::new(s.start(), end)
    }
}

/// The end of line `line`.
pub(crate) fn line_end(text: &Text, line: usize) -> Position {
    Position::new(line, text.line(line).len())
}

/// The byte at UTF-16 column `units` of `line` (clipped to the line).
fn column_in(line: &str, units: usize) -> usize {
    at_utf16(line, units, false)
}

/// VS Code's `CopyLinesCommand`: `s`'s lines copied below them (`down`) or
/// above, the cursor on the lower copy or the upper. A `noop` copy only
/// keeps its cursor.
fn copy(text: &Text, s: Selection, down: bool, noop: bool) -> Plan {
    let mut s = s;
    let mut end_down = 0;
    let mut start_down = 0;
    let (first, last) = lines_of(s);
    if last < s.end().line {
        end_down = 1;
        s = with_end(s, line_end(text, last));
    }
    let lines: Vec<&str> = (first..=last).map(|l| text.line(l)).collect();
    let source = lines.join("\n");
    if source.is_empty() && down {
        start_down += 1;
        end_down += 1;
    }
    let edits = if noop {
        Vec::new()
    } else if down {
        let at = Position::new(first, 0);
        vec![(at, at, format!("{source}\n"))]
    } else {
        let at = line_end(text, last);
        vec![(at, at, format!("\n{source}"))]
    };
    Plan {
        selection: s,
        edits,
        after: After::Tracked(Track {
            start_down,
            end_down,
            ..Track::of(text, s)
        }),
        auto_whitespace: false,
        closes: None,
    }
}

impl Editor<'_> {
    /// `plans` made as a step of their own (VS Code's `pushUndoStop`
    /// around `executeCommands` and `executeEdits`).
    pub(crate) fn line_step(&mut self, plans: Vec<Plan>) -> bool {
        self.history.stop();
        let changed = self.execute(plans, Kind::Other, false, false);
        self.history.stop();
        changed
    }

    /// Each cursor's lines copied below them or above
    /// (`editor.action.copyLinesDownAction`, `…Up…`). Of two cursors
    /// whose lines meet, the one added first copies. The cursors end up in
    /// the text's order, as in VS Code.
    pub(crate) fn copy_lines(&mut self, down: bool) -> bool {
        let text = self.document.as_text();
        let all = self.cursors.selections();
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by_key(|&i| (all[i].start(), all[i].end()));
        let mut noop = vec![false; all.len()];
        let mut prev = order[0];
        for &i in &order[1..] {
            if all[prev].end().line == all[i].start().line {
                if prev < i {
                    noop[i] = true;
                    continue;
                }
                noop[prev] = true;
            }
            // VS Code moves on only from a cursor that lost: a third
            // cursor after two apart is compared with the first
            // (COMPLIANCE.md).
            prev = i;
        }
        let plans = order
            .iter()
            .map(|&i| copy(text, all[i], down, noop[i]))
            .collect();
        self.line_step(plans)
    }

    /// Each selection copied after itself and selected, or a caret's line
    /// copied below it (`editor.action.duplicateSelection`).
    pub(crate) fn duplicate_selection(&mut self) -> bool {
        let text = self.document.as_text();
        let plans = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                if s.is_empty() {
                    return copy(text, s, true, false);
                }
                let end = s.end();
                Plan {
                    after: After::Select,
                    ..Plan::new(s, end, end, text.slice(s.start(), end))
                }
            })
            .collect();
        self.line_step(plans)
    }

    /// Each cursor's lines moved a line down or up past the next line
    /// (`editor.action.moveLinesDownAction`, `…Up…`), the cursors with
    /// them; none past the text's ends. Cursors on touching or
    /// neighbouring lines move theirs as one block, where VS Code drops
    /// all but one cursor (DESIGN.md).
    pub(crate) fn move_lines(&mut self, down: bool) -> bool {
        let text = self.document.as_text();
        let all = self.cursors.selections();
        let count = text.line_count();
        let mut spans: Vec<(usize, usize, usize)> = all
            .iter()
            .enumerate()
            .map(|(i, &s)| {
                let (first, last) = lines_of(s);
                (first, last, i)
            })
            .collect();
        spans.sort_unstable();
        // Blocks: (first line, last line, the cursors on them).
        let mut blocks: Vec<(usize, usize, Vec<usize>)> = Vec::new();
        for (first, last, i) in spans {
            match blocks.last_mut() {
                Some(b) if first <= b.1 + 1 => {
                    b.1 = b.1.max(last);
                    b.2.push(i);
                }
                _ => blocks.push((first, last, vec![i])),
            }
        }
        blocks.retain(|b| if down { b.1 + 1 < count } else { b.0 > 0 });
        // The passed line's text, and what the moved lines' indentation
        // gains, by the language's rules.
        let (lines, c, o) = self.rules();
        let ruled: Vec<Option<(String, isize)>> = blocks
            .iter()
            .map(|b| moved(c?, o, &lines, b.0, b.1, down))
            .collect();
        let text = self.document.as_text();
        let o = &self.options;
        let mut plans: Vec<Plan> = all
            .iter()
            .map(|&s| Plan {
                after: After::At(s),
                ..Plan::none(s)
            })
            .collect();
        for ((first, last, cursors), ruled) in blocks.into_iter().zip(ruled) {
            let passed = if down { last + 1 } else { first - 1 };
            let (passing, offset) = ruled.unwrap_or((text.line(passed).to_string(), 0));
            // Each moved line's indentation, before and after.
            let indents: Vec<(usize, String)> = (first..=last)
                .map(|l| {
                    let old = leading(text.line(l));
                    let new = match offset {
                        0 => old.to_string(),
                        _ => offset_by(old, offset, o),
                    };
                    (old.len(), new)
                })
                .collect();
            let edits = &mut plans[cursors[0]].edits;
            if down {
                let at = Position::new(first, 0);
                edits.push((at, at, format!("{passing}\n")));
                edits.push((line_end(text, last), line_end(text, passed), String::new()));
            } else {
                edits.push((
                    Position::new(passed, 0),
                    Position::new(first, 0),
                    String::new(),
                ));
            }
            for (l, (old, new)) in (first..).zip(&indents) {
                if text.line(l)[..*old] != **new {
                    edits.push((Position::new(l, 0), Position::new(l, *old), new.clone()));
                }
            }
            if !down {
                let end = line_end(text, last);
                edits.push((end, end, format!("\n{passing}")));
            }
            // The cursors go with their lines, keeping their places in the
            // text or in the indentation.
            let by = |p: Position, stays: bool| {
                let column = match p.line.checked_sub(first).and_then(|i| indents.get(i)) {
                    Some((old, new)) => reindented(p.column, *old, new.len(), stays),
                    None => p.column,
                };
                Position::new(if down { p.line + 1 } else { p.line - 1 }, column)
            };
            for i in cursors {
                let s = all[i];
                let (start, end) = (s.start(), s.end());
                let to = if s.is_empty() {
                    Selection::caret(by(start, start == line_end(text, start.line)))
                } else {
                    let mut to = by(end, true);
                    // VS Code's `_moveEndLineSelectionShrink`: an end in
                    // indentation taken away stays a column in.
                    let gone = end.line.checked_sub(first).and_then(|i| indents.get(i));
                    if start.line < end.line
                        && gone.is_some_and(|(old, new)| {
                            new.is_empty() && *old > 0 && (1..=*old).contains(&end.column)
                        })
                    {
                        to.column = 1;
                    }
                    Selection::spanning(by(start, false), to, s.is_reversed())
                };
                plans[i].after = After::At(to);
            }
        }
        self.line_step(plans)
    }

    /// Each cursor's lines deleted (`editor.action.deleteLines`): lines
    /// touching or next to each other as one, a caret where each was, at
    /// the column of the head of the first cursor there.
    pub(crate) fn delete_lines(&mut self) -> bool {
        let text = self.document.as_text();
        let count = text.line_count();
        if count == 1 && text.line(0).is_empty() {
            return false;
        }
        let mut ops: Vec<(usize, usize, Selection)> = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                let (first, last) = lines_of(s);
                (first, last, s)
            })
            .collect();
        ops.sort_by_key(|o| (o.0, o.1));
        let mut merged: Vec<(usize, usize, Selection)> = Vec::new();
        for op in ops {
            match merged.last_mut() {
                Some(m) if m.1 + 1 >= op.0 => m.1 = m.1.max(op.1),
                _ => merged.push(op),
            }
        }
        let mut deleted = 0;
        let plans = merged
            .into_iter()
            .map(|(first, last, s)| {
                let (from, to, caret_line, next) = if last + 1 < count {
                    (
                        Position::new(first, 0),
                        Position::new(last + 1, 0),
                        first,
                        last + 1,
                    )
                } else if first > 0 {
                    (
                        line_end(text, first - 1),
                        line_end(text, last),
                        first - 1,
                        first - 1,
                    )
                } else {
                    (Position::new(0, 0), line_end(text, last), 0, last + 1)
                };
                // The head's column on the line that comes to be there.
                let units = text.utf16_column(s.head);
                let column = if next < count {
                    column_in(text.line(next), units)
                } else {
                    0
                };
                let caret = Position::new(caret_line - deleted, column);
                deleted += last - first + 1;
                Plan {
                    after: After::At(Selection::caret(caret)),
                    ..Plan::new(s, from, to, "")
                }
            })
            .collect();
        self.line_step(plans)
    }

    /// A line inserted above each cursor's (`before`,
    /// `editor.action.insertLineBefore`) or below it
    /// (`editor.action.insertLineAfter`), with the indentation Enter
    /// gives, the caret on it. An undo step starts with it.
    pub(crate) fn insert_line(&mut self, before: bool) -> bool {
        let selections = self.cursors.selections();
        let (lines, c, o) = self.rules();
        let end = |line: usize| Position::new(line, lines.text(line).len());
        let plans = selections
            .into_iter()
            .map(|s| {
                let line = s.head.line;
                if !before {
                    return enter_at(&lines, c, o, s, end(line), end(line));
                }
                if line == 0 {
                    let at = Position::new(0, 0);
                    return Plan {
                        after: After::Start,
                        ..Plan::new(s, at, at, "\n")
                    };
                }
                enter_at(&lines, c, o, s, end(line - 1), end(line - 1))
            })
            .collect();
        self.history.stop();
        self.execute(plans, Kind::Other, false, false)
    }

    /// Everything left of each caret on its line deleted, or the line
    /// break before a caret at a line's start, or each selection with the
    /// rest of its first line before it (`deleteAllLeft`). Ranges that
    /// meet are deleted as one; the primary cursor stays first.
    pub(crate) fn delete_all_left(&mut self) -> bool {
        let text = self.document.as_text();
        let primary = self.cursors.primary().selection;
        let mut ranges: Vec<Selection> = self.cursors.selections();
        ranges.sort_by_key(|s| (s.start(), s.end()));
        let ranges = ranges.into_iter().map(|s| {
            let (start, end) = (s.start(), s.end());
            if !s.is_empty() {
                (Position::new(start.line, 0), end)
            } else if start.column > 0 {
                (Position::new(start.line, 0), start)
            } else if start.line > 0 {
                (line_end(text, start.line - 1), start)
            } else {
                (start, start)
            }
        });
        self.delete_ranges(merge_meeting(ranges), primary)
    }

    /// Everything right of each caret on its line deleted, or the line
    /// break after a caret at a line's end, or each selection
    /// (`deleteAllRight`). Ranges that meet are deleted as one; the
    /// primary cursor stays first.
    pub(crate) fn delete_all_right(&mut self) -> bool {
        let text = self.document.as_text();
        let primary = self.cursors.primary().selection;
        let mut ranges: Vec<(Position, Position)> = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                if !s.is_empty() {
                    return (s.start(), s.end());
                }
                let at = s.head;
                let end = line_end(text, at.line);
                if at == end && at.line + 1 < text.line_count() {
                    (at, Position::new(at.line + 1, 0))
                } else {
                    (at, end)
                }
            })
            .collect();
        ranges.sort();
        self.delete_ranges(merge_meeting(ranges.into_iter()), primary)
    }

    /// `ranges` deleted, a caret at each one's start carried through the
    /// deletions, the one the primary cursor meets first (VS Code's
    /// `AbstractDeleteAllToBoundaryAction`; it places the carets by the
    /// lines before, which only its clipping to the text puts right,
    /// COMPLIANCE.md).
    fn delete_ranges(&mut self, ranges: Vec<(Position, Position)>, primary: Selection) -> bool {
        let text = self.document.as_text();
        let mut plans: Vec<Plan> = ranges
            .into_iter()
            .map(|(from, to)| Plan {
                after: After::Tracked(Track::of(text, Selection::caret(from))),
                ..Plan::new(primary, from, to, "")
            })
            .collect();
        let meets = |p: &Plan| {
            p.edits
                .first()
                .is_some_and(|&(from, to, _)| from <= primary.end() && primary.start() <= to)
        };
        if let Some(i) = plans.iter().position(meets) {
            plans[..=i].rotate_right(1);
        }
        self.line_step(plans)
    }

    /// Each caret's line joined with the next, or each selection's lines
    /// joined (`editor.action.joinLines`): the next line's indentation
    /// gives way to one space, or to none after blanks or on an empty
    /// line.
    pub(crate) fn join_lines(&mut self) -> bool {
        let text = self.document.as_text();
        let count = text.line_count();
        let mut primary = self.cursors.primary().selection;
        let mut sorted = self.cursors.selections();
        sorted.sort_by_key(|s| (s.start(), s.end()));
        // Carets on one line, or selections meeting, as one.
        let mut reduced = Vec::new();
        let mut prev = sorted[0];
        for &cur in &sorted[1..] {
            if prev.is_empty() {
                if prev.end().line == cur.start().line {
                    if primary == prev {
                        primary = cur;
                    }
                    prev = cur;
                    continue;
                }
                if cur.start().line > prev.end().line + 1 {
                    reduced.push(prev);
                    prev = cur;
                } else {
                    prev = Selection::new(prev.start(), cur.end());
                }
            } else if cur.start().line > prev.end().line {
                reduced.push(prev);
                prev = cur;
            } else {
                prev = Selection::new(prev.start(), cur.end());
            }
        }
        reduced.push(prev);
        let mut plans = Vec::new();
        let mut primary_plan = None;
        let mut joined_lines = 0;
        for s in reduced {
            let (start, end) = (s.start(), s.end());
            let last = if s.is_empty() || start.line == end.line {
                (start.line + 1).min(count - 1)
            } else {
                end.line
            };
            let (joined, delta) = joined(text, start.line, last);
            let from = Position::new(start.line, 0);
            let to = line_end(text, last);
            if from != to {
                let line = start.line - joined_lines;
                let result = if s.is_empty() {
                    Selection::caret(Position::new(line, joined.len() - delta))
                } else if start.line == end.line {
                    Selection::new(
                        Position::new(line, start.column),
                        Position::new(line, end.column),
                    )
                } else {
                    let after = text.line(end.line).len() - end.column;
                    let column = joined.len().saturating_sub(after);
                    Selection::new(
                        Position::new(line, start.column),
                        Position::new(line, column),
                    )
                };
                let plan = Plan {
                    after: After::At(result),
                    ..Plan::new(s, from, to, joined)
                };
                // The primary cursor's result goes first (touching
                // counts, as `Range.intersectRanges` has it).
                if from <= primary.end() && primary.start() <= to {
                    primary_plan = Some(plans.len());
                }
                plans.push(plan);
            }
            joined_lines += last - start.line;
        }
        match primary_plan {
            Some(i) => plans[..=i].rotate_right(1),
            None => plans.insert(
                0,
                Plan {
                    after: After::At(primary),
                    ..Plan::none(primary)
                },
            ),
        }
        self.line_step(plans)
    }

    /// The characters each caret is between swapped, the caret moving on
    /// past them; at a line's end, its last character and the line break
    /// (`editor.action.transpose`). A selection stays as it is.
    pub(crate) fn transpose(&mut self) -> bool {
        let text = self.document.as_text();
        let plans = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                if !s.is_empty() {
                    return Plan::none(s);
                }
                let at = s.head;
                let line = text.line(at.line);
                let before = line[..at.column].chars().next_back();
                let from = Position::new(at.line, at.column - before.map_or(0, char::len_utf8));
                if at.column == line.len() {
                    if at.line + 1 == text.line_count() {
                        return Plan::none(s);
                    }
                    let swapped = format!("\n{}", before.map(String::from).unwrap_or_default());
                    return Plan::new(s, from, Position::new(at.line + 1, 0), swapped);
                }
                let after = line[at.column..].chars().next().expect("a character");
                let to = Position::new(at.line, at.column + after.len_utf8());
                let swapped: String = [Some(after), before].into_iter().flatten().collect();
                Plan {
                    after: After::Tracked(Track::of(text, Selection::caret(to))),
                    ..Plan::new(s, from, to, swapped)
                }
            })
            .collect();
        self.line_step(plans)
    }

    /// The lines of each selection of more than one line sorted, or of
    /// the whole text when there's one cursor on one line
    /// (`editor.action.sortLinesAscending`, `…Descending`). Nothing
    /// happens if a selection's lines are sorted already.
    pub(crate) fn sort_lines(&mut self, descending: bool) -> bool {
        let text = self.document.as_text();
        let selections = self.whole_text_or_selections();
        let mut plans = Vec::with_capacity(selections.len());
        for s in selections {
            let (first, mut last) = (s.start().line, s.end().line);
            if s.end().column == 0 {
                last = last.saturating_sub(1);
            }
            if first >= last {
                return false;
            }
            let before: Vec<&str> = (first..=last).map(|l| text.line(l)).collect();
            let mut after = before.clone();
            after.sort_by(|a, b| collate(a, b));
            if descending {
                after.reverse();
            }
            if after == before {
                return false;
            }
            plans.push(Plan {
                after: After::Tracked(Track::of(text, s)),
                ..Plan::new(
                    s,
                    Position::new(first, 0),
                    line_end(text, last),
                    after.join("\n"),
                )
            });
        }
        self.line_step(plans)
    }

    /// The cursors' selections, or one of the whole text when there's one
    /// cursor on one line (VS Code's sort, reverse and duplicate removal).
    fn whole_text_or_selections(&self) -> Vec<Selection> {
        let all = self.cursors.selections();
        if all.len() == 1 && all[0].start().line == all[0].end().line {
            let text = self.document.as_text();
            let last = text.line_count() - 1;
            return vec![Selection::new(Position::new(0, 0), line_end(text, last))];
        }
        all
    }

    /// Each selection's lines with only the first of any the same, or the
    /// whole text's when there's one cursor on one line
    /// (`editor.action.removeDuplicateLines`); each selection then covers
    /// the lines kept.
    pub(crate) fn delete_duplicate_lines(&mut self) -> bool {
        let text = self.document.as_text();
        if text.line_count() == 1 && text.line(0).is_empty() {
            return false;
        }
        let whole = self.cursors.len() == 1 && {
            let s = self.cursors.primary().selection;
            s.start().line == s.end().line
        };
        let selections = self.whole_text_or_selections();
        let mut deleted = 0;
        let mut plans: Vec<Plan> = selections
            .into_iter()
            .map(|s| {
                let (first, last) = (s.start().line, s.end().line);
                let mut seen = HashSet::new();
                let kept: Vec<&str> = (first..=last)
                    .map(|l| text.line(l))
                    .filter(|l| seen.insert(*l))
                    .collect();
                let start = first - deleted;
                let end = Position::new(start + kept.len() - 1, kept[kept.len() - 1].len());
                deleted += last - first + 1 - kept.len();
                Plan {
                    after: After::At(Selection::new(Position::new(start, 0), end)),
                    ..Plan::new(
                        s,
                        Position::new(first, 0),
                        line_end(text, last),
                        kept.join("\n"),
                    )
                }
            })
            .collect();
        if whole {
            // No selections given: the cursor carried, as VS Code's markers
            // carry it.
            let primary = self.cursors.primary().selection;
            plans[0].selection = primary;
            plans[0].after = After::Tracked(Track::outside(primary));
        }
        self.line_step(plans)
    }

    /// Each selection's lines in reverse order, or the whole text's when
    /// there's one cursor on one line (`editor.action.reverseLines`),
    /// leaving out a last line that's empty; the cursors go with their
    /// lines.
    pub(crate) fn reverse_lines(&mut self) -> bool {
        let text = self.document.as_text();
        let count = text.line_count();
        let original = self.cursors.selections();
        let plans = self
            .whole_text_or_selections()
            .into_iter()
            .zip(original)
            .map(|(s, cursor)| {
                let (first, mut last) = (s.start().line, s.end().line);
                if first < last && s.end().column == 0 {
                    last -= 1;
                }
                if last + 1 == count && text.line(last).is_empty() {
                    if last == first {
                        return Plan {
                            after: After::At(cursor),
                            ..Plan::none(cursor)
                        };
                    }
                    last -= 1;
                }
                let lines: Vec<&str> = (first..=last).rev().map(|l| text.line(l)).collect();
                let line = |l: usize| if l <= last { last - l + first } else { l };
                let at = |p: Position| Position::new(line(p.line), p.column);
                Plan {
                    after: After::At(Selection::new(at(cursor.anchor), at(cursor.head))),
                    ..Plan::new(
                        cursor,
                        Position::new(first, 0),
                        line_end(text, last),
                        lines.join("\n"),
                    )
                }
            })
            .collect();
        self.line_step(plans)
    }

    /// The blanks at the ends of lines deleted
    /// (`editor.action.trimTrailingWhitespace`); with `keep_at_cursors`
    /// (VS Code's on auto-save), not before a cursor on its line.
    pub(crate) fn trim_trailing_whitespace(&mut self, keep_at_cursors: bool) -> bool {
        let text = self.document.as_text();
        let mut cursors: Vec<Position> = if keep_at_cursors {
            self.cursors.selections().iter().map(|s| s.head).collect()
        } else {
            Vec::new()
        };
        cursors.sort();
        // The last cursor on each line.
        cursors.reverse();
        cursors.dedup_by_key(|p| p.line);
        cursors.reverse();
        let primary = self.cursors.primary().selection;
        let mut edits = Vec::new();
        let mut next = cursors.iter().peekable();
        for l in 0..text.line_count() {
            let line = text.line(l);
            let mut min = 0;
            if let Some(c) = next.next_if(|c| c.line == l) {
                min = c.column;
                if min == line.len() {
                    continue;
                }
            }
            let kept = line.trim_end_matches([' ', '\t']).len();
            if kept == line.len() {
                continue;
            }
            let from = kept.max(min);
            edits.push((Position::new(l, from), line_end(text, l), String::new()));
        }
        // VS Code's one command: the primary cursor's.
        let plan = Plan {
            selection: primary,
            edits,
            after: After::Tracked(Track::of(text, primary)),
            auto_whitespace: false,
            closes: None,
        };
        let rest = self
            .cursors
            .selections()
            .into_iter()
            .skip(1)
            .map(Plan::none);
        let plans = std::iter::once(plan).chain(rest).collect();
        self.line_step(plans)
    }

    /// Each selection's text, or the word at each caret, changed to `case`
    /// (`editor.action.transformToUppercase` and the others); the
    /// cursors carried as VS Code's markers carry them.
    pub(crate) fn transform_case(&mut self, case: Case) -> bool {
        let text = self.document.as_text();
        let separators = &self.options.word_separators;
        let plans = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                let (from, to) = if s.is_empty() {
                    match words::at(text, s.head, separators) {
                        Some((start, end)) => (
                            Position::new(s.head.line, start),
                            Position::new(s.head.line, end),
                        ),
                        None => return Plan::none(s),
                    }
                } else {
                    (s.start(), s.end())
                };
                Plan {
                    after: After::Tracked(Track::outside(s)),
                    ..Plan::new(s, from, to, transform(case, &text.slice(from, to)))
                }
            })
            .collect();
        self.line_step(plans)
    }
}

/// Where a character falls in `Intl.Collator`'s order (CLDR's root
/// collation) at the first level: whitespace, punctuation and symbols,
/// digits, then letters, case aside. `None` for characters it skips (the
/// controls). Characters past ASCII come after, by code point (COMPLIANCE.md).
fn primary(c: char) -> Option<u32> {
    const ORDER: &str =
        "\t\n\u{b}\u{c}\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$0123456789abcdefghijklmnopqrstuvwxyz";
    if c.is_ascii() {
        let lower = c.to_ascii_lowercase();
        return ORDER.find(lower).map(|i| i as u32);
    }
    let lower = c.to_lowercase().next().unwrap_or(c);
    Some(ORDER.len() as u32 + lower as u32)
}

/// Two lines in `Intl.Collator`'s order: by their characters case aside,
/// then lower case before upper.
fn collate(a: &str, b: &str) -> Ordering {
    let key = |s: &str| -> Vec<u32> { s.chars().filter_map(primary).collect() };
    let case = |s: &str| -> Vec<bool> {
        s.chars()
            .filter(|&c| primary(c).is_some())
            .map(char::is_uppercase)
            .collect()
    };
    key(a).cmp(&key(b)).then_with(|| case(a).cmp(&case(b)))
}

/// Where column `column` of a line goes when its indentation, `old` long,
/// becomes `new` long: as VS Code tracks a place (`nodeAcceptEdit`),
/// `stays` when it doesn't move past text put in right at it.
fn reindented(column: usize, old: usize, new: usize, stays: bool) -> usize {
    let shared = old.min(new);
    if column > old {
        column - old + new
    } else if column < shared || (column == shared && (old > new || stays)) {
        column
    } else {
        new
    }
}

/// Lines `first..=last` joined as VS Code's join does it, and how far
/// before the joined line's end the last line's text starts.
fn joined(text: &Text, first: usize, last: usize) -> (String, usize) {
    let mut joined = text.line(first).to_string();
    let mut delta = 0;
    for l in first + 1..=last {
        let line = text.line(l);
        let rest = line.trim_start_matches([' ', '\t']);
        if rest.is_empty() {
            delta = 0;
            continue;
        }
        let mut space = !joined.is_empty();
        if space && joined.ends_with([' ', '\t']) {
            space = false;
            let kept = joined.trim_end_matches(is_js_space).len();
            joined.truncate(kept);
            joined.push(' ');
        }
        if space {
            joined.push(' ');
        }
        joined.push_str(rest);
        delta = rest.len() + usize::from(space);
    }
    (joined, delta)
}

/// Ranges in order, those that meet or overlap as one (VS Code's
/// `Range.intersectRanges` and `plusRange`).
fn merge_meeting(ranges: impl Iterator<Item = (Position, Position)>) -> Vec<(Position, Position)> {
    let mut out: Vec<(Position, Position)> = Vec::new();
    for (from, to) in ranges {
        match out.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::{Command, Editor, Language, Position, Selection};

    fn p(line: usize, column: usize) -> Position {
        Position::new(line, column)
    }

    fn editor(text: &str, carets: &[Position]) -> Editor<'static> {
        let mut e = Editor::new(Language::plain_text(), text);
        let s: Vec<Selection> = carets.iter().map(|&c| Selection::caret(c)).collect();
        e.set_selections(&s);
        e
    }

    fn heads(e: &Editor) -> Vec<Position> {
        e.selections().iter().map(|s| s.head).collect()
    }

    /// Cursors on neighbouring lines move them as one block, all cursors
    /// kept (DESIGN.md); at the text's end the block stays.
    #[test]
    fn neighbouring_lines_move_as_one() {
        let mut e = editor("a\nb\nc\nd", &[p(1, 1), p(0, 1)]);
        assert!(e.run(Command::MoveLinesDown));
        assert_eq!(e.text().to_string(), "c\na\nb\nd");
        assert_eq!(heads(&e), [p(2, 1), p(1, 1)]);
        assert!(e.run(Command::MoveLinesDown));
        assert!(!e.run(Command::MoveLinesDown));
        assert_eq!(e.text().to_string(), "c\nd\na\nb");
        assert!(e.run(Command::MoveLinesUp));
        assert_eq!(e.text().to_string(), "c\na\nb\nd");
        e.run(Command::Undo);
        assert_eq!(e.text().to_string(), "c\nd\na\nb");
    }

    /// Of cursors whose lines meet, one copies, whatever cursors come
    /// before them (VS Code compares later ones with the first only, so
    /// line 2 here would be copied twice).
    #[test]
    fn meeting_cursors_copy_once() {
        let mut e = editor("a\nb\nc\nd", &[p(0, 0), p(2, 0), p(2, 1)]);
        e.run(Command::CopyLinesDown);
        assert_eq!(e.text().to_string(), "a\na\nb\nc\nc\nd");
        assert_eq!(heads(&e), [p(1, 0), p(4, 0), p(4, 1)]);
    }

    /// A caret after a selection of many lines lands on its own line.
    #[test]
    fn delete_all_left_after_lines_deleted() {
        let mut e = Editor::new(Language::plain_text(), "one\ntwo\nthree\nfour");
        e.set_selections(&[Selection::new(p(0, 1), p(1, 2)), Selection::caret(p(3, 2))]);
        e.run(Command::DeleteAllLeft);
        assert_eq!(e.text().to_string(), "o\nthree\nur");
        assert_eq!(heads(&e), [p(0, 0), p(2, 0)]);
    }

    /// Sorting as Node's `Intl.Collator` (en-US, ICU) sorts, checked
    /// against its output: every ASCII character but the controls it skips,
    /// and words where case and punctuation weigh in only after letters.
    #[test]
    fn collation_as_intl_collator() {
        let mut ascii: Vec<String> = (0u8..128)
            .map(|b| char::from(b).to_string())
            .filter(|c| super::primary(c.chars().next().unwrap()).is_some())
            .collect();
        ascii.sort_by(|a, b| super::collate(a, b));
        let node = "\t\n\u{b}\u{c}\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$0123456789aAbBcCdDeEfFgGhHiIjJkKlLmMnNoOpPqQrRsStTuUvVwWxXyYzZ";
        assert_eq!(ascii.concat(), node);
        let mut words = [
            "b", "A", "a", "B", "ab", "Ab", "aB", "a-b", "ab-", "a b", "a1", "a10", "a2",
        ];
        words.sort_by(|a, b| super::collate(a, b));
        assert_eq!(words.join("|"), "a|A|a b|a-b|a1|a10|a2|ab|aB|Ab|ab-|b|B");
    }

    /// A cursor with a selection is left alone, the carets transposing
    /// their own characters.
    #[test]
    fn transpose_skips_selections() {
        let mut e = Editor::new(Language::plain_text(), "abc\nxyz");
        e.set_selections(&[Selection::new(p(0, 0), p(0, 2)), Selection::caret(p(1, 1))]);
        e.run(Command::Transpose);
        assert_eq!(e.text().to_string(), "abc\nyxz");
        assert_eq!(e.selections()[0], Selection::new(p(0, 0), p(0, 2)));
        assert_eq!(e.selections()[1], Selection::caret(p(1, 2)));
    }
}

//! VS Code's comment commands at every cursor (`lineCommentCommand.ts`,
//! `blockCommentCommand.ts`): lines commented and uncommented, in block
//! comments where the language has no line comment, and selections put in
//! block comments and taken out.

use crate::editor::Editor;
use crate::edits::{After, Plan, Track};
use crate::lines::{line_end, lines_of, with_end};
use forgo_lib_languages::Configuration;
use forgo_lib_text::{Position, Selection, Text};
use std::collections::HashMap;

/// A plan's edits.
type Edits = Vec<(Position, Position, String)>;

/// The language's block comment, if it has both its ends.
fn block_tokens(c: &Configuration) -> Option<(&str, &str)> {
    c.block_comment()
        .filter(|(open, close)| !open.is_empty() && !close.is_empty())
}

/// Where the text of `line` starts, past its spaces and tabs, if it has
/// any.
fn text_start(line: &str) -> Option<usize> {
    line.find(|c| c != ' ' && c != '\t')
}

/// The first `token` in `line` starting at or after `from` (JavaScript's
/// `indexOf`).
fn first_from(line: &str, token: &str, from: isize) -> Option<usize> {
    let from = from.max(0) as usize;
    let places = line.as_bytes().windows(token.len()).enumerate().skip(from);
    places
        .into_iter()
        .find(|(_, w)| *w == token.as_bytes())
        .map(|(i, _)| i)
}

/// The last `token` in `line` starting at or before `to` (`lastIndexOf`).
fn last_to(line: &str, token: &str, to: usize) -> Option<usize> {
    let places = line.as_bytes().windows(token.len()).take(to + 1);
    places
        .collect::<Vec<_>>()
        .iter()
        .rposition(|w| *w == token.as_bytes())
}

/// Whether `token` is at `at` in `line`, ASCII case aside.
fn has_at(line: &str, token: &str, at: usize) -> bool {
    let there = line.as_bytes().get(at..at + token.len());
    there.is_some_and(|t| t.eq_ignore_ascii_case(token.as_bytes()))
}

/// A line to comment or uncomment.
#[derive(Clone, Debug)]
struct Line {
    line: usize,
    /// Where the comment is, or goes.
    at: usize,
    /// The comment's length, with the space after it.
    len: usize,
}

/// Comments lined up: each at the least indentation of all, back to an
/// indent stop (VS Code's `_normalizeInsertionPoint`).
fn line_up(text: &Text, lines: &mut [Line], indent_size: usize) {
    // The first place in `line`, up to `to`, at visible column `until`, and
    // its column.
    let walk = |line: &str, to: usize, until: usize| {
        let (mut at, mut column) = (0, 0);
        for b in line.bytes().take(to) {
            if column >= until {
                break;
            }
            column += if b == b'\t' {
                indent_size - column % indent_size
            } else {
                1
            };
            at += 1;
        }
        (at, column)
    };
    let columns = lines
        .iter()
        .map(|l| walk(text.line(l.line), l.at, usize::MAX).1);
    let least = columns.min().unwrap_or(0) / indent_size * indent_size;
    for l in lines {
        let (at, column) = walk(text.line(l.line), l.at, least);
        // Before a tab that goes past it.
        l.at = if column > least { at - 1 } else { at };
    }
}

/// The edits that take a comment out: its start (line, column, length) and
/// its end.
fn uncomment(start: (usize, usize, usize), end: (usize, usize, usize)) -> Edits {
    let ends = |(line, at, len): (usize, usize, usize)| {
        (Position::new(line, at), Position::new(line, at + len))
    };
    let (start, end) = (ends(start), ends(end));
    if start.1 >= end.0 {
        return vec![(start.0, end.1, String::new())];
    }
    vec![
        (start.0, start.1, String::new()),
        (end.0, end.1, String::new()),
    ]
}

/// The edits that put `from`..`to` in a comment.
fn comment(from: Position, to: Position, open: &str, close: &str, space: bool) -> Edits {
    if from == to {
        return vec![(from, to, format!("{open}  {close}"))];
    }
    let space = if space { " " } else { "" };
    vec![
        (from, from, format!("{open}{space}")),
        (to, to, format!("{space}{close}")),
    ]
}

/// The edits that take the block comment around `s`, or on its line, out
/// (VS Code's `_attemptRemoveBlockComment`).
fn uncomment_lines(text: &Text, s: Selection, open: &str, close: &str) -> Option<Edits> {
    let (from, to) = (s.start(), s.end());
    let (mut first, mut last) = (from.line, to.line);
    let before = close.len() + from.column.max(text_start(text.line(first)).unwrap_or(0));
    let mut start = last_to(text.line(first), open, before);
    let mut end = first_from(
        text.line(last),
        close,
        to.column as isize - open.len() as isize,
    );
    if let (Some(at), None) = (start, end) {
        end = first_from(text.line(first), close, (at + open.len()) as isize);
        last = first;
    }
    if let (None, Some(at)) = (start, end) {
        start = last_to(text.line(last), open, at);
        first = last;
    }
    if s.is_empty() && (start.is_none() || end.is_none()) {
        start = first_from(text.line(first), open, 0);
        if let Some(at) = start {
            end = first_from(text.line(first), close, (at + open.len()) as isize);
        }
    }
    let (start, end) = (start?, end?);
    Some(uncomment(
        with_space_after(text, first, start, open.len()),
        with_space_before(text, last, end, close.len()),
    ))
}

/// A comment's start with the space after it, if there's one.
fn with_space_after(text: &Text, line: usize, at: usize, len: usize) -> (usize, usize, usize) {
    let space = text.line(line)[at + len..].starts_with(' ');
    (line, at, len + usize::from(space))
}

/// A comment's end with the space before it.
fn with_space_before(text: &Text, line: usize, at: usize, len: usize) -> (usize, usize, usize) {
    let space = usize::from(text.line(line)[..at].ends_with(' '));
    (line, at - space, len + space)
}

impl Editor<'_> {
    /// Each cursor's lines commented (`add`), uncommented, or either as
    /// they are (VS Code's `CommentLineAction`). A line two cursors share is
    /// the first added's. The cursors end up in the text's order, as in VS
    /// Code.
    pub(crate) fn line_comment(&mut self, add: Option<bool>) -> bool {
        let Some(c) = self.document.language().configuration() else {
            return false;
        };
        let all = self.cursors.selections();
        let mut owners: HashMap<usize, usize> = HashMap::new();
        for (i, &s) in all.iter().enumerate() {
            let (first, last) = lines_of(s);
            for l in [first, last] {
                owners.entry(l).or_insert(i);
            }
        }
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by_key(|&i| (all[i].start(), all[i].end()));
        let plans = order
            .into_iter()
            .map(|i| {
                let (first, last) = lines_of(all[i]);
                let mine = |l: &usize| owners.get(l).is_none_or(|&o| o == i);
                let lines: Vec<usize> = (first..=last).filter(mine).collect();
                self.line_comment_plan(c, all[i], &lines, add)
            })
            .collect();
        self.line_step(plans)
    }

    /// One cursor's part: `lines` of those `s` covers.
    fn line_comment_plan(
        &self,
        c: &Configuration,
        s: Selection,
        lines: &[usize],
        add: Option<bool>,
    ) -> Plan {
        let text = self.document.as_text();
        let o = &self.options;
        let (first, last) = lines_of(s);
        // A later line it ends at the start of isn't commented.
        let down = usize::from(last < s.end().line);
        let s = if down == 1 {
            with_end(s, line_end(text, last))
        } else {
            s
        };
        let mut caret_on = 0;
        let edits = if lines.is_empty() {
            Vec::new()
        } else if let Some(token) = c.line_comment().filter(|t| !t.is_empty()) {
            let edits = self.line_comment_edits(c, token, lines, add);
            // A caret at its line's end goes after the comment put in there.
            if let Some((_, _, put)) = edits
                .iter()
                .find(|(from, to, _)| from == to && *from == s.head)
                && s.head == line_end(text, s.head.line)
            {
                caret_on = put.len();
            }
            edits
        } else if let Some((open, close)) = block_tokens(c) {
            uncomment_lines(text, s, open, close).unwrap_or_else(|| {
                let line = text.line(first);
                let blank = if s.is_empty() { line.len() } else { 0 };
                let from = Position::new(first, text_start(line).unwrap_or(blank));
                let edits = comment(from, line_end(text, last), open, close, o.comment_space);
                if edits.len() == 1 {
                    caret_on = open.len() + 1;
                }
                edits
            })
        } else {
            Vec::new()
        };
        Plan {
            edits,
            after: After::Tracked(Track {
                end_down: down,
                caret_on,
                ..Track::of(text, s)
            }),
            ..Plan::none(s)
        }
    }

    /// The edits that comment or uncomment `lines` with `token` (VS Code's
    /// `_analyzeLines` and what follows from it).
    fn line_comment_edits(
        &self,
        c: &Configuration,
        token: &str,
        lines: &[usize],
        add: Option<bool>,
    ) -> Edits {
        let text = self.document.as_text();
        let o = &self.options;
        let at_start = c.line_comment_no_indent();
        let place = |l: usize| match text_start(text.line(l)) {
            _ if at_start => 0,
            Some(at) => at,
            None => text.line(l).len(),
        };
        let has_text = |l: &usize| text_start(text.line(*l)).is_some();
        let full: Vec<usize> = lines.iter().copied().filter(has_text).collect();
        let commented = |l: &usize| has_at(text.line(*l), token, place(*l));
        let remove = match add {
            Some(add) => !add,
            None => !full.is_empty() && full.iter().all(commented),
        };
        let mut chosen: Vec<Line> = if remove {
            full.into_iter().filter(commented).collect()
        } else if (full.is_empty() && add.is_none()) || !o.comment_skips_blank_lines {
            lines.to_vec()
        } else {
            full
        }
        .into_iter()
        .map(|line| {
            let at = place(line);
            let space =
                remove && o.comment_space && text.line(line)[at + token.len()..].starts_with(' ');
            let len = token.len() + usize::from(space);
            Line { line, at, len }
        })
        .collect();
        if !remove {
            line_up(text, &mut chosen, o.indent_size);
        }
        let space = if o.comment_space { " " } else { "" };
        chosen
            .into_iter()
            .map(|l| {
                let from = Position::new(l.line, l.at);
                if remove {
                    (from, Position::new(l.line, l.at + l.len), String::new())
                } else {
                    (from, from, format!("{token}{space}"))
                }
            })
            .collect()
    }

    /// Each selection put in a block comment, or taken out of the one
    /// around it (VS Code's `BlockCommentCommand`).
    pub(crate) fn block_comment(&mut self) -> bool {
        let c = self.document.language().configuration();
        let Some((open, close)) = c.and_then(block_tokens) else {
            return false;
        };
        let text = self.document.as_text();
        let space = self.options.comment_space;
        let plans = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                let (from, to) = (s.start(), s.end());
                let (first, last) = (text.line(from.line), text.line(to.line));
                let start = last_to(first, open, from.column + open.len());
                let end = first_from(last, close, to.column as isize - close.len() as isize);
                // Not when the comment that starts there ends before.
                let around = start.zip(end).filter(|&(start, end)| {
                    let after = start + open.len();
                    if from.line == to.line {
                        !first.get(after..end).is_some_and(|t| t.contains(close))
                    } else {
                        !first[after..].contains(close) && !last[..end].contains(close)
                    }
                });
                let (edits, single) = match around {
                    Some((start, end)) => {
                        let (start, end) = if space {
                            (
                                with_space_after(text, from.line, start, open.len()),
                                with_space_before(text, to.line, end, close.len()),
                            )
                        } else {
                            ((from.line, start, open.len()), (to.line, end, close.len()))
                        };
                        (uncomment(start, end), After::End)
                    }
                    None => {
                        let inside = -(close.len() as isize) - 1;
                        let edits = comment(from, to, open, close, space);
                        (edits, After::Offset(0, inside))
                    }
                };
                let after = if edits.len() == 1 {
                    single
                } else {
                    After::Between
                };
                Plan {
                    edits,
                    after,
                    ..Plan::none(s)
                }
            })
            .collect();
        self.line_step(plans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// VS Code's `_normalizeInsertionPoint`, case by case.
    #[test]
    fn normalize_insertion_point() {
        for (lines, indent_size, expected) in [
            (&[("  XX", 2), ("    YY", 4)][..], 4, &[0, 0][..]),
            (
                &[
                    ("\t\t\tXX", 3),
                    ("    \tYY", 5),
                    ("        ZZ", 8),
                    ("\t\tTT", 2),
                ][..],
                4,
                &[2, 5, 8, 2][..],
            ),
            (
                &[
                    ("\t\t\t   XX", 6),
                    ("    \t\t\t\tYY", 8),
                    ("        ZZ", 8),
                    ("\t\t    TT", 6),
                ][..],
                4,
                &[2, 5, 8, 2][..],
            ),
            (
                &[("\t\t", 2), ("\t\t\t", 3), ("\t\t\t\t", 4), ("\t\t\t", 3)][..],
                4,
                &[2, 2, 2, 2][..],
            ),
            (
                &[
                    ("\t\t", 2),
                    ("\t\t\t", 3),
                    ("\t\t\t\t", 4),
                    ("\t\t\t", 3),
                    ("    ", 4),
                ][..],
                2,
                &[2, 2, 2, 2, 4][..],
            ),
            (
                &[
                    ("\t\t", 2),
                    ("\t\t\t", 3),
                    ("\t\t\t\t", 4),
                    ("\t\t\t", 3),
                    ("    ", 4),
                ][..],
                4,
                &[1, 1, 1, 1, 4][..],
            ),
            (
                &[
                    (" \t", 2),
                    ("  \t", 3),
                    ("   \t", 4),
                    ("    ", 4),
                    ("\t", 1),
                ][..],
                4,
                &[2, 3, 4, 4, 1][..],
            ),
            (
                &[
                    (" \t\t", 3),
                    ("  \t\t", 4),
                    ("   \t\t", 5),
                    ("    \t", 5),
                    ("\t", 1),
                ][..],
                4,
                &[2, 3, 4, 4, 1][..],
            ),
            (&[("\t", 1), ("    ", 4)][..], 4, &[1, 4][..]),
            (&[("\t", 1), ("   ", 3)][..], 4, &[0, 0][..]),
            (&[("\t", 1), ("  ", 2)][..], 4, &[0, 0][..]),
            (&[("\t", 1), (" ", 1)][..], 4, &[0, 0][..]),
            (&[("\t", 1), ("", 0)][..], 4, &[0, 0][..]),
        ] {
            let text: Vec<&str> = lines.iter().map(|l| l.0).collect();
            let text = Text::new(&text.join("\n"));
            let mut at: Vec<Line> = lines
                .iter()
                .enumerate()
                .map(|(line, &(_, at))| Line { line, at, len: 0 })
                .collect();
            line_up(&text, &mut at, indent_size);
            let at: Vec<usize> = at.iter().map(|l| l.at).collect();
            assert_eq!(at, expected, "{lines:?}");
        }
    }
}

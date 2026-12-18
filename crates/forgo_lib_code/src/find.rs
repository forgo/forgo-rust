//! Finding text as VS Code's model finds it (`textModelSearch.ts`) for its
//! multi-cursor commands: plain text, with case or without (simple case
//! folding, as JavaScript's `/iu`), whole words or not; the next match
//! wrapping around the end, the previous one wrapping around the start, or
//! all of them. A text with a line break is searched across lines.

use crate::words::{Class, class};
use forgo_lib_text::{Position, Text};

/// What to find.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Query {
    /// The text, its line breaks as `\n`.
    pub text: String,
    pub match_case: bool,
    /// Only whole words, by these separators.
    pub whole_word: Option<String>,
}

/// A character as `/iu` compares it: its simple lowercase, when that's one
/// character.
fn fold(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

impl Query {
    /// The first match in `hay` starting at or after `from` (bytes), as VS
    /// Code's `Searcher.next` finds it: a match that isn't a whole word
    /// (when asked) is skipped, the search going on after it.
    fn next_in(&self, hay: &str, mut from: usize) -> Option<(usize, usize)> {
        loop {
            let (start, end) = self.raw_next(hay, from)?;
            if self.is_valid(hay, start, end) {
                return Some((start, end));
            }
            from = end;
        }
    }

    /// The next place `self.text` occurs in `hay` at or after `from`.
    fn raw_next(&self, hay: &str, from: usize) -> Option<(usize, usize)> {
        if self.match_case {
            return hay[from..]
                .find(&self.text)
                .map(|i| (from + i, from + i + self.text.len()));
        }
        let needle: Vec<char> = self.text.chars().map(fold).collect();
        for (i, _) in hay[from..].char_indices() {
            let start = from + i;
            let mut chars = hay[start..].char_indices();
            let mut end = start;
            let mut ok = true;
            for &n in &needle {
                match chars.next() {
                    Some((j, c)) if fold(c) == n => end = start + j + c.len_utf8(),
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                return Some((start, end));
            }
        }
        None
    }

    /// VS Code's `isValidMatch`: a boundary on each side (the text's ends,
    /// a character that isn't regular, a line break), or the match's own
    /// end character not regular.
    fn is_valid(&self, hay: &str, start: usize, end: usize) -> bool {
        let Some(separators) = &self.whole_word else {
            return true;
        };
        let regular = |c: char| class(c, separators) == Class::Regular && c != '\r' && c != '\n';
        let left = match hay[..start].chars().next_back() {
            None => true,
            Some(before) => {
                !regular(before) || hay[start..end].chars().next().is_some_and(|c| !regular(c))
            }
        };
        let right = match hay[end..].chars().next() {
            None => true,
            Some(after) => {
                !regular(after)
                    || hay[start..end]
                        .chars()
                        .next_back()
                        .is_some_and(|c| !regular(c))
            }
        };
        left && right
    }

    /// Every match in `hay`, one after another.
    fn all_in(&self, hay: &str) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut from = 0;
        while from <= hay.len() {
            let Some((start, end)) = self.raw_next(hay, from) else {
                break;
            };
            if self.is_valid(hay, start, end) {
                out.push((start, end));
            }
            from = end.max(start + 1);
            while from < hay.len() && !hay.is_char_boundary(from) {
                from += 1;
            }
        }
        out
    }

    fn multiline(&self) -> bool {
        self.text.contains('\n')
    }
}

/// The text from line `first` on, lines joined with `\n`, and where each
/// line starts in it.
fn joined(text: &Text, first: usize) -> (String, Vec<usize>) {
    let mut hay = String::new();
    let mut starts = Vec::new();
    for i in first..text.line_count() {
        if i > first {
            hay.push('\n');
        }
        starts.push(hay.len());
        hay.push_str(text.line(i));
    }
    (hay, starts)
}

/// An offset into `joined(text, first)` as a place.
fn place(starts: &[usize], first: usize, offset: usize) -> Position {
    let i = starts.partition_point(|&s| s <= offset) - 1;
    Position::new(first + i, offset - starts[i])
}

/// The first match at or after `at`, wrapping around the text's end (VS
/// Code's `findNextMatch`).
pub(crate) fn next(text: &Text, at: Position, q: &Query) -> Option<(Position, Position)> {
    if q.text.is_empty() {
        return None;
    }
    if q.multiline() {
        for start in [at, Position::new(0, 0)] {
            let (hay, starts) = joined(text, start.line);
            if let Some((s, e)) = q.next_in(&hay, start.column) {
                return Some((place(&starts, start.line, s), place(&starts, start.line, e)));
            }
            if start == Position::new(0, 0) {
                break;
            }
        }
        return None;
    }
    let lines = text.line_count();
    if let Some((s, e)) = q.next_in(text.line(at.line), at.column) {
        return Some((Position::new(at.line, s), Position::new(at.line, e)));
    }
    for i in 1..=lines {
        let line = (at.line + i) % lines;
        if let Some((s, e)) = q.next_in(text.line(line), 0) {
            return Some((Position::new(line, s), Position::new(line, e)));
        }
    }
    None
}

/// The last match before `at`, wrapping around the text's start (VS Code's
/// `findPreviousMatch`).
pub(crate) fn previous(text: &Text, at: Position, q: &Query) -> Option<(Position, Position)> {
    if q.text.is_empty() {
        return None;
    }
    if q.multiline() {
        let all = all(text, q);
        let before = all.iter().rev().find(|(_, e)| *e <= at).copied();
        return before.or_else(|| all.last().copied());
    }
    let lines = text.line_count();
    let last_in = |hay: &str| {
        let mut found = None;
        let mut from = 0;
        while let Some((s, e)) = q.next_in(hay, from) {
            found = Some((s, e));
            if e == hay.len() {
                break;
            }
            from = e;
        }
        found
    };
    let line = text.line(at.line);
    if let Some((s, e)) = last_in(&line[..at.column]) {
        return Some((Position::new(at.line, s), Position::new(at.line, e)));
    }
    for i in 1..=lines {
        let l = (lines + at.line - i) % lines;
        if let Some((s, e)) = last_in(text.line(l)) {
            return Some((Position::new(l, s), Position::new(l, e)));
        }
    }
    None
}

/// Every match, in the text's order (VS Code's `findMatches`).
pub(crate) fn all(text: &Text, q: &Query) -> Vec<(Position, Position)> {
    if q.text.is_empty() {
        return Vec::new();
    }
    if q.multiline() {
        let (hay, starts) = joined(text, 0);
        return q
            .all_in(&hay)
            .into_iter()
            .map(|(s, e)| (place(&starts, 0, s), place(&starts, 0, e)))
            .collect();
    }
    (0..text.line_count())
        .flat_map(|line| {
            q.all_in(text.line(line))
                .into_iter()
                .map(move |(s, e)| (Position::new(line, s), Position::new(line, e)))
        })
        .collect()
}

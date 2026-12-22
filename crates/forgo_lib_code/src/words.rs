//! Words as VS Code's cursor finds them (`cursorWordOperations.ts`,
//! `wordCharacterClassifier.ts`): runs of regular characters, and runs of
//! the `wordSeparators`, with spaces and tabs between. Offsets are bytes of a
//! line.

use forgo_lib_text::{Position, Text};

/// What a character is, for words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    Regular,
    Whitespace,
    Separator,
}

/// What a word is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Regular,
    Separator,
}

/// A word on a line: from `start` to `end` (bytes), and the class of the
/// character that ended the search for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Word {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
    pub next: Class,
}

/// How a word move stops (VS Code's `WordNavigationType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// At words' starts (`cursorWordStartLeft`, `cursorWordStartRight`).
    Start,
    /// At words' starts, a single separator before a word taken with it
    /// when there's one cursor (`cursorWordLeft`).
    StartFast,
    /// At words' ends (`cursorWordEndLeft`, `cursorWordRight`).
    End,
    /// At regular words' starts, separators skipped, with VS Code's default
    /// separators (`cursorWordAccessibilityLeft`, `…Right`).
    Accessibility,
}

/// VS Code's default `editor.wordSeparators`.
pub(crate) const DEFAULT_SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";

pub(crate) fn class(c: char, separators: &str) -> Class {
    if c == ' ' || c == '\t' {
        Class::Whitespace
    } else if separators.contains(c) {
        Class::Separator
    } else {
        Class::Regular
    }
}

/// The word before byte `column` of `line`, or the one it's in (VS Code's
/// `_findPreviousWordOnLine`).
pub(crate) fn previous(line: &str, column: usize, separators: &str) -> Option<Word> {
    let mut kind = None;
    for (i, c) in line[..column].char_indices().rev() {
        let class = class(c, separators);
        let after = i + c.len_utf8();
        let word = |kind: Kind| Word {
            start: after,
            end: end_of(line, separators, kind, after),
            kind,
            next: class,
        };
        match class {
            Class::Regular => {
                if kind == Some(Kind::Separator) {
                    return Some(word(Kind::Separator));
                }
                kind = Some(Kind::Regular);
            }
            Class::Separator => {
                if kind == Some(Kind::Regular) {
                    return Some(word(Kind::Regular));
                }
                kind = Some(Kind::Separator);
            }
            Class::Whitespace => {
                if let Some(k) = kind {
                    return Some(word(k));
                }
            }
        }
    }
    kind.map(|kind| Word {
        start: 0,
        end: end_of(line, separators, kind, 0),
        kind,
        next: Class::Whitespace,
    })
}

fn end_of(line: &str, separators: &str, kind: Kind, start: usize) -> usize {
    for (i, c) in line[start..].char_indices() {
        match (class(c, separators), kind) {
            (Class::Whitespace, _)
            | (Class::Separator, Kind::Regular)
            | (Class::Regular, Kind::Separator) => {
                return start + i;
            }
            _ => {}
        }
    }
    line.len()
}

/// The word at or after byte `column` of `line` (VS Code's
/// `_findNextWordOnLine`).
pub(crate) fn next(line: &str, column: usize, separators: &str) -> Option<Word> {
    let mut kind = None;
    for (j, c) in line[column..].char_indices() {
        let i = column + j;
        let class = class(c, separators);
        let word = |kind: Kind| Word {
            start: start_of(line, separators, kind, i),
            end: i,
            kind,
            next: class,
        };
        match class {
            Class::Regular => {
                if kind == Some(Kind::Separator) {
                    return Some(word(Kind::Separator));
                }
                kind = Some(Kind::Regular);
            }
            Class::Separator => {
                if kind == Some(Kind::Regular) {
                    return Some(word(Kind::Regular));
                }
                kind = Some(Kind::Separator);
            }
            Class::Whitespace => {
                if let Some(k) = kind {
                    return Some(word(k));
                }
            }
        }
    }
    kind.map(|kind| Word {
        start: start_of(line, separators, kind, line.len()),
        end: line.len(),
        kind,
        next: Class::Whitespace,
    })
}

/// Where the word of `kind` ending at `before` starts.
fn start_of(line: &str, separators: &str, kind: Kind, before: usize) -> usize {
    for (i, c) in line[..before].char_indices().rev() {
        match (class(c, separators), kind) {
            (Class::Whitespace, _)
            | (Class::Separator, Kind::Regular)
            | (Class::Regular, Kind::Separator) => {
                return i + c.len_utf8();
            }
            _ => {}
        }
    }
    0
}

/// Whether `w` is a single separator character.
fn single(line: &str, w: &Word) -> bool {
    w.kind == Kind::Separator && line[w.start..w.end].chars().count() == 1
}

/// Where a word move left from `p` stops (VS Code's `moveWordLeft`).
pub(crate) fn move_left(
    text: &Text,
    p: Position,
    stop: Stop,
    many_cursors: bool,
    separators: &str,
) -> Position {
    let separators = if stop == Stop::Accessibility {
        DEFAULT_SEPARATORS
    } else {
        separators
    };
    let (mut line, mut column) = (p.line, p.column);
    if column == 0 && line > 0 {
        line -= 1;
        column = text.line(line).len();
    }
    let l = text.line(line);
    let mut prev = previous(l, column, separators);
    let column = match stop {
        Stop::Start => prev.map_or(0, |w| w.start),
        Stop::StartFast => {
            if let Some(w) = prev
                && !many_cursors
                && single(l, &w)
                && w.next == Class::Regular
            {
                prev = previous(l, w.start, separators);
            }
            prev.map_or(0, |w| w.start)
        }
        Stop::Accessibility => {
            while let Some(w) = prev
                && w.kind == Kind::Separator
            {
                prev = previous(l, w.start, separators);
            }
            prev.map_or(0, |w| w.start)
        }
        Stop::End => {
            if let Some(w) = prev
                && column <= w.end
            {
                prev = previous(l, w.start, separators);
            }
            prev.map_or(0, |w| w.end)
        }
    };
    Position::new(line, column)
}

/// Where a word move right from `p` stops (VS Code's `moveWordRight`).
pub(crate) fn move_right(text: &Text, p: Position, stop: Stop, separators: &str) -> Position {
    let separators = if stop == Stop::Accessibility {
        DEFAULT_SEPARATORS
    } else {
        separators
    };
    let (mut line, mut column) = (p.line, p.column);
    let mut moved_down = false;
    if column == text.line(line).len() && line + 1 < text.line_count() {
        moved_down = true;
        line += 1;
        column = 0;
    }
    let l = text.line(line);
    let mut next_word = next(l, column, separators);
    let column = match stop {
        Stop::End => {
            if let Some(w) = next_word
                && single(l, &w)
                && w.next == Class::Regular
            {
                next_word = next(l, w.end, separators);
            }
            next_word.map_or(l.len(), |w| w.end)
        }
        Stop::Accessibility => {
            // Past a line end, as if before the first character.
            let from = if moved_down { None } else { Some(column) };
            while let Some(w) = next_word
                && (w.kind == Kind::Separator || from.is_some_and(|c| w.start <= c))
            {
                next_word = next(l, w.end, separators);
            }
            next_word.map_or(l.len(), |w| w.start)
        }
        Stop::Start | Stop::StartFast => {
            if let Some(w) = next_word
                && !moved_down
                && column >= w.start
            {
                next_word = next(l, w.end, separators);
            }
            next_word.map_or(l.len(), |w| w.start)
        }
    };
    Position::new(line, column)
}

/// What deleting a word left from caret `p` deletes (VS Code's
/// `deleteWordLeft`, without the language's pairs): with `blanks`, a run
/// of two or more spaces and tabs before it alone; else back to a word's
/// start (`Stop::Start`) or end.
pub(crate) fn delete_left(
    text: &Text,
    p: Position,
    stop: Stop,
    blanks: bool,
    separators: &str,
) -> Option<(Position, Position)> {
    if p == Position::new(0, 0) {
        return None;
    }
    let l = text.line(p.line);
    if blanks {
        let run = l[..p.column].len() - l[..p.column].trim_end_matches([' ', '\t']).len();
        if run >= 2 {
            return Some((Position::new(p.line, p.column - run), p));
        }
    }
    let mut prev = previous(l, p.column, separators);
    let at = |prev: Option<Word>, end: bool| match prev {
        Some(w) => Position::new(p.line, if end { w.end } else { w.start }),
        None if p.column > 0 => Position::new(p.line, 0),
        None => Position::new(p.line - 1, text.line(p.line - 1).len()),
    };
    if stop == Stop::Start {
        return Some((at(prev, false), p));
    }
    if let Some(w) = prev
        && p.column <= w.end
    {
        prev = previous(l, w.start, separators);
    }
    Some((at(prev, true), p))
}

/// What deleting a word right from caret `p` deletes (VS Code's
/// `deleteWordRight`): with `blanks`, the spaces and tabs after it alone;
/// else to a word's end (`Stop::End`) or start.
pub(crate) fn delete_right(
    text: &Text,
    p: Position,
    stop: Stop,
    blanks: bool,
    separators: &str,
) -> Option<(Position, Position)> {
    let last = text.line_count() - 1;
    let l = text.line(p.line);
    if p.line == last && p.column == l.len() {
        return None;
    }
    if blanks {
        let run = l[p.column..].len() - l[p.column..].trim_start_matches([' ', '\t']).len();
        if run > 0 {
            return Some((p, Position::new(p.line, p.column + run)));
        }
    }
    let mut next_word = next(l, p.column, separators);
    if stop != Stop::End
        && let Some(w) = next_word
        && p.column >= w.start
    {
        next_word = next(l, w.end, separators);
    }
    let to = match next_word {
        Some(w) => Position::new(p.line, if stop == Stop::End { w.end } else { w.start }),
        None if p.column < l.len() || p.line == last => Position::new(p.line, l.len()),
        None => {
            let below = text.line(p.line + 1);
            let column = next(below, 0, separators).map_or(below.len(), |w| w.start);
            Position::new(p.line + 1, column)
        }
    };
    Some((p, to))
}

/// What `deleteInsideWord` deletes at caret `p`: the blanks around it, or
/// the word it touches with the blanks after (or before) it, or what's
/// between the words around it.
pub(crate) fn delete_inside(
    text: &Text,
    p: Position,
    only_word: bool,
    separators: &str,
) -> (Position, Position) {
    let l = text.line(p.line);
    let at = |c: usize| Position::new(p.line, c);
    let blank = |i: usize| matches!(l.as_bytes().get(i), Some(b' ' | b'\t'));
    // Blanks on both sides: all of them.
    if !l.is_empty() {
        let left = p.column.saturating_sub(1);
        let right = p.column.min(l.len() - 1);
        if blank(left) && blank(right) {
            let mut start = left;
            while start > 0 && blank(start - 1) {
                start -= 1;
            }
            let mut end = right;
            while end + 1 < l.len() && blank(end + 1) {
                end += 1;
            }
            return (at(start), at(end + 1));
        }
    }
    if l.is_empty() {
        return if p.line > 0 {
            (
                Position::new(p.line - 1, text.line(p.line - 1).len()),
                at(0),
            )
        } else if p.line + 1 < text.line_count() {
            (at(0), Position::new(p.line + 1, 0))
        } else {
            (at(0), at(0))
        };
    }
    let around = |s: usize, e: usize| (at(s.min(p.column)), at(e.max(p.column)));
    let touches = |w: &Word| w.start <= p.column && p.column <= w.end;
    let with_blanks = |w: &Word| {
        let (mut s, mut e) = (w.start, w.end);
        if only_word {
            return around(s, e);
        }
        let mut right = false;
        while e < l.len() && blank(e) {
            right = true;
            e += 1;
        }
        if !right {
            while s > 0 && blank(s - 1) {
                s -= 1;
            }
        }
        around(s, e)
    };
    let prev = previous(l, p.column, separators);
    if let Some(w) = prev
        && touches(&w)
    {
        return with_blanks(&w);
    }
    let next_word = next(l, p.column, separators);
    if let Some(w) = next_word
        && touches(&w)
    {
        return with_blanks(&w);
    }
    match (prev, next_word) {
        (Some(a), Some(b)) => around(a.end, b.start),
        (Some(a), None) => around(a.start, a.end),
        (None, Some(b)) => around(b.start, b.end),
        (None, None) => around(0, l.len()),
    }
}

/// The regular word at caret `p`: the one it's in or ends, else the one it
/// starts (VS Code's `getWordAtPosition`).
pub(crate) fn at(text: &Text, p: Position, separators: &str) -> Option<(usize, usize)> {
    let l = text.line(p.line);
    let within = |w: &Word| w.kind == Kind::Regular && w.start <= p.column && p.column <= w.end;
    previous(l, p.column, separators)
        .filter(within)
        .or_else(|| next(l, p.column, separators).filter(within))
        .map(|w| (w.start, w.end))
}

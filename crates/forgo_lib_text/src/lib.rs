//! Text being edited, as an editor holds it: lines, places in them (a line
//! and a byte, or a column in UTF-16 code units as JavaScript and the DOM
//! count), and edits that say which lines they replaced. No dependencies.
//!
//! ```
//! use forgo_lib_text::{Position, Text};
//!
//! let mut text = Text::new("fn main() {\n    print(\"é\");\n}\n");
//! // The last line is the empty one after the final break.
//! assert_eq!(text.line_count(), 4);
//! assert_eq!(text.line(1), "    print(\"é\");");
//!
//! // `é` is two bytes, and one UTF-16 code unit.
//! assert_eq!(text.utf16_column(Position::new(1, 13)), 12);
//! assert_eq!(text.from_utf16(1, 12), Ok(Position::new(1, 13)));
//!
//! // Replacing it with two lines: line 1 became lines 1 and 2.
//! let change = text.edit(Position::new(1, 11), Position::new(1, 13), "a\nb");
//! assert_eq!((change.start, change.removed, change.inserted), (1, 1, 2));
//! assert_eq!(text.to_string(), "fn main() {\n    print(\"a\nb\");\n}\n");
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod batch;
pub mod chars;
mod history;
mod selection;

pub use batch::{Applied, Batch, Editable, Made, Stickiness};
pub use history::History;
pub use selection::{Cursor, Cursors, Origin, Selection, Whole};

use std::fmt;

/// A place in a [`Text`]: a line (from 0) and a byte in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    /// The line, from 0.
    pub line: usize,
    /// The byte in the line, from 0 (at a character's start).
    pub column: usize,
}

impl Position {
    /// Line `line`, byte `column`.
    pub const fn new(line: usize, column: usize) -> Position {
        Position { line, column }
    }
}

/// A change to a text: from `from` to `to` (as the text was) replaced with
/// `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// Where the replaced text starts.
    pub from: Position,
    /// Where it ends (not included).
    pub to: Position,
    /// What replaces it.
    pub text: String,
}

/// The lines an edit replaced: `removed` lines from `start` (those the
/// edit touched) are now `inserted` lines from `start`, and the lines
/// after them moved by `inserted - removed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// The first line the edit touched.
    pub start: usize,
    /// How many lines it touched (at least one).
    pub removed: usize,
    /// How many lines are there now (at least one).
    pub inserted: usize,
}

/// A text as lines, each kept with its line break (`\n` or `\r\n`). An
/// empty text, or one that ends with a line break, has an empty last line,
/// as an editor shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    lines: Vec<String>,
}

impl Default for Text {
    /// An empty text: one empty line.
    fn default() -> Text {
        Text::new("")
    }
}

impl Text {
    /// `text`, in lines.
    pub fn new(text: &str) -> Text {
        Text { lines: split(text) }
    }

    /// How many lines it has (an empty text has one, empty).
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Line `i` (from 0), without its line break.
    ///
    /// # Panics
    ///
    /// If there's no line `i`.
    pub fn line(&self, i: usize) -> &str {
        let t = &self.lines[i];
        t.strip_suffix("\r\n")
            .or_else(|| t.strip_suffix('\n'))
            .unwrap_or(t)
    }

    /// Line `i` (from 0) with its line break, if it has one (all but the
    /// last do).
    ///
    /// # Panics
    ///
    /// If there's no line `i`.
    pub fn line_with_break(&self, i: usize) -> &str {
        &self.lines[i]
    }

    /// Replaces the text from `from` to `to` (not after it) with `text`,
    /// and says which lines that replaced.
    ///
    /// # Panics
    ///
    /// If a line is past the last, a column past its line's end (its line
    /// break not counted) or not at a character's start, or `to` is before
    /// `from`.
    pub fn edit(&mut self, from: Position, to: Position, text: &str) -> Change {
        assert!(from <= to, "an edit from {from:?} to {to:?}");
        for p in [from, to] {
            let line = self.line(p.line);
            assert!(
                line.is_char_boundary(p.column),
                "{p:?} is past its line's end or inside a character",
            );
        }
        let (a, b) = (from.line, to.line);
        let last = &self.lines[b];
        let mut joined = String::with_capacity(from.column + text.len() + last.len() - to.column);
        joined.push_str(&self.lines[a][..from.column]);
        joined.push_str(text);
        joined.push_str(&last[to.column..]);
        let mut new = split(&joined);
        if b + 1 < self.lines.len() {
            // `joined` ends with the last replaced line's break: the line
            // after it is the next one, not a new empty one.
            new.pop();
        }
        let inserted = new.len();
        self.lines.splice(a..=b, new);
        Change {
            start: a,
            removed: b - a + 1,
            inserted,
        }
    }

    /// The text from `from` to `to`, line breaks as they are.
    ///
    /// # Panics
    ///
    /// If a place is outside the text or not at a character's start, or
    /// `to` is before `from`.
    pub fn slice(&self, from: Position, to: Position) -> String {
        assert!(from <= to, "a slice from {from:?} to {to:?}");
        if from.line == to.line {
            return self.line_with_break(from.line)[from.column..to.column].to_string();
        }
        let mut out = self.lines[from.line][from.column..].to_string();
        for line in &self.lines[from.line + 1..to.line] {
            out.push_str(line);
        }
        out.push_str(&self.lines[to.line][..to.column]);
        out
    }

    /// Makes `edit`: [`Text::edit`].
    pub fn apply(&mut self, edit: &Edit) -> Change {
        self.edit(edit.from, edit.to, &edit.text)
    }

    /// The column of `p` in UTF-16 code units (a column past its line's
    /// end counts as the end).
    ///
    /// # Panics
    ///
    /// If there's no line `p.line`, or `p.column` is inside a character.
    pub fn utf16_column(&self, p: Position) -> usize {
        let line = self.line(p.line);
        line[..p.column.min(line.len())].encode_utf16().count()
    }

    /// The place at line `line`, column `column` in UTF-16 code units.
    pub fn from_utf16(&self, line: usize, column: usize) -> Result<Position, Utf16Error> {
        if line >= self.lines.len() {
            return Err(Utf16Error::NoLine {
                line,
                lines: self.lines.len(),
            });
        }
        let text = self.line(line);
        let mut units = 0;
        for (byte, c) in text.char_indices() {
            if units == column {
                return Ok(Position::new(line, byte));
            }
            units += c.len_utf16();
            if units > column {
                return Err(Utf16Error::InsideCharacter { line, column });
            }
        }
        if units == column {
            Ok(Position::new(line, text.len()))
        } else {
            Err(Utf16Error::PastEnd {
                line,
                column,
                length: units,
            })
        }
    }
}

impl fmt::Display for Text {
    /// The whole text, line breaks and all.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.lines.iter().try_for_each(|l| f.write_str(l))
    }
}

/// Why a place in UTF-16 code units ([`Text::from_utf16`]) isn't in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Utf16Error {
    /// The text has no such line.
    NoLine {
        /// The line asked for.
        line: usize,
        /// How many lines the text has.
        lines: usize,
    },
    /// The column is inside a character of two code units (a surrogate
    /// pair).
    InsideCharacter {
        /// The line.
        line: usize,
        /// The column asked for.
        column: usize,
    },
    /// The column is past the line's end.
    PastEnd {
        /// The line.
        line: usize,
        /// The column asked for.
        column: usize,
        /// The line's length in UTF-16 code units.
        length: usize,
    },
}

impl fmt::Display for Utf16Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Utf16Error::NoLine { line, lines } => {
                write!(f, "no line {line}: the document has {lines}")
            }
            Utf16Error::InsideCharacter { line, column } => {
                write!(f, "column {column} of line {line} is inside a character")
            }
            Utf16Error::PastEnd {
                line,
                column,
                length,
            } => write!(f, "column {column} is past line {line}'s end ({length})"),
        }
    }
}

impl std::error::Error for Utf16Error {}

/// `text` in lines, each with its line break (an empty last line after a
/// final break, as an editor shows it).
fn split(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
    if text.is_empty() || text.ends_with('\n') {
        lines.push(String::new());
    }
    lines
}

// Everything public can be shared and sent between threads.
const _: () = {
    const fn shareable<T: Send + Sync>() {}
    shareable::<Position>();
    shareable::<Edit>();
    shareable::<Change>();
    shareable::<Text>();
    shareable::<Utf16Error>();
    shareable::<Selection>();
    shareable::<Cursor>();
    shareable::<Cursors>();
    shareable::<Batch>();
    shareable::<Applied>();
    shareable::<History>();
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        for (text, lines) in [
            ("", vec![""]),
            ("a", vec!["a"]),
            ("a\n", vec!["a", ""]),
            ("a\r\nb", vec!["a", "b"]),
            ("\n\n", vec!["", "", ""]),
            ("a\rb", vec!["a\rb"]),
        ] {
            let t = Text::new(text);
            let got: Vec<&str> = (0..t.line_count()).map(|i| t.line(i)).collect();
            assert_eq!(got, lines, "{text:?}");
            assert_eq!(t.to_string(), text);
        }
        assert_eq!(Text::new("a\r\nb").line_with_break(0), "a\r\n");
        assert_eq!(Text::default(), Text::new(""));
    }

    /// Random edits, each the same as replacing that part of the whole
    /// text as a string; and the change says which lines it replaced.
    #[test]
    fn edits_as_whole_texts() {
        let pieces = ["", "a", "é", "\n", "\r\n", "xy\nz", "😀", "\n\n"];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for _ in 0..200 {
            let mut text = Text::new("");
            let mut whole = String::new();
            for _ in 0..30 {
                // Two places, as bytes in the whole text.
                let places: Vec<usize> = (0..=whole.len())
                    .filter(|&i| whole.is_char_boundary(i) && !whole[..i].ends_with('\r'))
                    .collect();
                let (mut x, mut y) = (places[next(places.len())], places[next(places.len())]);
                if x > y {
                    std::mem::swap(&mut x, &mut y);
                }
                let at = |i: usize| {
                    let line = whole[..i].matches('\n').count();
                    let start = whole[..i].rfind('\n').map_or(0, |s| s + 1);
                    Position::new(line, i - start)
                };
                let piece = pieces[next(pieces.len())];
                let before_lines = text.line_count();
                let (from, to) = (at(x), at(y));
                let change = text.edit(from, to, piece);
                whole.replace_range(x..y, piece);
                assert_eq!(text.to_string(), whole);
                assert_eq!(text.line_count(), whole.split('\n').count());
                assert_eq!(change.start, from.line);
                assert_eq!(change.removed, to.line - from.line + 1);
                assert_eq!(
                    text.line_count() + change.removed,
                    before_lines + change.inserted
                );
            }
        }
    }

    #[test]
    fn utf16() {
        let t = Text::new("a😀é\nb");
        // a (1), 😀 (2), é (1).
        assert_eq!(t.utf16_column(Position::new(0, 1)), 1);
        assert_eq!(t.utf16_column(Position::new(0, 5)), 3);
        assert_eq!(t.utf16_column(Position::new(0, 7)), 4);
        assert_eq!(t.utf16_column(Position::new(0, 99)), 4);
        assert_eq!(t.from_utf16(0, 3), Ok(Position::new(0, 5)));
        assert_eq!(t.from_utf16(0, 4), Ok(Position::new(0, 7)));
        assert_eq!(t.from_utf16(1, 1), Ok(Position::new(1, 1)));
        assert_eq!(
            t.from_utf16(0, 2).unwrap_err().to_string(),
            "column 2 of line 0 is inside a character"
        );
        assert_eq!(
            t.from_utf16(0, 5).unwrap_err().to_string(),
            "column 5 is past line 0's end (4)"
        );
        assert_eq!(
            t.from_utf16(2, 0).unwrap_err().to_string(),
            "no line 2: the document has 2"
        );
        for line in 0..t.line_count() {
            for (byte, _) in t.line(line).char_indices() {
                let p = Position::new(line, byte);
                assert_eq!(t.from_utf16(line, t.utf16_column(p)), Ok(p));
            }
        }
    }

    #[test]
    fn apply() {
        let mut t = Text::new("ab\ncd");
        let edit = Edit {
            from: Position::new(0, 1),
            to: Position::new(1, 1),
            text: "X".into(),
        };
        assert_eq!(
            t.apply(&edit),
            Change {
                start: 0,
                removed: 2,
                inserted: 1
            }
        );
        assert_eq!(t.to_string(), "aXd");
    }

    #[test]
    #[should_panic(expected = "inside a character")]
    fn edit_inside_a_character() {
        Text::new("é").edit(Position::new(0, 1), Position::new(0, 1), "");
    }
}

//! VS Code's multi-cursor commands (`multicursor.ts`): adding a cursor at
//! the next match of the selection (Cmd+D) and its relatives, selecting
//! every match, cursors above and below, cursors at selected lines' ends.

use crate::editor::Editor;
use crate::find::{self, Query};
use crate::moves;
use crate::words;
use forgo_lib_text::{Cursor, Position, Selection};

/// A run of Cmd+D and its relatives (VS Code's `MultiCursorSession`): what's
/// searched for, and the word a caret starts it on, to select first.
#[derive(Clone, Debug)]
pub(crate) struct Session {
    query: Query,
    current: Option<Selection>,
}

impl Editor<'_> {
    /// The session, made if there's none (VS Code's
    /// `MultiCursorSession.create`): from a single caret, its word, found
    /// whole and with case; from the primary selection, its text, found as
    /// the find options say.
    fn session(&mut self) -> bool {
        if self.find.is_some() {
            return true;
        }
        let selections = self.cursors.selections();
        let single_caret = selections.len() == 1 && selections[0].is_empty();
        let (whole_word, match_case) = if single_caret {
            (true, true)
        } else {
            (self.options.find_whole_word, self.options.find_match_case)
        };
        let s = selections[0];
        let text = self.document.as_text();
        let (search, current) = if s.is_empty() {
            let Some((start, end)) = words::at(text, s.start(), &self.options.word_separators)
            else {
                return false;
            };
            let line = s.start().line;
            (
                text.line(line)[start..end].to_string(),
                Some(Selection::new(
                    Position::new(line, start),
                    Position::new(line, end),
                )),
            )
        } else {
            (text.slice(s.start(), s.end()).replace("\r\n", "\n"), None)
        };
        self.find = Some(Session {
            query: Query {
                text: search,
                match_case,
                whole_word: whole_word.then(|| self.options.word_separators.clone()),
            },
            current,
        });
        true
    }

    /// The next match after (or `before`) the selection added last; the
    /// word a caret started the session on, first.
    fn next_match(&mut self, before: bool) -> Option<Selection> {
        let session = self.find.as_mut()?;
        if let Some(current) = session.current.take() {
            return Some(current);
        }
        let selections = self.cursors.selections();
        let last = selections[selections.len() - 1];
        let text = self.document.as_text();
        let (start, end) = if before {
            find::previous(text, last.start(), &session.query)?
        } else {
            find::next(text, last.end(), &session.query)?
        };
        Some(Selection::new(start, end))
    }

    /// Cmd+D and its relatives: the next (or previous) match added as a
    /// cursor, or put in place of the selection added last (`replace`).
    pub(crate) fn add_match(&mut self, before: bool, replace: bool) -> bool {
        if self.find.is_none() && !before && !replace {
            // Many cursors not all on the same text: each caret's word
            // selected, and that's all (VS Code's controller).
            let selections = self.cursors.selections();
            if selections.len() > 1 && !self.same_text(&selections) {
                let text = self.document.as_text();
                let separators = &self.options.word_separators;
                let expanded: Vec<Selection> = selections
                    .iter()
                    .map(|&s| {
                        if !s.is_empty() {
                            return s;
                        }
                        match words::at(text, s.start(), separators) {
                            Some((a, b)) => Selection::new(
                                Position::new(s.start().line, a),
                                Position::new(s.start().line, b),
                            ),
                            None => s,
                        }
                    })
                    .collect();
                self.cursors.set_selections(&expanded);
                return false;
            }
        }
        if !self.session() {
            return false;
        }
        let Some(found) = self.next_match(before) else {
            return false;
        };
        let mut selections = self.cursors.selections();
        if replace {
            selections.pop();
        }
        selections.push(found);
        self.cursors.set_selections(&selections);
        false
    }

    /// Whether every selection has the first's text (VS Code's
    /// `modelRangesContainSameText`), ignoring case unless the find options
    /// match it.
    fn same_text(&self, selections: &[Selection]) -> bool {
        let text = self.document.as_text();
        let first = text.slice(selections[0].start(), selections[0].end());
        selections[1..].iter().all(|s| {
            if s.is_empty() {
                return false;
            }
            let this = text.slice(s.start(), s.end());
            if self.options.find_match_case {
                this == first
            } else {
                this.to_lowercase() == first.to_lowercase()
            }
        })
    }

    /// Every match selected, the one at the primary selection primary
    /// (VS Code's `selectAll` of the controller: Cmd+Shift+L).
    pub(crate) fn select_highlights(&mut self) -> bool {
        if !self.session() {
            return false;
        }
        let Some(session) = &self.find else {
            return false;
        };
        let mut matches: Vec<Selection> = find::all(self.document.as_text(), &session.query)
            .into_iter()
            .map(|(s, e)| Selection::new(s, e))
            .collect();
        if matches.is_empty() {
            return false;
        }
        let primary = self.cursors.primary().selection;
        if let Some(i) = matches
            .iter()
            .position(|m| m.start() <= primary.end() && primary.start() <= m.end())
        {
            matches.swap(0, i);
        }
        self.cursors.set_selections(&matches);
        false
    }

    /// A cursor above (or below) each, at the visible column it has or
    /// wants (VS Code's `addCursorUp`, `addCursorDown`, `translateUp`):
    /// none past the first or last line.
    pub(crate) fn insert_cursor(&mut self, up: bool) -> bool {
        self.history.stop();
        let rows = self.rows();
        let tab = self.options.tab_size;
        let mut out = Vec::with_capacity(self.cursors.len() * 2);
        for &c in self.cursors.all() {
            out.push(c);
            let s = c.selection;
            let (anchor, anchor_leftover) =
                moves::vertical(rows, s.anchor, c.anchor_leftover, 1, up, false, tab);
            let (head, leftover) = moves::vertical(rows, s.head, c.leftover, 1, up, false, tab);
            out.push(Cursor {
                selection: Selection::new(anchor, head),
                leftover,
                anchor_leftover,
                origin: None,
            });
        }
        self.cursors.set(out);
        false
    }

    /// A caret at the end of each line of each selection, and at its end
    /// (VS Code's `insertCursorAtEndOfEachLineSelected`); a selection
    /// ending at a line's start leaves that line out.
    pub(crate) fn cursors_at_line_ends(&mut self) -> bool {
        let text = self.document.as_text();
        let mut out = Vec::new();
        for s in self.cursors.selections() {
            if s.is_empty() {
                continue;
            }
            let (start, end) = (s.start(), s.end());
            for line in start.line..end.line {
                out.push(Selection::caret(Position::new(line, text.line(line).len())));
            }
            if end.column > 0 {
                out.push(Selection::caret(end));
            }
        }
        if !out.is_empty() {
            self.cursors.set_selections(&out);
        }
        false
    }
}

/// A column selection in progress (VS Code's `IColumnSelectData`): from a
/// line and visible column to a line and visible column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColumnSelect {
    from_line: usize,
    from_column: usize,
    to_line: usize,
    to_column: usize,
}

/// Where a column selection goes next (VS Code's column select commands).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnMove {
    /// A visible column left (`cursorColumnSelectLeft`).
    Left,
    /// A visible column right, as far as the longest line's end
    /// (`cursorColumnSelectRight`).
    Right,
    /// A line up (`cursorColumnSelectUp`).
    Up,
    /// A line down (`cursorColumnSelectDown`).
    Down,
    /// A page up (`cursorColumnSelectPageUp`).
    PageUp,
    /// A page down (`cursorColumnSelectPageDown`).
    PageDown,
}

impl Editor<'_> {
    /// The column selection in progress, or one from the primary cursor
    /// (VS Code's `getCursorColumnSelectData`).
    fn column_data(&self) -> ColumnSelect {
        if let Some(c) = self.column {
            return c;
        }
        let text = self.document.as_text();
        let tab = self.options.tab_size;
        let s = self.cursors.primary().selection;
        let visible =
            |p: Position| forgo_lib_text::chars::visible_column(text.line(p.line), p.column, tab);
        ColumnSelect {
            from_line: s.anchor.line,
            from_column: visible(s.anchor),
            to_line: s.head.line,
            to_column: visible(s.head),
        }
    }

    /// One selection per line from `from` to `to`, between the visible
    /// columns (VS Code's `ColumnSelection.columnSelect`): lines that end
    /// before the rectangle left out, unless all do (then a caret at each
    /// line's end).
    fn column_select(&mut self, c: ColumnSelect) -> bool {
        use forgo_lib_text::chars::{column_from_visible, visible_column};
        let text = self.document.as_text();
        let tab = self.options.tab_size;
        let reversed = c.from_line > c.to_line;
        let count = c.from_line.abs_diff(c.to_line) + 1;
        let line_at = |i: usize| {
            if reversed {
                c.from_line - i
            } else {
                c.from_line + i
            }
        };
        let (ltr, rtl) = (c.from_column < c.to_column, c.from_column > c.to_column);
        let mut out = Vec::new();
        let rows = self.rows();
        let shown = || (0..count).map(line_at).filter(|&l| !rows.is_hidden(l));
        for line in shown() {
            let l = text.line(line);
            let start = column_from_visible(l, c.from_column, tab);
            let end = column_from_visible(l, c.to_column, tab);
            let (vs, ve) = (visible_column(l, start, tab), visible_column(l, end, tab));
            if ltr && (vs > c.to_column || ve < c.from_column) {
                continue;
            }
            if rtl && (ve > c.from_column || vs < c.to_column) {
                continue;
            }
            out.push(Selection::new(
                Position::new(line, start),
                Position::new(line, end),
            ));
        }
        if out.is_empty() {
            for line in shown() {
                out.push(Selection::caret(Position::new(line, text.line(line).len())));
            }
        }
        self.history.stop();
        self.cursors.set_selections(&out);
        self.column = Some(c);
        false
    }

    /// A column selection from a click: to line `line`, visible column
    /// `column`, from where the last one started (`extend`) or from there
    /// (VS Code's `columnSelect`).
    pub(crate) fn column_select_to(&mut self, line: usize, column: usize, extend: bool) -> bool {
        let line = line.min(self.document.as_text().line_count() - 1);
        let prev = self.column_data();
        let (from_line, from_column) = if extend {
            (prev.from_line, prev.from_column)
        } else {
            (line, column)
        };
        self.column_select(ColumnSelect {
            from_line,
            from_column,
            to_line: line,
            to_column: column,
        })
    }

    /// The column selection moved (VS Code's `columnSelectLeft` and the
    /// others).
    pub(crate) fn column_select_move(&mut self, to: ColumnMove) -> bool {
        let text = self.document.as_text();
        let tab = self.options.tab_size;
        let mut c = self.column_data();
        match to {
            ColumnMove::Left => c.to_column = c.to_column.saturating_sub(1),
            ColumnMove::Right => {
                let (a, b) = (c.from_line.min(c.to_line), c.from_line.max(c.to_line));
                let widest = (a..=b)
                    .map(|l| {
                        forgo_lib_text::chars::visible_column(text.line(l), text.line(l).len(), tab)
                    })
                    .max()
                    .unwrap_or(0);
                if c.to_column < widest {
                    c.to_column += 1;
                }
            }
            ColumnMove::Up | ColumnMove::PageUp => {
                let n = if to == ColumnMove::Up {
                    1
                } else {
                    self.options.page_size
                };
                let rows = self.rows();
                c.to_line = rows.line(rows.row(c.to_line).saturating_sub(n));
            }
            ColumnMove::Down | ColumnMove::PageDown => {
                let n = if to == ColumnMove::Down {
                    1
                } else {
                    self.options.page_size
                };
                let rows = self.rows();
                c.to_line = rows.line(rows.row(c.to_line) + n);
            }
        }
        self.column_select(c)
    }
}

//! Indenting as VS Code's editor does it: Tab and Shift+Tab (`tab`,
//! `outdent`, `TabOperation`), and indenting and outdenting lines
//! (`editor.action.indentLines`, `outdentLines`, `ShiftCommand`).
//!
//! The language's part, the indentation a blank line should have and the
//! lines its Enter rules leave out of line, comes with step 3e; these are
//! VS Code's rules for plain text.

use crate::editor::{Editor, Options};
use crate::edits::{After, Kind, Plan, normalize_indentation, tracking};
use forgo_lib_text::chars::{next_tab_stop, prev_tab_stop, visible_column};
use forgo_lib_text::{Position, Selection, Text};
use std::collections::BTreeSet;

/// Whether `line` is all whitespace, as JavaScript's `/^\s*$/` reads it.
fn blank(line: &str) -> bool {
    line.chars()
        .all(|c| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
}

/// The bytes of `line`'s indentation (its spaces and tabs).
fn indentation(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// The indentation for a line whose content starts at byte `end`: to the
/// next indent stop, or with `unshift` the one before (VS Code's
/// `ShiftCommand.shiftIndent`, `unshiftIndent`).
fn shifted(line: &str, end: usize, unshift: bool, o: &Options) -> String {
    let column = visible_column(line, end, o.tab_size);
    let (unit, size) = if o.insert_spaces {
        (" ".repeat(o.indent_size), o.indent_size)
    } else {
        ("\t".to_string(), o.tab_size)
    };
    let stop = if unshift {
        prev_tab_stop(column, size)
    } else {
        next_tab_stop(column, size)
    };
    unit.repeat(stop / size)
}

/// Selection `s`'s lines indented, or outdented with `unshift` (VS Code's
/// `ShiftCommand`). A selection ending at a later line's start leaves that
/// line out; empty lines are indented only when the selection is on one
/// line. Lines an earlier cursor shifted (`done`) are left out: two cursors
/// on a line shift it once (DESIGN.md).
fn shift(
    text: &Text,
    s: Selection,
    unshift: bool,
    o: &Options,
    done: &mut BTreeSet<usize>,
) -> Plan {
    let (start, end) = (s.start(), s.end());
    let last = if end.column == 0 && start.line != end.line {
        end.line - 1
    } else {
        end.line
    };
    let empty_lines = start.line == last;
    let mut edits = Vec::new();
    let mut keep_start = false;
    // A caret on a blank line goes to the end of its new indentation.
    let caret_to_end = if o.use_tab_stops {
        s.is_empty() && blank(text.line(start.line))
    } else {
        !unshift && s.is_empty() && text.line(start.line).is_empty()
    };
    for l in start.line..=last {
        let line = text.line(l);
        let indent = indentation(line);
        if (unshift && indent == 0) || (!empty_lines && !unshift && line.is_empty()) {
            continue;
        }
        if !done.insert(l) {
            continue;
        }
        let at = Position::new(l, 0);
        if o.use_tab_stops {
            let to = shifted(line, indent, unshift, o);
            edits.push((at, Position::new(l, indent), to));
            if l == start.line && !s.is_empty() {
                keep_start = start.column <= indent;
            }
        } else if unshift {
            // An indent's worth, or up to a tab.
            let mut n = indent.min(o.indent_size);
            if let Some(i) = line[..n].find('\t') {
                n = i + 1;
            }
            edits.push((at, Position::new(l, n), String::new()));
        } else {
            let one = if o.insert_spaces {
                " ".repeat(o.indent_size)
            } else {
                "\t".to_string()
            };
            edits.push((at, at, one));
            if l == start.line && !s.is_empty() {
                keep_start = start.column == 0;
            }
        }
    }
    let after = if caret_to_end {
        After::End
    } else {
        After::Tracked {
            stickiness: tracking(text, s),
            keep_start,
        }
    };
    Plan {
        selection: s,
        edits,
        after,
        auto_whitespace: false,
    }
}

/// Spaces to the next indent stop (or a tab) in place of selection `s`
/// (VS Code's `_replaceJumpToNextIndent`).
fn to_next_indent(text: &Text, s: Selection, o: &Options) -> Plan {
    let start = s.start();
    let insert = if o.insert_spaces {
        let column = visible_column(text.line(start.line), start.column, o.tab_size);
        " ".repeat(o.indent_size - column % o.indent_size)
    } else {
        "\t".to_string()
    };
    Plan::new(s, start, s.end(), insert)
}

impl Editor<'_> {
    /// Tab at every cursor (VS Code's `tab`, `TabOperation`). A caret on a
    /// blank line gives it one indent if it doesn't start with one, and
    /// otherwise goes on to the next indent stop, as a caret elsewhere
    /// does; a selection within a line is replaced by the same; a selection
    /// of whole lines, or of more than one, indents them.
    pub(crate) fn tab(&mut self) -> bool {
        let text = self.document.as_text();
        let o = &self.options;
        let mut done = BTreeSet::new();
        let plans: Vec<Plan> = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                let (start, end) = (s.start(), s.end());
                let line = text.line(start.line);
                if s.is_empty() {
                    // The language's indentation for the line comes with
                    // step 3e; in plain text it's one indent.
                    let good = normalize_indentation("\t", o);
                    let mut plan = if blank(line) && !line.starts_with(&good) {
                        let to = Position::new(start.line, line.len());
                        Plan::new(s, Position::new(start.line, 0), to, good)
                    } else {
                        to_next_indent(text, s, o)
                    };
                    plan.auto_whitespace = true;
                    plan
                } else if start.line == end.line && (start.column != 0 || end.column != line.len())
                {
                    to_next_indent(text, s, o)
                } else {
                    shift(text, s, false, o, &mut done)
                }
            })
            .collect();
        self.own_step(plans)
    }

    /// Every cursor's lines indented, or outdented with `unshift` (VS
    /// Code's `editor.action.indentLines`, `outdent`).
    pub(crate) fn shift_lines(&mut self, unshift: bool) -> bool {
        let text = self.document.as_text();
        let mut done = BTreeSet::new();
        let plans: Vec<Plan> = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| shift(text, s, unshift, &self.options, &mut done))
            .collect();
        self.own_step(plans)
    }

    /// `plans` made as a step of their own, undo stops before and after
    /// even when nothing changes (VS Code's `pushUndoStop` around
    /// `executeCommands`).
    fn own_step(&mut self, plans: Vec<Plan>) -> bool {
        self.history.stop();
        let changed = self.execute(plans, Kind::Other, false, false);
        self.history.stop();
        changed
    }
}

#[cfg(test)]
mod tests {
    use crate::{Command, Editor, Language, Position, Selection};

    fn p(line: usize, column: usize) -> Position {
        Position::new(line, column)
    }

    fn carets(e: &Editor) -> Vec<Position> {
        e.selections().iter().map(|s| s.head).collect()
    }

    /// Two cursors on a line shift it once, not twice as in VS Code, and
    /// both stay (DESIGN.md).
    #[test]
    fn two_cursors_on_a_line_shift_it_once() {
        let mut e = Editor::new(Language::plain_text(), "ab\ncd");
        e.set_selections(&[Selection::caret(p(0, 1)), Selection::caret(p(0, 2))]);
        assert!(e.run(Command::IndentLines));
        assert_eq!(e.text().to_string(), "    ab\ncd");
        assert_eq!(carets(&e), [p(0, 5), p(0, 6)]);
        assert!(e.run(Command::Outdent));
        assert_eq!(e.text().to_string(), "ab\ncd");
        assert_eq!(carets(&e), [p(0, 1), p(0, 2)]);
        // A selection ending on a line another starts on.
        e.set_selections(&[
            Selection::new(p(0, 0), p(1, 1)),
            Selection::new(p(1, 2), p(1, 2)),
        ]);
        e.run(Command::IndentLines);
        assert_eq!(e.text().to_string(), "    ab\n    cd");
    }

    /// Tab at carets on many lines, as one undo step.
    #[test]
    fn tab_at_many_cursors() {
        let mut e = Editor::new(Language::plain_text(), "a\n\n  b");
        let all = [p(0, 1), p(1, 0), p(2, 1)];
        e.set_selections(&all.map(Selection::caret));
        assert!(e.run(Command::Tab));
        assert_eq!(e.text().to_string(), "a   \n    \n     b");
        assert_eq!(carets(&e), [p(0, 4), p(1, 4), p(2, 4)]);
        e.run(Command::Undo);
        assert_eq!(e.text().to_string(), "a\n\n  b");
        assert_eq!(carets(&e), all);
    }

    /// Nothing to outdent changes nothing, and still ends the undo step.
    #[test]
    fn outdent_with_nothing_to_do() {
        let mut e = Editor::new(Language::plain_text(), "ab");
        e.run(Command::Type("x".into()));
        assert!(!e.run(Command::Outdent));
        e.run(Command::Type("y".into()));
        e.run(Command::Undo);
        assert_eq!(e.text().to_string(), "xab");
    }
}

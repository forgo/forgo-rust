//! Indenting as VS Code's editor does it: Tab and Shift+Tab (`tab`,
//! `outdent`, `TabOperation`), and indenting and outdenting lines
//! (`editor.action.indentLines`, `outdentLines`, `ShiftCommand`).
//!
//! The language's part is VS Code's too: the indentation a blank line
//! should have (`TabOperation._goodIndentForLine`), and the blanks a line's
//! on-enter rule left past an indent stop, which shifting keeps.

use crate::editor::{Editor, Options};
use crate::edits::{After, Kind, Plan, Track, normalize_indentation};
use crate::moves::is_js_space;
use crate::rules::{EnterAction, Lines, enter_action, tab_indent};
use forgo_lib_text::chars::{next_tab_stop, prev_tab_stop, visible_column};
use forgo_lib_text::{Position, Selection, Text};
use std::collections::{BTreeSet, HashMap};

/// Whether `line` is all whitespace, as JavaScript's `/^\s*$/` reads it.
fn blank(line: &str) -> bool {
    line.chars().all(is_js_space)
}

/// The bytes of `line`'s indentation (its spaces and tabs).
fn indentation(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// The indentation for a line whose content starts at byte `end`: to the
/// next indent stop, or with `unshift` the one before (VS Code's
/// `ShiftCommand.shiftIndent`, `unshiftIndent`).
pub(crate) fn shifted(line: &str, end: usize, unshift: bool, o: &Options) -> String {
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
/// `out_of_line` holds the on-enter rules' actions at the lines before
/// lines whose content starts past an indent stop.
fn shift(
    text: &Text,
    s: Selection,
    unshift: bool,
    o: &Options,
    done: &mut BTreeSet<usize>,
    out_of_line: &HashMap<usize, EnterAction>,
) -> Plan {
    let start = s.start();
    let last = last_line(s);
    let empty_lines = start.line == last;
    let mut previous_extra = 0;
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
        let mut indent = indentation(line);
        let extra = std::mem::take(&mut previous_extra);
        if (unshift && indent == 0) || (!empty_lines && !unshift && line.is_empty()) {
            continue;
        }
        if !done.insert(l) {
            continue;
        }
        if o.use_tab_stops
            && let Some(action) = out_of_line.get(&l)
        {
            // Blanks the rule appended (a comment's ` * `) aren't
            // indentation: they stay after it.
            let mut extra = extra;
            for ch in action.append.chars() {
                if extra >= o.indent_size || ch != ' ' {
                    break;
                }
                extra += 1;
            }
            extra = extra.saturating_sub(action.remove);
            for _ in 0..extra {
                if indent == 0 || !line[..indent].ends_with(' ') {
                    break;
                }
                indent -= 1;
            }
            previous_extra = extra;
            if unshift && indent == 0 {
                continue;
            }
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
        After::Tracked(Track {
            keep_start,
            ..Track::of(text, s)
        })
    };
    Plan {
        selection: s,
        edits,
        after,
        auto_whitespace: false,
        closes: None,
    }
}

/// The last line `s` shifts: not a later line it ends at the start of.
fn last_line(s: Selection) -> usize {
    let (start, end) = (s.start(), s.end());
    if end.column == 0 && start.line != end.line {
        end.line - 1
    } else {
        end.line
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
    /// blank line gives it the indentation the language's rules want there
    /// (one indent, in plain text) if it doesn't start with it, and
    /// otherwise goes on to the next indent stop, as a caret elsewhere
    /// does; a selection within a line is replaced by the same; a selection
    /// of whole lines, or of more than one, indents them.
    pub(crate) fn tab(&mut self) -> bool {
        let selections = self.cursors.selections();
        let good: Vec<Option<String>> = {
            let (lines, c, o) = self.rules();
            selections
                .iter()
                .map(|s| {
                    let line = lines.text(s.start().line);
                    (s.is_empty() && blank(&line)).then(|| {
                        let good = c.and_then(|c| tab_indent(c, o, &lines, s.start().line));
                        normalize_indentation(good.as_deref().unwrap_or("\t"), o)
                    })
                })
                .collect()
        };
        let out_of_line = self.out_of_line(&selections);
        let text = self.document.as_text();
        let o = &self.options;
        let mut done = BTreeSet::new();
        let plans: Vec<Plan> = selections
            .into_iter()
            .zip(good)
            .map(|(s, good)| {
                let (start, end) = (s.start(), s.end());
                let line = text.line(start.line);
                if s.is_empty() {
                    let mut plan = match good {
                        Some(good) if !line.starts_with(&good) => {
                            let to = Position::new(start.line, line.len());
                            Plan::new(s, Position::new(start.line, 0), to, good)
                        }
                        _ => to_next_indent(text, s, o),
                    };
                    plan.auto_whitespace = true;
                    plan
                } else if start.line == end.line && (start.column != 0 || end.column != line.len())
                {
                    to_next_indent(text, s, o)
                } else {
                    shift(text, s, false, o, &mut done, &out_of_line)
                }
            })
            .collect();
        self.own_step(plans)
    }

    /// Every cursor's lines indented, or outdented with `unshift` (VS
    /// Code's `editor.action.indentLines`, `outdent`).
    pub(crate) fn shift_lines(&mut self, unshift: bool) -> bool {
        let selections = self.cursors.selections();
        let out_of_line = self.out_of_line(&selections);
        let text = self.document.as_text();
        let mut done = BTreeSet::new();
        let plans: Vec<Plan> = selections
            .into_iter()
            .map(|s| shift(text, s, unshift, &self.options, &mut done, &out_of_line))
            .collect();
        self.own_step(plans)
    }

    /// For each line `selections` shift whose content starts past an
    /// indent stop, the on-enter rule's action at the end of the line
    /// before, if one matches (VS Code's `ShiftCommand`, with tab stops).
    fn out_of_line(&mut self, selections: &[Selection]) -> HashMap<usize, EnterAction> {
        let (lines, c, o) = self.rules();
        let mut out = HashMap::new();
        let Some(c) = c.filter(|_| o.use_tab_stops) else {
            return out;
        };
        for s in selections {
            for l in s.start().line.max(1)..=last_line(*s) {
                let line = lines.text(l);
                let column = visible_column(&line, indentation(&line), o.tab_size);
                if column.is_multiple_of(o.indent_size) {
                    continue;
                }
                let end = Position::new(l - 1, lines.text(l - 1).len());
                if let Some(action) = enter_action(c, o.auto_indent, &lines, end, end) {
                    out.insert(l, action);
                }
            }
        }
        out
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

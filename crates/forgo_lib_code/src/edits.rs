//! The editor's edits at every cursor, as VS Code makes them: one batch per
//! command (`CommandExecutor`), undo steps by the kind of edit
//! (`cursorTypeEditOperations.ts`), and typing, Enter, Backspace, Delete,
//! cut, copy and paste (`cursorTypeOperations.ts`,
//! `cursorDeleteOperations.ts`, `PasteOperation`, the view model's
//! `getPlainTextToCopy`).

use crate::editor::{AutoIndent, Editor, Options};
use crate::moves;
use crate::rules::{DocumentLines, Lines, enter_action, indent_for_enter, leading, unshift};
use forgo_lib_languages::{Configuration, Indent};
use forgo_lib_text::chars::{
    column_from_visible, left_delete_offset, next_tab_stop, prev_tab_stop, visible_column,
};
use forgo_lib_text::{Batch, Cursor, Position, Selection, Stickiness, Text};

/// The kind of the last edit, for where undo steps go (VS Code's
/// `EditOperationType`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Other,
    DeletingLeft,
    DeletingRight,
    TypingOther,
    TypingFirstSpace,
    TypingConsecutiveSpace,
}

impl Kind {
    fn is_typing(self) -> bool {
        matches!(
            self,
            Kind::TypingOther | Kind::TypingFirstSpace | Kind::TypingConsecutiveSpace
        )
    }

    /// The kind of typing `ch` after `self` (VS Code's `getTypingOperation`).
    pub(crate) fn typing(self, ch: &str) -> Kind {
        if ch == " " {
            if matches!(self, Kind::TypingFirstSpace | Kind::TypingConsecutiveSpace) {
                Kind::TypingConsecutiveSpace
            } else {
                Kind::TypingFirstSpace
            }
        } else {
            Kind::TypingOther
        }
    }

    /// Whether typing of kind `next` after `self` starts a step (VS Code's
    /// `shouldPushStackElementBetween`): a space after a word does, and the
    /// word after it joins the space's step.
    pub(crate) fn starts_step(self, next: Kind) -> bool {
        if self.is_typing() && !next.is_typing() {
            return true;
        }
        if self == Kind::TypingFirstSpace {
            return false;
        }
        let space = |k: Kind| matches!(k, Kind::TypingFirstSpace | Kind::TypingConsecutiveSpace);
        if space(self) || space(next) {
            space(self) != space(next)
        } else {
            self != next
        }
    }
}

/// Where a cursor goes after its edits (VS Code's commands'
/// `computeCursorState`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum After {
    /// A caret after the text its first edit put in (`ReplaceCommand`).
    End,
    /// Its selection, carried through the edits, moving past text put in
    /// at it (`ReplaceCommandThatPreservesSelection` with
    /// `forceMoveMarkers`).
    Keep,
    /// A selection tracked through the edits ([`Track`]).
    Tracked(Track),
    /// The text its first edit put in, selected
    /// (`ReplaceCommandThatSelectsText`).
    Select,
    /// A caret where its first edit put text in, before it
    /// (`ReplaceCommandWithoutChangingPosition`).
    Start,
    /// This selection, in the text after the edits, made valid (VS Code's
    /// `executeEdits` with the cursors' end state).
    At(Selection),
    /// A caret lines and columns from the end of the text its first edit
    /// put in (`ReplaceCommandWithOffsetCursorState`).
    Offset(isize, isize),
    /// What's between its first edit's text and its last's, selected
    /// (`BlockCommentCommand`).
    Between,
}

/// A selection tracked through a command's edits as VS Code tracks one
/// (`trackSelection`), then adjusted as the command says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Track {
    /// The selection tracked: the cursor's, or one the command makes.
    pub selection: Selection,
    pub stickiness: Stickiness,
    /// The start doesn't move right of its column (`ShiftCommand`'s
    /// `_selectionStartColumnStaysPut`).
    pub keep_start: bool,
    /// Lines the start and the end go on by, each to its line's start
    /// (`CopyLinesCommand`'s deltas).
    pub start_down: usize,
    pub end_down: usize,
    /// Columns a caret goes on by (`LineCommentCommand`'s `_deltaColumn`).
    pub caret_on: usize,
}

impl Track {
    /// Selection `s` tracked as VS Code tracks it ([`tracking`]).
    pub(crate) fn of(text: &Text, s: Selection) -> Track {
        Track {
            selection: s,
            stickiness: tracking(text, s),
            keep_start: false,
            start_down: 0,
            end_down: 0,
            caret_on: 0,
        }
    }

    /// Selection `s` carried through edits that aren't its command's, as
    /// VS Code's cursors follow their markers (`readSelectionFromMarkers`):
    /// a selection grows at its edges, and a caret moves past text put in
    /// at it.
    pub(crate) fn outside(s: Selection) -> Track {
        Track {
            selection: s,
            stickiness: if s.is_empty() {
                Stickiness::GrowsAfter
            } else {
                Stickiness::AlwaysGrows
            },
            keep_start: false,
            start_down: 0,
            end_down: 0,
            caret_on: 0,
        }
    }
}

/// How VS Code tracks selection `s` through a command's edits
/// (`trackSelection`): a selection doesn't grow; a caret at its line's end
/// stays before text put in at it, any other moves past it.
pub(crate) fn tracking(text: &Text, s: Selection) -> Stickiness {
    if !s.is_empty() {
        Stickiness::NeverGrows
    } else if s.head.column == text.line(s.head.line).len() {
        Stickiness::GrowsBefore
    } else {
        Stickiness::GrowsAfter
    }
}

/// What one cursor does in a command: its edits, and where it goes.
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    /// The cursor as it is.
    pub selection: Selection,
    /// Its edits: (from, to, text).
    pub edits: Vec<(Position, Position, String)>,
    pub after: After,
    /// Its edits put in indentation that the next edit takes out again if
    /// it's all a line has (Enter; VS Code's `insertsAutoWhitespace`).
    pub auto_whitespace: bool,
    /// Its text ends in a closing character the editor puts in: the
    /// lengths of the opening typed and the closing.
    pub closes: Option<(usize, usize)>,
}

impl Plan {
    pub(crate) fn new(
        selection: Selection,
        from: Position,
        to: Position,
        text: impl Into<String>,
    ) -> Plan {
        Plan {
            selection,
            edits: vec![(from, to, text.into())],
            after: After::End,
            auto_whitespace: false,
            closes: None,
        }
    }

    /// A cursor that does nothing.
    pub(crate) fn none(selection: Selection) -> Plan {
        Plan {
            selection,
            edits: Vec::new(),
            after: After::End,
            auto_whitespace: false,
            closes: None,
        }
    }
}

/// Enter in place of `from`..`to` for the cursor at `s` (VS Code's
/// `_enter`): a line break and indentation by the language's on-enter
/// rules, brackets and indentation rules, as far as `auto_indent` goes, or
/// else the indentation before `from` on its line, in the editor's units.
/// The indentation is taken out again if the line is left as only that.
pub(crate) fn enter_at(
    lines: &dyn Lines,
    c: Option<&Configuration>,
    o: &Options,
    s: Selection,
    from: Position,
    to: Position,
) -> Plan {
    let typed = |text: String| Plan {
        auto_whitespace: true,
        ..Plan::new(s, from, to, text)
    };
    if o.auto_indent == AutoIndent::None {
        return typed("\n".to_string());
    }
    let line = lines.text(from.line);
    let lead = leading(&line);
    let indentation = lead[..lead.len().min(from.column)].to_string();
    let normal = |i: &str| normalize_indentation(i, o);
    if o.auto_indent == AutoIndent::Keep {
        return typed(format!("\n{}", normal(&indentation)));
    }
    let Some(c) = c else {
        return typed(format!("\n{}", normal(&indentation)));
    };
    if let Some(r) = enter_action(c, o.auto_indent, lines, from, to) {
        let indented = format!("{}{}", r.indentation, r.append);
        return match r.indent {
            Indent::None | Indent::Indent => typed(format!("\n{}", normal(&indented))),
            Indent::IndentOutdent => {
                let (outer, inner) = (normal(&r.indentation), normal(&indented));
                let columns = inner.len() as isize - outer.len() as isize;
                Plan {
                    after: After::Offset(-1, columns),
                    ..typed(format!("\n{inner}\n{outer}"))
                }
            }
            Indent::Outdent => {
                let outdented = format!("{}{}", unshift(&r.indentation, o), r.append);
                typed(format!("\n{}", normal(&outdented)))
            }
        };
    }
    if let Some(after) = indent_for_enter(c, o, lines, from, to) {
        // The blanks after the caret go, the new line taking the rules'.
        let end_line = lines.text(to.line);
        let first = end_line.find(|ch| ch != ' ' && ch != '\t');
        let end = match first {
            Some(f) => Position::new(to.line, to.column.max(f)),
            None => Position::new(to.line, end_line.len()),
        };
        let after = normal(&after);
        let mut columns = 0;
        if first.is_some_and(|f| to.column <= f) {
            let mut seen = visible_column(&end_line, to.column, o.tab_size);
            if !o.insert_spaces {
                seen = seen.div_ceil(o.indent_size);
            }
            columns = (seen as isize - after.len() as isize).min(0);
        }
        return Plan {
            auto_whitespace: true,
            after: After::Offset(0, columns),
            ..Plan::new(s, from, end, format!("\n{after}"))
        };
    }
    typed(format!("\n{}", normal(&indentation)))
}

/// What a copy puts on the clipboard, as VS Code's editor does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clipboard {
    /// The text.
    pub text: String,
    /// Each cursor's text, when several cursors copied (to paste one at
    /// each cursor again).
    pub per_cursor: Option<Vec<String>>,
    /// Whether a caret's whole line was copied (one cursor, a caret): a
    /// paste then goes in above the caret's line.
    pub whole_lines: bool,
}

/// `text`'s line breaks as `eol`.
fn with_eol(text: &str, eol: &str) -> String {
    if !text.contains(['\r', '\n']) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(['\r', '\n']) {
        out.push_str(&rest[..i]);
        out.push_str(eol);
        let len = if rest[i..].starts_with("\r\n") { 2 } else { 1 };
        rest = &rest[i + len..];
    }
    out.push_str(rest);
    out
}

/// Indentation made of `options`' units: spaces, or tabs and then spaces
/// (VS Code's `normalizeIndentation`, on the leading whitespace of `s`).
pub(crate) fn normalize_indentation(s: &str, options: &Options) -> String {
    let blank = s.len() - s.trim_start_matches([' ', '\t']).len();
    let mut spaces = 0;
    for c in s[..blank].chars() {
        spaces = if c == '\t' {
            next_tab_stop(spaces, options.indent_size)
        } else {
            spaces + 1
        };
    }
    let mut out = String::new();
    if !options.insert_spaces {
        out.push_str(&"\t".repeat(spaces / options.indent_size));
        spaces %= options.indent_size;
    }
    out.push_str(&" ".repeat(spaces));
    out.push_str(&s[blank..]);
    out
}

impl<'l> Editor<'l> {
    /// Makes `plans` (one per cursor, in the order the cursors will be in
    /// after) as one batch, VS Code's command executor: undo steps before
    /// and after it as asked, the cursors where their edits put them. A
    /// command that edits nothing changes nothing.
    pub(crate) fn execute(
        &mut self,
        plans: Vec<Plan>,
        kind: Kind,
        stop_before: bool,
        stop_after: bool,
    ) -> bool {
        if plans.iter().all(|p| p.edits.is_empty()) {
            return false;
        }
        let before = self.cursors.selections();
        if stop_before {
            self.history.stop();
        }
        let mut batch = Batch::new();
        for (i, p) in plans.iter().enumerate() {
            for (from, to, text) in &p.edits {
                batch.push(i, *from, *to, with_eol(text, self.eol));
            }
        }
        // The indentation the last Enter put in, taken out (VS Code's
        // `_pushEditOperations`): a cursor past every plan's.
        let edits: Vec<(Position, Position, &str)> = plans
            .iter()
            .flat_map(|p| p.edits.iter().map(|(f, t, s)| (*f, *t, s.as_str())))
            .collect();
        for (from, to) in self.trims(&before, &edits) {
            batch.push(plans.len(), from, to, "");
        }
        // The lines Enter's inserts start on, as they were, by cursor.
        let old: Vec<(usize, String)> = plans
            .iter()
            .enumerate()
            .filter(|(_, p)| p.auto_whitespace)
            .flat_map(|(i, p)| p.edits.iter().map(move |e| (i, e)))
            .filter(|(_, (f, t, _))| f == t)
            .map(|(i, (f, _, _))| (i, self.document.as_text().line(f.line).to_string()))
            .collect();
        let made = batch.apply(&mut self.document);
        if made.is_empty() {
            return false;
        }
        self.auto_whitespace = self.auto_whitespace_lines(&plans, &made, &old);
        self.carry_closed(&made);
        let closed: Vec<crate::pairs::Closed> = plans
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let end = made.edits_of(i).first()?.inserted_end;
                Some(crate::pairs::Closed::ending(end, p.closes?))
            })
            .collect();
        let mut cursors = Vec::with_capacity(plans.len());
        for (i, p) in plans.iter().enumerate() {
            if made.dropped.contains(&i) {
                continue;
            }
            let mine = made.edits_of(i);
            let s = p.selection;
            let selection = match (mine.first(), p.after) {
                (Some(e), After::End) => Selection::caret(e.inserted_end),
                (Some(e), After::Select) => Selection::new(e.inserted_start, e.inserted_end),
                (Some(e), After::Start) => Selection::caret(e.inserted_start),
                (Some(e), After::Offset(lines, columns)) => {
                    let end = e.inserted_end;
                    let line = end.line.saturating_add_signed(lines);
                    let column = end.column.saturating_add_signed(columns);
                    let text = self.document.as_text();
                    Selection::caret(moves::valid(text, Position::new(line, column)))
                }
                (Some(e), After::Between) => {
                    let last = mine.last().unwrap_or(e);
                    Selection::new(e.inserted_end, last.inserted_start)
                }
                (_, After::At(at)) => {
                    let text = self.document.as_text();
                    Selection::new(moves::valid(text, at.anchor), moves::valid(text, at.head))
                }
                (_, After::Tracked(t)) => {
                    let s = t.selection;
                    let (mut start, mut end) = made.track(s.start(), s.end(), t.stickiness);
                    if t.keep_start && start.column > s.start().column {
                        start.column = s.start().column;
                    }
                    if t.start_down > 0 {
                        start = Position::new(start.line + t.start_down, 0);
                    }
                    if t.end_down > 0 {
                        end = Position::new(end.line + t.end_down, 0);
                    }
                    if s.is_empty() {
                        start.column += t.caret_on;
                        end = start;
                    }
                    Selection::spanning(start, end, s.is_reversed())
                }
                // Carried through the edits: VS Code keeps a cursor
                // without edits where it was, unmoved (DESIGN.md).
                _ => {
                    let force = p.after == After::Keep && !mine.is_empty();
                    if s.is_empty() {
                        Selection::caret(made.carry(s.head, force))
                    } else {
                        let (start, end) =
                            (made.carry(s.start(), force), made.carry(s.end(), force));
                        Selection::spanning(start, end, s.is_reversed())
                    }
                }
            };
            cursors.push(Cursor::new(selection));
        }
        self.cursors.set(cursors);
        if !closed.is_empty() {
            self.closed.push(closed);
        }
        self.check_closed();
        self.history
            .record(made, &before, &self.cursors.selections());
        if stop_after {
            self.history.stop();
        }
        self.last = kind;
        true
    }

    /// The lines the last Enter left blank to empty in an edit of `edits`
    /// with the cursors at `before` (VS Code's `_pushEditOperations`): only
    /// when every cursor has an edit on its lines, and not a line an edit
    /// touches, unless it only puts a line break in at the line's end or
    /// start.
    pub(crate) fn trims(
        &self,
        before: &[Selection],
        edits: &[(Position, Position, &str)],
    ) -> Vec<(Position, Position)> {
        if !self.options.trim_auto_whitespace || self.auto_whitespace.is_empty() {
            return Vec::new();
        }
        let near = before.iter().all(|s| {
            edits
                .iter()
                .any(|(f, t, _)| !(f.line > s.end().line || s.start().line > t.line))
        });
        if !near {
            return Vec::new();
        }
        let text = self.document.as_text();
        let mut out = Vec::new();
        for &line in &self.auto_whitespace {
            if line >= text.line_count() {
                continue;
            }
            let len = text.line(line).len();
            let allowed = edits.iter().all(|&(f, t, s)| {
                line < f.line
                    || line > t.line
                    || (f == t && line == f.line && f.column == len && s.starts_with('\n'))
                    || (f == t && line == f.line && f.column == 0 && s.ends_with('\n'))
            });
            if allowed && len > 0 {
                out.push((Position::new(line, 0), Position::new(line, len)));
            }
        }
        out
    }

    /// The lines Enter's inserts in `made` left as only their indentation,
    /// for the next edit to empty (VS Code's `trimAutoWhitespaceLineNumbers`):
    /// each line of an insert, the first only if it was blank before
    /// (`old`), and only those now blank and changed.
    fn auto_whitespace_lines(
        &self,
        plans: &[Plan],
        made: &forgo_lib_text::Applied,
        old: &[(usize, String)],
    ) -> Vec<usize> {
        if !self.options.trim_auto_whitespace {
            return Vec::new();
        }
        let mut candidates: Vec<(usize, &str)> = Vec::new();
        for (i, p) in plans.iter().enumerate() {
            if !p.auto_whitespace {
                continue;
            }
            for e in made.edits_of(i) {
                if e.replaced_start != e.replaced_end {
                    continue;
                }
                // Enter has one insert per cursor.
                let before = old
                    .iter()
                    .find(|(c, _)| *c == i)
                    .map_or("", |(_, s)| s.as_str());
                for line in e.inserted_start.line..=e.inserted_end.line {
                    if line == e.inserted_start.line {
                        if !before.trim_start_matches([' ', '\t']).is_empty() {
                            continue;
                        }
                        candidates.push((line, before));
                    } else {
                        candidates.push((line, ""));
                    }
                }
            }
        }
        candidates.sort_by_key(|c| std::cmp::Reverse(c.0));
        candidates.dedup_by_key(|c| c.0);
        let text = self.document.as_text();
        candidates
            .into_iter()
            .filter(|&(line, before)| {
                let now = text.line(line);
                !now.is_empty() && now != before && now.trim_start_matches([' ', '\t']).is_empty()
            })
            .map(|(line, _)| line)
            .collect()
    }

    /// Types `text`, a character (grapheme cluster) at a time, each at every
    /// cursor (VS Code's `type` from the keyboard).
    pub(crate) fn type_text(&mut self, text: &str) -> bool {
        let mut changed = false;
        let mut i = 0;
        while i < text.len() {
            let n = if text[i..].starts_with("\r\n") {
                2
            } else {
                forgo_lib_text::chars::next_char_len(text, i)
            };
            let ch = &text[i..i + n];
            changed |= if ch == "\n" || ch == "\r\n" || ch == "\r" {
                self.enter()
            } else {
                self.type_char(ch)
            };
            i += n;
        }
        changed
    }

    /// One character at every cursor, by the first of the language's rules
    /// that applies at all of them (VS Code's `typeWithInterceptors`), or
    /// else in place of each selection (`SimpleCharacterTypeOperation`).
    fn type_char(&mut self, ch: &str) -> bool {
        if let Some(changed) = self.type_by_rules(ch) {
            return changed;
        }
        let kind = self.last.typing(ch);
        let stop = self.last.starts_step(kind);
        let plans = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| Plan::new(s, s.start(), s.end(), ch))
            .collect();
        self.execute(plans, kind, stop, false)
    }

    /// Enter at every cursor (VS Code's `EnterOperation`).
    pub(crate) fn enter(&mut self) -> bool {
        let selections = self.cursors.selections();
        let (lines, c, o) = self.rules();
        let plans = selections
            .into_iter()
            .map(|s| enter_at(&lines, c, o, s, s.start(), s.end()))
            .collect();
        self.execute(plans, Kind::TypingOther, true, false)
    }

    /// What the language's rules read: the document's lines, the
    /// language's configuration, and the options.
    pub(crate) fn rules(&mut self) -> (DocumentLines<'_, 'l>, Option<&'l Configuration>, &Options) {
        let c = self.document.language().configuration();
        (DocumentLines::new(&mut self.document), c, &self.options)
    }

    /// Backspace at every cursor (VS Code's `deleteLeft`): a selection, or
    /// back to the last indent stop in the indentation, or a code point or
    /// emoji, or the line break before.
    pub(crate) fn delete_left(&mut self) -> bool {
        if let Some(changed) = self.delete_pairs() {
            return changed;
        }
        let text = self.document.as_text();
        let mut stop = self.last != Kind::DeletingLeft;
        let plans: Vec<Plan> = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                let (from, to) = delete_left_range(text, s, &self.options);
                if from == to {
                    return Plan::none(s);
                }
                stop |= from.line != to.line;
                Plan::new(s, from, to, "")
            })
            .collect();
        self.execute(plans, Kind::DeletingLeft, stop, false)
    }

    /// Delete at every cursor (VS Code's `deleteRight`): a selection, or the
    /// character after, or the line break.
    pub(crate) fn delete_right(&mut self) -> bool {
        let text = self.document.as_text();
        let mut stop = self.last != Kind::DeletingRight;
        let plans: Vec<Plan> = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                let (from, to) = if s.is_empty() {
                    (s.head, moves::right(text, s.head))
                } else {
                    (s.start(), s.end())
                };
                if from == to {
                    return Plan::none(s);
                }
                stop |= from.line != to.line;
                Plan::new(s, from, to, "")
            })
            .collect();
        self.execute(plans, Kind::DeletingRight, stop, false)
    }

    /// A word deleted at every cursor (VS Code's `DeleteWordCommand`): a
    /// selection, or to where the word move would stop. A step of its own.
    pub(crate) fn delete_word(
        &mut self,
        left: bool,
        stop: crate::words::Stop,
        blanks: bool,
    ) -> bool {
        let text = self.document.as_text();
        let separators = &self.options.word_separators;
        let plans = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                let range = if !s.is_empty() {
                    Some((s.start(), s.end()))
                } else if left {
                    self.pair_around(s.head).or_else(|| {
                        crate::words::delete_left(text, s.head, stop, blanks, separators)
                    })
                } else {
                    crate::words::delete_right(text, s.head, stop, blanks, separators)
                };
                match range {
                    Some((from, to)) => Plan::new(s, from, to, ""),
                    None => Plan::none(s),
                }
            })
            .collect();
        self.execute(plans, Kind::Other, true, true)
    }

    /// The word at every caret deleted (VS Code's `deleteInsideWord`). A
    /// step of its own.
    pub(crate) fn delete_inside_word(&mut self, only_word: bool) -> bool {
        let text = self.document.as_text();
        let separators = &self.options.word_separators;
        let plans = self
            .cursors
            .selections()
            .into_iter()
            .map(|s| {
                let (from, to) = if s.is_empty() {
                    crate::words::delete_inside(text, s.head, only_word, separators)
                } else {
                    (s.start(), s.end())
                };
                Plan::new(s, from, to, "")
            })
            .collect();
        self.execute(plans, Kind::Other, true, true)
    }

    /// What copying puts on the clipboard (VS Code's `getPlainTextToCopy`):
    /// the selections' text, in the text's order; with only carets, their
    /// whole lines; with both, the carets' lines and the selections' text.
    pub fn copy(&self) -> Clipboard {
        let text = self.document.as_text();
        let mut ranges = self.cursors.selections();
        ranges.sort_by_key(|s| (s.start(), s.end()));
        let any_selected = ranges.iter().any(|s| !s.is_empty());
        let any_empty = ranges.iter().any(|s| s.is_empty());
        if !any_selected {
            let mut out = String::new();
            let mut last = None;
            for s in &ranges {
                if last == Some(s.head.line) {
                    continue;
                }
                last = Some(s.head.line);
                out.push_str(text.line(s.head.line));
                out.push_str(self.eol);
            }
            return Clipboard {
                text: out,
                per_cursor: None,
                // A single caret's line goes in above a caret's line when
                // pasted (VS Code's `isFromEmptySelection`).
                whole_lines: ranges.len() == 1,
            };
        }
        let mut parts = Vec::new();
        let mut last = None;
        for s in &ranges {
            let line = s.start().line;
            if s.is_empty() {
                if any_empty && last != Some(line) {
                    parts.push(text.line(line).to_string());
                }
            } else {
                parts.push(text.slice(s.start(), s.end()));
            }
            last = Some(line);
        }
        let text = parts.join(self.eol);
        Clipboard {
            text,
            per_cursor: (parts.len() > 1).then_some(parts),
            whole_lines: false,
        }
    }

    /// Cut at every cursor (VS Code's `cut`): each selection, or a caret's
    /// whole line; the cursors after it in the text's order.
    pub(crate) fn cut(&mut self) -> bool {
        let text = self.document.as_text();
        let mut sorted = self.cursors.selections();
        sorted.sort_by_key(|s| s.start());
        let last_line = text.line_count() - 1;
        let mut last_cut: Option<(Position, Position)> = None;
        let plans = sorted
            .into_iter()
            .map(|s| {
                if !s.is_empty() {
                    return Plan::new(s, s.start(), s.end(), "");
                }
                let line = s.head.line;
                let (from, to) = if line < last_line {
                    (Position::new(line, 0), Position::new(line + 1, 0))
                } else if line > 0 && last_cut.is_none_or(|(_, end)| end.line != line) {
                    (
                        Position::new(line - 1, text.line(line - 1).len()),
                        Position::new(line, text.line(line).len()),
                    )
                } else {
                    (
                        Position::new(line, 0),
                        Position::new(line, text.line(line).len()),
                    )
                };
                last_cut = Some((from, to));
                if from == to {
                    Plan::none(s)
                } else {
                    Plan::new(s, from, to, "")
                }
            })
            .collect();
        self.execute(plans, Kind::Other, true, true)
    }

    /// Pastes `text` (VS Code's `PasteOperation`): with several cursors, one
    /// piece at each when `per_cursor` has as many, or when the text has as
    /// many lines; else the whole text at each. Whole lines copied from a
    /// caret go in above a caret's line, the caret moving with its line.
    pub(crate) fn paste(
        &mut self,
        text: &str,
        per_cursor: Option<&[String]>,
        whole_lines: bool,
    ) -> bool {
        let selections = self.cursors.selections();
        if let Some(pieces) = distribute(selections.len(), text, per_cursor, whole_lines) {
            let mut sorted = selections;
            sorted.sort_by_key(|s| (s.start(), s.end()));
            let plans = sorted
                .into_iter()
                .zip(pieces)
                .map(|(s, piece)| Plan::new(s, s.start(), s.end(), piece))
                .collect();
            return self.execute(plans, Kind::Other, true, true);
        }
        let mut on_new_line = whole_lines;
        let plans = selections
            .into_iter()
            .map(|s| {
                if on_new_line && !s.is_empty() {
                    on_new_line = false;
                }
                if on_new_line && text.find('\n') != Some(text.len() - 1) {
                    on_new_line = false;
                }
                if on_new_line {
                    let at = Position::new(s.head.line, 0);
                    Plan {
                        selection: s,
                        edits: vec![(at, at, text.to_string())],
                        after: After::Keep,
                        auto_whitespace: false,
                        closes: None,
                    }
                } else {
                    Plan::new(s, s.start(), s.end(), text)
                }
            })
            .collect();
        self.execute(plans, Kind::Other, true, true)
    }
}

/// The pieces of a paste, one per cursor, if it's spread over them (VS
/// Code's `_distributePasteToCursors`).
fn distribute(
    cursors: usize,
    text: &str,
    per_cursor: Option<&[String]>,
    whole_lines: bool,
) -> Option<Vec<String>> {
    if cursors == 1 {
        return None;
    }
    if let Some(pieces) = per_cursor
        && pieces.len() == cursors
    {
        return Some(pieces.to_vec());
    }
    if whole_lines {
        return None;
    }
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    let lines: Vec<String> = split_lines(text).map(String::from).collect();
    (lines.len() == cursors).then_some(lines)
}

/// `text` split at `\r\n`, `\r` and `\n` (VS Code's `splitLines`).
fn split_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let r = rest?;
        match r.find(['\r', '\n']) {
            Some(i) => {
                let len = if r[i..].starts_with("\r\n") { 2 } else { 1 };
                rest = Some(&r[i + len..]);
                Some(&r[..i])
            }
            None => {
                rest = None;
                Some(r)
            }
        }
    })
}

/// What Backspace deletes at `s` (VS Code's `getDeleteLeftRange`).
fn delete_left_range(text: &Text, s: Selection, options: &Options) -> (Position, Position) {
    if !s.is_empty() {
        return (s.start(), s.end());
    }
    let p = s.head;
    if options.use_tab_stops && p.column > 0 {
        let line = text.line(p.line);
        let blank = line.len() - line.trim_start_matches([' ', '\t']).len();
        // In the indentation (a line of only blanks is all indentation).
        if p.column <= blank {
            let from = visible_column(line, p.column, options.tab_size);
            let to = prev_tab_stop(from, options.indent_size);
            let column = column_from_visible(line, to, options.tab_size);
            return (Position::new(p.line, column), p);
        }
    }
    if p.column > 0 {
        let line = text.line(p.line);
        (Position::new(p.line, left_delete_offset(line, p.column)), p)
    } else if p.line > 0 {
        (Position::new(p.line - 1, text.line(p.line - 1).len()), p)
    } else {
        (p, p)
    }
}

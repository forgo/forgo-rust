//! Typing by the language's rules at every cursor, as VS Code's editor does
//! (`cursorTypeEditOperations.ts`): indenting the line as a character
//! completes it, typing over a closing character the editor put in,
//! closing pairs, surrounding selections, and lining a closing bracket up
//! with its opening. A rule applies when it applies at every cursor.
//! Backspace between pairs the editor closed deletes both sides
//! (`cursorDeleteOperations.ts`).

use crate::document::TokenKind;
use crate::editor::{AutoClosed, AutoClosing, AutoIndent, AutoSurround, Editor};
use crate::edits::{After, Kind, Plan, Track, normalize_indentation};
use crate::moves::len_utf16;
use crate::rules::{Lines, indent_for_type, leading};
use crate::words::{Class, class};
use forgo_lib_languages::{Configuration, Pattern};
use forgo_lib_text::{Applied, Position, Selection, Stickiness};

/// The characters a pair is closed before, by default, for quotes and for
/// brackets.
const BEFORE_QUOTES: &str = ";:.,=}])> \n\t";
const BEFORE_BRACKETS: &str = "'\"`;:.,=}])> \n\t";

fn is_quote(c: &str) -> bool {
    matches!(c, "'" | "\"" | "`")
}

/// A pair's rule for closing, with the kinds of text it isn't closed in.
struct Pair<'c> {
    pub open: &'c str,
    pub close: &'c str,
    not_in: &'c [String],
    before_text: Option<&'c Pattern>,
}

impl Pair<'_> {
    /// Whether typing `ch` after `before` completes the opening, where the
    /// pair is closed.
    fn opened_by(&self, before: &str, ch: &str) -> bool {
        let rest = self.open.strip_suffix(ch);
        rest.is_some_and(|rest| before.ends_with(rest))
            && self
                .before_text
                .is_none_or(|p| p.is_match(&format!("{before}{ch}")))
    }

    fn allows(&self, kind: TokenKind) -> bool {
        let name = match kind {
            TokenKind::Other => return true,
            TokenKind::Comment => "comment",
            TokenKind::String => "string",
            TokenKind::Regex => "regex",
        };
        !self.not_in.iter().any(|n| n == name)
    }

    /// A character in `0-9a-zA-Z` in neither the opening nor the closing.
    fn neutral(&self) -> Option<char> {
        ('0'..='9')
            .chain('a'..='z')
            .chain('A'..='Z')
            .find(|&c| !self.open.contains(c) && !self.close.contains(c))
    }
}

/// The pairs closed as they're typed: the configuration's, or its
/// brackets.
fn pairs(c: &Configuration) -> Vec<Pair<'_>> {
    if c.auto_closing_pairs().is_empty() {
        c.brackets()
            .iter()
            .map(|(open, close)| Pair {
                open,
                close,
                not_in: &[],
                before_text: None,
            })
            .collect()
    } else {
        c.auto_closing_pairs()
            .iter()
            .map(|p| Pair {
                open: p.open(),
                close: p.close(),
                not_in: p.not_in(),
                before_text: p.before_text(),
            })
            .collect()
    }
}

/// A closing character the editor put in, tracked as the text changes (VS
/// Code's `AutoClosedAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Closed {
    /// The closing.
    closing: (Position, Position),
    /// The pair, from the opening typed to the closing.
    pair: (Position, Position),
}

impl Closed {
    /// A pair whose closing ends at `end`, by the lengths of its opening
    /// (what was typed of it) and closing.
    pub(crate) fn ending(end: Position, (open, close): (usize, usize)) -> Closed {
        let back = |n: usize| Position::new(end.line, end.column.saturating_sub(n));
        Closed {
            closing: (back(close), end),
            pair: (back(open + close), end),
        }
    }
}

/// `closed` carried through `made`, as VS Code's decorations are.
pub(crate) fn carry(closed: &mut [Vec<Closed>], made: &Applied) {
    for c in closed.iter_mut().flatten() {
        for r in [&mut c.closing, &mut c.pair] {
            *r = made.track(r.0, r.1, Stickiness::NeverGrows);
        }
    }
}

/// The last character of `text`, and the first, as text.
fn last_char(text: &str) -> &str {
    let n = text.chars().next_back().map_or(0, char::len_utf8);
    &text[text.len() - n..]
}

fn first_char(text: &str) -> &str {
    &text[..text.chars().next().map_or(0, char::len_utf8)]
}

/// A caret before the closing the plan's text ends in.
fn closing_plan(s: Selection, from: Position, text: String, ch: &str, close: &str) -> Plan {
    Plan {
        after: After::Offset(0, -(close.len() as isize)),
        closes: Some((ch.len(), close.len())),
        ..Plan::new(s, from, s.end(), text)
    }
}

impl<'l> Editor<'l> {
    pub(crate) fn carry_closed(&mut self, made: &Applied) {
        carry(&mut self.closed, made);
    }

    /// Lets go of the groups of closing characters whose pairs the cursors
    /// aren't all inside any more, or that go over lines (VS Code's
    /// `_validateAutoClosedActions`).
    pub(crate) fn check_closed(&mut self) {
        if self.closed.is_empty() {
            return;
        }
        let selections = self.cursors.in_order();
        self.closed.retain(|group| {
            let mut around: Vec<_> = group.iter().map(|c| c.pair).collect();
            around.sort();
            around.iter().all(|(from, to)| from.line == to.line)
                && selections.len() <= around.len()
                && selections
                    .iter()
                    .zip(&around)
                    .all(|(s, (from, to))| *from < s.start() && s.end() < *to)
        });
    }

    /// Whether the editor put in the closing character at `at`.
    fn put_in(&self, at: Position) -> bool {
        self.closed.iter().flatten().any(|c| c.closing.0 == at)
    }

    /// The language's configuration, and every cursor's place if they're
    /// all carets.
    fn carets(&self) -> Option<(&'l Configuration, Vec<Position>)> {
        let c = self.document.language().configuration()?;
        let selections = self.cursors.selections();
        let carets = selections.iter().all(|s| s.is_empty());
        carets.then(|| (c, selections.iter().map(|s| s.head).collect()))
    }

    /// Types `ch` by the first rule that applies at every cursor, in VS
    /// Code's order; `None` when none does.
    pub(crate) fn type_by_rules(&mut self, ch: &str) -> Option<bool> {
        let c = self.document.language().configuration()?;
        if let Some(changed) = self.type_indenting(c, ch) {
            return Some(changed);
        }
        if self.types_over(ch) {
            let kind = Kind::TypingOther;
            let stop = self.last.starts_step(kind);
            let plans = self.at_each(|s| {
                let after = Position::new(s.head.line, s.head.column + ch.len());
                Plan::new(s, s.head, after, ch)
            });
            return Some(self.execute(plans, kind, stop, false));
        }
        if let Some((open, close)) = self.auto_closing(ch) {
            if open.len() > ch.len() {
                let plans = self.at_each(|s| Plan::new(s, s.head, s.head, ch));
                return Some(self.type_then_close(plans, ch, &close));
            }
            let plans =
                self.at_each(|s| closing_plan(s, s.head, format!("{ch}{close}"), ch, &close));
            return Some(self.execute(plans, Kind::TypingOther, true, false));
        }
        if let Some(close) = self.surrounding(c, ch) {
            let text = self.document.as_text();
            let plans = self
                .cursors
                .selections()
                .into_iter()
                .map(|s| {
                    let (start, end) = (s.start(), s.end());
                    let inside = Selection::new(start, end);
                    Plan {
                        edits: vec![(start, start, ch.to_string()), (end, end, close.clone())],
                        after: After::Tracked(Track::of(text, inside)),
                        ..Plan::none(s)
                    }
                })
                .collect();
            return Some(self.execute(plans, Kind::Other, true, true));
        }
        self.type_electric(c, ch)
    }

    /// A plan for each cursor.
    fn at_each(&self, f: impl Fn(Selection) -> Plan) -> Vec<Plan> {
        self.cursors.selections().into_iter().map(f).collect()
    }

    /// `plans` typing `ch`, then `close` put in after it as a step to undo
    /// first, leaving a longer opening typed (VS Code's
    /// `typeAndAutoCloseWithUndoStop`).
    fn type_then_close(&mut self, plans: Vec<Plan>, ch: &str, close: &str) -> bool {
        if !self.execute(plans, Kind::TypingOther, true, true) {
            return false;
        }
        let plans = self.at_each(|s| closing_plan(s, s.head, close.to_string(), ch, close));
        self.execute(plans, Kind::TypingOther, false, false);
        true
    }

    /// `ch` typed with the line's indentation changed by the indentation
    /// rules (VS Code's `AutoIndentOperation`), closing a pair too.
    fn type_indenting(&mut self, c: &Configuration, ch: &str) -> Option<bool> {
        let selections = self.cursors.selections();
        let indented: Vec<String> = {
            let (lines, _, o) = self.rules();
            let opens = pairs(c).iter().any(|p| last_char(p.open) == ch);
            selections
                .iter()
                .map(|s| {
                    let (from, to) = (s.start(), s.end());
                    let line = lines.text(from.line);
                    let lead = leading(&line);
                    let now = &lead[..lead.len().min(from.column)];
                    indent_for_type(c, o, &lines, (from, to), ch, opens)
                        .filter(|i| *i != normalize_indentation(now, o))
                        .map(|i| {
                            // The text before the caret, past the old
                            // indentation.
                            let rest = line.get(lead.len()..from.column).unwrap_or("");
                            normalize_indentation(&i, o) + rest
                        })
                })
                .collect::<Option<_>>()?
        };
        let pair = self.auto_closing(ch);
        let line_start = |s: Selection| Position::new(s.start().line, 0);
        let plan = |(s, before): (Selection, String)| match &pair {
            Some((open, close)) if open.len() == ch.len() => {
                closing_plan(s, line_start(s), format!("{before}{ch}{close}"), ch, close)
            }
            _ => Plan {
                auto_whitespace: true,
                ..Plan::new(s, line_start(s), s.end(), before + ch)
            },
        };
        let plans = selections.into_iter().zip(indented).map(plan).collect();
        Some(match &pair {
            Some((open, close)) if open.len() > ch.len() => self.type_then_close(plans, ch, close),
            _ => self.execute(plans, Kind::TypingOther, true, false),
        })
    }

    /// Whether `ch` types over the same closing character at every caret
    /// (VS Code's `isAutoClosingOvertype`).
    fn types_over(&self, ch: &str) -> bool {
        let strategy = self.options.auto_closing_overtype;
        let Some((c, carets)) = self.carets() else {
            return false;
        };
        let single = |t: &str| len_utf16(t) == 1;
        strategy != AutoClosed::Never
            && single(ch)
            && pairs(c).iter().any(|p| p.close == ch && single(p.open))
            && carets.iter().all(|&at| {
                let (before, after) = self.document.line(at.line).split_at(at.column);
                // Not a quote after a backslash.
                let escaped = is_quote(ch) && before.ends_with('\\') && len_utf16(before) > 1;
                after.starts_with(ch)
                    && !escaped
                    && (strategy == AutoClosed::Always || self.put_in(at))
            })
    }

    /// The pair whose opening typing `ch` completes at every caret, and
    /// what to put in to close it (VS Code's `getAutoClosingPair`).
    fn auto_closing(&mut self, ch: &str) -> Option<(String, String)> {
        let (c, carets) = self.carets()?;
        let pairs = pairs(c);
        let lines: Vec<(String, String)> = carets
            .iter()
            .map(|at| {
                let (before, after) = self.document.line(at.line).split_at(at.column);
                (before.to_string(), after.to_string())
            })
            .collect();
        // The longest opening, the first of any as long.
        let pair = pairs
            .iter()
            .rev()
            .filter(|p| last_char(p.open) == ch)
            .filter(|p| lines.iter().all(|(before, _)| p.opened_by(before, ch)))
            .max_by_key(|p| p.open.len())?;
        let quote = is_quote(ch);
        let comment = c
            .block_comment()
            .is_some_and(|(start, _)| pair.open.contains(start));
        let strategy = match (quote, comment) {
            (true, _) => self.options.auto_closing_quotes,
            (_, true) => self.options.auto_closing_comments,
            _ => self.options.auto_closing_brackets,
        };
        let closes_before = |next: &str| match strategy {
            AutoClosing::Always => true,
            AutoClosing::BeforeWhitespace => matches!(next, " " | "\t"),
            AutoClosing::Never => false,
            AutoClosing::LanguageDefined => c
                .auto_close_before()
                .unwrap_or(if quote {
                    BEFORE_QUOTES
                } else {
                    BEFORE_BRACKETS
                })
                .contains(next),
        };
        if strategy == AutoClosing::Never {
            return None;
        }
        // A pair within this one (`(`, `)` in `(*`, `*)`), closed already.
        let within = pairs
            .iter()
            .rev()
            .filter(|p| pair.open.len() > 1 && p.open != pair.open)
            .filter(|p| pair.open.contains(p.open) && pair.close.ends_with(p.close))
            .max_by_key(|p| p.open.len())
            .map_or("", |p| p.close);
        for (&at, (before, after)) in carets.iter().zip(&lines) {
            let next = first_char(after);
            if !next.is_empty() {
                let opens = pairs.iter().any(|p| after.starts_with(p.open));
                let closes = pairs.iter().any(|p| after.starts_with(p.close));
                if (opens || !closes) && !closes_before(next) {
                    return None;
                }
            }
            if !quote
                && !comment
                && strategy != AutoClosing::Always
                && self.document.unmatched_closing_after(at, pair.open)
            {
                return None;
            }
            // Not a quote after a word (`don't`).
            let last = before.chars().next_back();
            if len_utf16(pair.open) == 1
                && matches!(ch, "'" | "\"")
                && strategy != AutoClosing::Always
                && last.is_some_and(|b| class(b, &self.options.word_separators) == Class::Regular)
            {
                return None;
            }
            // Not where the pair isn't closed: by what's before the caret,
            // and by what a neutral character typed here would be (a quote
            // might end a string).
            let kinds = self.document.kinds(at.line);
            let byte = at.column.saturating_sub(last.map_or(0, char::len_utf8));
            let here = kinds.iter().find(|(r, _)| r.contains(&byte));
            if here.is_some_and(|(_, kind)| !pair.allows(*kind)) {
                return None;
            }
            if let Some(n) = pair.neutral() {
                let n = n.encode_utf8(&mut [0; 4]).to_string();
                if !pair.allows(self.document.kind_if_typed(at.line, at.column, &n)) {
                    return None;
                }
            }
        }
        let close = if lines.iter().all(|(_, after)| after.starts_with(within)) {
            &pair.close[..pair.close.len() - within.len()]
        } else {
            pair.close
        };
        Some((pair.open.to_string(), close.to_string()))
    }

    /// The closing that goes after every selection when `ch` goes before
    /// it (VS Code's `SurroundSelectionOperation`).
    fn surrounding(&self, c: &Configuration, ch: &str) -> Option<String> {
        let quote = is_quote(ch);
        match self.options.auto_surround {
            AutoSurround::LanguageDefined => {}
            AutoSurround::Quotes if quote => {}
            AutoSurround::Brackets if !quote => {}
            _ => return None,
        }
        let close = match c.surrounding_pairs() {
            [] => pairs(c).iter().rfind(|p| p.open == ch)?.close.to_string(),
            p => p.iter().rfind(|(open, _)| open == ch)?.1.clone(),
        };
        let text = self.document.as_text();
        let surrounds = self.cursors.selections().iter().all(|s| {
            let selected = text.slice(s.start(), s.end());
            // Something, and not a quote typed over a quote.
            selected.contains(|c: char| !matches!(c, ' ' | '\t' | '\r' | '\n'))
                && !(quote && is_quote(&selected))
        });
        surrounds.then_some(close)
    }

    /// A closing bracket typed first on its line, by one cursor, lined up
    /// with the line its opening is on (VS Code's
    /// `InterceptorElectricCharOperation`).
    fn type_electric(&mut self, c: &Configuration, ch: &str) -> Option<bool> {
        let (_, carets) = self.carets()?;
        let [at] = carets[..] else { return None };
        if self.options.auto_indent < AutoIndent::Brackets
            || !c.brackets().iter().any(|(_, close)| last_char(close) == ch)
        {
            return None;
        }
        let kinds = self.document.kinds(at.line);
        let here = kinds.iter().find(|(r, _)| r.contains(&at.column));
        if here.or(kinds.last()).is_some_and(|(_, k)| !k.is_code()) {
            return None;
        }
        let line = self.document.line(at.line).to_string();
        let typed = format!("{}{ch}", &line[..at.column]);
        // The last bracket in it, which must close, with only blanks
        // before it.
        let (start, bracket, closes) = c
            .brackets()
            .iter()
            .flat_map(|(o, cl)| [(o, false), (cl, true)])
            .filter(|(b, _)| !b.is_empty())
            .filter_map(|(b, closes)| Some((typed.rfind(b.as_str())?, b, closes)))
            .max_by_key(|(i, b, _)| (i + b.len(), b.len()))?;
        if !closes || !typed[..start].trim().is_empty() {
            return None;
        }
        let place = Position::new(at.line, start.min(at.column));
        let opening = self.document.opening_before(place, bracket)?;
        if opening.line == at.line {
            return None;
        }
        let indentation = leading(self.document.line(opening.line));
        let rest = typed.trim_start_matches([' ', '\t']);
        let text = normalize_indentation(indentation, &self.options) + rest;
        let s = self.cursors.primary().selection;
        let plan = Plan::new(s, Position::new(at.line, 0), at, text);
        Some(self.execute(vec![plan], Kind::TypingOther, false, true))
    }

    /// The pair Backspace at `at` deletes whole: the characters on each
    /// side, a pair the editor closed (VS Code's `isAutoClosingPairDelete`,
    /// for one caret).
    pub(crate) fn pair_around(&self, at: Position) -> Option<(Position, Position)> {
        let c = self.document.language().configuration()?;
        let o = &self.options;
        let (before, after) = self.document.line(at.line).split_at(at.column);
        let (open, close) = (last_char(before), first_char(after));
        let strategy = if is_quote(open) {
            o.auto_closing_quotes
        } else {
            o.auto_closing_brackets
        };
        let deletes = match o.auto_closing_delete {
            AutoClosed::Always => true,
            AutoClosed::Auto => self.put_in(at),
            AutoClosed::Never => false,
        };
        let paired = !open.is_empty()
            && !close.is_empty()
            && pairs(c).iter().any(|p| p.open == open && p.close == close);
        (deletes && strategy != AutoClosing::Never && paired).then(|| {
            (
                Position::new(at.line, at.column - open.len()),
                Position::new(at.line, at.column + close.len()),
            )
        })
    }

    /// Backspace at carets that are all between pairs the editor closed:
    /// both sides go (VS Code's `_runAutoClosingPairDelete`).
    pub(crate) fn delete_pairs(&mut self) -> Option<bool> {
        let plan = |s: Selection| {
            let (from, to) = self.pair_around(s.head).filter(|_| s.is_empty())?;
            Some(Plan::new(s, from, to, ""))
        };
        let selections = self.cursors.selections();
        let plans = selections.into_iter().map(plan).collect::<Option<_>>()?;
        Some(self.execute(plans, Kind::DeletingLeft, true, false))
    }
}

//! Editing as VS Code edits a language: what typing, Enter, Backspace and
//! toggling comments do to a [`Document`], by the language's configuration
//! (`language-configuration.json`) and its highlighting.
//!
//! The rules follow VS Code's editor (`cursorTypeEditOperations.ts`,
//! `onEnter.ts`, `enterAction.ts`, `cursorDeleteOperations.ts`) with its
//! default settings, auto-indenting at the "advanced" level: on-enter rules
//! and brackets, not yet the indentation rules ("full").

use crate::document::{Document, TokenKind};
use forgo_lib_languages::{AutoClosingPair, Configuration, Indent, Pattern};
use forgo_lib_text::{Edit, Position};

/// What a keystroke does: one edit, and the selection after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typing {
    /// The edit (nothing replaced by nothing when the key does nothing).
    pub edit: Edit,
    /// Where the selection starts after the edit.
    pub anchor: Position,
    /// Where the caret is after the edit.
    pub head: Position,
    /// Where a closing character the edit put in by itself now is (`)`
    /// after typing `(`): typing it then types over it, and Backspace
    /// between the pair deletes both, if the caller passes it back.
    pub closed: Option<Position>,
}

/// Characters that end words, for the rule that a quote typed after a word
/// character isn't closed (VS Code's default `editor.wordSeparators`).
const SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";

/// The characters a pair is closed before, by default, for quotes and for
/// brackets.
pub(crate) const BEFORE_QUOTES: &str = ";:.,=}])> \n\t";
pub(crate) const BEFORE_BRACKETS: &str = "'\"`;:.,=}])> \n\t";

pub(crate) fn is_quote(c: &str) -> bool {
    matches!(c, "'" | "\"" | "`")
}

/// Where `text` inserted at `p` ends.
fn advance(p: Position, text: &str) -> Position {
    match text.rfind('\n') {
        Some(i) => Position::new(p.line + text.matches('\n').count(), text.len() - i - 1),
        None => Position::new(p.line, p.column + text.len()),
    }
}

fn ordered(a: Position, b: Position) -> (Position, Position) {
    if a <= b { (a, b) } else { (b, a) }
}

/// A pair's rule for closing, with the kinds of text it isn't closed in.
pub(crate) struct Pair<'c> {
    pub open: &'c str,
    pub close: &'c str,
    not_in: &'c [String],
    before_text: Option<&'c Pattern>,
}

impl Pair<'_> {
    /// Whether typing `ch` after `before` completes the opening, where the
    /// pair is closed.
    pub(crate) fn opened_by(&self, before: &str, ch: &str) -> bool {
        let rest = self.open.strip_suffix(ch);
        rest.is_some_and(|rest| before.ends_with(rest))
            && self
                .before_text
                .is_none_or(|p| p.is_match(&format!("{before}{ch}")))
    }

    pub(crate) fn allows(&self, kind: TokenKind) -> bool {
        let name = match kind {
            TokenKind::Other => return true,
            TokenKind::Comment => "comment",
            TokenKind::String => "string",
            TokenKind::Regex => "regex",
        };
        !self.not_in.iter().any(|n| n == name)
    }

    /// A character in `0-9a-zA-Z` in neither the opening nor the closing.
    pub(crate) fn neutral(&self) -> Option<char> {
        ('0'..='9')
            .chain('a'..='z')
            .chain('A'..='Z')
            .find(|&c| !self.open.contains(c) && !self.close.contains(c))
    }
}

/// The pairs closed as they're typed: the configuration's, or its
/// brackets.
pub(crate) fn pairs(c: &Configuration) -> Vec<Pair<'_>> {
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
            .map(|p: &AutoClosingPair| Pair {
                open: p.open(),
                close: p.close(),
                not_in: p.not_in(),
                before_text: p.before_text(),
            })
            .collect()
    }
}

impl Document<'_> {
    /// The text from `from` to `to`.
    fn between(&self, from: Position, to: Position) -> String {
        if from.line == to.line {
            return self.line(from.line)[from.column..to.column].to_string();
        }
        let mut out = self.line(from.line)[from.column..].to_string();
        for i in from.line + 1..to.line {
            out.push('\n');
            out.push_str(self.line(i));
        }
        out.push('\n');
        out.push_str(&self.line(to.line)[..to.column]);
        out
    }

    /// What typing `text` does with the selection from `anchor` to `head`,
    /// as VS Code types it: a closing character the editor put in is typed
    /// over (if `head` is in `closed`), an opening is closed (`(` gives
    /// `()`, unless what follows is a word, or it's inside a string or
    /// comment its pair isn't closed in), a selection is wrapped in a pair
    /// (`(` around `x` gives `(x)`); else the text replaces the selection.
    ///
    /// ```
    /// use forgo_lib_code::{Document, Language, Position};
    ///
    /// let mut doc = Document::new(Language::find("typescript").unwrap(), "f\n");
    /// let at = Position::new(0, 1);
    /// let t = doc.typing(at, at, "(", &[]);
    /// assert_eq!(t.edit.text, "()");
    /// assert_eq!(t.head, Position::new(0, 2));
    /// assert_eq!(t.closed, Some(Position::new(0, 2)));
    /// ```
    pub fn typing(
        &mut self,
        anchor: Position,
        head: Position,
        text: &str,
        closed: &[Position],
    ) -> Typing {
        let (from, to) = ordered(anchor, head);
        let mut chars = text.chars();
        let single = matches!((chars.next(), chars.next()), (Some(_), None));
        if let (true, Some(c)) = (single, self.language().configuration()) {
            if from == to {
                if self.overtypes(c, head, text, closed) {
                    let after = Position::new(head.line, head.column + text.len());
                    return Typing {
                        edit: Edit {
                            from: head,
                            to: after,
                            text: text.to_string(),
                        },
                        anchor: after,
                        head: after,
                        closed: None,
                    };
                }
                if let Some(close) = self.auto_close(c, head, text) {
                    let caret = Position::new(head.line, head.column + text.len());
                    return Typing {
                        edit: Edit {
                            from: head,
                            to: head,
                            text: format!("{text}{close}"),
                        },
                        anchor: caret,
                        head: caret,
                        closed: Some(caret),
                    };
                }
            } else if let Some(close) = self.surrounds(c, from, to, text) {
                let selected = self.between(from, to);
                let shift = |p: Position| {
                    if p.line == from.line {
                        Position::new(p.line, p.column + text.len())
                    } else {
                        p
                    }
                };
                return Typing {
                    edit: Edit {
                        from,
                        to,
                        text: format!("{text}{selected}{close}"),
                    },
                    anchor: shift(anchor),
                    head: shift(head),
                    closed: None,
                };
            }
        }
        let end = advance(from, text);
        Typing {
            edit: Edit {
                from,
                to,
                text: text.to_string(),
            },
            anchor: end,
            head: end,
            closed: None,
        }
    }

    /// Whether typing `ch` at `at` types over the same closing character,
    /// one the editor put in.
    fn overtypes(&self, c: &Configuration, at: Position, ch: &str, closed: &[Position]) -> bool {
        let single = pairs(c)
            .iter()
            .any(|p| p.close == ch && p.open.chars().count() == 1 && ch.chars().count() == 1);
        let line = self.line(at.line);
        single
            && line[at.column..].starts_with(ch)
            && !(is_quote(ch) && line[..at.column].ends_with('\\'))
            && closed.contains(&at)
    }

    /// The closing that typing `ch` at `at` puts in after it, if any
    /// (VS Code's `getAutoClosingPair`).
    fn auto_close(&mut self, c: &Configuration, at: Position, ch: &str) -> Option<String> {
        let pairs = pairs(c);
        let line = self.line(at.line).to_string();
        let before = &line[..at.column];
        let after = &line[at.column..];
        // The longest opening that typing `ch` completes.
        let pair = pairs
            .iter()
            .filter(|p| p.opened_by(before, ch))
            .max_by_key(|p| p.open.len())?;
        // A pair inside it ((, ) in (*, *)) whose closing is already there.
        let contained = (pair.open.len() > 1)
            .then(|| {
                pairs
                    .iter()
                    .filter(|q| {
                        q.open != pair.open
                            && pair.open.contains(q.open)
                            && pair.close.ends_with(q.close)
                    })
                    .max_by_key(|q| q.open.len())
            })
            .flatten();
        let contained_close = contained.map_or("", |q| q.close);
        // Only before a character it's closed before, or a closing.
        if let Some(next) = after.chars().next() {
            let set = c.auto_close_before().unwrap_or(if is_quote(ch) {
                BEFORE_QUOTES
            } else {
                BEFORE_BRACKETS
            });
            let starts = pairs
                .iter()
                .any(|p| p.open.starts_with(next) && after.starts_with(p.open));
            let closes = pairs
                .iter()
                .any(|p| p.close.starts_with(next) && after.starts_with(p.close));
            if !(set.contains(next) || (!starts && closes)) {
                return None;
            }
        }
        // A quote after a word character isn't closed (`don't`).
        if pair.open.chars().count() == 1
            && matches!(ch, "'" | "\"")
            && let Some(b) = before.chars().next_back()
            && !b.is_whitespace()
            && !SEPARATORS.contains(b)
        {
            return None;
        }
        // Not inside a string or comment the pair isn't closed in: the
        // token before the caret, and what a neutral character typed here
        // would be.
        let kinds = self.kinds(at.line);
        if !kinds.is_empty() {
            let byte = before.char_indices().next_back().map_or(0, |(i, _)| i);
            let kind = kinds
                .iter()
                .find(|(r, _)| r.contains(&byte))
                .or(kinds.first())
                .map_or(TokenKind::Other, |(_, k)| *k);
            if !pair.allows(kind) {
                return None;
            }
        }
        if let Some(n) = pair.neutral() {
            let typed = self.kind_if_typed(at.line, at.column, n.encode_utf8(&mut [0; 4]));
            if !pair.allows(typed) {
                return None;
            }
        }
        let close = if after.starts_with(contained_close) {
            &pair.close[..pair.close.len() - contained_close.len()]
        } else {
            pair.close
        };
        Some(close.to_string())
    }

    /// The closing that wraps a selection as `ch` is typed, if any.
    fn surrounds(
        &self,
        c: &Configuration,
        from: Position,
        to: Position,
        ch: &str,
    ) -> Option<String> {
        let close = match c.surrounding_pairs() {
            [] => pairs(c)
                .iter()
                .find(|p| p.open == ch)
                .map(|p| p.close.to_string()),
            surrounding => surrounding
                .iter()
                .find(|(open, _)| open == ch)
                .map(|(_, close)| close.clone()),
        }?;
        let text = self.between(from, to);
        if !text.contains(|c: char| c != ' ' && c != '\t' && c != '\n') {
            return None;
        }
        // A quote typed over a quote is a quote.
        if is_quote(ch) && is_quote(&text) {
            return None;
        }
        Some(close)
    }

    /// What Backspace does with the selection from `anchor` to `head`: the
    /// selection deleted; or, between a pair the editor closed (`(|)`, the
    /// closing in `closed`), both; or, in a line's indentation of spaces,
    /// back to the last stop (`indent` columns apart); or the character
    /// before (the line joined to the one before, at its start).
    pub fn backspace(
        &mut self,
        anchor: Position,
        head: Position,
        closed: &[Position],
        indent: usize,
    ) -> Typing {
        let (from, to) = ordered(anchor, head);
        let delete = |from: Position, to: Position| Typing {
            edit: Edit {
                from,
                to,
                text: String::new(),
            },
            anchor: from,
            head: from,
            closed: None,
        };
        if from != to {
            return delete(from, to);
        }
        let line = self.line(head.line);
        let before = &line[..head.column];
        let Some(prev) = before.chars().next_back() else {
            return match head.line {
                0 => delete(head, head),
                l => delete(Position::new(l - 1, self.line(l - 1).len()), head),
            };
        };
        let start = head.column - prev.len_utf8();
        // A pair the editor closed.
        if let (Some(c), Some(next)) = (
            self.language().configuration(),
            line[head.column..].chars().next(),
        ) {
            let pair = pairs(c).iter().any(|p| {
                p.open.chars().eq(std::iter::once(prev))
                    && p.close.chars().eq(std::iter::once(next))
            });
            if pair && closed.contains(&head) {
                return delete(
                    Position::new(head.line, start),
                    Position::new(head.line, head.column + next.len_utf8()),
                );
            }
        }
        // Back to the last indentation stop, in spaces before the text.
        if indent > 1 && before.bytes().all(|b| b == b' ') {
            let stop = (before.len() - 1) / indent * indent;
            return delete(Position::new(head.line, stop), head);
        }
        delete(Position::new(head.line, start), head)
    }

    /// What Enter does with the selection from `anchor` to `head`, as VS
    /// Code's on-enter rules and brackets say (`indent` is one level: four
    /// spaces, or a tab): `{|}` gives the caret its own indented line,
    /// with `}` on the next; after `{`, the new line is indented; a rule
    /// can continue a comment (` * ` in `/** */`).
    pub fn enter(&mut self, anchor: Position, head: Position, indent: &str) -> Typing {
        let (from, to) = ordered(anchor, head);
        let line = self.line(from.line).to_string();
        let leading = line.len() - line.trim_start_matches([' ', '\t']).len();
        let mut indentation = line[..leading.min(from.column)].to_string();
        let action = self.language().configuration().and_then(|c| {
            let before = self.processed(c, from.line, 0, from.column);
            let after_len = self.line(to.line).len();
            let after = self.processed(c, to.line, to.column, after_len);
            let previous = match from.line {
                0 => String::new(),
                l => {
                    let n = self.line(l - 1).len();
                    self.processed(c, l - 1, 0, n)
                }
            };
            on_enter(c, &previous, &before, &after)
        });
        let normal = |s: &str| normalize(s, indent);
        let text = match action {
            None => format!("\n{}", normal(&indentation)),
            Some((kind, append, remove)) => {
                let append = match (kind, append) {
                    (Indent::Indent | Indent::IndentOutdent, None) => "\t".to_string(),
                    (Indent::Indent, Some(a)) => format!("\t{a}"),
                    (_, a) => a.unwrap_or_default(),
                };
                if remove > 0 {
                    let keep = indentation.chars().count().saturating_sub(remove);
                    indentation = indentation.chars().take(keep).collect();
                }
                match kind {
                    Indent::IndentOutdent => {
                        let inner = normal(&format!("{indentation}{append}"));
                        let outer = normal(&indentation);
                        let caret = Position::new(from.line + 1, inner.len());
                        return Typing {
                            edit: Edit {
                                from,
                                to,
                                text: format!("\n{inner}\n{outer}"),
                            },
                            anchor: caret,
                            head: caret,
                            closed: None,
                        };
                    }
                    Indent::Outdent => {
                        format!(
                            "\n{}",
                            normal(&format!("{}{append}", unshift(&indentation, indent)))
                        )
                    }
                    _ => format!("\n{}", normal(&format!("{indentation}{append}"))),
                }
            }
        };
        let end = advance(from, &text);
        Typing {
            edit: Edit { from, to, text },
            anchor: end,
            head: end,
            closed: None,
        }
    }

    /// Part of line `i`, the brackets inside its strings, comments and
    /// regular expressions taken out (as VS Code tests its on-enter rules).
    fn processed(&mut self, c: &Configuration, i: usize, start: usize, end: usize) -> String {
        let kinds = self.kinds(i);
        let line = self.line(i);
        let mut out = String::with_capacity(end - start);
        let mut at = start;
        let mut push = |piece: &str, kind: TokenKind| {
            if kind == TokenKind::Other {
                out.push_str(piece);
                return;
            }
            let mut rest = piece;
            while let Some(ch) = rest.chars().next() {
                let bracket = c
                    .brackets()
                    .iter()
                    .flat_map(|(o, cl)| [o.as_str(), cl.as_str()])
                    .find(|b| !b.is_empty() && rest.starts_with(b));
                match bracket {
                    Some(b) => rest = &rest[b.len()..],
                    None => {
                        out.push(ch);
                        rest = &rest[ch.len_utf8()..];
                    }
                }
            }
        };
        for (r, kind) in &kinds {
            let (a, b) = (r.start.max(at), r.end.min(end));
            if a < b {
                if a > at {
                    push(&line[at..a], TokenKind::Other);
                }
                push(&line[a..b], *kind);
                at = b;
            }
        }
        if at < end {
            push(&line[at..end], TokenKind::Other);
        }
        out
    }

    /// Lines `first` to `last` commented with the language's line comment,
    /// or uncommented if every line with text is (as VS Code toggles them):
    /// the comment goes at the least indentation, with a space after it,
    /// and lines with no text are left as they are. `None` if the language
    /// has no line comment.
    pub fn toggle_line_comment(&mut self, anchor: Position, head: Position) -> Option<Typing> {
        let token = self.language().configuration()?.line_comment()?.to_string();
        let (from, to) = ordered(anchor, head);
        // A selection ending at a line's start doesn't take that line.
        let last = if to.line > from.line && to.column == 0 {
            to.line - 1
        } else {
            to.line
        };
        let lines: Vec<String> = (from.line..=last)
            .map(|i| self.line(i).to_string())
            .collect();
        let indent = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
        let texts: Vec<&String> = lines.iter().filter(|l| !l.trim().is_empty()).collect();
        let remove = !texts.is_empty() && texts.iter().all(|l| l[indent(l)..].starts_with(&token));
        let column = texts.iter().map(|l| indent(l)).min().unwrap_or(0);
        // Each line's change: (where, bytes removed, text inserted).
        let changes: Vec<(usize, usize, String)> = lines
            .iter()
            .map(|l| {
                if l.trim().is_empty() {
                    return (0, 0, String::new());
                }
                if remove {
                    let at = indent(l);
                    let rest = &l[at + token.len()..];
                    let n = token.len() + usize::from(rest.starts_with(' '));
                    (at, n, String::new())
                } else {
                    (column, 0, format!("{token} "))
                }
            })
            .collect();
        let text: Vec<String> = lines
            .iter()
            .zip(&changes)
            .map(|(l, (at, n, insert))| format!("{}{insert}{}", &l[..*at], &l[at + n..]))
            .collect();
        let moved = |p: Position| {
            if p.line < from.line || p.line > last {
                return p;
            }
            let (at, n, insert) = &changes[p.line - from.line];
            let column = if p.column < *at {
                p.column
            } else if p.column < at + n {
                *at
            } else {
                p.column - n + insert.len()
            };
            Position::new(p.line, column)
        };
        Some(Typing {
            edit: Edit {
                from: Position::new(from.line, 0),
                to: Position::new(last, lines.last().map_or(0, String::len)),
                text: text.join("\n"),
            },
            anchor: moved(anchor),
            head: moved(head),
            closed: None,
        })
    }
}

/// VS Code's `OnEnterSupport.onEnter`: the first on-enter rule whose
/// patterns match, else `{|}` (indent and outdent) or `{|` (indent).
fn on_enter(
    c: &Configuration,
    previous: &str,
    before: &str,
    after: &str,
) -> Option<(Indent, Option<String>, usize)> {
    for rule in c.on_enter_rules() {
        let matches = rule.before_text().is_match(before)
            && rule.after_text().is_none_or(|p| p.is_match(after))
            && rule
                .previous_line_text()
                .is_none_or(|p| p.is_match(previous));
        if matches {
            return Some((
                rule.indent(),
                rule.append_text().map(String::from),
                rule.remove_text(),
            ));
        }
    }
    let brackets: Vec<(&str, &str)> = match c.brackets() {
        [] => vec![("(", ")"), ("{", "}"), ("[", "]")],
        b => b.iter().map(|(o, cl)| (o.as_str(), cl.as_str())).collect(),
    };
    let opens = |b: &str| {
        let t = before.trim_end();
        t.ends_with(b) && word_bounded_end(t, b)
    };
    let closes = |b: &str| {
        let t = after.trim_start();
        t.starts_with(b) && word_bounded_start(t, b)
    };
    if !before.is_empty()
        && !after.is_empty()
        && brackets.iter().any(|(o, cl)| opens(o) && closes(cl))
    {
        return Some((Indent::IndentOutdent, None, 0));
    }
    if !before.is_empty() && brackets.iter().any(|(o, _)| opens(o)) {
        return Some((Indent::Indent, None, 0));
    }
    None
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// For an opening that starts with a word character (`begin`), `\b` before
/// it, as VS Code's bracket patterns have.
fn word_bounded_end(text: &str, open: &str) -> bool {
    let starts_word = open.chars().next().is_some_and(is_word_char);
    let before = text[..text.len() - open.len()].chars().next_back();
    !starts_word || !before.is_some_and(is_word_char)
}

/// For a closing that ends with a word character (`end`), `\b` after it.
fn word_bounded_start(text: &str, close: &str) -> bool {
    let ends_word = close.chars().next_back().is_some_and(is_word_char);
    let after = text[close.len()..].chars().next();
    !ends_word || !after.is_some_and(is_word_char)
}

/// Indentation in the editor's: a tab as `indent` when that's spaces.
fn normalize(indentation: &str, indent: &str) -> String {
    if indent.starts_with('\t') {
        indentation.to_string()
    } else {
        indentation.replace('\t', indent)
    }
}

/// Indentation one level less.
fn unshift(indentation: &str, indent: &str) -> String {
    if let Some(s) = indentation.strip_suffix('\t') {
        return s.to_string();
    }
    let spaces = indentation.len() - indentation.trim_end_matches(' ').len();
    let n = spaces.min(indent.len().max(1));
    indentation[..indentation.len() - n].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;

    fn doc(language: &str, text: &str) -> Option<Document<'static>> {
        Some(Document::new(Language::find(language)?, text))
    }

    /// Typing `text` at `(line, column)` of a document of `before`: the text after.
    fn typed(
        language: &str,
        before: &str,
        at: (usize, usize),
        text: &str,
    ) -> Option<(String, Position)> {
        let mut d = doc(language, before)?;
        let p = Position::new(at.0, at.1);
        let t = d.typing(p, p, text, &[]);
        d.edit(t.edit.from, t.edit.to, &t.edit.text);
        Some((d.text(), t.head))
    }

    #[test]
    fn pairs_close_as_typed() {
        let Some(_) = Language::find("typescript") else {
            return;
        };
        let p = Position::new;
        assert_eq!(
            typed("typescript", "f", (0, 1), "("),
            Some(("f()".into(), p(0, 2)))
        );
        // Not before a word.
        assert_eq!(
            typed("typescript", "fx", (0, 1), "("),
            Some(("f(x".into(), p(0, 2)))
        );
        // Before a closing, or a character in `autoCloseBefore`.
        assert_eq!(
            typed("typescript", "a)", (0, 1), "["),
            Some(("a[])".into(), p(0, 2)))
        );
        assert_eq!(
            typed("typescript", "a;", (0, 1), "{"),
            Some(("a{};".into(), p(0, 2)))
        );
        // A quote after a word character isn't closed.
        assert_eq!(
            typed("typescript", "don", (0, 3), "'"),
            Some(("don'".into(), p(0, 4)))
        );
        assert_eq!(
            typed("typescript", "x = ", (0, 4), "'"),
            Some(("x = ''".into(), p(0, 5)))
        );
        // Not inside a string or comment the pair isn't closed in.
        assert_eq!(
            typed("typescript", "s = \"a \"", (0, 7), "'").unwrap().0,
            "s = \"a '\""
        );
        assert_eq!(
            typed("typescript", "// a ", (0, 5), "'").unwrap().0,
            "// a '"
        );
        assert_eq!(
            typed("typescript", "// a ", (0, 5), "(").unwrap().0,
            "// a ()"
        );
        // A quote that ends a string isn't closed again.
        assert_eq!(
            typed("typescript", "s = \"abc", (0, 8), "\"").unwrap().0,
            "s = \"abc\""
        );
        // Multi-character openings.
        assert_eq!(
            typed("typescript", "/*", (0, 2), "*"),
            Some(("/** */".into(), p(0, 3)))
        );
        assert_eq!(
            typed("typescript", "`a $", (0, 4), "{").unwrap().0,
            "`a ${}"
        );
        // Typing over the closing the editor put in.
        let mut d = doc("typescript", "f").unwrap();
        let t = d.typing(p(0, 1), p(0, 1), "(", &[]);
        d.edit(t.edit.from, t.edit.to, &t.edit.text);
        let closed = t.closed.unwrap();
        let t = d.typing(closed, closed, ")", &[closed]);
        assert_eq!((t.edit.from, t.edit.to), (p(0, 2), p(0, 3)));
        d.edit(t.edit.from, t.edit.to, &t.edit.text);
        assert_eq!((d.text(), t.head), ("f()".into(), p(0, 3)));
        // Not one the user typed.
        let t = d.typing(p(0, 2), p(0, 2), ")", &[]);
        assert_eq!(t.edit.from, t.edit.to);
    }

    #[test]
    fn python_prefixed_strings() {
        if Language::find("python").is_none() {
            return;
        }
        assert_eq!(
            typed("python", "x = f", (0, 5), "\"").unwrap().0,
            "x = f\"\""
        );
        assert_eq!(typed("python", "x = ", (0, 4), "\"").unwrap().0, "x = \"\"");
    }

    #[test]
    fn selections_wrapped() {
        let Some(mut d) = doc("typescript", "a bc d") else {
            return;
        };
        let p = Position::new;
        let t = d.typing(p(0, 2), p(0, 4), "(", &[]);
        assert_eq!(t.edit.text, "(bc)");
        assert_eq!((t.anchor, t.head), (p(0, 3), p(0, 5)));
        // Whitespace isn't wrapped; a quote over a quote is a quote.
        assert_eq!(d.typing(p(0, 1), p(0, 2), "(", &[]).edit.text, "(");
        let mut q = doc("typescript", "'").unwrap();
        assert_eq!(q.typing(p(0, 0), p(0, 1), "\"", &[]).edit.text, "\"");
    }

    #[test]
    fn backspace() {
        let Some(mut d) = doc("typescript", "f()\n        x") else {
            return;
        };
        let p = Position::new;
        // Between a pair the editor closed: both.
        let t = d.backspace(p(0, 2), p(0, 2), &[p(0, 2)], 4);
        assert_eq!((t.edit.from, t.edit.to), (p(0, 1), p(0, 3)));
        // One the user typed: one.
        let t = d.backspace(p(0, 2), p(0, 2), &[], 4);
        assert_eq!((t.edit.from, t.edit.to), (p(0, 1), p(0, 2)));
        // In indentation: to the last stop.
        let t = d.backspace(p(1, 8), p(1, 8), &[], 4);
        assert_eq!((t.edit.from, t.edit.to), (p(1, 4), p(1, 8)));
        // At a line's start: joined.
        let t = d.backspace(p(1, 0), p(1, 0), &[], 4);
        assert_eq!((t.edit.from, t.edit.to), (p(0, 3), p(1, 0)));
    }

    fn entered(language: &str, before: &str, at: (usize, usize)) -> Option<(String, Position)> {
        let mut d = doc(language, before)?;
        let p = Position::new(at.0, at.1);
        let t = d.enter(p, p, "    ");
        d.edit(t.edit.from, t.edit.to, &t.edit.text);
        Some((d.text(), t.head))
    }

    #[test]
    fn enter() {
        if Language::find("typescript").is_none() {
            return;
        }
        let p = Position::new;
        // Between brackets: the caret on its own indented line.
        assert_eq!(
            entered("typescript", "  if (x) {}", (0, 10)),
            Some(("  if (x) {\n      \n  }".into(), p(1, 6)))
        );
        // After an opening: indented.
        assert_eq!(
            entered("typescript", "  f(", (0, 4)),
            Some(("  f(\n      ".into(), p(1, 6)))
        );
        // Otherwise the indentation kept.
        assert_eq!(
            entered("typescript", "  x;", (0, 4)),
            Some(("  x;\n  ".into(), p(1, 2)))
        );
        // A bracket in a string doesn't count.
        assert_eq!(
            entered("typescript", "s = \"{\"", (0, 7)).unwrap().0,
            "s = \"{\"\n"
        );
        // A doc comment continues.
        assert_eq!(
            entered("typescript", "/** a */", (0, 5)),
            Some(("/** a\n * \n */".into(), p(1, 3)))
        );
        if Language::find("python").is_some() {
            assert_eq!(
                entered("python", "def f():", (0, 8)),
                Some(("def f():\n    ".into(), p(1, 4)))
            );
        }
        if Language::find("rust").is_some() {
            // Rust's rule continues a line comment.
            assert_eq!(entered("rust", "// a b", (0, 4)).unwrap().0, "// a\n//  b");
        }
    }

    #[test]
    fn line_comments() {
        let Some(mut d) = doc("typescript", "  a;\n\n    b;") else {
            return;
        };
        let p = Position::new;
        let t = d.toggle_line_comment(p(0, 3), p(2, 5)).unwrap();
        assert_eq!(t.edit.text, "  // a;\n\n  //   b;");
        assert_eq!((t.anchor, t.head), (p(0, 6), p(2, 8)));
        d.edit(t.edit.from, t.edit.to, &t.edit.text);
        let t = d.toggle_line_comment(p(0, 0), p(2, 0)).unwrap();
        // The last line isn't taken (the selection ends at its start).
        assert_eq!(t.edit.text, "  a;\n");
        let t = d.toggle_line_comment(p(0, 0), p(2, 1)).unwrap();
        assert_eq!(t.edit.text, "  a;\n\n    b;");
    }
}

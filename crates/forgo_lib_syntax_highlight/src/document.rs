//! [`Document`]: a text being edited, its highlighting kept up to date
//! line by line (the live document of `EDITOR.md`, layer 2).

use crate::highlight::Highlighter;
use crate::language::{Language, State};
use crate::render::Render;
use crate::scope::Scope;
use std::ops::Range;
use std::sync::Arc;

/// A place in a [`Document`]: a line (from 0) and a byte in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    /// The line, from 0.
    pub line: usize,
    /// The byte in the line, from 0 (at a character's start).
    pub column: usize,
}

impl Position {
    /// Line `line`, byte `column`.
    pub fn new(line: usize, column: usize) -> Position {
        Position { line, column }
    }
}

/// A text being edited, its highlighting kept up to date line by line, as
/// an editor needs it.
///
/// An edit highlights its lines again, and the lines after it only until
/// one ends as it did before (as VS Code does: typing inside a line rarely
/// changes what follows). Lines are highlighted when they're asked for
/// ([`render_line`](Document::render_line)), or a few at a time in the
/// background ([`highlight`](Document::highlight)); which lines' highlighting
/// changed, to paint again, [`take_changed`](Document::take_changed) says.
///
/// ```
/// use forgo_lib_syntax_highlight::{Document, Language, Position, html};
///
/// fn html(doc: &mut Document, i: usize) -> String {
///     let mut w = html::Writer::new(&html::Options::scopes().with_pre(false));
///     doc.render_line(i, &mut w);
///     w.finish()
/// }
///
/// let c = Language::find("c").unwrap();
/// let mut doc = Document::new(c, "int x;\n/* a */\nint y;");
/// assert!(html(&mut doc, 2).contains("hl-storage.type"));
/// assert_eq!(doc.take_changed(), Some(0..3));
///
/// // Typing inside the comment: only its line changes.
/// doc.edit(Position::new(1, 4), Position::new(1, 4), "b ");
/// assert_eq!(doc.line(1), "/* ab  */");
/// assert!(doc.highlight(usize::MAX));
/// assert_eq!(doc.take_changed(), Some(1..2));
///
/// // Taking the comment's end away: the line after it changes too.
/// doc.edit(Position::new(1, 7), Position::new(1, 9), "");
/// assert!(doc.highlight(usize::MAX));
/// assert_eq!(doc.take_changed(), Some(1..3));
/// assert!(html(&mut doc, 2).contains("hl-comment.block"));
/// ```
pub struct Document<'l> {
    highlighter: Highlighter<'l>,
    lines: Vec<Line>,
    /// The lines before this are highlighted as their text now is.
    valid: usize,
    /// Each line's open brackets at its start, for the lines before this
    /// (pair indexes, innermost last).
    opened: Vec<Vec<u16>>,
    /// The lines from `valid` to this one (this one too) may not be
    /// highlighted as their text, after the line before them, now is: they
    /// were edited, or the state they start in changed. Those after it, up
    /// to `reached`, are. So once a line from here on ends as it did
    /// before, the lines up to `reached` are up to date.
    stale: usize,
    /// The lines from this on haven't been highlighted (since an edit
    /// before them).
    reached: usize,
    /// The lines whose highlighting changed since [`Document::take_changed`].
    changed: Option<Range<usize>>,
    /// The state line `valid` starts in, if it's at hand (carried from the
    /// line before).
    next: Option<State>,
    /// The scopes the lines' events name, by [`Scope::id`].
    scopes: Vec<Option<Scope>>,
    /// A line's events as they're recorded.
    scratch: Vec<u32>,
}

struct Line {
    /// The line with its line break (the last has none).
    text: String,
    /// The state at its end, once highlighted (beyond `valid`, from before
    /// an edit); the line before's, when it's the same.
    end: Option<Arc<State>>,
    /// How it's highlighted, inside the scopes it starts in: events, each
    /// a kind (the low 2 bits) and a number.
    events: Box<[u32]>,
}

/// An event's kinds: text (its length in bytes), scopes closing (how
/// many), a scope opening (its [`Scope::id`]).
const TEXT: u32 = 0;
const POP: u32 = 1;
const PUSH: u32 = 2;
/// The largest number an event holds.
const MAX: u32 = u32::MAX >> 2;
/// A line's events kept as scratch, when all are highlighted, up to this
/// many.
const IDLE_EVENTS: usize = 1 << 12;

/// A [`Render`] that keeps a line's events.
struct Recorder<'a> {
    events: &'a mut Vec<u32>,
    scopes: &'a mut Vec<Option<Scope>>,
}

impl Render for Recorder<'_> {
    fn push(&mut self, scope: Scope) {
        let id = scope.id();
        let i = id as usize;
        if i >= self.scopes.len() {
            self.scopes.resize(i + 1, None);
        }
        self.scopes[i] = Some(scope);
        self.events.push(id << 2 | PUSH);
    }

    fn pop(&mut self) {
        match self.events.last_mut() {
            Some(e) if *e & 3 == POP && *e >> 2 < MAX => *e += 1 << 2,
            _ => self.events.push(1 << 2 | POP),
        }
    }

    fn text(&mut self, mut text: &str) {
        // Each piece at most `MAX` bytes, cut between characters.
        while !text.is_empty() {
            let mut cut = text.len().min(MAX as usize);
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            self.events.push((cut as u32) << 2 | TEXT);
            text = &text[cut..];
        }
    }
}

impl<'l> Document<'l> {
    /// A document of `text` in `language`, not yet highlighted.
    pub fn new(language: &'l Language, text: &str) -> Document<'l> {
        Document {
            highlighter: Highlighter::new(language),
            lines: split(text),
            valid: 0,
            stale: 0,
            reached: 0,
            opened: Vec::new(),
            changed: None,
            next: None,
            scopes: Vec::new(),
            scratch: Vec::new(),
        }
    }

    /// The language it's highlighted as.
    pub fn language(&self) -> &'l Language {
        self.highlighter.language()
    }

    /// How many lines it has (an empty text has one, empty).
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Line `i` (from 0), without its line break.
    pub fn line(&self, i: usize) -> &str {
        let t = &self.lines[i].text;
        t.strip_suffix("\r\n")
            .or_else(|| t.strip_suffix('\n'))
            .unwrap_or(t)
    }

    /// The whole text.
    pub fn text(&self) -> String {
        self.lines.iter().map(|l| l.text.as_str()).collect()
    }

    /// Replaces the text from `from` to `to` (not after it) with `text`.
    /// The lines it touches are highlighted again when they're next asked
    /// for, and those after only as far as their highlighting changes.
    ///
    /// # Panics
    ///
    /// If a line is past the last, a column past its line's end (its line
    /// break not counted) or not at a character's start, or `to` is before
    /// `from`.
    pub fn edit(&mut self, from: Position, to: Position, text: &str) {
        assert!(from <= to, "an edit from {from:?} to {to:?}");
        for p in [from, to] {
            let line = self.line(p.line);
            assert!(
                line.is_char_boundary(p.column),
                "{p:?} is past its line's end or inside a character",
            );
        }
        let (a, b) = (from.line, to.line);
        let last = &self.lines[b].text;
        let mut joined = String::with_capacity(from.column + text.len() + last.len() - to.column);
        joined.push_str(&self.lines[a].text[..from.column]);
        joined.push_str(text);
        joined.push_str(&last[to.column..]);
        let mut new = split(&joined);
        if b + 1 < self.lines.len() {
            // `joined` ends with the last replaced line's break: the line
            // after it is the next one, not a new empty one.
            new.pop();
        }
        // The last new line ends where the last replaced line ended: its
        // state from before is what to compare the new one with.
        if let Some(l) = new.last_mut() {
            l.end = self.lines[b].end.take();
        }
        let (m, removed) = (new.len(), b - a + 1);
        self.lines.splice(a..=b, new);
        self.next = None;
        // Where a line from before is now: one after the edit moves, a
        // replaced one is the first new one.
        let moved = |x: usize| {
            if x > b { x + m - removed } else { x.min(a) }
        };
        if a < self.reached {
            self.valid = self.valid.min(a);
            self.opened.truncate(a + 1);
            self.stale = if self.stale > b {
                moved(self.stale)
            } else {
                a + m - 1
            };
            self.reached = moved(self.reached);
        }
        // The lines whose highlighting changed, where they are now (the
        // edit's own are added when they're highlighted again).
        if let Some(r) = self.changed.take() {
            let end = if r.end > a {
                moved(r.end - 1).max(a + m - 1) + 1
            } else {
                r.end
            };
            self.changed = Some(moved(r.start)..end);
        }
    }

    /// Highlights up to `lines` more lines (from the first not up to date);
    /// whether every line is now highlighted. For highlighting in slices
    /// of time, between frames: `highlight(100)`.
    pub fn highlight(&mut self, lines: usize) -> bool {
        let mut n = 0;
        while self.valid < self.lines.len() && n < lines {
            self.highlight_next();
            n += 1;
        }
        self.valid == self.lines.len()
    }

    /// The lines whose highlighting changed since this was last asked, to
    /// paint again (an edit's own lines are among them once highlighted).
    /// Some of them may not be highlighted yet (they changed, and then an
    /// edit before them made them out of date):
    /// [`render_line`](Document::render_line) highlights them.
    pub fn take_changed(&mut self) -> Option<Range<usize>> {
        self.changed.take()
    }

    /// Line `i` highlighted into `out` (the lines before it highlighted
    /// first, if they aren't): the language's scope, the scopes the line
    /// starts inside, its text and scopes, and all of them closed.
    ///
    /// # Panics
    ///
    /// If there's no line `i`.
    pub fn render_line(&mut self, i: usize, out: &mut impl Render) {
        while self.valid <= i {
            self.highlight_next();
        }
        let language = self.highlighter.language();
        out.push(language.scope());
        let start: &[Scope] = match i {
            0 => &[],
            _ => self.lines[i - 1]
                .end
                .as_ref()
                .map_or(&[], |s| s.scopes.as_slice()),
        };
        for &s in start {
            out.push(s);
        }
        let line = &self.lines[i];
        let mut at = 0;
        for &e in &line.events {
            let n = (e >> 2) as usize;
            match e & 3 {
                TEXT => {
                    out.text(&line.text[at..at + n]);
                    at += n;
                }
                POP => (0..n).for_each(|_| out.pop()),
                _ => out.push(self.scopes[n].expect("a scope recorded")),
            }
        }
        // The scopes the line ends inside are open.
        for _ in line.end.as_ref().map_or(&[][..], |s| s.scopes.as_slice()) {
            out.pop();
        }
        out.pop();
    }

    /// Highlights the first line not up to date; if it ends as it did
    /// before, and the lines after it are as they were, they're up to date
    /// too.
    fn highlight_next(&mut self) {
        let i = self.valid;
        let mut state = match self.next.take() {
            Some(s) => s,
            None if i == 0 => self.highlighter.language().start(),
            None => self.lines[i - 1]
                .end
                .as_deref()
                .cloned()
                .unwrap_or_default(),
        };
        self.scratch.clear();
        self.highlighter.line(
            &mut state,
            &self.lines[i].text,
            &mut Recorder {
                events: &mut self.scratch,
                scopes: &mut self.scopes,
            },
        );
        let (before, rest) = self.lines.split_at_mut(i);
        let line = &mut rest[0];
        if line.events.len() == self.scratch.len() {
            line.events.copy_from_slice(&self.scratch);
        } else {
            line.events = self.scratch.as_slice().into();
        }
        let same = line.end.as_deref() == Some(&state);
        if !same {
            // The line before's end, if it's the same: lines inside one
            // construct mostly end alike.
            line.end = Some(match before.last().and_then(|l| l.end.as_ref()) {
                Some(e) if **e == state => e.clone(),
                _ => Arc::new(state.clone()),
            });
        }
        self.changed = Some(match self.changed.take() {
            Some(r) => r.start.min(i)..r.end.max(i + 1),
            None => i..i + 1,
        });
        self.valid = i + 1;
        // The lines after it may open and close other brackets now.
        self.opened.truncate(i + 1);
        if same && i >= self.stale {
            // The lines after start as they did, and are as they were.
            self.valid = self.valid.max(self.reached);
        } else if !same && i + 1 < self.reached {
            // The next line starts in another state.
            self.stale = self.stale.max(i + 1);
        }
        self.reached = self.reached.max(self.valid);
        if self.valid == self.lines.len() {
            self.stale = 0;
            // All highlighted: the highlighter's buffers wait idle.
            self.highlighter.trim();
            if self.scratch.capacity() > IDLE_EVENTS {
                self.scratch = Vec::new();
            }
        } else if self.valid == i + 1 {
            self.next = Some(state);
        }
    }
}

/// What a piece of text is, for editing (VS Code's `StandardTokenType`):
/// pairs aren't closed, or brackets counted, inside strings, comments and
/// regular expressions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Other,
    Comment,
    String,
    Regex,
}

impl TokenKind {
    /// The kind of a token in `scopes` (outermost first): that of the
    /// innermost scope whose name says one, as vscode-textmate finds it
    /// (`\b(comment|string|regex|meta\.embedded)\b`, the first in the
    /// name; `meta.embedded` is code again).
    pub(crate) fn of<'s>(scopes: impl IntoIterator<Item = &'s Scope>) -> TokenKind {
        let mut kind = TokenKind::Other;
        for s in scopes {
            if let Some(k) = TokenKind::named(s.as_str()) {
                kind = k;
            }
        }
        kind
    }

    fn named(name: &str) -> Option<TokenKind> {
        let word = |b: Option<&u8>| b.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
        let bytes = name.as_bytes();
        let mut best: Option<(usize, TokenKind)> = None;
        for (w, kind) in [
            ("comment", TokenKind::Comment),
            ("string", TokenKind::String),
            ("regex", TokenKind::Regex),
            ("meta.embedded", TokenKind::Other),
        ] {
            let mut from = 0;
            while let Some(i) = name[from..].find(w).map(|i| i + from) {
                let end = i + w.len();
                if !word(i.checked_sub(1).and_then(|j| bytes.get(j))) && !word(bytes.get(end)) {
                    if best.is_none_or(|(b, _)| i < b) {
                        best = Some((i, kind));
                    }
                    break;
                }
                from = i + 1;
            }
        }
        best.map(|(_, k)| k)
    }
}

/// A [`Render`] that finds the kind of text at a byte of a line.
struct KindAt {
    open: Vec<Scope>,
    at: usize,
    byte: usize,
    kind: Option<TokenKind>,
}

impl Render for KindAt {
    fn push(&mut self, scope: Scope) {
        self.open.push(scope);
    }

    fn pop(&mut self) {
        self.open.pop();
    }

    fn text(&mut self, text: &str) {
        if self.kind.is_none() && self.at <= self.byte && self.byte < self.at + text.len() {
            self.kind = Some(TokenKind::of(&self.open));
        }
        self.at += text.len();
    }
}

impl Document<'_> {
    /// Line `i`'s pieces of text (byte ranges, its line break left out),
    /// each with its kind, highlighting the lines up to it first.
    pub(crate) fn kinds(&mut self, i: usize) -> Vec<(Range<usize>, TokenKind)> {
        while self.valid <= i {
            self.highlight_next();
        }
        let mut open: Vec<Scope> = match i {
            0 => Vec::new(),
            _ => self.lines[i - 1]
                .end
                .as_ref()
                .map_or_else(Vec::new, |s| s.scopes.clone()),
        };
        let length = self.line(i).len();
        let mut out = Vec::new();
        let mut at = 0;
        for &e in self.lines[i].events.iter() {
            let n = (e >> 2) as usize;
            match e & 3 {
                TEXT => {
                    let end = (at + n).min(length);
                    if end > at {
                        out.push((at..end, TokenKind::of(&open)));
                    }
                    at += n;
                }
                POP => {
                    for _ in 0..n {
                        open.pop();
                    }
                }
                _ => open.extend(self.scopes[n]),
            }
        }
        out
    }

    /// Line `i`'s pieces of text in an `entity.name…` scope: (start, end,
    /// the innermost such scope, every scope open there), highlighting the
    /// lines up to it first.
    pub(crate) fn named(&mut self, i: usize) -> Vec<(usize, usize, Scope, Vec<Scope>)> {
        while self.valid <= i {
            self.highlight_next();
        }
        let mut open: Vec<Scope> = match i {
            0 => Vec::new(),
            _ => self.lines[i - 1]
                .end
                .as_ref()
                .map_or_else(Vec::new, |s| s.scopes.clone()),
        };
        let length = self.line(i).len();
        let mut out = Vec::new();
        let mut at = 0;
        for &e in self.lines[i].events.iter() {
            let n = (e >> 2) as usize;
            match e & 3 {
                TEXT => {
                    let end = (at + n).min(length);
                    if end > at
                        && let Some(&name) = open
                            .iter()
                            .rev()
                            .find(|s| s.as_str().starts_with("entity.name."))
                    {
                        out.push((at, end, name, open.clone()));
                    }
                    at += n;
                }
                POP => {
                    for _ in 0..n {
                        open.pop();
                    }
                }
                _ => open.extend(self.scopes[n]),
            }
        }
        out
    }

    /// The kind `text` would be, typed at byte `byte` of line `i`: the line
    /// highlighted again with it there (as VS Code asks, to tell a quote
    /// that opens a string from one that closes it).
    pub(crate) fn kind_if_typed(&mut self, i: usize, byte: usize, text: &str) -> TokenKind {
        while self.valid <= i {
            self.highlight_next();
        }
        let mut state = match i {
            0 => self.highlighter.language().start(),
            _ => self.lines[i - 1]
                .end
                .as_deref()
                .cloned()
                .unwrap_or_default(),
        };
        let line = &self.lines[i].text;
        let mut typed = String::with_capacity(line.len() + text.len());
        typed.push_str(&line[..byte]);
        typed.push_str(text);
        typed.push_str(&line[byte..]);
        let mut k = KindAt {
            open: state.scopes.clone(),
            at: 0,
            byte,
            kind: None,
        };
        self.highlighter.line(&mut state, &typed, &mut k);
        k.kind.unwrap_or(TokenKind::Other)
    }
}

/// A bracket in a line's code (not in a string, comment or regular
/// expression), as VS Code colours and matches them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bracket {
    /// Where it starts, in bytes.
    pub column: usize,
    /// Its length in bytes.
    pub len: usize,
    /// Whether it opens.
    pub open: bool,
    /// Which pair it is: its index in the language's brackets.
    pub pair: usize,
    /// How many brackets are open around it (an opening counted outside
    /// itself, a closing as its opening); `None` for a closing that
    /// closes no opening (VS Code's "unexpected" bracket).
    pub depth: Option<usize>,
}

impl<'l> Document<'l> {
    /// The language's brackets (its `colorizedBracketPairs`, else its
    /// `brackets`), as pairs of strings.
    fn bracket_pairs(&self) -> Vec<(&'l str, &'l str)> {
        let language: &'l Language = self.language();
        let Some(c) = language.configuration() else {
            return Vec::new();
        };
        let pairs = c.colorized_bracket_pairs().unwrap_or(c.brackets());
        pairs
            .iter()
            .filter(|(o, cl)| !o.is_empty() && !cl.is_empty())
            .map(|(o, cl)| (o.as_str(), cl.as_str()))
            .collect()
    }

    /// The brackets in line `i`'s code, in order, without depths.
    fn line_brackets(
        &mut self,
        i: usize,
        pairs: &[(&str, &str)],
    ) -> Vec<(usize, usize, bool, usize)> {
        let kinds = self.kinds(i);
        let line = self.line(i);
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let mut out = Vec::new();
        for (range, kind) in kinds {
            if kind != TokenKind::Other {
                continue;
            }
            let mut at = range.start;
            while at < range.end {
                let rest = &line[at..range.end];
                // The longest bracket here; a word-like one (`begin`) only
                // as a whole word.
                let found = pairs
                    .iter()
                    .enumerate()
                    .flat_map(|(k, (o, cl))| [(k, *o, true), (k, *cl, false)])
                    .filter(|(_, b, _)| rest.starts_with(b))
                    .filter(|(_, b, _)| {
                        let first = b.chars().next();
                        let last = b.chars().next_back();
                        !(word(first) && word(line[..at].chars().next_back()))
                            && !(word(last) && word(line[at + b.len()..].chars().next()))
                    })
                    .max_by_key(|(_, b, _)| b.len());
                match found {
                    Some((k, b, open)) => {
                        out.push((at, b.len(), open, k));
                        at += b.len();
                    }
                    None => at += rest.chars().next().map_or(1, char::len_utf8),
                }
            }
        }
        out
    }

    /// The brackets open at line `i`'s start (pair indexes, innermost last),
    /// from those of the lines before.
    fn opened_at(&mut self, i: usize, pairs: &[(&str, &str)]) -> Vec<u16> {
        if self.opened.is_empty() {
            self.opened.push(Vec::new());
        }
        while self.opened.len() <= i {
            let l = self.opened.len() - 1;
            let mut open = self.opened[l].clone();
            for (_, _, is_open, k) in self.line_brackets(l, pairs) {
                if is_open {
                    open.push(k as u16);
                } else if open.last() == Some(&(k as u16)) {
                    open.pop();
                }
            }
            self.opened.push(open);
        }
        self.opened[i].clone()
    }

    /// Line `i`'s brackets in its code, each with its depth (how many are
    /// open around it): what VS Code colours, by depth. A closing that
    /// doesn't close the innermost open bracket is unexpected.
    ///
    /// ```
    /// use forgo_lib_syntax_highlight::{Document, Language};
    ///
    /// let mut doc = Document::new(Language::find("json").unwrap(), "{\"a\": [1, \"]\"]}");
    /// let depths: Vec<_> = doc.brackets(0).iter().map(|b| (b.column, b.depth)).collect();
    /// // The `]` in the string isn't a bracket.
    /// assert_eq!(depths, [(0, Some(0)), (6, Some(1)), (13, Some(1)), (14, Some(0))]);
    /// ```
    pub fn brackets(&mut self, i: usize) -> Vec<Bracket> {
        let pairs = self.bracket_pairs();
        if pairs.is_empty() {
            return Vec::new();
        }
        let mut open = self.opened_at(i, &pairs);
        self.line_brackets(i, &pairs)
            .into_iter()
            .map(|(column, len, is_open, pair)| {
                let depth = if is_open {
                    open.push(pair as u16);
                    Some(open.len() - 1)
                } else if open.last() == Some(&(pair as u16)) {
                    open.pop();
                    Some(open.len())
                } else {
                    None
                };
                Bracket {
                    column,
                    len,
                    open: is_open,
                    pair,
                    depth,
                }
            })
            .collect()
    }

    /// The bracket touching `at` (ending there, else starting there) and
    /// the one that pairs with it, if any: where each starts, and their
    /// lengths. Looks at most `limit` lines away.
    pub fn matching_bracket(
        &mut self,
        at: Position,
        limit: usize,
    ) -> Option<[(Position, usize); 2]> {
        let pairs = self.bracket_pairs();
        if pairs.is_empty() || at.line >= self.line_count() {
            return None;
        }
        let here = self.line_brackets(at.line, &pairs);
        let b = here
            .iter()
            .find(|(c, len, _, _)| c + len == at.column)
            .or_else(|| here.iter().find(|(c, _, _, _)| *c == at.column))
            .copied()?;
        let (column, len, open, pair) = b;
        let start = (Position::new(at.line, column), len);
        let mut depth = 0usize;
        if open {
            let end = (at.line + limit).min(self.line_count() - 1);
            for l in at.line..=end {
                for (c, n, is_open, k) in self.line_brackets(l, &pairs) {
                    if k != pair || (l == at.line && c <= column) {
                        continue;
                    }
                    if is_open {
                        depth += 1;
                    } else if depth == 0 {
                        return Some([start, (Position::new(l, c), n)]);
                    } else {
                        depth -= 1;
                    }
                }
            }
        } else {
            let first = at.line.saturating_sub(limit);
            for l in (first..=at.line).rev() {
                for (c, n, is_open, k) in self.line_brackets(l, &pairs).into_iter().rev() {
                    if k != pair || (l == at.line && c >= column) {
                        continue;
                    }
                    if !is_open {
                        depth += 1;
                    } else if depth == 0 {
                        return Some([(Position::new(l, c), n), start]);
                    } else {
                        depth -= 1;
                    }
                }
            }
        }
        None
    }
}

impl Document<'_> {
    /// The ranges of lines that fold, as VS Code finds them without a
    /// language server (`indentRangeProvider.ts`): a line folds the lines
    /// after it that are indented more (blank ones within; for an
    /// off-side language, as Python, blank lines after a block belong to
    /// the next); and the language's folding markers (`#region` and
    /// `#endregion`) fold the lines between them. Each range is its first
    /// line (which stays shown) and its last, from the outermost and first;
    /// tabs are `tab_size` columns.
    ///
    /// ```
    /// use forgo_lib_syntax_highlight::{Document, Language};
    ///
    /// let mut doc = Document::new(Language::find("python").unwrap(), "def f():\n    x = 1\n\n    return x\n\ny = 2\n");
    /// assert_eq!(doc.folding_ranges(4), [(0, 3)]);
    /// ```
    pub fn folding_ranges(&mut self, tab_size: usize) -> Vec<(usize, usize)> {
        let configuration = self.language().configuration();
        let off_side = configuration.is_some_and(|c| c.off_side());
        let markers = configuration.and_then(|c| c.folding_markers());
        let tab = tab_size.max(1);
        // (indent, the line a region ending above starts at, its line);
        // indent -1 is the sentinel, -2 an end marker.
        let n = self.line_count();
        let mut previous: Vec<(isize, usize, usize)> = vec![(-1, n, n)];
        let mut out: Vec<(usize, usize, isize)> = Vec::new();
        for line in (0..n).rev() {
            let text = self.line(line);
            let indent = indent_level(text, tab);
            if indent == -1 {
                if off_side {
                    previous.last_mut().expect("the sentinel").1 = line;
                }
                continue;
            }
            let (start, end) = match markers {
                Some((s, e)) => {
                    let start = s.is_match(text);
                    (start, !start && e.is_match(text))
                }
                None => (false, false),
            };
            if start {
                // The regions back to the end marker are discarded.
                if let Some(i) = previous.iter().rposition(|r| r.0 == -2).filter(|&i| i > 0) {
                    previous.truncate(i + 1);
                    let p = &mut previous[i];
                    out.push((line, p.2, indent));
                    *p = (indent, line, line);
                    continue;
                }
            } else if end {
                previous.push((-2, line, line));
                continue;
            }
            let mut p = *previous.last().expect("the sentinel");
            if p.0 > indent {
                while p.0 > indent {
                    previous.pop();
                    p = *previous.last().expect("the sentinel");
                }
                let end = p.1.saturating_sub(1);
                if end > line {
                    out.push((line, end, indent));
                }
            }
            if p.0 == indent {
                previous.last_mut().expect("the sentinel").1 = line;
            } else {
                previous.push((indent, line, line));
            }
        }
        // Found from the last line up: the first, outermost first.
        out.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        out.into_iter().map(|(s, e, _)| (s, e)).collect()
    }
}

/// VS Code's `computeIndentLevel`: the columns of a line's indentation
/// (a tab to the next stop), or -1 for a line of only whitespace.
fn indent_level(line: &str, tab: usize) -> isize {
    let mut indent = 0usize;
    for b in line.bytes() {
        match b {
            b' ' => indent += 1,
            b'\t' => indent = indent - indent % tab + tab,
            _ => return indent as isize,
        }
    }
    -1
}

/// `text` in lines, each with its line break (an empty last line after a
/// final break, as an editor shows it).
fn split(text: &str) -> Vec<Line> {
    let mut lines: Vec<Line> = text
        .split_inclusive('\n')
        .map(|t| Line {
            text: t.to_string(),
            end: None,
            events: Box::default(),
        })
        .collect();
    if text.is_empty() || text.ends_with('\n') {
        lines.push(Line {
            text: String::new(),
            end: None,
            events: Box::default(),
        });
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html;

    /// Each line as a document renders it, and as highlighting the whole
    /// text line by line does.
    fn lines_of(doc: &mut Document) -> Vec<String> {
        (0..doc.line_count())
            .map(|i| {
                let mut w = html::Writer::new(&html::Options::scopes().with_pre(false));
                doc.render_line(i, &mut w);
                w.finish()
            })
            .collect()
    }

    fn fresh(language: &Language, text: &str) -> Vec<String> {
        let mut h = Highlighter::new(language);
        let mut state = language.start();
        split(text)
            .iter()
            .map(|l| {
                let mut w = html::Writer::new(&html::Options::scopes().with_pre(false));
                h.render_line(&mut state, &l.text, &mut w);
                w.finish()
            })
            .collect()
    }

    #[test]
    fn lines_and_text() {
        let c = Language::plain_text();
        for text in ["", "a", "a\n", "a\nb", "a\r\nb\n\n"] {
            let doc = Document::new(c, text);
            assert_eq!(doc.text(), text);
            assert_eq!(doc.line_count(), text.split('\n').count(), "{text:?}");
        }
        let mut doc = Document::new(c, "ab\ncd\nef");
        doc.edit(Position::new(0, 1), Position::new(2, 1), "X\nY");
        assert_eq!(doc.text(), "aX\nYf");
        doc.edit(Position::new(1, 2), Position::new(1, 2), "\n");
        assert_eq!(doc.text(), "aX\nYf\n");
        assert_eq!(doc.line_count(), 3);
        doc.edit(Position::new(0, 0), Position::new(2, 0), "");
        assert_eq!(doc.text(), "");
        assert_eq!(doc.line_count(), 1);
    }

    /// Random edits, with lines highlighted in between as an editor asks
    /// for them (some in slices, some one by one, some all): every line as
    /// highlighting the whole new text gives it.
    #[test]
    fn edits_as_whole_texts() {
        let texts = [
            (
                "rust",
                "fn main() {\n    let s = \"a\";\n    /* c */ x(s);\n}\n",
            ),
            (
                "typescript",
                "const a = `x ${b}`;\n/** doc */\nfunction f(a: number) { return a => a; }\n",
            ),
            (
                "python",
                "def f(x):\n    \"\"\"doc\n    \"\"\"\n    return x  # c\n",
            ),
            (
                "css",
                ".a { color: red; }\n/* c */\n@media (x) { .b { margin: 0 } }\n",
            ),
            ("markdown", "# T\n\n```js\nlet a = 1;\n```\n\n- *a* `b`\n"),
            (
                "html",
                "<p>a</p>\n<script>\nlet a = 1;\n</script>\n<!-- c -->\n",
            ),
            ("json", "{\n  \"a\": [1, \"b\"],\n  \"c\": {}\n}\n"),
            ("shellscript", "cat <<EOF\n$a\nEOF\necho \"$(x)\" # c\n"),
        ];
        let pieces = [
            "\n", "\"", "'", "/*", "*/", "`", "{", "}", "#", " ", "x", "ab", "\"\"\"", "```",
            "<!--", "-->", "<script>", "EOF", "\n\n",
        ];
        for seed in 0..12u64 {
            // Small and deterministic: a linear congruential generator.
            let mut seed = seed.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1;
            let mut rand = move |n: usize| {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (seed >> 33) as usize % n.max(1)
            };
            for (name, text) in texts {
                let Some(language) = Language::find(name) else {
                    continue;
                };
                // Longer texts: the same lines a few times over.
                let text = text.repeat(1 + rand(4));
                let mut doc = Document::new(language, &text);
                let mut now = text.clone();
                // What an editor shows, painted again only where
                // `take_changed` says (or where it was edited).
                let mut shown: Vec<Option<String>> = vec![None; doc.line_count()];
                for step in 0..40 {
                    let (from, to, piece) = random_edit(&doc, &mut rand, &pieces);
                    let before = doc.line_count();
                    doc.edit(from, to, piece);
                    let new = doc.line_count() + to.line + 1 - before - from.line;
                    shown.splice(from.line..=to.line, std::iter::repeat_n(None, new));
                    // The same edit on the text as a whole.
                    let offset = |p: Position| -> usize {
                        let before: usize =
                            now.split_inclusive('\n').take(p.line).map(str::len).sum();
                        before + p.column
                    };
                    let (s, e) = (offset(from), offset(to));
                    now.replace_range(s..e, piece);
                    assert_eq!(doc.text(), now, "{name}, step {step}");
                    match rand(6) {
                        0 => {
                            doc.highlight(rand(5));
                        }
                        1 => {
                            let i = rand(doc.line_count());
                            doc.render_line(i, &mut html::Writer::new(&html::Options::scopes()));
                        }
                        2 => repaint(&mut doc, &mut shown, &now, &format!("{name}, step {step}")),
                        _ => {}
                    }
                }
                repaint(&mut doc, &mut shown, &now, name);
            }
        }
    }

    /// Highlights all of `doc`, paints again the lines it says changed, and
    /// checks every line is as highlighting `text` whole makes it.
    fn repaint(doc: &mut Document, shown: &mut [Option<String>], text: &str, what: &str) {
        doc.highlight(usize::MAX);
        if let Some(r) = doc.take_changed() {
            let lines = lines_of(doc);
            for i in r {
                shown[i] = Some(lines[i].clone());
            }
        }
        let fresh: Vec<_> = fresh(doc.language(), text).into_iter().map(Some).collect();
        assert_eq!(shown, fresh, "{what}: {text:?}");
    }

    /// An edit somewhere: from a place, to the same line or the next,
    /// replaced with one of `pieces` (or nothing).
    fn random_edit<'p>(
        doc: &Document,
        rand: &mut impl FnMut(usize) -> usize,
        pieces: &[&'p str],
    ) -> (Position, Position, &'p str) {
        let line = rand(doc.line_count());
        let len = doc.line(line).len();
        let col = rand(len + 1);
        let to_line = (line + rand(4) / 3).min(doc.line_count() - 1);
        let to_col = if to_line == line {
            (col + rand(3)).min(len)
        } else {
            rand(doc.line(to_line).len() + 1)
        };
        let piece = match rand(pieces.len() + 2) {
            k if k < pieces.len() => pieces[k],
            _ => "",
        };
        (
            Position::new(line, col),
            Position::new(to_line, to_col),
            piece,
        )
    }

    #[test]
    fn brackets_and_their_depths() {
        let Some(rust) = Language::find("rust") else {
            return;
        };
        let mut doc = Document::new(rust, "fn f() {\n    let s = \"}\"; // )\n    g(a[0]);\n}");
        let line = |doc: &mut Document, i| -> Vec<(usize, Option<usize>)> {
            doc.brackets(i)
                .iter()
                .map(|b| (b.column, b.depth))
                .collect()
        };
        assert_eq!(
            line(&mut doc, 0),
            [(4, Some(0)), (5, Some(0)), (7, Some(0))]
        );
        // In a string and a comment: none.
        assert_eq!(line(&mut doc, 1), []);
        assert_eq!(
            line(&mut doc, 2),
            [(5, Some(1)), (7, Some(2)), (9, Some(2)), (10, Some(1))]
        );
        assert_eq!(line(&mut doc, 3), [(0, Some(0))]);
        // The pair at the caret, either side of it.
        let p = Position::new;
        assert_eq!(
            doc.matching_bracket(p(0, 8), 100),
            Some([(p(0, 7), 1), (p(3, 0), 1)])
        );
        assert_eq!(
            doc.matching_bracket(p(3, 0), 100),
            Some([(p(0, 7), 1), (p(3, 0), 1)])
        );
        assert_eq!(
            doc.matching_bracket(p(2, 7), 100),
            Some([(p(2, 7), 1), (p(2, 9), 1)])
        );
        assert_eq!(doc.matching_bracket(p(1, 4), 100), None);
        // An edit opening a bracket deepens the lines after it.
        doc.edit(p(1, 4), p(1, 4), "(");
        assert_eq!(line(&mut doc, 2)[0], (5, Some(2)));
        // An unexpected closing.
        doc.edit(p(3, 0), p(3, 0), "]");
        assert_eq!(doc.brackets(3)[0].depth, None);
    }

    #[test]
    fn folding_by_indentation_and_markers() {
        let Some(ts) = Language::find("typescript") else {
            return;
        };
        let text = "function f() {\n  if (x) {\n    y();\n  }\n\n  z();\n}\n// #region things\nconst a = 1;\nconst b = 2;\n// #endregion\n";
        let mut doc = Document::new(ts, text);
        assert_eq!(doc.folding_ranges(4), [(0, 5), (1, 2), (7, 10)]);
        // Tabs to the next stop.
        let mut doc = Document::new(ts, "a {\n\tb\n\t\tc\n}");
        assert_eq!(doc.folding_ranges(4), [(0, 2), (1, 2)]);
        if let Some(py) = Language::find("python") {
            // Off-side: the blank line before `y` isn't in `f`'s range.
            let mut doc = Document::new(py, "def f():\n    if x:\n        y\n\nz\n");
            assert_eq!(doc.folding_ranges(4), [(0, 2), (1, 2)]);
        }
    }

    /// Typing inside a line of a long text highlights only that line
    /// again; opening a comment highlights the rest.
    #[test]
    fn edits_highlight_what_changed() {
        let Some(c) = Language::find("c") else {
            return;
        };
        let text = "int x = 1; // a\n".repeat(1000);
        let mut doc = Document::new(c, &text);
        assert!(!doc.highlight(10));
        assert_eq!(doc.take_changed(), Some(0..10));
        assert!(doc.highlight(usize::MAX));
        assert_eq!(doc.take_changed(), Some(10..1001));
        doc.edit(Position::new(500, 4), Position::new(500, 5), "yz");
        assert!(doc.highlight(1));
        assert_eq!(doc.take_changed(), Some(500..501));
        // A comment that doesn't end: every line after is in it.
        doc.edit(Position::new(500, 0), Position::new(500, 0), "/*");
        assert!(!doc.highlight(100));
        assert_eq!(doc.take_changed(), Some(500..600));
        assert!(doc.highlight(usize::MAX));
        assert_eq!(doc.take_changed(), Some(600..1001));
        // An edit in lines not highlighted yet, and one before them that
        // doesn't change what follows: neither stops the lines between
        // being highlighted.
        doc.edit(Position::new(0, 0), Position::new(0, 0), "/*");
        assert!(!doc.highlight(3));
        doc.edit(Position::new(900, 0), Position::new(900, 2), "");
        doc.edit(Position::new(1, 4), Position::new(1, 4), "w");
        assert!(doc.highlight(usize::MAX));
        assert_eq!(lines_of(&mut doc), fresh(c, &doc.text()));
    }
}

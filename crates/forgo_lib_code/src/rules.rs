//! The language's indentation rules as VS Code's editor applies them:
//! on-enter rules and brackets (`onEnter.ts`, `enterAction.ts`) and
//! indentation rules (`indentRules.ts`, `autoIndent.ts`), reading lines
//! with the brackets in their strings, comments and regexes taken out
//! (`indentationLineProcessor.ts`). Lines are counted from 0 here, where
//! VS Code counts from 1.
//!
//! One language's rules apply to the whole text: VS Code's rules for a
//! language embedded in another (a script in HTML) come later.

use crate::document::{Document, TokenKind};
use crate::editor::{AutoIndent, Options};
use crate::edits::normalize_indentation;
use crate::indent::shifted;
use crate::moves::is_js_space;
use forgo_lib_languages::{Configuration, Indent, IndentationRules};
use forgo_lib_text::Position;
use std::cell::RefCell;
use std::ops::Range;

/// A line's pieces, each with its kind.
pub(crate) type Kinds = Vec<(Range<usize>, TokenKind)>;

/// Lines for the rules to read: the document's, or one of VS Code's
/// "virtual models" (the document with a line swapped, or lines moved).
pub(crate) trait Lines {
    /// Line `n` (VS Code's `getLineContent`).
    fn text(&self, n: usize) -> String;
    /// The text line `n`'s tokens are of, and their kinds (VS Code's
    /// `getLineTokens`, which a virtual model may take from another line).
    fn tokens(&self, n: usize) -> (String, Kinds);
}

/// A document's lines, highlighted as they're read.
pub(crate) struct DocumentLines<'a, 'l> {
    document: RefCell<&'a mut Document<'l>>,
}

impl<'a, 'l> DocumentLines<'a, 'l> {
    pub(crate) fn new(document: &'a mut Document<'l>) -> Self {
        DocumentLines {
            document: RefCell::new(document),
        }
    }
}

impl Lines for DocumentLines<'_, '_> {
    fn text(&self, n: usize) -> String {
        self.document.borrow().as_text().line(n).to_string()
    }

    fn tokens(&self, n: usize) -> (String, Kinds) {
        let mut document = self.document.borrow_mut();
        let kinds = document.kinds(n);
        (document.as_text().line(n).to_string(), kinds)
    }
}

/// The lines with line `at` as `text`, all of it code (VS Code's
/// `createVirtualModelWithModifiedTokensAtLine`, with a line already read).
pub(crate) struct WithLine<'b> {
    pub base: &'b dyn Lines,
    pub at: usize,
    pub text: String,
}

impl Lines for WithLine<'_> {
    fn text(&self, n: usize) -> String {
        if n == self.at {
            self.text.clone()
        } else {
            self.base.text(n)
        }
    }

    fn tokens(&self, n: usize) -> (String, Kinds) {
        if n == self.at {
            let len = self.text.len();
            (self.text.clone(), vec![(0..len, TokenKind::Other)])
        } else {
            self.base.tokens(n)
        }
    }
}

/// The lines read through `map`, line `content.0`'s text (not its
/// tokens) as `content.1` (VS Code's `MoveLinesCommand.createVirtualModel`).
pub(crate) struct Mapped<'b> {
    pub base: &'b dyn Lines,
    pub map: &'b dyn Fn(usize) -> usize,
    pub content: Option<(usize, String)>,
}

impl Lines for Mapped<'_> {
    fn text(&self, n: usize) -> String {
        match &self.content {
            Some((at, text)) if *at == n => text.clone(),
            _ => self.base.text((self.map)(n)),
        }
    }

    fn tokens(&self, n: usize) -> (String, Kinds) {
        self.base.tokens((self.map)(n))
    }
}

/// The brackets taken out of strings, comments and regexes: the
/// configuration's, and those it colours.
fn brackets(c: &Configuration) -> Vec<&str> {
    let mut all: Vec<&str> = c
        .brackets()
        .iter()
        .chain(c.colorized_bracket_pairs().unwrap_or_default())
        .flat_map(|(open, close)| [open.as_str(), close.as_str()])
        .filter(|b| !b.is_empty())
        .collect();
    // Longer first, as a regex of alternatives matches them.
    all.sort_by_key(|b| std::cmp::Reverse(b.len()));
    all.dedup();
    all
}

/// The part `range` of a line (`text`, its tokens' `kinds`) with the
/// brackets taken out of its strings, comments and regexes (VS Code's
/// `IndentationLineProcessor.getProcessedTokens` on a slice).
pub(crate) fn processed(
    c: &Configuration,
    text: &str,
    kinds: &Kinds,
    range: Range<usize>,
) -> String {
    let brackets = brackets(c);
    let mut out = String::new();
    let mut covered = range.start;
    let piece = |out: &mut String, part: &str, kind: TokenKind| {
        if kind == TokenKind::Other || brackets.is_empty() {
            out.push_str(part);
            return;
        }
        let mut rest = part;
        while !rest.is_empty() {
            if let Some(b) = brackets.iter().find(|b| rest.starts_with(**b)) {
                rest = &rest[b.len()..];
            } else {
                let n = rest.chars().next().map_or(1, char::len_utf8);
                out.push_str(&rest[..n]);
                rest = &rest[n..];
            }
        }
    };
    for (r, kind) in kinds {
        let (start, end) = (r.start.max(range.start), r.end.min(range.end));
        if start >= end {
            continue;
        }
        if start > covered {
            out.push_str(&text[covered..start]);
        }
        piece(&mut out, &text[start..end], *kind);
        covered = end;
    }
    if covered < range.end {
        out.push_str(&text[covered..range.end]);
    }
    out
}

/// A line of `lines` processed whole, with `indentation` in place of its
/// own when given (VS Code's `getProcessedLine`).
fn processed_line(
    c: &Configuration,
    lines: &dyn Lines,
    n: usize,
    indentation: Option<&str>,
) -> String {
    let (text, kinds) = lines.tokens(n);
    let line = processed(c, &text, &kinds, 0..text.len());
    match indentation {
        Some(new) => format!("{new}{}", &line[leading(&line).len()..]),
        None => line,
    }
}

/// The spaces and tabs a line starts with (VS Code's
/// `getLeadingWhitespace`).
pub(crate) fn leading(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// Whether `line` is all whitespace (`/^\s*$/`).
fn blank(line: &str) -> bool {
    line.chars().all(is_js_space)
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `text` ends with `open` and blanks (VS Code's
/// `_createOpenBracketRegExp`: `\b` first when it starts with a word
/// character).
fn opens(text: &str, open: &str) -> bool {
    let t = text.trim_end_matches(is_js_space);
    t.ends_with(open)
        && (!open.starts_with(is_word) || !t[..t.len() - open.len()].ends_with(is_word))
}

/// Whether `text` starts with blanks and `close` (`\b` after it when it
/// ends with a word character).
fn closes(text: &str, close: &str) -> bool {
    let t = text.trim_start_matches(is_js_space);
    t.starts_with(close) && (!close.ends_with(is_word) || !t[close.len()..].starts_with(is_word))
}

/// What Enter does between `before` and `after` under `previous` (VS
/// Code's `OnEnterSupport.onEnter`): the first on-enter rule that matches,
/// then a pair of brackets around the caret, then an open bracket before
/// it. A language with none of brackets, indentation rules and on-enter
/// rules has none of this.
pub(crate) fn on_enter<'c>(
    c: &'c Configuration,
    auto: AutoIndent,
    previous: &str,
    before: &str,
    after: &str,
) -> Option<(Indent, Option<&'c str>, usize)> {
    if c.brackets().is_empty() && c.indentation_rules().is_none() && c.on_enter_rules().is_empty() {
        return None;
    }
    if auto >= AutoIndent::Advanced {
        for rule in c.on_enter_rules() {
            if rule.before_text().is_match(before)
                && rule.after_text().is_none_or(|p| p.is_match(after))
                && rule
                    .previous_line_text()
                    .is_none_or(|p| p.is_match(previous))
            {
                return Some((rule.indent(), rule.append_text(), rule.remove_text()));
            }
        }
    }
    if auto < AutoIndent::Brackets {
        return None;
    }
    let defaults = [
        ("(".to_string(), ")".to_string()),
        ("{".to_string(), "}".to_string()),
        ("[".to_string(), "]".to_string()),
    ];
    let pairs = if c.brackets().is_empty() {
        &defaults[..]
    } else {
        c.brackets()
    };
    if !before.is_empty()
        && !after.is_empty()
        && pairs
            .iter()
            .any(|(o, cl)| opens(before, o) && closes(after, cl))
    {
        return Some((Indent::IndentOutdent, None, 0));
    }
    if !before.is_empty() && pairs.iter().any(|(o, _)| opens(before, o)) {
        return Some((Indent::Indent, None, 0));
    }
    None
}

/// What Enter does in place of `from`..`to` (VS Code's `getEnterAction`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EnterAction {
    pub indent: Indent,
    /// Text after the new line's indentation (a tab for one more indent).
    pub append: String,
    /// Characters the rule takes off the indentation.
    pub remove: usize,
    /// The indentation of `from`'s line, before `from`, less `remove`.
    pub indentation: String,
}

/// VS Code's `getEnterAction`: the on-enter rules on the processed text
/// around the range.
pub(crate) fn enter_action(
    c: &Configuration,
    auto: AutoIndent,
    lines: &dyn Lines,
    from: Position,
    to: Position,
) -> Option<EnterAction> {
    let (text, kinds) = lines.tokens(from.line);
    let before = processed(c, &text, &kinds, 0..from.column);
    let (after_text, after_kinds) = lines.tokens(to.line);
    let after = processed(c, &after_text, &after_kinds, to.column..after_text.len());
    let previous = match from.line {
        0 => String::new(),
        n => processed_line(c, lines, n - 1, None),
    };
    let (indent, append, remove) = on_enter(c, auto, &previous, &before, &after)?;
    let append = match append.filter(|a| !a.is_empty()) {
        None if matches!(indent, Indent::Indent | Indent::IndentOutdent) => "\t".to_string(),
        None => String::new(),
        Some(a) if indent == Indent::Indent => format!("\t{a}"),
        Some(a) => a.to_string(),
    };
    let line = lines.text(from.line);
    let lead = leading(&line);
    let mut indentation = lead[..lead.len().min(from.column)].to_string();
    if remove > 0 {
        indentation.truncate(indentation.len().saturating_sub(remove));
    }
    Some(EnterAction {
        indent,
        append,
        remove,
        indentation,
    })
}

/// The indentation rules read on processed lines (VS Code's
/// `ProcessedIndentRulesSupport`).
struct Rules<'c> {
    configuration: &'c Configuration,
    rules: &'c IndentationRules,
}

impl Rules<'_> {
    fn of(c: &Configuration) -> Option<Rules<'_>> {
        Some(Rules {
            configuration: c,
            rules: c.indentation_rules()?,
        })
    }

    fn line(&self, lines: &dyn Lines, n: usize) -> String {
        processed_line(self.configuration, lines, n, None)
    }

    fn increase(&self, text: &str) -> bool {
        self.rules.increase().is_some_and(|p| p.is_match(text))
    }

    fn decrease(&self, text: &str) -> bool {
        self.rules.decrease().is_some_and(|p| p.is_match(text))
    }

    fn indent_next(&self, text: &str) -> bool {
        self.rules
            .indent_next_line()
            .is_some_and(|p| p.is_match(text))
    }

    fn ignore(&self, text: &str) -> bool {
        self.rules
            .unindented_line()
            .is_some_and(|p| p.is_match(text))
    }
}

/// Where line `n`'s indentation comes from (VS Code's
/// `getInheritIndentForLine`): a line's indentation, one more when
/// `indent`, and the line it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inherited {
    pub indentation: String,
    pub indent: bool,
    pub line: Option<usize>,
}

/// The nearest line above `n` that isn't blank or left unindented (VS
/// Code's `getPrecedingValidLine`).
fn preceding_valid(rules: &Rules, lines: &dyn Lines, n: usize) -> Option<usize> {
    (0..n).rev().find(|&l| {
        let text = lines.text(l);
        !(rules.ignore(&rules.line(lines, l)) || blank(&text))
    })
}

/// VS Code's `getInheritIndentForLine`, `honor` its
/// `honorIntentialIndent`.
pub(crate) fn inherit(
    c: &Configuration,
    auto: AutoIndent,
    lines: &dyn Lines,
    n: usize,
    honor: bool,
) -> Option<Inherited> {
    if auto < AutoIndent::Full {
        return None;
    }
    let rules = Rules::of(c)?;
    let none = |indentation: &str, line: Option<usize>| Inherited {
        indentation: indentation.to_string(),
        indent: false,
        line,
    };
    if n == 0 {
        return Some(none("", None));
    }
    for prior in (0..n).rev() {
        if !lines.text(prior).is_empty() {
            break;
        }
        if prior == 0 {
            return Some(none("", None));
        }
    }
    let p = preceding_valid(&rules, lines, n)?;
    let text = |l: usize| lines.text(l);
    let processed = rules.line(lines, p);
    if rules.increase(&processed) || rules.indent_next(&processed) {
        return Some(Inherited {
            indentation: leading(&text(p)).to_string(),
            indent: true,
            line: Some(p),
        });
    }
    if rules.decrease(&processed) {
        return Some(none(leading(&text(p)), Some(p)));
    }
    if p == 0 {
        return Some(none(leading(&text(0)), Some(0)));
    }
    // The line before, read raw as VS Code reads it here.
    let previous = text(p - 1);
    let metadata = (
        rules.increase(&previous),
        rules.decrease(&previous),
        rules.indent_next(&previous),
    );
    let temporary_run = |below: usize| {
        let stop = (0..below)
            .rev()
            .find(|&i| !rules.indent_next(&rules.line(lines, i)));
        stop.map_or(0, |s| s + 1)
    };
    if !metadata.0 && !metadata.1 && metadata.2 {
        let line = temporary_run(p - 1);
        return Some(none(leading(&text(line)), Some(line)));
    }
    if honor {
        return Some(none(leading(&text(p)), Some(p)));
    }
    for i in (0..=p).rev() {
        let processed = rules.line(lines, i);
        if rules.increase(&processed) {
            return Some(Inherited {
                indentation: leading(&text(i)).to_string(),
                indent: true,
                line: Some(i),
            });
        } else if rules.indent_next(&processed) {
            let line = temporary_run(i);
            return Some(none(leading(&text(line)), Some(line)));
        } else if rules.decrease(&processed) {
            return Some(none(leading(&text(i)), Some(i)));
        }
    }
    Some(none(leading(&text(0)), Some(0)))
}

/// The indentation line `from.line` takes when `ch` is typed in place of
/// `from`..`to` (VS Code's `getIndentActionForType`), if typing it changes
/// what the rules say: it completes a line that's outdented (`}`), or
/// opens a block on its own line after one that indents only the next.
pub(crate) fn indent_for_type(
    c: &Configuration,
    o: &Options,
    lines: &dyn Lines,
    (from, to): (Position, Position),
    ch: &str,
    opens_pair: bool,
) -> Option<String> {
    if o.auto_indent < AutoIndent::Full {
        return None;
    }
    let rules = Rules::of(c)?;
    let (text, kinds) = lines.tokens(from.line);
    let before = processed(c, &text, &kinds, 0..from.column);
    let (after_text, after_kinds) = lines.tokens(to.line);
    let after = processed(c, &after_text, &after_kinds, to.column..after_text.len());
    let (around, typed) = (format!("{before}{after}"), format!("{before}{ch}{after}"));
    if !rules.decrease(&around) && rules.decrease(&typed) {
        let inherited = inherit(c, o.auto_indent, lines, from.line, false)?;
        return Some(if inherited.indent {
            inherited.indentation
        } else {
            unshift(&inherited.indentation, o)
        });
    }
    if from == to
        && from.line > 0
        && opens_pair
        && blank(&around)
        && rules.indent_next(&lines.text(from.line - 1))
        && rules.increase(&typed)
    {
        let inherited = inherit(c, o.auto_indent, lines, from.line, false)?;
        // An indentation the user changed stays.
        if shift(&inherited.indentation, o) == leading(&lines.text(from.line)) {
            return Some(inherited.indentation);
        }
    }
    None
}

/// One indent stop more than `indentation` (VS Code's `shiftIndent`).
pub(crate) fn shift(indentation: &str, o: &Options) -> String {
    shifted(indentation, indentation.len(), false, o)
}

/// One indent stop less (VS Code's `unshiftIndent`).
pub(crate) fn unshift(indentation: &str, o: &Options) -> String {
    shifted(indentation, indentation.len(), true, o)
}

/// The indentation after Enter in place of `from`..`to` by the
/// indentation rules (VS Code's `getIndentForEnter`, its `afterEnter`).
pub(crate) fn indent_for_enter(
    c: &Configuration,
    o: &Options,
    lines: &dyn Lines,
    from: Position,
    to: Position,
) -> Option<String> {
    let auto = o.auto_indent;
    if auto < AutoIndent::Full {
        return None;
    }
    let rules = Rules::of(c)?;
    let (text, kinds) = lines.tokens(from.line);
    let before = processed(c, &text, &kinds, 0..from.column);
    let (after_text, after_kinds) = lines.tokens(to.line);
    let after = processed(c, &after_text, &after_kinds, to.column..after_text.len());
    let before_indent = leading(&before).to_string();
    let virtual_lines = WithLine {
        base: lines,
        at: from.line,
        text: before,
    };
    let Some(action) = inherit(c, auto, &virtual_lines, from.line + 1, true) else {
        return Some(before_indent);
    };
    let mut indentation = action.indentation;
    if action.indent {
        indentation = shift(&indentation, o);
    }
    if rules.decrease(&after) {
        indentation = unshift(&indentation, o);
    }
    Some(indentation)
}

/// The indentation for typing at a blank line (VS Code's
/// `TabOperation._goodIndentForLine`), normalized.
pub(crate) fn tab_indent(
    c: &Configuration,
    o: &Options,
    lines: &dyn Lines,
    n: usize,
) -> Option<String> {
    let auto = o.auto_indent;
    let (mut indentation, action) = match inherit(c, auto, lines, n, false) {
        Some(i) => (i.indentation, i.indent),
        None => {
            if n == 0 {
                return None;
            }
            let last = (0..n)
                .rev()
                .find(|&l| !lines.text(l).trim_end_matches([' ', '\t']).is_empty())?;
            let end = Position::new(last, lines.text(last).len());
            let indentation = enter_action(c, auto, lines, end, end)
                .map(|e| format!("{}{}", e.indentation, e.append))
                .unwrap_or_default();
            (indentation, false)
        }
    };
    if action {
        indentation = normalize_indentation(&shift(&indentation, o), o);
    }
    (!indentation.is_empty()).then_some(indentation)
}

/// The indentation line `n` should have (VS Code's
/// `getGoodIndentForLine`).
pub(crate) fn good_indent(
    c: &Configuration,
    o: &Options,
    lines: &dyn Lines,
    n: usize,
) -> Option<String> {
    let auto = o.auto_indent;
    if auto < AutoIndent::Full {
        return None;
    }
    let rules = Rules::of(c)?;
    let indent = inherit(c, auto, lines, n, true)?;
    let decrease = || rules.decrease(&rules.line(lines, n));
    if let Some(from) = indent.line {
        let apply = (from..n.saturating_sub(1)).all(|l| blank(&lines.text(l)));
        if apply {
            let text = lines.text(from);
            if let Some((action, append, remove)) = on_enter(c, auto, "", &text, "") {
                let mut indentation = leading(&text).to_string();
                indentation.truncate(indentation.len().saturating_sub(remove));
                match action {
                    Indent::Indent | Indent::IndentOutdent => indentation = shift(&indentation, o),
                    Indent::Outdent => indentation = unshift(&indentation, o),
                    Indent::None => {}
                }
                if decrease() {
                    indentation = unshift(&indentation, o);
                }
                if let Some(a) = append {
                    indentation.push_str(a);
                }
                return Some(leading(&indentation).to_string());
            }
        }
    }
    Some(match (decrease(), indent.indent) {
        (true, true) | (false, false) => indent.indentation,
        (true, false) => unshift(&indent.indentation, o),
        (false, true) => shift(&indent.indentation, o),
    })
}

/// The spaces indentation is worth, a tab as `tab_size` wherever it is
/// (VS Code's `getSpaceCnt`).
fn spaces(indentation: &str, o: &Options) -> isize {
    let width = |c| if c == '\t' { o.tab_size } else { 1 };
    indentation.chars().map(width).sum::<usize>() as isize
}

/// Indentation worth `spaces` (VS Code's `generateIndent`).
fn indentation_of(spaces: isize, o: &Options) -> String {
    let spaces = spaces.max(0) as usize;
    if o.insert_spaces {
        return " ".repeat(spaces);
    }
    "\t".repeat(spaces / o.tab_size) + &" ".repeat(spaces % o.tab_size)
}

/// `line` with its indentation worth `offset` spaces more, or less.
pub(crate) fn offset_by(line: &str, offset: isize, o: &Options) -> String {
    indentation_of(spaces(leading(line), o) + offset, o)
}

/// What the rules make of lines `first..=last` moved past the line below
/// (`down`) or above: that line's text in its new place, and the spaces
/// the moved lines' indentation gains (VS Code's `MoveLinesCommand` with
/// `autoIndent` full, for a language with indentation rules). `None`
/// leaves every line as it is.
pub(crate) fn moved(
    c: &Configuration,
    o: &Options,
    lines: &dyn Lines,
    first: usize,
    last: usize,
    down: bool,
) -> Option<(String, isize)> {
    if o.auto_indent < AutoIndent::Full {
        return None;
    }
    let rules = Rules::of(c)?;
    if first == last && lines.text(first).is_empty() {
        return None;
    }
    let content = |line: &str| line.trim_start_matches(is_js_space).to_string();
    // How far `line` is from the indentation Enter gives after line
    // `above` (`parseEnterResult`).
    let after_enter = |line: usize, above: usize| {
        let end = Position::new(above, lines.text(above).len());
        let enter = enter_action(c, o.auto_indent, lines, end, end)?;
        let prefix = match enter.indent {
            Indent::None | Indent::Indent => enter.indentation + &enter.append,
            Indent::IndentOutdent => enter.indentation,
            Indent::Outdent => unshift(&enter.indentation, o) + &enter.append,
        };
        let text = lines.text(line);
        if !content(&text).contains(&content(&prefix)) {
            return None;
        }
        let mut indentation = leading(&prefix).to_string();
        if rules.decrease(&text) {
            indentation = unshift(&indentation, o);
        }
        Some(spaces(&indentation, o) - spaces(leading(&text), o))
    };
    // The same after the nearest line before `below` with something on it
    // (`matchEnterRule`).
    let after_text = |line: usize, below: usize| {
        let above = (0..below)
            .rev()
            .find(|&l| leading(&lines.text(l)) != lines.text(l))?;
        after_enter(line, above)
    };
    let gain = |indentation: Option<String>| {
        indentation.map_or(0, |i| {
            spaces(&i, o) - spaces(leading(&lines.text(first)), o)
        })
    };
    if !down {
        let passed = first - 1;
        let offset = after_text(first, passed).unwrap_or_else(|| {
            let map = |n| if n == passed { first } else { n };
            let view = Mapped {
                base: lines,
                map: &map,
                content: None,
            };
            gain(good_indent(c, o, &view, passed))
        });
        return Some((lines.text(passed), offset));
    }
    let passed = last + 1;
    let text = lines.text(passed);
    let ruled = |offset| offset_by(&text, offset, o) + &content(&text);
    let text = match after_text(passed, first) {
        // Matched, the indentation is made again, in the editor's units.
        Some(offset) => ruled(offset),
        None => {
            let map = |n| if n == first { passed } else { n };
            let view = Mapped {
                base: lines,
                map: &map,
                content: None,
            };
            let good = good_indent(c, o, &view, first);
            match good.map(|i| spaces(&i, o) - spaces(leading(&text), o)) {
                None | Some(0) => text,
                Some(offset) => ruled(offset),
            }
        }
    };
    let matched = if leading(&text) == text {
        after_text(first, first)
    } else {
        after_enter(first, passed)
    };
    let offset = matched.unwrap_or_else(|| {
        let map = |n| match n {
            n if n == first => passed,
            n if n > first && n <= passed => n - 1,
            n => n,
        };
        let view = Mapped {
            base: lines,
            map: &map,
            content: Some((first, text.clone())),
        };
        gain(good_indent(c, o, &view, first + 1))
    });
    Some((text, offset))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brackets_out_of_strings() {
        let c = Configuration::from_json(r#"{ "brackets": [["{", "}"], ["(", ")"]] }"#).unwrap();
        let kinds = vec![
            (0..4, TokenKind::Other),
            (4..9, TokenKind::String),
            (9..10, TokenKind::Other),
        ];
        assert_eq!(processed(&c, "a = \"{(}\";", &kinds, 0..10), "a = \"\";");
        assert_eq!(processed(&c, "a = \"{(}\";", &kinds, 2..6), "= \"");
    }

    #[test]
    fn brackets_around_the_caret() {
        let c =
            Configuration::from_json(r#"{ "brackets": [["{", "}"], ["begin", "end"]] }"#).unwrap();
        let at = |before: &str, after: &str| {
            on_enter(&c, AutoIndent::Full, "", before, after).map(|r| r.0)
        };
        assert_eq!(at("f() {", "}"), Some(Indent::IndentOutdent));
        assert_eq!(at("f() {  ", ""), Some(Indent::Indent));
        assert_eq!(at("x begin", ""), Some(Indent::Indent));
        assert_eq!(at("xbegin", ""), None);
        assert_eq!(at("", "}"), None);
    }
}

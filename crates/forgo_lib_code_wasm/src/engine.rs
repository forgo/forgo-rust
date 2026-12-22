//! [`Engine`]: an editor's core in the page, run by VS Code's command IDs,
//! with places as JavaScript counts them (UTF-16 code units).

use crate::document::{View, check, position, utf16};
use forgo_lib_code::{
    AutoClosed, AutoClosing, AutoIndent, AutoSurround, Clipboard, Command, Direction, Edited,
    Editor, Options, Position, Selection, Unit,
};
use forgo_lib_json::{Document as Json, Object, Value};
use forgo_lib_syntax_highlight_wasm::{Ranges, language};

/// A text being edited at many cursors, with what can be undone:
/// forgo_lib_code's `Editor`, run by VS Code's command IDs. Lines are from
/// 0, and columns in UTF-16 code units.
///
/// ```
/// use forgo_lib_code_wasm::Engine;
///
/// let mut engine = Engine::new("let a = b;\nlet b = a;", "rust").unwrap();
/// // A caret in `a`, and its next occurrence with it (Cmd+D, twice).
/// engine.set_selections(&[0, 4, 0, 4]);
/// engine.command("editor.action.addSelectionToNextFindMatch", "").unwrap();
/// engine.command("editor.action.addSelectionToNextFindMatch", "").unwrap();
/// engine.command("type", r#"{ "text": "xy" }"#).unwrap();
/// assert_eq!(engine.text(), "let xy = b;\nlet b = xy;");
/// assert_eq!(engine.selections(), [0, 6, 0, 6, 1, 10, 1, 10]);
/// engine.command("undo", "").unwrap();
/// assert_eq!(engine.text(), "let a = b;\nlet b = a;");
/// ```
pub struct Engine {
    editor: Editor<'static>,
}

/// A field of a command's arguments, or of options, that isn't as it
/// should be.
fn bad(what: &str, name: &str) -> String {
    format!("{what}: {name} isn't as it should be")
}

/// The fields of a command's arguments.
struct Args<'a> {
    id: &'a str,
    fields: Option<Object<'a>>,
}

impl<'a> Args<'a> {
    fn get(&self, name: &str) -> Option<Value<'a>> {
        self.fields.as_ref()?.get(name).filter(|v| !v.is_null())
    }

    /// A field read by `f`, or `default` without it.
    fn or<T>(
        &self,
        name: &str,
        default: T,
        f: impl Fn(Value<'a>) -> Option<T>,
    ) -> Result<T, String> {
        match self.get(name) {
            Some(v) => f(v).ok_or_else(|| bad(self.id, name)),
            None => Ok(default),
        }
    }

    fn flag(&self, name: &str) -> Result<bool, String> {
        self.or(name, false, |v| v.as_bool())
    }

    fn need<T>(&self, name: &str, f: impl Fn(Value<'a>) -> Option<T>) -> Result<T, String> {
        let v = self
            .get(name)
            .ok_or_else(|| format!("{}: no {name}", self.id))?;
        f(v).ok_or_else(|| bad(self.id, name))
    }
}

fn number(v: Value<'_>) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

fn string(v: Value<'_>) -> Option<String> {
    v.as_str().map(str::to_string)
}

/// `{ first, second }` as two numbers.
fn two(v: Value<'_>, first: &str, second: &str) -> Option<(usize, usize)> {
    let o = v.as_object()?;
    Some((number(o.get(first)?)?, number(o.get(second)?)?))
}

impl Engine {
    /// An editor of `code` in `language` (a name, alias or extension, or a
    /// grammar added under that name), a caret at its start.
    pub fn new(code: &str, language_name: &str) -> Result<Engine, String> {
        let mut editor = Editor::new(language(language_name)?, code);
        editor.document_mut().keep_edits();
        Ok(Engine { editor })
    }

    /// Runs the command VS Code runs by `id`, with its arguments as JSON
    /// (empty for none): whether the text changed. Those with arguments:
    /// - `type`: `text`;
    /// - `paste`: `text`, `pasteOnNewLine`, `multicursorText`, as
    ///   [`copy`](Engine::copy) gives them;
    /// - `cursorMove`: `to`, `by`, `value`, `select`, and `visible` (`{
    ///   first, last }`, the lines on screen) for the viewport's moves;
    /// - what the mouse does, with a `position` (`{ line, column }`):
    ///   `_moveTo`, `_moveToSelect`, `createCursor` (and `wholeLine`),
    ///   `_lastCursorMoveToSelect`, `_wordSelect`, `_wordSelectDrag`,
    ///   `lastCursorWordSelect`, `_lineSelect`, `_lineSelectDrag`,
    ///   `lastCursorLineSelect`, `lastCursorLineSelectDrag`;
    /// - `columnSelect`: `line`, `column` (a visible column, from 0),
    ///   `extend`;
    /// - `deleteInsideWord`: `onlyWord`;
    /// - `editor.action.trimTrailingWhitespace`: `reason` (`auto-save`
    ///   keeps the blanks before the cursors).
    pub fn command(&mut self, id: &str, args: &str) -> Result<bool, String> {
        let command = self.read(id, args)?;
        Ok(self.editor.run(command))
    }

    fn read(&self, id: &str, args: &str) -> Result<Command, String> {
        let json = match args.trim() {
            "" | "null" | "undefined" => None,
            text => Some(Json::parse(text).map_err(|e| format!("{id}: {e}"))?),
        };
        let fields = match &json {
            Some(j) => Some(
                j.root()
                    .as_object()
                    .ok_or_else(|| bad(id, "its arguments"))?,
            ),
            None => None,
        };
        let a = Args { id, fields };
        Ok(match id {
            "type" => Command::Type(a.need("text", string)?),
            "paste" => Command::Paste {
                text: a.need("text", string)?,
                per_cursor: a.or("multicursorText", None, |v| {
                    v.as_array()?
                        .iter()
                        .map(string)
                        .collect::<Option<_>>()
                        .map(Some)
                })?,
                whole_lines: a.flag("pasteOnNewLine")?,
            },
            "_moveTo" | "_moveToSelect" => Command::MoveTo {
                position: self.position(&a)?,
                select: id == "_moveToSelect",
            },
            "createCursor" => Command::CreateCursor {
                position: self.position(&a)?,
                whole_line: a.flag("wholeLine")?,
            },
            "_lastCursorMoveToSelect" => Command::LastCursorMoveToSelect {
                position: self.position(&a)?,
            },
            "_wordSelect" | "_wordSelectDrag" => Command::WordSelect {
                position: self.position(&a)?,
                drag: id == "_wordSelectDrag",
            },
            "lastCursorWordSelect" => Command::LastCursorWordSelect {
                position: self.position(&a)?,
            },
            "_lineSelect" | "_lineSelectDrag" => Command::LineSelect {
                position: self.position(&a)?,
                drag: id == "_lineSelectDrag",
            },
            "lastCursorLineSelect" | "lastCursorLineSelectDrag" => Command::LastCursorLineSelect {
                position: self.position(&a)?,
                drag: id == "lastCursorLineSelectDrag",
            },
            "cursorMove" => Command::CursorMove {
                to: a.need("to", |v| direction(v.as_str()?))?,
                by: a.or("by", Unit::Default, |v| match v.as_str()? {
                    "halfLine" => Some(Unit::HalfLine),
                    "character" | "line" | "wrappedLine" | "foldedLine" => Some(Unit::Default),
                    _ => None,
                })?,
                value: a.or("value", 1, number)?,
                select: a.flag("select")?,
                visible: a.or("visible", (0, usize::MAX), |v| two(v, "first", "last"))?,
            },
            "columnSelect" => Command::ColumnSelect {
                line: a.need("line", number)?,
                column: a.need("column", number)?,
                extend: a.flag("extend")?,
            },
            "deleteInsideWord" => Command::DeleteInsideWord {
                only_word: a.flag("onlyWord")?,
            },
            "editor.action.trimTrailingWhitespace" => Command::TrimTrailingWhitespace {
                keep_at_cursors: a.or("reason", false, |v| Some(v.as_str()? == "auto-save"))?,
            },
            _ => Command::from_id(id).ok_or_else(|| format!("no command {id:?}"))?,
        })
    }

    /// Sets the options given (JSON, by VS Code's names: `tabSize`,
    /// `insertSpaces`, `autoClosingBrackets`, …), the others staying.
    /// `pageSize` is how many lines Page Up and Down move.
    pub fn set_options(&mut self, options: &str) -> Result<(), String> {
        let json = Json::parse(options).map_err(|e| format!("options: {e}"))?;
        let fields = json.root().as_object().ok_or("options: not an object")?;
        let mut o = self.editor.options().clone();
        for (name, v) in fields.iter() {
            set(&mut o, name, v).ok_or_else(|| bad("options", name))?;
        }
        self.editor.set_options(o);
        Ok(())
    }

    /// Edits the text as another language. The selections and what can be
    /// undone stay.
    pub fn set_language(&mut self, name: &str) -> Result<(), String> {
        self.editor.set_language(language(name)?);
        Ok(())
    }

    /// The selections, the primary first: `[anchor line, anchor column,
    /// head line, head column]` for each, flat.
    pub fn selections(&self) -> Vec<usize> {
        let doc = self.editor.document();
        let places = |s: Selection| [utf16(doc, s.anchor), utf16(doc, s.head)];
        let all = self.editor.selections();
        all.into_iter().flat_map(places).flatten().collect()
    }

    /// Sets the selections, flat as [`selections`](Engine::selections)
    /// gives them, places past the text's or a line's end going to it.
    pub fn set_selections(&mut self, flat: &[usize]) {
        let selection =
            |&[al, ac, hl, hc]: &[usize; 4]| Selection::new(self.place(al, ac), self.place(hl, hc));
        let all: Vec<Selection> = flat.as_chunks::<4>().0.iter().map(selection).collect();
        if !all.is_empty() {
            self.editor.set_selections(&all);
        }
    }

    /// What copying the selections puts on the clipboard, for `paste`.
    pub fn copy(&self) -> Clipboard {
        self.editor.copy()
    }

    /// An edit from outside the commands, the cursors carried through it: a
    /// step of its own to undo.
    pub fn replace(&mut self, from: [usize; 2], to: [usize; 2], text: &str) -> Result<(), String> {
        let doc = self.editor.document();
        let (from, to) = (
            position(doc, from[0], from[1])?,
            position(doc, to[0], to[1])?,
        );
        if to < from {
            return Err("an edit that ends before it starts".to_string());
        }
        self.editor.replace(from, to, text);
        Ok(())
    }

    /// The edits made since this was last asked, in the order made, each in
    /// the text as it was just before.
    pub fn take_edits(&mut self) -> Vec<Edited> {
        self.editor.document_mut().take_edits()
    }

    /// The lines a view has folded away, `[first, last]` for each range,
    /// flat: moving up and down passes over them. Said again after an edit
    /// that moves them.
    pub fn set_hidden(&mut self, flat: &[usize]) {
        let ranges = flat.as_chunks::<2>().0.iter().map(|&[a, b]| (a, b));
        self.editor.set_hidden(ranges.collect());
    }

    /// A command's `position`.
    fn position(&self, a: &Args<'_>) -> Result<Position, String> {
        let (line, column) = a.need("position", |v| two(v, "line", "column"))?;
        Ok(self.place(line, column))
    }

    /// The nearest place to `line`, `column` there is.
    fn place(&self, line: usize, column: usize) -> Position {
        let text = self.editor.text();
        if line >= text.line_count() {
            let last = text.line_count() - 1;
            return Position::new(last, text.line(last).len());
        }
        let mut units = 0;
        let l = text.line(line);
        for (i, c) in l.char_indices() {
            units += c.len_utf16();
            if units > column {
                return Position::new(line, i);
            }
        }
        Position::new(line, l.len())
    }

    /// How many lines it has.
    pub fn line_count(&self) -> usize {
        self.editor.text().line_count()
    }

    /// Line `i`, without its line break.
    pub fn line(&self, i: usize) -> Result<String, String> {
        check(self.editor.document(), i)?;
        Ok(self.editor.text().line(i).to_string())
    }

    /// The whole text.
    pub fn text(&self) -> String {
        self.editor.text().to_string()
    }

    /// Highlights up to `lines` more lines: whether all are.
    pub fn highlight(&mut self, lines: usize) -> bool {
        self.editor.document_mut().highlight(lines)
    }

    /// As [`Document::take_changed`](crate::Document::take_changed).
    pub fn take_changed(&mut self) -> Vec<u32> {
        let changed = self.editor.document_mut().take_changed();
        changed.map_or_else(Vec::new, |r| vec![r.start as u32, r.end as u32])
    }

    /// As [`Document::line_html_with`](crate::Document::line_html_with).
    pub fn line_html(
        &mut self,
        i: usize,
        format: &str,
        theme: &str,
        brackets: bool,
    ) -> Result<String, String> {
        View(self.editor.document_mut()).line_html_with(i, format, theme, brackets)
    }

    /// As [`Document::line_tokens`](crate::Document::line_tokens).
    pub fn line_tokens(&mut self, i: usize) -> Result<Vec<u32>, String> {
        View(self.editor.document_mut()).line_tokens(i)
    }

    /// As [`Document::line_styles`](crate::Document::line_styles).
    pub fn line_styles(&mut self, i: usize, theme: &str) -> Result<Vec<String>, String> {
        View(self.editor.document_mut()).line_styles(i, theme)
    }

    /// As [`Document::symbols`](crate::Document::symbols).
    pub fn symbols(&mut self, tab_size: usize) -> (Vec<String>, Vec<String>, Vec<usize>) {
        View(self.editor.document_mut()).symbols(tab_size)
    }

    /// As [`Document::folding_ranges`](crate::Document::folding_ranges).
    pub fn folding_ranges(&mut self, tab_size: usize) -> Vec<usize> {
        View(self.editor.document_mut()).folding_ranges(tab_size)
    }

    /// As [`Document::matching_bracket`](crate::Document::matching_bracket).
    pub fn matching_bracket(&mut self, line: usize, column: usize) -> Result<Vec<usize>, String> {
        View(self.editor.document_mut()).matching_bracket(line, column)
    }

    /// As [`Document::line_ranges`](crate::Document::line_ranges).
    pub fn line_ranges(&mut self, i: usize, theme: &str) -> Result<Ranges, String> {
        View(self.editor.document_mut()).line_ranges(i, theme)
    }
}

/// VS Code's `cursorMove` directions.
fn direction(name: &str) -> Option<Direction> {
    Some(match name {
        "left" => Direction::Left,
        "right" => Direction::Right,
        "up" => Direction::Up,
        "down" => Direction::Down,
        "prevBlankLine" => Direction::PrevBlankLine,
        "nextBlankLine" => Direction::NextBlankLine,
        "wrappedLineStart" => Direction::LineStart,
        "wrappedLineFirstNonWhitespaceCharacter" => Direction::LineFirstNonBlank,
        "wrappedLineColumnCenter" => Direction::LineCenter,
        "wrappedLineEnd" => Direction::LineEnd,
        "wrappedLineLastNonWhitespaceCharacter" => Direction::LineLastNonBlank,
        "viewPortTop" => Direction::ViewportTop,
        "viewPortCenter" => Direction::ViewportCenter,
        "viewPortBottom" => Direction::ViewportBottom,
        "viewPortIfOutside" => Direction::ViewportIfOutside,
        _ => return None,
    })
}

/// Sets one option; `None` for one there isn't, or a value it can't have.
fn set(o: &mut Options, name: &str, v: Value<'_>) -> Option<()> {
    let size = || number(v).filter(|&n| n > 0);
    let closing = || {
        Some(match v.as_str()? {
            "always" => AutoClosing::Always,
            "languageDefined" => AutoClosing::LanguageDefined,
            "beforeWhitespace" => AutoClosing::BeforeWhitespace,
            "never" => AutoClosing::Never,
            _ => return None,
        })
    };
    let closed = || {
        Some(match v.as_str()? {
            "always" => AutoClosed::Always,
            "auto" => AutoClosed::Auto,
            "never" => AutoClosed::Never,
            _ => return None,
        })
    };
    match name {
        "tabSize" => o.tab_size = size()?,
        "indentSize" => o.indent_size = size()?,
        "insertSpaces" => o.insert_spaces = v.as_bool()?,
        "wordSeparators" => o.word_separators = string(v)?,
        "useTabStops" => o.use_tab_stops = v.as_bool()?,
        "pageSize" => o.page_size = size()?,
        "trimAutoWhitespace" => o.trim_auto_whitespace = v.as_bool()?,
        "findMatchCase" => o.find_match_case = v.as_bool()?,
        "findWholeWord" => o.find_whole_word = v.as_bool()?,
        "autoIndent" => {
            o.auto_indent = match v.as_str()? {
                "none" => AutoIndent::None,
                "keep" => AutoIndent::Keep,
                "brackets" => AutoIndent::Brackets,
                "advanced" => AutoIndent::Advanced,
                "full" => AutoIndent::Full,
                _ => return None,
            }
        }
        "autoClosingBrackets" => o.auto_closing_brackets = closing()?,
        "autoClosingQuotes" => o.auto_closing_quotes = closing()?,
        "autoClosingComments" => o.auto_closing_comments = closing()?,
        "autoClosingOvertype" => o.auto_closing_overtype = closed()?,
        "autoClosingDelete" => o.auto_closing_delete = closed()?,
        "autoSurround" => {
            o.auto_surround = match v.as_str()? {
                "languageDefined" => AutoSurround::LanguageDefined,
                "quotes" => AutoSurround::Quotes,
                "brackets" => AutoSurround::Brackets,
                "never" => AutoSurround::Never,
                _ => return None,
            }
        }
        "comments.insertSpace" => o.comment_space = v.as_bool()?,
        "readOnly" => o.read_only = v.as_bool()?,
        "comments.ignoreEmptyLines" => o.comment_skips_blank_lines = v.as_bool()?,
        _ => return None,
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_by_id() {
        let mut e = Engine::new("é😀 one\ntwo", "json").unwrap();
        // Past the end of a line, and inside 😀 (code units 1 to 3).
        e.set_selections(&[0, 2, 1, 99]);
        assert_eq!(e.selections(), [0, 1, 1, 3]);
        assert!(e.command("editor.action.commentLine", "").unwrap());
        assert_eq!(e.text(), "// é😀 one\n// two");
        let edits = e.take_edits();
        assert_eq!(edits.len(), 2);
        assert_eq!((edits[0].from, edits[0].text.as_str()), ((1, 0), "// "));
        assert!(e.take_edits().is_empty());
        assert!(e.command("undo", "null").unwrap());
        let edits = e.take_edits();
        assert_eq!((edits[0].from, edits[0].to), ((1, 0), (1, 3)));
        assert!(
            !e.command("_moveTo", r#"{ "position": { "line": 0, "column": 3 } }"#)
                .unwrap()
        );
        assert_eq!(e.selections(), [0, 3, 0, 3]);
        let there = r#"{ "position": { "line": 1, "column": 1 } }"#;
        e.command("createCursor", there).unwrap();
        e.command("lastCursorWordSelect", there).unwrap();
        assert_eq!(e.selections(), [0, 3, 0, 3, 1, 0, 1, 3]);
        e.command("removeSecondaryCursors", "").unwrap();
        e.command(
            "cursorMove",
            r#"{ "to": "right", "value": 2, "select": true }"#,
        )
        .unwrap();
        assert_eq!(e.selections(), [0, 3, 0, 5]);
        // Copied at two cursors, pasted a piece at each.
        e.set_selections(&[0, 4, 0, 7, 1, 0, 1, 3]);
        let c = e.copy();
        assert_eq!(c.per_cursor.as_deref().map(<[_]>::len), Some(2));
        e.command(
            "paste",
            r#"{ "text": "x\ny", "multicursorText": ["x", "y"], "pasteOnNewLine": false }"#,
        )
        .unwrap();
        assert_eq!(e.text(), "é😀 x\ny");
    }

    #[test]
    fn what_isnt_understood_is_told() {
        let mut e = Engine::new("", "json").unwrap();
        let mut says = |id: &str, args: &str| e.command(id, args).unwrap_err();
        assert_eq!(says("nope", ""), "no command \"nope\"");
        assert_eq!(says("type", ""), "type: no text");
        assert_eq!(
            says("type", r#"{ "text": 1 }"#),
            "type: text isn't as it should be"
        );
        assert_eq!(
            says("cursorMove", r#"{ "to": "away" }"#),
            "cursorMove: to isn't as it should be"
        );
        assert!(says("type", "{").starts_with("type: "));
        assert!(e.set_options(r#"{ "tabSize": 0 }"#).is_err());
        assert!(e.set_options(r#"{ "colour": 1 }"#).is_err());
        assert!(e.set_language("cobol").is_err());
    }

    /// Every ID runs, on a text of a few lines, and what it does is undone.
    #[test]
    fn every_id_runs() {
        for id in Command::ids() {
            let text = "fn a() {\n    b(\"c\"); // d\n}\nb\n";
            let mut e = Engine::new(text, "rust").unwrap();
            e.set_selections(&[1, 4, 1, 4, 2, 0, 3, 1]);
            let edits = Command::from_id(id).unwrap().edits();
            if e.command(id, "").unwrap() {
                assert!(edits, "{id}");
                e.command("undo", "").unwrap();
            }
            assert_eq!(e.text(), text, "{id}");
            // A read-only editor's selections still move.
            e.set_options(r#"{ "readOnly": true }"#).unwrap();
            assert!(!e.command(id, "").unwrap(), "{id}");
            assert_eq!(e.text(), text, "{id}");
        }
    }

    #[test]
    fn options_and_languages() {
        let mut e = Engine::new("a", "json").unwrap();
        e.set_options(r#"{ "tabSize": 2, "indentSize": 2, "autoClosingBrackets": "never" }"#)
            .unwrap();
        e.command("type", r#"{ "text": "[" }"#).unwrap();
        e.command("editor.action.indentLines", "").unwrap();
        assert_eq!(e.text(), "  [a");
        // Another language: undone all the same, and its edits still kept.
        e.set_language("rust").unwrap();
        e.take_edits();
        e.command("undo", "").unwrap();
        e.command("undo", "").unwrap();
        assert_eq!(e.text(), "a");
        assert_eq!(e.take_edits().len(), 2);
    }

    /// Configurations added at runtime (forgo_lib_syntax_highlight_wasm's
    /// `add_configuration`) are what an engine edits by.
    #[test]
    fn configurations_added_at_runtime() {
        forgo_lib_syntax_highlight_wasm::add_grammar(
            r#"{ "scopeName": "source.conf-demo", "patterns": [] }"#,
            vec!["conf-demo".into()],
        )
        .unwrap();
        forgo_lib_syntax_highlight_wasm::add_configuration(
            "conf-demo",
            r##"{ "brackets": [["{", "}"]], "comments": { "lineComment": "#" } }"##,
        )
        .unwrap();
        let mut e = Engine::new("x {", "conf-demo").unwrap();
        e.set_selections(&[0, 3, 0, 3]);
        e.command("type", r#"{ "text": "\n" }"#).unwrap();
        assert_eq!(e.text(), "x {\n    ");
        e.set_selections(&[0, 0, 0, 0]);
        e.command("editor.action.commentLine", "").unwrap();
        assert_eq!(e.line(0).unwrap(), "# x {");
    }
}

//! VS Code's test helpers, for porting its editor tests as they read: places
//! are VS Code's, 1-based, columns in UTF-16 code units; selections print as
//! VS Code's `Selection.toString()` does (`[1,1 -> 1,5]`, anchor first).

use forgo_lib_code::{Command, Editor, Language, Options, Position, Selection};
use forgo_lib_syntax_highlight::{Configuration, Grammars};

/// An editor under test.
pub struct Ed {
    pub e: Editor<'static>,
}

/// An editor of `text` in plain text, with VS Code's default options.
pub fn editor(text: &str) -> Ed {
    with_options(text, Options::default())
}

/// An editor of `lines`, joined with `\n`.
pub fn lines(lines: &[&str]) -> Ed {
    editor(&lines.join("\n"))
}

/// An editor of `text` with `options`.
pub fn with_options(text: &str, options: Options) -> Ed {
    with_language(Language::plain_text(), text, options)
}

/// An editor of `text` in `language`, with `options`.
pub fn with_language(language: &'static Language, text: &str, options: Options) -> Ed {
    let mut e = Editor::with_options(language, text, options);
    e.document_mut().highlight(usize::MAX);
    Ed { e }
}

/// A language as VS Code's tests register one: a configuration
/// (`language-configuration.json`), and a TextMate grammar's `patterns`
/// standing in for the test's tokenizer (`[]` for none).
pub fn language(configuration: &str, patterns: &str) -> &'static Language {
    let mut grammars = Grammars::new();
    let grammar = format!(r#"{{ "scopeName": "source.test", "patterns": {patterns} }}"#);
    let scope = grammars.add_json(&grammar).expect("a test grammar");
    let configuration = Configuration::from_json(configuration).expect("a test configuration");
    let language = grammars.language(&scope).expect("the test language");
    Box::leak(Box::new(language.with_configuration(configuration)))
}

/// VS Code's `Selection(anchorLine, anchorColumn, headLine, headColumn)`.
pub fn sel(al: usize, ac: usize, hl: usize, hc: usize) -> [usize; 4] {
    [al, ac, hl, hc]
}

/// A caret at VS Code's `Position(line, column)`.
pub fn pos(l: usize, c: usize) -> [usize; 4] {
    [l, c, l, c]
}

impl Ed {
    /// VS Code's place `(line, column)` as a position: past a line's end,
    /// the end; past the last line, the line after it (for the editor to
    /// make valid, as VS Code does).
    pub fn at(&self, line: usize, column: usize) -> Position {
        let text = self.e.text();
        if line > text.line_count() {
            return Position::new(line - 1, 0);
        }
        let l = text.line(line - 1);
        let mut units = 0;
        for (i, ch) in l.char_indices() {
            if units >= column.saturating_sub(1) {
                return Position::new(line - 1, i);
            }
            units += ch.len_utf16();
        }
        Position::new(line - 1, l.len())
    }

    /// A position as VS Code's `(line, column)`.
    pub fn vs(&self, p: Position) -> (usize, usize) {
        (p.line + 1, self.e.text().utf16_column(p) + 1)
    }

    /// The selections as VS Code prints them, the primary first.
    pub fn cursors(&self) -> Vec<String> {
        self.e
            .selections()
            .iter()
            .map(|s| {
                let (al, ac) = self.vs(s.anchor);
                let (hl, hc) = self.vs(s.head);
                format!("[{al},{ac} -> {hl},{hc}]")
            })
            .collect()
    }

    /// VS Code's `assertCursor`.
    #[track_caller]
    pub fn assert_cursor(&self, expected: &[[usize; 4]]) {
        let expected: Vec<String> = expected
            .iter()
            .map(|[al, ac, hl, hc]| format!("[{al},{ac} -> {hl},{hc}]"))
            .collect();
        assert_eq!(self.cursors(), expected);
    }

    /// VS Code's `setSelections`.
    pub fn set_selections(&mut self, selections: &[[usize; 4]]) {
        let s: Vec<Selection> = selections
            .iter()
            .map(|&[al, ac, hl, hc]| Selection::new(self.at(al, ac), self.at(hl, hc)))
            .collect();
        self.e.set_selections(&s);
    }

    pub fn run(&mut self, command: Command) {
        self.e.run(command);
    }

    // VS Code's test helpers, by name.

    pub fn move_to(&mut self, line: usize, column: usize, select: bool) {
        let position = self.at(line, column);
        self.run(Command::MoveTo { position, select });
    }

    pub fn move_left(&mut self, select: bool) {
        self.run(Command::Left { select });
    }

    pub fn move_right(&mut self, select: bool) {
        self.run(Command::Right { select });
    }

    pub fn move_up(&mut self, select: bool) {
        self.run(Command::Up { select });
    }

    pub fn move_down(&mut self, select: bool) {
        self.run(Command::Down { select });
    }

    pub fn move_to_beginning_of_line(&mut self, select: bool) {
        self.run(Command::Home { select });
    }

    pub fn move_to_end_of_line(&mut self, select: bool) {
        self.run(Command::End { select });
    }

    pub fn move_to_beginning_of_buffer(&mut self, select: bool) {
        self.run(Command::Top { select });
    }

    pub fn move_to_end_of_buffer(&mut self, select: bool) {
        self.run(Command::Bottom { select });
    }

    /// VS Code's `viewModel.type(text, 'keyboard')`.
    pub fn type_text(&mut self, text: &str) {
        self.run(Command::Type(text.to_string()));
    }

    pub fn delete_left(&mut self) {
        self.run(Command::DeleteLeft);
    }

    pub fn delete_right(&mut self) {
        self.run(Command::DeleteRight);
    }

    pub fn undo(&mut self) {
        self.run(Command::Undo);
    }

    pub fn redo(&mut self) {
        self.run(Command::Redo);
    }

    /// VS Code's `viewModel.paste(text, pasteOnNewLine, multicursorText)`.
    pub fn paste(&mut self, text: &str, whole_lines: bool, per_cursor: Option<&[&str]>) {
        self.run(Command::Paste {
            text: text.to_string(),
            per_cursor: per_cursor.map(|p| p.iter().map(|s| s.to_string()).collect()),
            whole_lines,
        });
    }

    /// VS Code's `viewModel.cut()`.
    pub fn cut(&mut self) {
        self.run(Command::Cut);
    }

    /// VS Code's `model.getLineContent(line)`.
    pub fn line(&self, line: usize) -> &str {
        self.e.text().line(line - 1)
    }

    /// VS Code's `model.getValue()`: the text as it is.
    pub fn raw(&self) -> String {
        self.e.text().to_string()
    }

    /// The text between two places (VS Code's `model.getValueInRange`).
    pub fn in_range(&self, [al, ac, hl, hc]: [usize; 4]) -> String {
        let (a, b) = (self.at(al, ac), self.at(hl, hc));
        self.e.text().slice(a.min(b), a.max(b))
    }

    /// The text, lines joined with `\n` (VS Code's `getValue(EndOfLinePreference.LF)`).
    pub fn value(&self) -> String {
        let t = self.e.text();
        (0..t.line_count())
            .map(|i| t.line(i))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// UTF-16 length, as VS Code's `LINE.length`.
pub fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// VS Code's `testCommand`: an editor of `lines` with `selection`,
/// `command` run, giving `expected` and `after`.
#[track_caller]
pub fn check(
    command: Command,
    lines: &[&str],
    selection: [usize; 4],
    expected: &[&str],
    after: [usize; 4],
) {
    let mut t = editor(&lines.join("\n"));
    t.set_selections(&[selection]);
    t.run(command);
    assert_eq!(t.value(), expected.join("\n"));
    t.assert_cursor(&[after]);
}

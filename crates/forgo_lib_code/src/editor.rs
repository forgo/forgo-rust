//! [`Editor`]: a document with many cursors and an undo history, running VS
//! Code's editing commands at every cursor. See `DESIGN.md`.

use crate::document::Document;
use crate::edits::Kind;
use crate::moves;
use crate::words::{self, Stop};
use forgo_lib_syntax_highlight::Language;
use forgo_lib_text::{Batch, Cursor, Cursors, Editable, History, Position, Selection, Text};

impl Editable for Document<'_> {
    fn text(&self) -> &Text {
        self.as_text()
    }

    fn replace(&mut self, from: Position, to: Position, text: &str) {
        self.edit(from, to, text);
    }
}

/// How an editor edits: VS Code's settings, with VS Code's defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Columns between tab stops (`editor.tabSize`: 4).
    pub tab_size: usize,
    /// Columns an indent is (`editor.indentSize`: 4).
    pub indent_size: usize,
    /// Indent with spaces, not tabs (`editor.insertSpaces`: true).
    pub insert_spaces: bool,
    /// Characters that end words, besides spaces and tabs
    /// (`editor.wordSeparators`).
    pub word_separators: String,
    /// Backspace in indentation goes back to the last tab stop
    /// (`editor.useTabStops`: true).
    pub use_tab_stops: bool,
    /// Lines Page Up and Page Down move (in VS Code, the lines on screen,
    /// less 2).
    pub page_size: usize,
    /// The indentation Enter puts on a line is taken out again by the next
    /// edit if the line is still only that (`editor.trimAutoWhitespace`:
    /// true).
    pub trim_auto_whitespace: bool,
    /// Cmd+D from a selection matches case: the Find widget's Match Case
    /// (false), as VS Code's `editor.selectedTextMatchMode` (`findOptions`)
    /// has it.
    pub find_match_case: bool,
    /// Cmd+D from a selection matches whole words only: the Find widget's
    /// Match Whole Word (false).
    pub find_whole_word: bool,
    /// How much of the language's rules indents (`editor.autoIndent`:
    /// full).
    pub auto_indent: AutoIndent,
    /// When an opening bracket is closed as it's typed
    /// (`editor.autoClosingBrackets`: as the language defines).
    pub auto_closing_brackets: AutoClosing,
    /// When a quote is (`editor.autoClosingQuotes`: as the language
    /// defines).
    pub auto_closing_quotes: AutoClosing,
    /// When a block comment is (`editor.autoClosingComments`: as the
    /// language defines).
    pub auto_closing_comments: AutoClosing,
    /// Which closing characters are typed over
    /// (`editor.autoClosingOvertype`: those the editor put in).
    pub auto_closing_overtype: AutoClosed,
    /// Which pairs Backspace between them deletes whole
    /// (`editor.autoClosingDelete`: those the editor closed).
    pub auto_closing_delete: AutoClosed,
    /// What typed over a selection surrounds it (`editor.autoSurround`:
    /// brackets and quotes, as the language defines).
    pub auto_surround: AutoSurround,
    /// Comments go in with a space inside, and come out with it
    /// (`editor.comments.insertSpace`: true).
    pub comment_space: bool,
    /// Line comments leave blank lines among others alone
    /// (`editor.comments.ignoreEmptyLines`: true).
    pub comment_skips_blank_lines: bool,
    /// No command edits, or undoes (`editor.readOnly`). Edits from outside
    /// still go in ([`Editor::replace`]).
    pub read_only: bool,
}

/// When a pair's opening is closed as it's typed (VS Code's
/// `EditorAutoClosingStrategy`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AutoClosing {
    /// Before any character, brackets even when a closing is waiting.
    Always,
    /// Before the characters the language says (`autoCloseBefore`).
    #[default]
    LanguageDefined,
    /// Before spaces, tabs and the line's end.
    BeforeWhitespace,
    /// Never.
    Never,
}

/// Which closing characters typing over and Backspace apply to (VS Code's
/// `EditorAutoClosingEditStrategy`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AutoClosed {
    /// Every one.
    Always,
    /// Those the editor put in, while the cursors stay between the pairs.
    #[default]
    Auto,
    /// None.
    Never,
}

/// What surrounds a selection it's typed over (VS Code's
/// `EditorAutoSurroundStrategy`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AutoSurround {
    /// The language's brackets and quotes.
    #[default]
    LanguageDefined,
    /// Its quotes only.
    Quotes,
    /// Its brackets only.
    Brackets,
    /// Nothing.
    Never,
}

/// How much of the language's rules indents lines as one types, presses
/// Enter, Tab and moves lines (VS Code's `editor.autoIndent`), each level
/// with those before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AutoIndent {
    /// None: Enter puts in a line break alone.
    None,
    /// The line's indentation is kept.
    Keep,
    /// And brackets indent: Enter after an open bracket, or between a pair.
    Brackets,
    /// And the language's on-enter rules.
    Advanced,
    /// And its indentation rules.
    #[default]
    Full,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            tab_size: 4,
            indent_size: 4,
            insert_spaces: true,
            word_separators: "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?".to_string(),
            use_tab_stops: true,
            page_size: 20,
            trim_auto_whitespace: true,
            find_match_case: false,
            find_whole_word: false,
            auto_indent: AutoIndent::Full,
            auto_closing_brackets: AutoClosing::LanguageDefined,
            auto_closing_quotes: AutoClosing::LanguageDefined,
            auto_closing_comments: AutoClosing::LanguageDefined,
            auto_closing_overtype: AutoClosed::Auto,
            auto_closing_delete: AutoClosed::Auto,
            auto_surround: AutoSurround::LanguageDefined,
            comment_space: true,
            comment_skips_blank_lines: true,
            read_only: false,
        }
    }
}

/// Where VS Code's `cursorMove` command goes (its `to`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// `left`: by characters, or half a line.
    Left,
    /// `right`.
    Right,
    /// `up`: by lines.
    Up,
    /// `down`.
    Down,
    /// `prevBlankLine`: the start of the blank line before the text around.
    PrevBlankLine,
    /// `nextBlankLine`.
    NextBlankLine,
    /// `wrappedLineStart`: the line's start (no lines wrap here).
    LineStart,
    /// `wrappedLineFirstNonWhitespaceCharacter`.
    LineFirstNonBlank,
    /// `wrappedLineColumnCenter`: the middle of the line.
    LineCenter,
    /// `wrappedLineEnd`.
    LineEnd,
    /// `wrappedLineLastNonWhitespaceCharacter`: after the last non-blank
    /// character.
    LineLastNonBlank,
    /// `viewPortTop`: the `value`th line from the top of what's visible, at
    /// its first non-blank character; one cursor.
    ViewportTop,
    /// `viewPortCenter`: the middle line of what's visible; one cursor.
    ViewportCenter,
    /// `viewPortBottom`: the `value`th line from the bottom; one cursor.
    ViewportBottom,
    /// `viewPortIfOutside`: each cursor not visible brought into view.
    ViewportIfOutside,
}

/// How far VS Code's `cursorMove` goes (its `by`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    /// `character` (left and right), `line` or `wrappedLine` (up and down):
    /// `value` of them.
    #[default]
    Default,
    /// `halfLine`: left or right by half the line's length.
    HalfLine,
}

/// A command, as VS Code names it: what keys, menus and the wasm protocol
/// ask an [`Editor`] to do. Each acts at every cursor, as one step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// One cursor at `position`, or the primary selecting to it (`_moveTo`,
    /// `_moveToSelect`: a click, a shift-click): by words or lines, if it
    /// started as one.
    MoveTo {
        /// Where.
        position: Position,
        /// Select from the primary's anchor.
        select: bool,
    },
    /// Another cursor at `position`, or with several cursors, the one
    /// there taken away (`createCursor`: an Alt+click).
    CreateCursor {
        /// Where.
        position: Position,
        /// Select its whole line.
        whole_line: bool,
    },
    /// The cursor added last selecting to `position`
    /// (`_lastCursorMoveToSelect`: an Alt+click dragged).
    LastCursorMoveToSelect {
        /// Where.
        position: Position,
    },
    /// The word at `position`, or the blanks between words, as the one
    /// selection (`_wordSelect`: a double-click), or the primary extended
    /// to it by whole words (`_wordSelectDrag`).
    WordSelect {
        /// Where.
        position: Position,
        /// Extend the primary.
        drag: bool,
    },
    /// The same for the cursor added last, extended if it's a selection
    /// (`lastCursorWordSelect`).
    LastCursorWordSelect {
        /// Where.
        position: Position,
    },
    /// The line at `position` with its break, as the one selection
    /// (`_lineSelect`: a triple-click, a click on its number), or the
    /// primary extended to it by whole lines (`_lineSelectDrag`).
    LineSelect {
        /// Where.
        position: Position,
        /// Extend the primary.
        drag: bool,
    },
    /// The same for the cursor added last (`lastCursorLineSelect`,
    /// `lastCursorLineSelectDrag`).
    LastCursorLineSelect {
        /// Where.
        position: Position,
        /// Extend it.
        drag: bool,
    },
    /// A character left; a selection collapses to its start
    /// (`cursorLeft`, `cursorLeftSelect`).
    Left {
        /// Move the head only.
        select: bool,
    },
    /// A character right; a selection collapses to its end (`cursorRight`,
    /// `cursorRightSelect`).
    Right {
        /// Move the head only.
        select: bool,
    },
    /// A line up, keeping the column (`cursorUp`, `cursorUpSelect`).
    Up {
        /// Move the head only.
        select: bool,
    },
    /// A line down, keeping the column (`cursorDown`, `cursorDownSelect`).
    Down {
        /// Move the head only.
        select: bool,
    },
    /// A page up (`cursorPageUp`, `cursorPageUpSelect`).
    PageUp {
        /// Move the head only.
        select: bool,
    },
    /// A page down (`cursorPageDown`, `cursorPageDownSelect`).
    PageDown {
        /// Move the head only.
        select: bool,
    },
    /// To the line's first non-blank character, or its start if there
    /// already (`cursorHome`, `cursorHomeSelect`).
    Home {
        /// Move the head only.
        select: bool,
    },
    /// To the line's end (`cursorEnd`, `cursorEndSelect`).
    End {
        /// Move the head only.
        select: bool,
    },
    /// To the text's start (`cursorTop`, `cursorTopSelect`).
    Top {
        /// Move the head only.
        select: bool,
    },
    /// To the text's end (`cursorBottom`, `cursorBottomSelect`).
    Bottom {
        /// Move the head only.
        select: bool,
    },
    /// VS Code's `cursorMove` command: `to`, `by` `value` of them,
    /// selecting or not. The viewport moves take the lines on screen,
    /// `visible` (first and last, from 0).
    CursorMove {
        /// Where.
        to: Direction,
        /// By what.
        by: Unit,
        /// How many (at least 1).
        value: usize,
        /// Move the head only.
        select: bool,
        /// The first and last line on screen.
        visible: (usize, usize),
    },
    /// A word left, stopping as `stop` says (`cursorWordLeft`:
    /// `StartFast`; `cursorWordStartLeft`, `cursorWordEndLeft`,
    /// `cursorWordAccessibilityLeft`; and their `Select`s). From the
    /// caret, a selection or not.
    WordLeft {
        /// Where words stop it.
        stop: Stop,
        /// Move the head only.
        select: bool,
    },
    /// A word right (`cursorWordRight` and `cursorWordEndRight`: `End`;
    /// `cursorWordStartRight`, `cursorWordAccessibilityRight`; and their
    /// `Select`s).
    WordRight {
        /// Where words stop it.
        stop: Stop,
        /// Move the head only.
        select: bool,
    },
    /// A word deleted left (`deleteWordLeft`: `Start` with `blanks`;
    /// `deleteWordStartLeft`, `deleteWordEndLeft`): a selection, or back to
    /// where the move would stop; with `blanks`, a run of two or more
    /// spaces and tabs alone.
    DeleteWordLeft {
        /// Where words stop it.
        stop: Stop,
        /// Delete a run of blanks before the caret alone.
        blanks: bool,
    },
    /// A word deleted right (`deleteWordRight`: `End` with `blanks`;
    /// `deleteWordStartRight`, `deleteWordEndRight`).
    DeleteWordRight {
        /// Where words stop it.
        stop: Stop,
        /// Delete the blanks after the caret alone.
        blanks: bool,
    },
    /// The word at the caret deleted with the blanks after (or before) it,
    /// or only the word (`deleteInsideWord`).
    DeleteInsideWord {
        /// Leave the blanks around the word.
        only_word: bool,
    },
    /// The next match of the selection added as a cursor
    /// (`editor.action.addSelectionToNextFindMatch`, Cmd+D). From a caret,
    /// its word is selected first and then found whole and with case;
    /// from a selection, its text is found as the find options say. Many
    /// cursors not on the same text have their carets' words selected
    /// instead.
    AddSelectionToNextFindMatch,
    /// The previous match added (`editor.action.addSelectionToPreviousFindMatch`).
    AddSelectionToPreviousFindMatch,
    /// The selection added last moved to the next match
    /// (`editor.action.moveSelectionToNextFindMatch`, Cmd+K Cmd+D).
    MoveSelectionToNextFindMatch,
    /// The selection added last moved to the previous match
    /// (`editor.action.moveSelectionToPreviousFindMatch`).
    MoveSelectionToPreviousFindMatch,
    /// Every match of the selection selected, the one at the primary
    /// primary (`editor.action.selectHighlights`, Cmd+Shift+L).
    SelectHighlights,
    /// A cursor above each (`editor.action.insertCursorAbove`).
    InsertCursorAbove,
    /// A cursor below each (`editor.action.insertCursorBelow`).
    InsertCursorBelow,
    /// A caret at the end of each line of each selection
    /// (`editor.action.insertCursorAtEndOfEachLineSelected`).
    InsertCursorAtEndOfEachLineSelected,
    /// A column selection to line `line`, visible column `column` (from
    /// 0), as a drag with Shift+Alt makes one (`columnSelect`): from where
    /// the column selection in progress (or the primary cursor) started
    /// with `extend`, else from that place.
    ColumnSelect {
        /// The line.
        line: usize,
        /// The visible column.
        column: usize,
        /// Keep the column selection's start.
        extend: bool,
    },
    /// The column selection (or the primary cursor's) moved a column or
    /// line (`cursorColumnSelectLeft` and the others).
    ColumnSelectMove(crate::multicursor::ColumnMove),
    /// `text` typed at every cursor, a character at a time, each replacing
    /// the cursor's selection; a line break is Enter (`type`).
    Type(String),
    /// Tab (`tab`): at a caret, spaces to the next indent stop (or a tab),
    /// a blank line given one indent first; a selection within a line
    /// replaced by the same; whole lines, or more than one, indented.
    Tab,
    /// Shift+Tab (`outdent`, and `editor.action.outdentLines`): each
    /// cursor's lines back an indent stop.
    Outdent,
    /// Each cursor's lines on to the next indent stop
    /// (`editor.action.indentLines`).
    IndentLines,
    /// Each cursor's lines copied above them, the cursor on the upper copy
    /// (`editor.action.copyLinesUpAction`).
    CopyLinesUp,
    /// Each cursor's lines copied below them, the cursor on the lower copy
    /// (`editor.action.copyLinesDownAction`).
    CopyLinesDown,
    /// Each selection copied after itself and selected, a caret's line
    /// copied below it (`editor.action.duplicateSelection`).
    DuplicateSelection,
    /// Each cursor's lines moved up past the line above
    /// (`editor.action.moveLinesUpAction`).
    MoveLinesUp,
    /// Each cursor's lines moved down past the line below
    /// (`editor.action.moveLinesDownAction`).
    MoveLinesDown,
    /// Each cursor's lines deleted (`editor.action.deleteLines`).
    DeleteLines,
    /// A line inserted above each cursor's, the caret on it
    /// (`editor.action.insertLineBefore`).
    InsertLineBefore,
    /// A line inserted below each cursor's, the caret on it
    /// (`editor.action.insertLineAfter`).
    InsertLineAfter,
    /// Each caret's line up to the caret deleted, or the line break before
    /// it at a line's start; each selection with the rest of its first
    /// line (`deleteAllLeft`).
    DeleteAllLeft,
    /// Each caret's line after the caret deleted, or the line break at a
    /// line's end; each selection (`deleteAllRight`).
    DeleteAllRight,
    /// Each caret's line joined with the next, each selection's lines
    /// joined (`editor.action.joinLines`).
    JoinLines,
    /// The characters on each side of each caret swapped
    /// (`editor.action.transpose`).
    Transpose,
    /// The lines of each selection sorted, or of the whole text with one
    /// cursor on one line, as `Intl.Collator` orders them
    /// (`editor.action.sortLinesAscending`).
    SortLinesAscending,
    /// The same, in reverse (`editor.action.sortLinesDescending`).
    SortLinesDescending,
    /// Each selection's lines with only the first of any the same, or the
    /// whole text's with one cursor on one line
    /// (`editor.action.removeDuplicateLines`).
    DeleteDuplicateLines,
    /// Each selection's lines in reverse order, or the whole text's with
    /// one cursor on one line (`editor.action.reverseLines`).
    ReverseLines,
    /// The blanks at the ends of lines deleted
    /// (`editor.action.trimTrailingWhitespace`).
    TrimTrailingWhitespace {
        /// Keep the blanks before a cursor on its line (VS Code's, saving
        /// automatically).
        keep_at_cursors: bool,
    },
    /// Each selection, or the word at each caret, changed to a case
    /// (`editor.action.transformToUppercase` and the others).
    TransformCase(crate::Case),
    /// Each cursor's lines commented, or uncommented if they all are
    /// (`editor.action.commentLine`).
    ToggleLineComment,
    /// Each cursor's lines commented (`editor.action.addCommentLine`).
    AddLineComment,
    /// Each cursor's lines uncommented, those that are
    /// (`editor.action.removeCommentLine`).
    RemoveLineComment,
    /// Each selection put in a block comment, or taken out of one
    /// (`editor.action.blockComment`).
    ToggleBlockComment,
    /// Backspace (`deleteLeft`).
    DeleteLeft,
    /// Delete (`deleteRight`).
    DeleteRight,
    /// Each selection, or a caret's whole line, cut out
    /// (`editor.action.clipboardCutAction`; [`Editor::copy`] first gives
    /// what goes on the clipboard).
    Cut,
    /// `text` pasted (`paste`, `editor.action.clipboardPasteAction`): one
    /// piece at each cursor when `per_cursor` has one for each, or the
    /// text has a line for each; a caret's whole line copied goes in above
    /// a caret's line.
    Paste {
        /// The text.
        text: String,
        /// Each cursor's piece, from a copy at as many cursors.
        per_cursor: Option<Vec<String>>,
        /// Whether a caret's whole line was copied.
        whole_lines: bool,
    },
    /// One selection of all the text (`editor.action.selectAll`).
    SelectAll,
    /// Each selection collapsed to its caret (`cancelSelection`).
    CancelSelection,
    /// Only the primary cursor kept (`removeSecondaryCursors`).
    RemoveSecondaryCursors,
    /// The last step undone (`undo`).
    Undo,
    /// The last step undone done again (`redo`).
    Redo,
}

impl Command {
    /// Whether it edits the text, or undoes: what a read-only editor
    /// doesn't do. The others only move cursors and select.
    pub fn edits(&self) -> bool {
        use Command::*;
        !matches!(
            self,
            MoveTo { .. }
                | CreateCursor { .. }
                | LastCursorMoveToSelect { .. }
                | WordSelect { .. }
                | LastCursorWordSelect { .. }
                | LineSelect { .. }
                | LastCursorLineSelect { .. }
                | Left { .. }
                | Right { .. }
                | Up { .. }
                | Down { .. }
                | PageUp { .. }
                | PageDown { .. }
                | Home { .. }
                | End { .. }
                | Top { .. }
                | Bottom { .. }
                | CursorMove { .. }
                | WordLeft { .. }
                | WordRight { .. }
                | AddSelectionToNextFindMatch
                | AddSelectionToPreviousFindMatch
                | MoveSelectionToNextFindMatch
                | MoveSelectionToPreviousFindMatch
                | SelectHighlights
                | InsertCursorAbove
                | InsertCursorBelow
                | InsertCursorAtEndOfEachLineSelected
                | ColumnSelect { .. }
                | ColumnSelectMove(_)
                | SelectAll
                | CancelSelection
                | RemoveSecondaryCursors
        )
    }
}

/// A document with many cursors and an undo history, running VS Code's
/// editing commands ([`Command`]) at every cursor, as VS Code does.
///
/// ```
/// use forgo_lib_code::{Command, Editor, Language, Position};
///
/// let mut editor = Editor::new(Language::plain_text(), "one\ntwo");
/// editor.run(Command::End { select: false });
/// editor.run(Command::Down { select: true });
/// assert_eq!(editor.selections()[0].head, Position::new(1, 3));
/// ```
pub struct Editor<'l> {
    pub(crate) document: Document<'l>,
    pub(crate) cursors: Cursors,
    pub(crate) history: History,
    pub(crate) options: Options,
    /// The kind of the last edit, for where undo steps go.
    pub(crate) last: Kind,
    /// The line break edits put in: the text's most common one.
    pub(crate) eol: &'static str,
    /// Lines of only the indentation Enter put in, for the next edit to
    /// empty (VS Code's `_trimAutoWhitespaceLines`).
    pub(crate) auto_whitespace: Vec<usize>,
    /// The Cmd+D run in progress, until a selection changes otherwise.
    pub(crate) find: Option<crate::multicursor::Session>,
    /// The closing characters the editor put in, one group for each time
    /// it did, while every cursor stays between their pairs.
    pub(crate) closed: Vec<Vec<crate::pairs::Closed>>,
    /// The column selection in progress, until another command.
    pub(crate) column: Option<crate::multicursor::ColumnSelect>,
    /// The lines folded away, as ranges in order and apart.
    hidden: Vec<(usize, usize)>,
}

impl<'l> Editor<'l> {
    /// An editor of `text` in `language`, with VS Code's default options, a
    /// caret at the start.
    pub fn new(language: &'l Language, text: &str) -> Editor<'l> {
        Editor::with_options(language, text, Options::default())
    }

    /// An editor with `options`.
    pub fn with_options(language: &'l Language, text: &str, options: Options) -> Editor<'l> {
        // The line break most of the text has (`\n` for none).
        let crlf = text.matches("\r\n").count();
        let eol = if crlf > text.matches('\n').count() - crlf {
            "\r\n"
        } else {
            "\n"
        };
        Editor {
            document: Document::new(language, text),
            cursors: Cursors::default(),
            history: History::new(),
            options,
            last: Kind::Other,
            eol,
            auto_whitespace: Vec::new(),
            find: None,
            closed: Vec::new(),
            column: None,
            hidden: Vec::new(),
        }
    }

    /// The document: its text, highlighting, brackets, folding, outline.
    pub fn document(&self) -> &Document<'l> {
        &self.document
    }

    /// The document, to highlight and render (editing it through this
    /// leaves the cursors and undo behind: use [`Editor::replace`]).
    pub fn document_mut(&mut self) -> &mut Document<'l> {
        &mut self.document
    }

    /// Highlights and edits the text as `language`. The text, the cursors
    /// and what can be undone stay.
    pub fn set_language(&mut self, language: &'l Language) {
        let kept = self.document.edits_kept();
        self.document = Document::new(language, &self.document.text());
        if kept {
            self.document.keep_edits();
        }
        self.closed.clear();
        self.history.stop();
    }

    /// The text.
    pub fn text(&self) -> &Text {
        self.document.as_text()
    }

    /// The options.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Changes the options (VS Code's `updateOptions`).
    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    /// The lines a view has folded away, as ranges (`(first, last)`): moving
    /// up and down passes over them, and so do column selections and the
    /// cursors added above and below. They're the text's lines as it is
    /// now: say them again after an edit that moves them.
    pub fn set_hidden(&mut self, mut ranges: Vec<(usize, usize)>) {
        ranges.retain(|r| r.0 <= r.1);
        ranges.sort_unstable();
        ranges.dedup_by(|next, kept| {
            let meets = next.0 <= kept.1 + 1;
            if meets {
                kept.1 = kept.1.max(next.1);
            }
            meets
        });
        self.hidden = ranges;
    }

    /// The lines shown.
    pub(crate) fn rows(&self) -> moves::Rows<'_> {
        moves::Rows {
            text: self.document.as_text(),
            hidden: &self.hidden,
        }
    }

    /// The cursors.
    pub fn cursors(&self) -> &Cursors {
        &self.cursors
    }

    /// Every cursor's selection, the primary first.
    pub fn selections(&self) -> Vec<Selection> {
        self.cursors.selections()
    }

    /// Makes the cursors `selections` (the first the primary), each place
    /// made valid in the text; wanting no other columns. Not a step of its
    /// own to undo (VS Code's `setSelections`).
    pub fn set_selections(&mut self, selections: &[Selection]) {
        let text = self.document.as_text();
        let valid: Vec<Selection> = selections
            .iter()
            .map(|s| Selection::new(moves::valid(text, s.anchor), moves::valid(text, s.head)))
            .collect();
        self.cursors.set_selections(&valid);
        self.find = None;
        self.check_closed();
    }

    /// Replaces `from`..`to` with `text`, as an edit from outside the
    /// editor's commands (another view's, a formatter's): the cursors are
    /// carried through it, a caret it puts text in front of pushed along.
    /// A step of its own to undo.
    pub fn replace(&mut self, from: Position, to: Position, text: &str) {
        let before = self.cursors.selections();
        let mut batch = Batch::new();
        batch.push(0, from, to, text);
        for (from, to) in self.trims(&before, &[(from, to, text)]) {
            batch.push(1, from, to, "");
        }
        self.auto_whitespace.clear();
        let made = batch.apply(&mut self.document);
        let carried: Vec<Cursor> = self
            .cursors
            .all()
            .iter()
            .map(|c| {
                let s = c.selection;
                // As VS Code's own tracked ranges grow: both ends go after
                // text put in at them.
                let (start, end) = (made.carry(s.start(), false), made.carry(s.end(), true));
                let selection = if s.is_empty() {
                    Selection::caret(end)
                } else {
                    Selection::spanning(start, end, s.is_reversed())
                };
                Cursor::new(selection)
            })
            .collect();
        self.cursors.set(carried);
        self.find = None;
        self.carry_closed(&made);
        self.check_closed();
        self.history.stop();
        self.history
            .record(made, &before, &self.cursors.selections());
        self.history.stop();
    }

    /// Runs `command` at every cursor; whether the text changed.
    pub fn run(&mut self, command: Command) -> bool {
        use Command::*;
        if self.options.read_only && command.edits() {
            return false;
        }
        let session = matches!(
            command,
            AddSelectionToNextFindMatch
                | AddSelectionToPreviousFindMatch
                | MoveSelectionToNextFindMatch
                | MoveSelectionToPreviousFindMatch
                | SelectHighlights
        );
        let column = matches!(command, ColumnSelect { .. } | ColumnSelectMove(_));
        let before = self.cursors.selections();
        let changed = self.run_command(command);
        self.check_closed();
        // A column selection goes on only through its own commands.
        if !column {
            self.column = None;
        }
        // The Cmd+D run ends when the selections or the text change
        // otherwise (VS Code's `onDidChangeCursorSelection`).
        if !session && (changed || self.cursors.selections() != before) {
            self.find = None;
        }
        changed
    }

    fn run_command(&mut self, command: Command) -> bool {
        use Command::*;
        match command {
            AddSelectionToNextFindMatch => self.add_match(false, false),
            AddSelectionToPreviousFindMatch => self.add_match(true, false),
            MoveSelectionToNextFindMatch => self.add_match(false, true),
            MoveSelectionToPreviousFindMatch => self.add_match(true, true),
            SelectHighlights => self.select_highlights(),
            InsertCursorAbove => self.insert_cursor(true),
            InsertCursorBelow => self.insert_cursor(false),
            InsertCursorAtEndOfEachLineSelected => self.cursors_at_line_ends(),
            ColumnSelect {
                line,
                column,
                extend,
            } => self.column_select_to(line, column, extend),
            ColumnSelectMove(to) => self.column_select_move(to),
            MoveTo { position, select } => {
                let cursor = if select {
                    self.extended_to(*self.cursors.primary(), position)
                } else {
                    Cursor::caret(moves::valid(self.text(), position))
                };
                self.one_cursor(cursor)
            }
            CreateCursor {
                position,
                whole_line,
            } => self.create_cursor(position, whole_line),
            LastCursorMoveToSelect { position } => {
                self.last_cursor(|e, c| e.extended_to(c, position))
            }
            WordSelect { position, drag } => {
                let cursor = self.word_select(*self.cursors.primary(), position, drag);
                self.one_cursor(cursor)
            }
            LastCursorWordSelect { position } => self.last_cursor(|e, c| {
                let drag = !c.selection.is_empty();
                e.word_select(c, position, drag)
            }),
            LineSelect { position, drag } => {
                let cursor = self.line_select(*self.cursors.primary(), position, drag);
                self.one_cursor(cursor)
            }
            LastCursorLineSelect { position, drag } => {
                self.last_cursor(|e, c| e.line_select(c, position, drag))
            }
            Left { select } => self.each(|text, _, c| {
                let s = c.selection;
                if !select && !s.is_empty() {
                    return Cursor::caret(s.start());
                }
                moves::moved(c, moves::left(text, s.head), select, 0)
            }),
            Right { select } => self.each(|text, _, c| {
                let s = c.selection;
                if !select && !s.is_empty() {
                    return Cursor::caret(s.end());
                }
                moves::moved(c, moves::right(text, s.head), select, 0)
            }),
            Up { select } => self.vertical(1, true, select),
            Down { select } => self.vertical(1, false, select),
            PageUp { select } => self.vertical(self.options.page_size, true, select),
            PageDown { select } => self.vertical(self.options.page_size, false, select),
            Home { select } => self.each(|text, _, c| {
                let head = c.selection.head;
                let first = moves::first_non_blank(text, head.line);
                let column = if head.column == first { 0 } else { first };
                moves::moved(c, Position::new(head.line, column), select, 0)
            }),
            End { select } => self.each(|text, _, c| {
                let line = c.selection.head.line;
                moves::moved(c, Position::new(line, text.line(line).len()), select, 0)
            }),
            Top { select } => self.each(|_, _, c| moves::moved(c, Position::new(0, 0), select, 0)),
            Bottom { select } => {
                self.each(|text, _, c| moves::moved(c, moves::end_of_text(text), select, 0))
            }
            CursorMove {
                to,
                by,
                value,
                select,
                visible,
            } => self.cursor_move(to, by, value.max(1), select, visible),
            SelectAll => {
                self.history.stop();
                let end = moves::end_of_text(self.text());
                self.cursors
                    .set(vec![Cursor::new(Selection::new(Position::new(0, 0), end))]);
                false
            }
            CancelSelection => self.each(|_, _, c| Cursor::caret(c.selection.head)),
            RemoveSecondaryCursors => {
                self.history.stop();
                self.cursors.keep_primary();
                false
            }
            WordLeft { stop, select } => {
                let many = self.cursors.len() > 1;
                self.each(|text, o, c| {
                    let to =
                        words::move_left(text, c.selection.head, stop, many, &o.word_separators);
                    moves::moved(c, to, select, 0)
                })
            }
            WordRight { stop, select } => self.each(|text, o, c| {
                let to = words::move_right(text, c.selection.head, stop, &o.word_separators);
                moves::moved(c, to, select, 0)
            }),
            DeleteWordLeft { stop, blanks } => self.delete_word(true, stop, blanks),
            DeleteWordRight { stop, blanks } => self.delete_word(false, stop, blanks),
            DeleteInsideWord { only_word } => self.delete_inside_word(only_word),
            Type(text) => self.type_text(&text),
            Tab => self.tab(),
            Outdent => self.shift_lines(true),
            IndentLines => self.shift_lines(false),
            CopyLinesUp => self.copy_lines(false),
            CopyLinesDown => self.copy_lines(true),
            DuplicateSelection => self.duplicate_selection(),
            MoveLinesUp => self.move_lines(false),
            MoveLinesDown => self.move_lines(true),
            DeleteLines => self.delete_lines(),
            InsertLineBefore => self.insert_line(true),
            InsertLineAfter => self.insert_line(false),
            DeleteAllLeft => self.delete_all_left(),
            DeleteAllRight => self.delete_all_right(),
            JoinLines => self.join_lines(),
            Transpose => self.transpose(),
            SortLinesAscending => self.sort_lines(false),
            SortLinesDescending => self.sort_lines(true),
            DeleteDuplicateLines => self.delete_duplicate_lines(),
            ReverseLines => self.reverse_lines(),
            TrimTrailingWhitespace { keep_at_cursors } => {
                self.trim_trailing_whitespace(keep_at_cursors)
            }
            TransformCase(case) => self.transform_case(case),
            ToggleLineComment => self.line_comment(None),
            AddLineComment => self.line_comment(Some(true)),
            RemoveLineComment => self.line_comment(Some(false)),
            ToggleBlockComment => self.block_comment(),
            DeleteLeft => self.delete_left(),
            DeleteRight => self.delete_right(),
            Cut => self.cut(),
            Paste {
                text,
                per_cursor,
                whole_lines,
            } => self.paste(&text, per_cursor.as_deref(), whole_lines),
            Undo => self.undo_or_redo(true),
            Redo => self.undo_or_redo(false),
        }
    }

    /// Moves every cursor by `f` (the text, the options, the cursor): an
    /// undo stop first, then the cursors merged.
    fn each(&mut self, f: impl Fn(&Text, &Options, Cursor) -> Cursor) -> bool {
        self.history.stop();
        let text = self.document.as_text();
        let moved: Vec<Cursor> = self
            .cursors
            .all()
            .iter()
            .map(|&c| f(text, &self.options, c))
            .collect();
        self.cursors.set(moved);
        false
    }

    /// Every cursor `count` lines up or down (VS Code's `moveUp`,
    /// `moveDown`): without `select`, a selection moves from its start (up)
    /// or end (down), with the head's wanted column.
    fn vertical(&mut self, count: usize, up: bool, select: bool) -> bool {
        let tab = self.options.tab_size;
        let hidden = std::mem::take(&mut self.hidden);
        self.each(|text, _, c| {
            let s = c.selection;
            let from = if select || s.is_empty() {
                s.head
            } else if up {
                s.start()
            } else {
                s.end()
            };
            let rows = moves::Rows {
                text,
                hidden: &hidden,
            };
            let (at, leftover) = moves::vertical(rows, from, c.leftover, count, up, true, tab);
            moves::moved(c, at, select, leftover)
        });
        self.hidden = hidden;
        false
    }

    /// VS Code's `cursorMove` (`CursorMoveCommands.simpleMove`,
    /// `viewportMove`).
    fn cursor_move(
        &mut self,
        to: Direction,
        by: Unit,
        value: usize,
        select: bool,
        (first, last): (usize, usize),
    ) -> bool {
        use Direction::*;
        let tab = self.options.tab_size;
        let text = self.document.as_text();
        let lines = text.line_count();
        let (first, last) = (first.min(lines - 1), last.min(lines - 1));
        let to_line = |c: Cursor, line: usize, column: usize| {
            moves::moved(
                c,
                moves::valid(text, Position::new(line, column)),
                select,
                0,
            )
        };
        match to {
            Left | Right => self.each(|text, _, c| {
                let s = c.selection;
                if !select && !s.is_empty() {
                    return Cursor::caret(if to == Left { s.start() } else { s.end() });
                }
                // JavaScript's Math.round(length / 2): halves round up.
                let count = match by {
                    Unit::HalfLine => moves::len_utf16(text.line(s.head.line)).div_ceil(2),
                    Unit::Default => value,
                };
                let head = if to == Left {
                    moves::left_by(text, s.head, count)
                } else {
                    moves::right_by(text, s.head, count)
                };
                moves::moved(c, head, select, 0)
            }),
            Up => self.vertical(value, true, select),
            Down => self.vertical(value, false, select),
            PrevBlankLine | NextBlankLine => self.each(|text, _, c| {
                let mut line = c.selection.head.line;
                if to == PrevBlankLine {
                    while line > 0 && moves::is_blank(text, line) {
                        line -= 1;
                    }
                    while line > 0 && !moves::is_blank(text, line) {
                        line -= 1;
                    }
                } else {
                    let last = text.line_count() - 1;
                    while line < last && moves::is_blank(text, line) {
                        line += 1;
                    }
                    while line < last && !moves::is_blank(text, line) {
                        line += 1;
                    }
                }
                moves::moved(c, Position::new(line, 0), select, 0)
            }),
            LineStart | LineFirstNonBlank | LineCenter | LineEnd | LineLastNonBlank => {
                self.each(|text, _, c| {
                    let line = c.selection.head.line;
                    let l = text.line(line);
                    let column = match to {
                        LineStart => 0,
                        LineFirstNonBlank => moves::first_non_blank(text, line),
                        LineCenter => {
                            // VS Code's round((maxColumn + minColumn) / 2), 1-based.
                            let center = (moves::len_utf16(l) + 2).div_ceil(2);
                            moves::at_utf16(l, center - 1, false)
                        }
                        LineEnd => l.len(),
                        _ => moves::after_last_non_blank(text, line),
                    };
                    moves::moved(c, Position::new(line, column), select, 0)
                })
            }
            ViewportTop | ViewportCenter | ViewportBottom => {
                let line = match to {
                    ViewportTop => last.min(first + value - 1),
                    ViewportBottom => first.max(last.saturating_sub(value - 1)),
                    // round((start + end) / 2), 1-based.
                    _ => (first + last + 2).div_ceil(2) - 1,
                };
                let column = moves::first_non_blank(text, line);
                let cursor = to_line(*self.cursors.primary(), line, column);
                self.history.stop();
                self.cursors.set(vec![cursor]);
                false
            }
            ViewportIfOutside => self.each(|text, _, c| {
                let rows = moves::Rows { text, hidden: &[] };
                let head = c.selection.head;
                if first <= head.line && head.line < last {
                    return c;
                }
                let target = if head.line + 1 > last {
                    last.saturating_sub(1)
                } else {
                    first
                };
                let up = target < head.line;
                let count = head.line.abs_diff(target);
                let (at, leftover) = moves::vertical(rows, head, c.leftover, count, up, false, tab);
                moves::moved(c, at, select, leftover)
            }),
        }
    }

    /// The line break the editor's edits put in: the one most of the text
    /// had (`\n` for a text without any), as VS Code's model has one.
    pub fn eol(&self) -> &'static str {
        self.eol
    }

    fn undo_or_redo(&mut self, undo: bool) -> bool {
        self.last = Kind::Other;
        self.auto_whitespace.clear();
        let selections = if undo {
            self.history.undo(&mut self.document)
        } else {
            self.history.redo(&mut self.document)
        };
        match selections {
            Some(s) => {
                let mut closed = std::mem::take(&mut self.closed);
                if undo {
                    let made = self.history.undoing();
                    made.for_each(|m| crate::pairs::carry(&mut closed, m));
                } else {
                    let made = self.history.redoing();
                    made.for_each(|m| crate::pairs::carry(&mut closed, m));
                }
                self.closed = closed;
                self.set_selections(&s);
                true
            }
            None => false,
        }
    }
}

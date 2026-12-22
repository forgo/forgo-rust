//! The commands by VS Code's IDs, those an ID says everything of.

use crate::editor::Command::{self, *};
use crate::{Case, ColumnMove, Stop};

/// VS Code's command IDs, each with its command.
const IDS: &[(&str, Command)] = &[
    ("cursorLeft", Left { select: false }),
    ("cursorLeftSelect", Left { select: true }),
    ("cursorRight", Right { select: false }),
    ("cursorRightSelect", Right { select: true }),
    ("cursorUp", Up { select: false }),
    ("cursorUpSelect", Up { select: true }),
    ("cursorDown", Down { select: false }),
    ("cursorDownSelect", Down { select: true }),
    ("cursorPageUp", PageUp { select: false }),
    ("cursorPageUpSelect", PageUp { select: true }),
    ("cursorPageDown", PageDown { select: false }),
    ("cursorPageDownSelect", PageDown { select: true }),
    ("cursorHome", Home { select: false }),
    ("cursorHomeSelect", Home { select: true }),
    ("cursorEnd", End { select: false }),
    ("cursorEndSelect", End { select: true }),
    ("cursorTop", Top { select: false }),
    ("cursorTopSelect", Top { select: true }),
    ("cursorBottom", Bottom { select: false }),
    ("cursorBottomSelect", Bottom { select: true }),
    (
        "cursorWordLeft",
        WordLeft {
            stop: Stop::StartFast,
            select: false,
        },
    ),
    (
        "cursorWordLeftSelect",
        WordLeft {
            stop: Stop::StartFast,
            select: true,
        },
    ),
    (
        "cursorWordStartLeft",
        WordLeft {
            stop: Stop::Start,
            select: false,
        },
    ),
    (
        "cursorWordStartLeftSelect",
        WordLeft {
            stop: Stop::Start,
            select: true,
        },
    ),
    (
        "cursorWordEndLeft",
        WordLeft {
            stop: Stop::End,
            select: false,
        },
    ),
    (
        "cursorWordEndLeftSelect",
        WordLeft {
            stop: Stop::End,
            select: true,
        },
    ),
    (
        "cursorWordAccessibilityLeft",
        WordLeft {
            stop: Stop::Accessibility,
            select: false,
        },
    ),
    (
        "cursorWordAccessibilityLeftSelect",
        WordLeft {
            stop: Stop::Accessibility,
            select: true,
        },
    ),
    (
        "cursorWordRight",
        WordRight {
            stop: Stop::End,
            select: false,
        },
    ),
    (
        "cursorWordRightSelect",
        WordRight {
            stop: Stop::End,
            select: true,
        },
    ),
    (
        "cursorWordStartRight",
        WordRight {
            stop: Stop::Start,
            select: false,
        },
    ),
    (
        "cursorWordStartRightSelect",
        WordRight {
            stop: Stop::Start,
            select: true,
        },
    ),
    (
        "cursorWordEndRight",
        WordRight {
            stop: Stop::End,
            select: false,
        },
    ),
    (
        "cursorWordEndRightSelect",
        WordRight {
            stop: Stop::End,
            select: true,
        },
    ),
    (
        "cursorWordAccessibilityRight",
        WordRight {
            stop: Stop::Accessibility,
            select: false,
        },
    ),
    (
        "cursorWordAccessibilityRightSelect",
        WordRight {
            stop: Stop::Accessibility,
            select: true,
        },
    ),
    (
        "deleteWordLeft",
        DeleteWordLeft {
            stop: Stop::Start,
            blanks: true,
        },
    ),
    (
        "deleteWordStartLeft",
        DeleteWordLeft {
            stop: Stop::Start,
            blanks: false,
        },
    ),
    (
        "deleteWordEndLeft",
        DeleteWordLeft {
            stop: Stop::End,
            blanks: false,
        },
    ),
    (
        "deleteWordRight",
        DeleteWordRight {
            stop: Stop::End,
            blanks: true,
        },
    ),
    (
        "deleteWordStartRight",
        DeleteWordRight {
            stop: Stop::Start,
            blanks: false,
        },
    ),
    (
        "deleteWordEndRight",
        DeleteWordRight {
            stop: Stop::End,
            blanks: false,
        },
    ),
    ("deleteInsideWord", DeleteInsideWord { only_word: false }),
    (
        "editor.action.addSelectionToNextFindMatch",
        AddSelectionToNextFindMatch,
    ),
    (
        "editor.action.addSelectionToPreviousFindMatch",
        AddSelectionToPreviousFindMatch,
    ),
    (
        "editor.action.moveSelectionToNextFindMatch",
        MoveSelectionToNextFindMatch,
    ),
    (
        "editor.action.moveSelectionToPreviousFindMatch",
        MoveSelectionToPreviousFindMatch,
    ),
    ("editor.action.selectHighlights", SelectHighlights),
    ("editor.action.insertCursorAbove", InsertCursorAbove),
    ("editor.action.insertCursorBelow", InsertCursorBelow),
    (
        "editor.action.insertCursorAtEndOfEachLineSelected",
        InsertCursorAtEndOfEachLineSelected,
    ),
    ("cursorColumnSelectLeft", ColumnSelectMove(ColumnMove::Left)),
    (
        "cursorColumnSelectRight",
        ColumnSelectMove(ColumnMove::Right),
    ),
    ("cursorColumnSelectUp", ColumnSelectMove(ColumnMove::Up)),
    ("cursorColumnSelectDown", ColumnSelectMove(ColumnMove::Down)),
    (
        "cursorColumnSelectPageUp",
        ColumnSelectMove(ColumnMove::PageUp),
    ),
    (
        "cursorColumnSelectPageDown",
        ColumnSelectMove(ColumnMove::PageDown),
    ),
    ("tab", Tab),
    ("outdent", Outdent),
    ("editor.action.outdentLines", Outdent),
    ("editor.action.indentLines", IndentLines),
    ("editor.action.copyLinesUpAction", CopyLinesUp),
    ("editor.action.copyLinesDownAction", CopyLinesDown),
    ("editor.action.duplicateSelection", DuplicateSelection),
    ("editor.action.moveLinesUpAction", MoveLinesUp),
    ("editor.action.moveLinesDownAction", MoveLinesDown),
    ("editor.action.deleteLines", DeleteLines),
    ("editor.action.insertLineBefore", InsertLineBefore),
    ("editor.action.insertLineAfter", InsertLineAfter),
    ("deleteAllLeft", DeleteAllLeft),
    ("deleteAllRight", DeleteAllRight),
    ("editor.action.joinLines", JoinLines),
    ("editor.action.transpose", Transpose),
    ("editor.action.sortLinesAscending", SortLinesAscending),
    ("editor.action.sortLinesDescending", SortLinesDescending),
    ("editor.action.removeDuplicateLines", DeleteDuplicateLines),
    ("editor.action.reverseLines", ReverseLines),
    (
        "editor.action.trimTrailingWhitespace",
        TrimTrailingWhitespace {
            keep_at_cursors: false,
        },
    ),
    (
        "editor.action.transformToUppercase",
        TransformCase(Case::Upper),
    ),
    (
        "editor.action.transformToLowercase",
        TransformCase(Case::Lower),
    ),
    (
        "editor.action.transformToTitlecase",
        TransformCase(Case::Title),
    ),
    (
        "editor.action.transformToSnakecase",
        TransformCase(Case::Snake),
    ),
    (
        "editor.action.transformToCamelcase",
        TransformCase(Case::Camel),
    ),
    (
        "editor.action.transformToPascalcase",
        TransformCase(Case::Pascal),
    ),
    (
        "editor.action.transformToKebabcase",
        TransformCase(Case::Kebab),
    ),
    ("editor.action.commentLine", ToggleLineComment),
    ("editor.action.addCommentLine", AddLineComment),
    ("editor.action.removeCommentLine", RemoveLineComment),
    ("editor.action.blockComment", ToggleBlockComment),
    ("deleteLeft", DeleteLeft),
    ("deleteRight", DeleteRight),
    ("editor.action.clipboardCutAction", Cut),
    ("editor.action.selectAll", SelectAll),
    ("cancelSelection", CancelSelection),
    ("removeSecondaryCursors", RemoveSecondaryCursors),
    ("undo", Undo),
    ("redo", Redo),
];

impl Command {
    /// The command VS Code runs by this ID, if it's one of these and needs
    /// nothing more said. Those that do (`type`, `paste`, `cursorMove`,
    /// `_moveTo`, `columnSelect`) are made with their fields.
    ///
    /// ```
    /// use forgo_lib_code::Command;
    ///
    /// let command = Command::from_id("editor.action.commentLine");
    /// assert_eq!(command, Some(Command::ToggleLineComment));
    /// assert_eq!(Command::from_id("type"), None);
    /// ```
    pub fn from_id(id: &str) -> Option<Command> {
        let (_, command) = IDS.iter().find(|(i, _)| *i == id)?;
        Some(command.clone())
    }

    /// Every ID [`Command::from_id`] knows.
    pub fn ids() -> impl Iterator<Item = &'static str> {
        IDS.iter().map(|(id, _)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Editor, Language, Position, Selection};

    #[test]
    fn ids_are_each_there_once() {
        let mut ids: Vec<_> = Command::ids().collect();
        ids.sort_unstable();
        let all = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), all);
        assert_eq!(Command::from_id("undo"), Some(Command::Undo));
        assert_eq!(Command::from_id("Undo"), None);
    }

    /// The edits kept, made again one after another in UTF-16, give the
    /// text the editor has.
    #[test]
    fn edits_kept_give_the_text() {
        let (Some(rust), Some(json)) = (Language::find("rust"), Language::find("json")) else {
            return;
        };
        let start = "é😀a a\n    a\n\nb a";
        let mut editor = Editor::new(rust, start);
        editor.document_mut().keep_edits();
        let mut shown: Vec<Vec<u16>> = start
            .split('\n')
            .map(|l| l.encode_utf16().collect())
            .collect();
        let last = Position::new(3, 3);
        editor.set_selections(&[
            Selection::new(Position::new(0, 6), Position::new(0, 7)),
            Selection::new(Position::new(1, 5), Position::new(2, 0)),
            Selection::new(last, last),
        ]);
        let run = [
            Command::Type("😀{\n".into()),
            Command::ToggleLineComment,
            Command::MoveLinesUp,
            Command::Undo,
            Command::Undo,
            Command::Redo,
            Command::DeleteLeft,
        ];
        for command in run {
            assert!(editor.run(command.clone()), "{command:?}");
            for e in editor.document_mut().take_edits() {
                let mut put = shown[e.from.0][..e.from.1].to_vec();
                put.extend(e.text.encode_utf16());
                put.extend(&shown[e.to.0][e.to.1..]);
                let lines = put.split(|&u| u == 10).map(<[u16]>::to_vec);
                shown.splice(e.from.0..=e.to.0, lines);
            }
            let text = String::from_utf16(&shown.join(&10)).unwrap();
            assert_eq!(text, editor.text().to_string(), "{command:?}");
        }
        // Another language keeps them too, and what can be undone.
        editor.set_language(json);
        assert!(editor.run(Command::Undo));
        assert!(!editor.document_mut().take_edits().is_empty());
    }
}

//! VS Code's `multicursor.test.ts`, ported: "Multicursor" (2 of 3: word wrap
//! left out), "Multicursor selection" (10 of 11: #5400 searches with the
//! Find widget's regex), and its "Selected text occurrence matching" cases
//! with the editor focused. VS Code's `selectedTextMatchMode` is given as
//! the find options it stands for (`caseSensitive`: match case,
//! `caseInsensitive`: neither); the cases about the Find widget itself
//! (its focus, its option changes, its regex, its highlights) need it and
//! are left out.

use crate::harness::*;
use forgo_lib_code::{Command, Options};

impl Ed {
    /// VS Code's `getSelections().map(fromRange)`: each as `[start line,
    /// start column, end line, end column]`, whichever way it points.
    fn ranges(&self) -> Vec<[usize; 4]> {
        self.e
            .selections()
            .iter()
            .map(|s| {
                let (sl, sc) = self.vs(s.start());
                let (el, ec) = self.vs(s.end());
                [sl, sc, el, ec]
            })
            .collect()
    }
}

fn next(t: &mut Ed) {
    t.run(Command::AddSelectionToNextFindMatch);
}

#[test]
fn issue_2205_multi_cursor_pastes_in_reverse_order() {
    let mut t = lines(&["abc", "def"]);
    t.set_selections(&[sel(2, 1, 2, 1)]);
    t.run(Command::InsertCursorAbove);
    assert_eq!(t.e.selections().len(), 2);
    t.paste("1\n2", false, Some(&["1", "2"]));
    assert_eq!((t.line(1), t.line(2)), ("1abc", "2def"));
}

#[test]
fn issue_1336_insert_cursor_below_on_last_line_adds_a_cursor_to_the_end_of_the_current_line() {
    let mut t = lines(&["abc"]);
    t.run(Command::InsertCursorBelow);
    assert_eq!(t.e.selections().len(), 1);
}

#[test]
fn issue_8817_cursor_position_changes_when_you_cancel_multicursor() {
    let mut t = lines(&["var x = (3 * 5)", "var y = (3 * 5)", "var z = (3 * 5)"]);
    t.set_selections(&[sel(2, 9, 2, 16)]);
    t.run(Command::SelectHighlights);
    assert_eq!(t.ranges(), [[2, 9, 2, 16], [1, 9, 1, 16], [3, 9, 3, 16]]);
    t.run(Command::RemoveSecondaryCursors);
    assert_eq!(t.ranges(), [[2, 9, 2, 16]]);
}

/// "AddSelectionToNextFindMatchAction can work with multiline", and "issue
/// #23541: Multiline Ctrl+D does not work in CRLF files".
#[test]
fn add_selection_to_next_find_match_can_work_with_multiline() {
    let lines_of = ["", "qwe", "rty", "", "qwe", "", "rty", "qwe", "rty"];
    for eol in ["\n", "\r\n"] {
        let mut t = editor(&lines_of.join(eol));
        t.set_selections(&[sel(2, 1, 3, 4)]);
        next(&mut t);
        assert_eq!(t.ranges(), [[2, 1, 3, 4], [8, 1, 9, 4]], "{eol:?}");
        t.run(Command::RemoveSecondaryCursors);
        assert_eq!(t.ranges(), [[2, 1, 3, 4]], "{eol:?}");
    }
}

#[test]
fn issue_6661_add_selection_to_next_find_match_can_work_with_touching_ranges() {
    let mut t = lines(&["abcabc", "abc", "abcabc"]);
    t.set_selections(&[sel(1, 1, 1, 4)]);
    next(&mut t);
    assert_eq!(t.ranges(), [[1, 1, 1, 4], [1, 4, 1, 7]]);
    for _ in 0..3 {
        next(&mut t);
    }
    assert_eq!(
        t.ranges(),
        [
            [1, 1, 1, 4],
            [1, 4, 1, 7],
            [2, 1, 2, 4],
            [3, 1, 3, 4],
            [3, 4, 3, 7]
        ]
    );
    t.type_text("z");
    assert_eq!(
        t.ranges(),
        [
            [1, 2, 1, 2],
            [1, 3, 1, 3],
            [2, 2, 2, 2],
            [3, 2, 3, 2],
            [3, 3, 3, 3]
        ]
    );
    assert_eq!(t.raw(), "zz\nz\nzz");
}

const ABC: [&str; 3] = ["abc pizza", "abc house", "abc bar"];

#[test]
fn starting_with_single_collapsed_selection() {
    let mut t = lines(&ABC);
    t.set_selections(&[sel(1, 2, 1, 2)]);
    let steps: [&[[usize; 4]]; 4] = [
        &[sel(1, 1, 1, 4)],
        &[sel(1, 1, 1, 4), sel(2, 1, 2, 4)],
        &[sel(1, 1, 1, 4), sel(2, 1, 2, 4), sel(3, 1, 3, 4)],
        &[sel(1, 1, 1, 4), sel(2, 1, 2, 4), sel(3, 1, 3, 4)],
    ];
    for expected in steps {
        next(&mut t);
        t.assert_cursor(expected);
    }
}

#[test]
fn starting_with_two_selections_one_being_collapsed() {
    for start in [
        [sel(1, 1, 1, 4), sel(2, 2, 2, 2)],
        [sel(1, 2, 1, 2), sel(2, 1, 2, 4)],
    ] {
        let mut t = lines(&ABC);
        t.set_selections(&start);
        let steps: [&[[usize; 4]]; 3] = [
            &[sel(1, 1, 1, 4), sel(2, 1, 2, 4)],
            &[sel(1, 1, 1, 4), sel(2, 1, 2, 4), sel(3, 1, 3, 4)],
            &[sel(1, 1, 1, 4), sel(2, 1, 2, 4), sel(3, 1, 3, 4)],
        ];
        for expected in steps {
            next(&mut t);
            t.assert_cursor(expected);
        }
    }
}

#[test]
fn starting_with_all_collapsed_selections() {
    let mut t = lines(&ABC);
    t.set_selections(&[sel(1, 2, 1, 2), sel(2, 2, 2, 2), sel(3, 1, 3, 1)]);
    for _ in 0..2 {
        next(&mut t);
        t.assert_cursor(&[sel(1, 1, 1, 4), sel(2, 1, 2, 4), sel(3, 1, 3, 4)]);
    }
}

#[test]
fn starting_with_all_collapsed_selections_on_different_words() {
    let mut t = lines(&ABC);
    t.set_selections(&[sel(1, 6, 1, 6), sel(2, 6, 2, 6), sel(3, 6, 3, 6)]);
    for _ in 0..2 {
        next(&mut t);
        t.assert_cursor(&[sel(1, 5, 1, 10), sel(2, 5, 2, 10), sel(3, 5, 3, 8)]);
    }
}

#[test]
fn issue_20651_add_selection_to_next_find_match_case_insensitive() {
    let mut t = lines(&["test", "testte", "Test", "testte", "test"]);
    t.set_selections(&[sel(1, 1, 1, 5)]);
    for n in [2, 3, 4, 5, 5] {
        next(&mut t);
        let expected: Vec<[usize; 4]> = (1..=n).map(|l| sel(l, 1, l, 5)).collect();
        t.assert_cursor(&expected);
    }
}

const FOO: [&str; 5] = ["foo", "FOObar", "foobar", "FOO", "foo"];

/// The selected text's matching: `match_case` for `caseSensitive`.
fn matching(match_case: bool) -> Options {
    Options {
        find_match_case: match_case,
        find_whole_word: false,
        ..Options::default()
    }
}

/// "Selected text occurrence matching": each command from a selection of
/// line `start`'s `foo` (VS Code's `assertSelectedText`), and from a caret
/// in it, run twice (`assertEmptySelection`).
#[test]
fn selected_text_occurrence_matching() {
    use Command::*;
    let cases: [(Command, usize, &[usize], &[usize], &[usize]); 5] = [
        // (command, start line, match case false, true, empty selection)
        (AddSelectionToNextFindMatch, 1, &[1, 2], &[1, 3], &[1, 5]),
        (
            AddSelectionToPreviousFindMatch,
            5,
            &[5, 4],
            &[5, 3],
            &[5, 1],
        ),
        (MoveSelectionToNextFindMatch, 1, &[2], &[3], &[5]),
        (MoveSelectionToPreviousFindMatch, 5, &[4], &[3], &[1]),
        (SelectHighlights, 1, &[1, 2, 3, 4, 5], &[1, 3, 5], &[1, 5]),
    ];
    let as_ranges = |lines: &[usize]| lines.iter().map(|&l| [l, 1, l, 4]).collect::<Vec<_>>();
    for (command, start, case_false, case_true, empty) in cases {
        for (match_case, expected) in [(false, case_false), (true, case_true)] {
            let mut t = with_options(&FOO.join("\n"), matching(match_case));
            t.set_selections(&[sel(start, 1, start, 4)]);
            t.run(command.clone());
            assert_eq!(
                t.ranges(),
                as_ranges(expected),
                "{command:?}, selected text, match case {match_case}"
            );
        }
        // From a caret: whole words and case, whatever the setting.
        for match_case in [false, true] {
            let mut t = with_options(&FOO.join("\n"), matching(match_case));
            t.set_selections(&[pos(start, 2)]);
            t.run(command.clone());
            t.run(command.clone());
            assert_eq!(
                t.ranges(),
                as_ranges(empty),
                "{command:?}, empty selection, match case {match_case}"
            );
        }
    }
}

#[test]
fn default_selected_text_matching_uses_find_match_case_and_whole_word_options() {
    let mut actual = Vec::new();
    for (find_match_case, find_whole_word) in
        [(false, false), (false, true), (true, false), (true, true)]
    {
        let mut t = with_options(
            &FOO.join("\n"),
            Options {
                find_match_case,
                find_whole_word,
                ..Options::default()
            },
        );
        t.set_selections(&[sel(1, 1, 1, 4)]);
        next(&mut t);
        actual.push(t.ranges());
    }
    assert_eq!(
        actual,
        [
            vec![[1, 1, 1, 4], [2, 1, 2, 4]],
            vec![[1, 1, 1, 4], [4, 1, 4, 4]],
            vec![[1, 1, 1, 4], [3, 1, 3, 4]],
            vec![[1, 1, 1, 4], [5, 1, 5, 4]],
        ]
    );
}

#[test]
fn issue_18239_replacing_selected_prefixes_preserves_differently_cased_identifiers() {
    let text = "accountQryConn *grpc.ClientConn\naccountQryClient proto.AccountQueryClient";
    let mut t = with_options(text, matching(true));
    t.set_selections(&[sel(1, 1, 1, 8)]);
    next(&mut t);
    t.type_text("voucher");
    assert_eq!(
        t.raw(),
        "voucherQryConn *grpc.ClientConn\nvoucherQryClient proto.AccountQueryClient"
    );
}

#[test]
fn select_all_replaces_only_selected_text_occurrences() {
    let mut t = with_options(&FOO.join("\n"), matching(true));
    t.set_selections(&[sel(1, 1, 1, 4)]);
    t.run(Command::SelectHighlights);
    t.type_text("baz");
    assert_eq!(t.raw(), "baz\nFOObar\nbazbar\nFOO\nbaz");
}

#[test]
fn mixed_case_initial_selections_are_compared_using_the_selection_setting() {
    let mut t = with_options("foo\nFOO\nfooBar", matching(false));
    t.set_selections(&[sel(1, 1, 1, 4), sel(2, 1, 2, 4)]);
    next(&mut t);
    assert_eq!(t.ranges(), [[1, 1, 1, 4], [2, 1, 2, 4], [3, 1, 3, 4]]);
}

#[test]
fn multiline_crlf_selections_match_literal_substrings() {
    let text = ["foo.", "bar", "FOO.", "BAR", "xfoo.", "bar"].join("\r\n");
    for (match_case, expected) in [
        (false, vec![[1, 1, 2, 4], [3, 1, 4, 4], [5, 2, 6, 4]]),
        (true, vec![[1, 1, 2, 4], [5, 2, 6, 4]]),
    ] {
        let mut t = with_options(&text, matching(match_case));
        t.set_selections(&[sel(1, 1, 2, 4)]);
        t.run(Command::SelectHighlights);
        assert_eq!(t.ranges(), expected, "match case {match_case}");
    }
}

// Ours, from VS Code's code (`multicursor.ts`, `cursorMoveCommands.ts`):
// no test of its own covers these.

/// `insertCursorAtEndOfEachLineSelected`: a caret at each line's end, and
/// at the selection's end; a selection ending at a line's start leaves
/// that line out; carets add nothing.
#[test]
fn insert_cursor_at_end_of_each_line_selected() {
    let mut t = lines(&["one", "two", "three", "four"]);
    t.set_selections(&[sel(1, 2, 3, 3), pos(4, 1)]);
    t.run(Command::InsertCursorAtEndOfEachLineSelected);
    t.assert_cursor(&[pos(1, 4), pos(2, 4), pos(3, 3)]);
    let mut t = lines(&["one", "two", "three"]);
    t.set_selections(&[sel(1, 1, 3, 1)]);
    t.run(Command::InsertCursorAtEndOfEachLineSelected);
    t.assert_cursor(&[pos(1, 4), pos(2, 4)]);
    // Only carets: nothing changes.
    let mut t = lines(&["one", "two"]);
    t.set_selections(&[pos(1, 2)]);
    t.run(Command::InsertCursorAtEndOfEachLineSelected);
    t.assert_cursor(&[pos(1, 2)]);
}

/// `insertCursorBelow` past a short line keeps the column it wants: the next
/// one comes back to it (`translateDown` with leftover columns); repeated,
/// the cursors in between merge away.
#[test]
fn insert_cursor_below_keeps_the_column() {
    let mut t = lines(&["abcdef", "ab", "abcdef", "abcdef"]);
    t.set_selections(&[pos(1, 6)]);
    t.run(Command::InsertCursorBelow);
    t.assert_cursor(&[pos(1, 6), pos(2, 3)]);
    t.run(Command::InsertCursorBelow);
    t.assert_cursor(&[pos(1, 6), pos(2, 3), pos(3, 6)]);
    t.run(Command::InsertCursorAbove);
    t.assert_cursor(&[pos(1, 6), pos(2, 3), pos(3, 6)]);
}

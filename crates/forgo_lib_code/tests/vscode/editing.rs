//! VS Code's `cursor.test.ts`, suite "Editor Controller": the cases of
//! typing, Enter, Backspace, Delete, cut, paste and undo that need no
//! language (see tests/README.md for the rest).

use crate::harness::*;
use forgo_lib_code::Options;

#[test]
fn issue_46208_allow_empty_selections_in_the_undo_redo_stack() {
    let mut t = editor("");
    for s in ["Hello", " ", "world", " "] {
        t.type_text(s);
    }
    assert_eq!(t.line(1), "Hello world ");
    t.assert_cursor(&[pos(1, 13)]);
    t.move_left(false);
    t.move_right(false);
    // `model.pushEditOperations`: an edit from outside the commands.
    let (from, to) = (t.at(1, 12), t.at(1, 13));
    t.e.replace(from, to, "");
    assert_eq!(t.line(1), "Hello world");
    t.assert_cursor(&[pos(1, 12)]);
    for (line, p) in [
        ("Hello world ", pos(1, 13)),
        ("Hello world", pos(1, 12)),
        ("Hello", pos(1, 6)),
        ("", pos(1, 1)),
    ] {
        t.undo();
        assert_eq!(t.line(1), line);
        t.assert_cursor(&[p]);
    }
    for (line, p) in [
        ("Hello", pos(1, 6)),
        ("Hello world", pos(1, 12)),
        ("Hello world ", pos(1, 13)),
        ("Hello world", pos(1, 12)),
        ("Hello world", pos(1, 12)),
    ] {
        t.redo();
        assert_eq!(t.line(1), line);
        t.assert_cursor(&[p]);
    }
}

#[test]
fn bug_16740_cut_line_doesnt_quite_cut_the_last_line() {
    // Part 1: there is text on the last line.
    let mut t = lines(&["asdasd", "qwerty"]);
    t.move_to(2, 1, false);
    t.assert_cursor(&[sel(2, 1, 2, 1)]);
    t.cut();
    assert_eq!(t.e.text().line_count(), 1);
    assert_eq!(t.line(1), "asdasd");
    // Part 2: there is no text on the last line.
    let mut t = lines(&["asdasd", ""]);
    t.move_to(2, 1, false);
    t.cut();
    assert_eq!(t.e.text().line_count(), 1);
    assert_eq!(t.line(1), "asdasd");
    t.cut();
    assert_eq!(t.e.text().line_count(), 1);
    assert_eq!(t.line(1), "");
}

#[test]
fn issue_128602_when_cutting_multiple_lines_the_last_line_will_not_be_erased() {
    let mut t = lines(&["a1", "a2", "a3"]);
    t.set_selections(&[sel(1, 1, 1, 1), sel(2, 1, 2, 1), sel(3, 1, 3, 1)]);
    t.cut();
    assert_eq!(t.e.text().line_count(), 1);
    assert_eq!(t.line(1), "");
}

#[test]
fn issue_1140_backspace_stops_prematurely() {
    let mut t = lines(&["function baz() {", "  return 1;", "};"]);
    t.move_to(3, 2, false);
    t.move_to(1, 14, true);
    t.assert_cursor(&[sel(3, 2, 1, 14)]);
    t.delete_left();
    t.assert_cursor(&[sel(1, 14, 1, 14)]);
    assert_eq!(t.e.text().line_count(), 1);
    assert_eq!(t.line(1), "function baz(;");
}

#[test]
fn issue_10212_pasting_entire_line_does_not_replace_selection() {
    let mut t = lines(&["line1", "line2"]);
    t.move_to(2, 1, false);
    t.move_to(2, 6, true);
    t.paste("line1\n", true, None);
    assert_eq!((t.line(1), t.line(2), t.line(3)), ("line1", "line1", ""));
}

#[test]
fn issue_74722_pasting_whole_line_does_not_replace_selection() {
    let mut t = lines(&["line1", "line sel 2", "line3"]);
    t.set_selections(&[sel(2, 6, 2, 9)]);
    t.paste("line1\n", true, None);
    assert_eq!(
        (t.line(1), t.line(2), t.line(3), t.line(4)),
        ("line1", "line line1", " 2", "line3")
    );
}

#[test]
fn issue_4996_multiple_cursor_paste_pastes_contents_of_all_cursors() {
    let mut t = lines(&["line1", "line2", "line3"]);
    t.set_selections(&[sel(1, 1, 1, 1), sel(2, 1, 2, 1)]);
    t.paste("a\nb\nc\nd", false, Some(&["a\nb", "c\nd"]));
    assert_eq!(t.raw(), "a\nbline1\nc\ndline2\nline3");
}

#[test]
fn multi_cursor_paste_cases() {
    let four = [
        sel(1, 1, 1, 5),
        sel(2, 1, 2, 5),
        sel(3, 1, 3, 5),
        sel(4, 1, 4, 5),
    ];
    let three = [sel(1, 1, 1, 1), sel(2, 1, 2, 1), sel(3, 1, 3, 1)];
    let cases: [(&str, &[&str], &[[usize; 4]], &str, &[&str]); 4] = [
        (
            "issue #16155: Paste into multiple cursors has edge case when number of lines equals number of cursors - 1",
            &["test", "test", "test", "test"],
            &four,
            "aaa\nbbb\nccc\n",
            &[
                "aaa", "bbb", "ccc", "", "aaa", "bbb", "ccc", "", "aaa", "bbb", "ccc", "", "aaa",
                "bbb", "ccc", "",
            ],
        ),
        (
            "issue #43722: Multiline paste doesn't work anymore",
            &["test", "test", "test", "test"],
            &four,
            "aaa\r\nbbb\r\nccc\r\nddd\r\n",
            &["aaa", "bbb", "ccc", "ddd"],
        ),
        (
            "issue #46440: (1) Pasting a multi-line selection pastes entire selection into every insertion point",
            &["line1", "line2", "line3"],
            &three,
            "a\nb\nc",
            &["aline1", "bline2", "cline3"],
        ),
        (
            "issue #46440: (2) Pasting a multi-line selection pastes entire selection into every insertion point",
            &["line1", "line2", "line3"],
            &three,
            "a\nb\nc\n",
            &["aline1", "bline2", "cline3"],
        ),
    ];
    for (name, text, selections, pasted, expected) in cases {
        let mut t = lines(text);
        t.set_selections(selections);
        t.paste(pasted, false, None);
        assert_eq!(t.raw(), expected.join("\n"), "{name}");
    }
}

/// With VS Code's default `multiCursorPaste` ("spread"): pieces copied at
/// as many cursors go one to each whatever the setting.
#[test]
fn issue_256039_paste_from_multiple_cursors_with_empty_selections() {
    let mut t = lines(&["line1", "line2", "line3"]);
    t.set_selections(&[sel(1, 1, 1, 1), sel(2, 1, 2, 1)]);
    t.paste("line1\nline2\n", true, Some(&["line1\n", "line2\n"]));
    assert_eq!(t.raw(), "line1\nline1\nline2\nline2\nline3");
}

#[test]
fn issue_12950_cannot_double_click_to_insert_emoji_using_osx_emoji_panel() {
    let mut t = lines(&["some lines", "and more lines", "just some text"]);
    t.move_to(3, 1, false);
    t.type_text("😍");
    assert_eq!(t.raw(), "some lines\nand more lines\n😍just some text");
}

/// `editor.executeEdits`: an edit from outside the commands.
#[test]
fn issue_15761_cursor_doesnt_move_in_a_redo_operation() {
    let mut t = lines(&["hello"]);
    t.set_selections(&[sel(1, 4, 1, 4)]);
    let at = t.at(1, 1);
    t.e.replace(at, at, "*");
    t.assert_cursor(&[sel(1, 5, 1, 5)]);
    t.undo();
    t.assert_cursor(&[sel(1, 4, 1, 4)]);
    t.redo();
    t.assert_cursor(&[sel(1, 5, 1, 5)]);
}

#[test]
fn issue_42783_api_calls_with_undo_leave_cursor_in_wrong_position() {
    let mut t = lines(&["ab"]);
    t.set_selections(&[sel(1, 1, 1, 1)]);
    let (from, to) = (t.at(1, 1), t.at(1, 3));
    t.e.replace(from, to, "");
    t.assert_cursor(&[sel(1, 1, 1, 1)]);
    t.undo();
    t.assert_cursor(&[sel(1, 1, 1, 1)]);
    let (from, to) = (t.at(1, 1), t.at(1, 2));
    t.e.replace(from, to, "");
    t.assert_cursor(&[sel(1, 1, 1, 1)]);
}

#[test]
fn issue_85712_paste_line_moves_cursor_to_start_of_current_line_rather_than_start_of_next_line() {
    let mut t = lines(&["abc123", ""]);
    t.set_selections(&[sel(2, 1, 2, 1)]);
    t.paste("something\n", true, None);
    assert_eq!(t.raw(), "abc123\nsomething\n");
    t.assert_cursor(&[pos(3, 1)]);
}

/// "issue #84897" and "issue #122914" (with `useTabStops: false`).
#[test]
fn left_delete_behavior_in_some_languages_is_changed() {
    for use_tab_stops in [true, false] {
        let mut t = with_options(
            "สวัสดี",
            Options {
                use_tab_stops,
                ..Options::default()
            },
        );
        t.set_selections(&[sel(1, 7, 1, 7)]);
        for expected in ["สวัสด", "สวัส", "สวั", "สว", "ส", ""] {
            t.delete_left();
            assert_eq!(t.value(), expected);
        }
    }
}

#[test]
fn issue_99629_emoji_modifiers_in_text_treated_separately_when_using_backspace() {
    let no_tab_stops = Options {
        use_tab_stops: false,
        ..Options::default()
    };
    let mut t = with_options("👶🏾", no_tab_stops.clone());
    let end = len16("👶🏾") + 1;
    t.set_selections(&[sel(1, end, 1, end)]);
    t.delete_left();
    assert_eq!(t.value(), "");
    // A ZWJ sequence.
    let text = "👨\u{200D}👩🏽\u{200D}👧\u{200D}👦";
    let mut t = with_options(text, no_tab_stops);
    let end = len16(text) + 1;
    t.set_selections(&[sel(1, end, 1, end)]);
    for expected in ["👨\u{200D}👩🏽\u{200D}👧", "👨\u{200D}👩🏽", "👨", ""] {
        t.delete_left();
        assert_eq!(t.value(), expected);
    }
}

#[test]
fn cursor_honors_insert_spaces_configuration_on_new_line() {
    let mut t = lines(&[
        "    \tMy First Line\t ",
        "\tMy Second Line",
        "    Third Line",
        "",
        "1",
    ]);
    t.move_to(1, 21, false);
    t.type_text("\n");
    assert_eq!(t.line(1), "    \tMy First Line\t ");
    assert_eq!(t.line(2), "        ");
}

#[test]
fn issue_148256_pressing_enter_creates_line_with_bad_indent() {
    let mut t = lines(&["  \t"]);
    t.move_to(1, 4, false);
    t.type_text("\n");
    assert_eq!(t.raw(), "  \t\n    ");
    let mut t = lines(&["  \t"]);
    t.e.set_options(Options {
        insert_spaces: false,
        ..Options::default()
    });
    t.move_to(1, 4, false);
    t.type_text("\n");
    assert_eq!(t.raw(), "  \t\n\t");
}

#[test]
fn issue_40695_maintain_cursor_position_when_copying_lines() {
    let mut t = lines(&[
        "    function f() {",
        "        // I'm gonna copy this line",
        "        // Another line",
        "        return 3;",
        "    }",
    ]);
    t.set_selections(&[sel(4, 10, 4, 10)]);
    t.paste("        // I'm gonna copy this line\n", true, None);
    assert_eq!(
        t.raw(),
        "    function f() {\n        // I'm gonna copy this line\n        // Another line\n        // I'm gonna copy this line\n        return 3;\n    }"
    );
    t.assert_cursor(&[pos(5, 10)]);
}

#[test]
fn use_tab_stops_is_off() {
    let mut t = with_options(
        "    x\n        a    \n    ",
        Options {
            use_tab_stops: false,
            ..Options::default()
        },
    );
    // Backspace removes just one blank.
    t.move_to(2, 9, false);
    t.delete_left();
    assert_eq!(t.line(2), "       a    ");
}

#[test]
fn backspace_removes_whitespaces_with_tab_size() {
    let mut t = lines(&[" \t \t     x", "        a    ", "    "]);
    // Not to a tab stop: there's text before.
    let end = len16(t.line(2)) + 1;
    t.move_to(2, end, false);
    t.delete_left();
    assert_eq!(t.line(2), "        a   ");
    // Back to a tab stop (4).
    t.move_to(2, 9, false);
    t.delete_left();
    assert_eq!(t.line(2), "    a   ");
    t.delete_left();
    assert_eq!(t.line(2), "a   ");
    // Undo: the indentation as it was.
    t.undo();
    assert_eq!(t.line(2), "        a   ");
    // Nothing breaks at (1, 1).
    t.move_to(1, 1, false);
    t.delete_left();
    assert_eq!(t.line(1), " \t \t     x");
    // Tab stops in mixed blanks too.
    t.move_to(1, 10, false);
    for expected in [" \t \t    x", " \t \tx", " \tx", "x"] {
        t.delete_left();
        assert_eq!(t.line(1), expected);
    }
    // On the last line.
    let end = len16(t.line(3)) + 1;
    t.move_to(3, end, false);
    t.delete_left();
    assert_eq!(t.line(3), "");
    // The line break.
    t.delete_left();
    assert_eq!(t.value(), "x\n        a   ");
    // A selection: only it.
    t.move_to(2, 3, false);
    t.move_to(2, 4, true);
    t.delete_left();
    assert_eq!(t.line(2), "       a   ");
}

#[test]
fn remove_auto_whitespace_off() {
    let mut t = with_options(
        "    some  line abc  ",
        Options {
            trim_auto_whitespace: false,
            ..Options::default()
        },
    );
    let end = len16(t.line(1)) + 1;
    t.move_to(1, end, false);
    t.type_text("\n");
    assert_eq!((t.line(1), t.line(2)), ("    some  line abc  ", "    "));
    t.type_text("\n");
    assert_eq!(
        (t.line(1), t.line(2), t.line(3)),
        ("    some  line abc  ", "    ", "    ")
    );
}

#[test]
fn remove_auto_whitespace_on_removes_only_whitespace_the_cursor_added_1() {
    let mut t = lines(&["    "]);
    let end = len16(t.line(1)) + 1;
    t.move_to(1, end, false);
    t.type_text("\n");
    assert_eq!((t.line(1), t.line(2)), ("    ", "    "));
    t.type_text("\n");
    assert_eq!((t.line(1), t.line(2), t.line(3)), ("    ", "", "    "));
}

#[test]
fn issue_15118_remove_auto_whitespace_when_pasting_entire_line() {
    let mut t = lines(&[
        "    function f() {",
        "        // I'm gonna copy this line",
        "        return 3;",
        "    }",
    ]);
    let end = len16(t.line(3)) + 1;
    t.move_to(3, end, false);
    t.type_text("\n");
    assert_eq!(
        t.raw(),
        "    function f() {\n        // I'm gonna copy this line\n        return 3;\n        \n    }"
    );
    let end = len16(t.line(4)) + 1;
    t.assert_cursor(&[pos(4, end)]);
    t.paste("        // I'm gonna copy this line\n", true, None);
    assert_eq!(
        t.raw(),
        "    function f() {\n        // I'm gonna copy this line\n        return 3;\n        // I'm gonna copy this line\n\n    }"
    );
    t.assert_cursor(&[pos(5, 1)]);
}

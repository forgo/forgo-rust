//! VS Code's `cursor.test.ts`, "Editor Controller": the cases of Enter,
//! Tab and indenting by a language's rules, in VS Code's test languages
//! (its indentation rules, and on-enter rules of one action). Typing by
//! the rules comes with the pairs (step 3e). The last two tests are ours.

use crate::harness::*;
use forgo_lib_code::{AutoIndent, Command, Language, Options};

/// VS Code's `indentRulesLanguage`: C-like indentation rules.
const INDENT_RULES: &str = r#"{"indentationRules": {"decreaseIndentPattern": "^\\s*((?!\\S.*\\/[*]).*[*]\\/\\s*)?[})\\]]|^\\s*(case\\b.*|default):\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$", "increaseIndentPattern": "^((?!\\/\\/).)*(\\{[^}\"'`]*|\\([^)\"']*|\\[[^\\]\"']*|^\\s*(\\{\\}|\\(\\)|\\[\\]|(case\\b.*|default):))\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$", "indentNextLinePattern": "^\\s*(for|while|if|else)\\b(?!.*[;{}]\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)", "unIndentedLinePattern": "^(?!.*([;{}]|\\S:)\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)(?!.*(\\{[^}\"']*|\\([^)\"']*|\\[[^\\]\"']*|^\\s*(\\{\\}|\\(\\)|\\[\\]|(case\\b.*|default):))\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)(?!^\\s*((?!\\S.*\\/[*]).*[*]\\/\\s*)?[})\\]]|^\\s*(case\\b.*|default):\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)(?!^\\s*(for|while|if|else)\\b(?!.*[;{}]\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$))"}}"#;

fn indent_rules() -> &'static Language {
    language(INDENT_RULES, "[]")
}

/// VS Code's `setupOnEnterLanguage`: one on-enter rule, `action`, for
/// every line.
fn on_enter(action: &str) -> &'static Language {
    let configuration = format!(
        r#"{{ "onEnterRules": [{{ "beforeText": ".*", "action": {{ "indent": "{action}" }} }}] }}"#
    );
    language(&configuration, "[]")
}

fn tabs() -> Options {
    Options {
        insert_spaces: false,
        ..Options::default()
    }
}

/// VS Code's `usingCursor` with the indentation rules language.
fn rules(text: &[&str], options: Options) -> Ed {
    with_language(indent_rules(), &text.join("\n"), options)
}

#[test]
fn enter_honors_increase_indent_pattern() {
    let mut t = rules(&["if (true) {", "\tif (true) {"], tabs());
    t.move_to(1, 12, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(2, 2)]);
    t.move_to(3, 13, false);
    t.assert_cursor(&[pos(3, 13)]);
    t.type_text("\n");
    t.assert_cursor(&[pos(4, 3)]);
}

#[test]
fn enter_honors_un_indented_line_pattern() {
    let mut t = rules(&["if (true) {", "\t\t\treturn true"], tabs());
    t.move_to(2, 15, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(3, 2)]);
}

#[test]
fn enter_honors_indent_next_line_pattern() {
    let mut t = rules(
        &[
            "if (true)",
            "\treturn true;",
            "if (true)",
            "\t\t\t\treturn true",
        ],
        tabs(),
    );
    t.move_to(2, 14, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(3, 1)]);
    t.move_to(5, 16, false);
    t.assert_cursor(&[pos(5, 16)]);
    t.type_text("\n");
    t.assert_cursor(&[pos(6, 2)]);
}

#[test]
fn enter_honors_indent_next_line_pattern_2() {
    let mut t = rules(&["if (true)", "\tif (true)"], tabs());
    t.move_to(2, 11, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(3, 3)]);
    t.type_text("console.log();");
    t.type_text("\n");
    t.assert_cursor(&[pos(4, 1)]);
}

#[test]
fn enter_honors_intential_indent() {
    let mut t = rules(
        &["if (true) {", "\tif (true) {", "return true;", "}}"],
        Options::default(),
    );
    t.move_to(3, 13, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(4, 1)]);
    assert_eq!(t.line(3), "return true;", "001");
}

#[test]
fn enter_supports_selection_1() {
    let mut t = rules(
        &["if (true) {", "\tif (true) {", "\t\treturn true;", "\t}a}"],
        tabs(),
    );
    t.move_to(4, 3, false);
    t.move_to(4, 4, true);
    t.assert_cursor(&[sel(4, 3, 4, 4)]);
    t.type_text("\n");
    t.assert_cursor(&[pos(5, 1)]);
    assert_eq!(t.line(4), "\t}", "001");
}

#[test]
fn enter_supports_selection_2() {
    let mut t = rules(&["if (true) {", "\tif (true) {"], tabs());
    t.move_to(2, 12, false);
    t.move_to(2, 13, true);
    t.assert_cursor(&[sel(2, 12, 2, 13)]);
    t.type_text("\n");
    t.assert_cursor(&[pos(3, 3)]);
    t.type_text("\n");
    t.assert_cursor(&[pos(4, 3)]);
}

#[test]
fn enter_honors_tab_size_and_insert_spaces_1() {
    let mut t = rules(&["if (true) {", "\tif (true) {"], Options::default());
    t.move_to(1, 12, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(2, 5)]);
    t.move_to(3, 13, false);
    t.assert_cursor(&[pos(3, 13)]);
    t.type_text("\n");
    t.assert_cursor(&[pos(4, 9)]);
}

#[test]
fn enter_honors_tab_size_and_insert_spaces_2_and_3() {
    for (options, first, second) in [
        (Options::default(), pos(2, 5), pos(4, 9)),
        (tabs(), pos(2, 2), pos(4, 3)),
    ] {
        let mut t = rules(&["if (true) {", "    if (true) {"], options);
        t.move_to(1, 12, false);
        t.type_text("\n");
        t.assert_cursor(&[first]);
        t.move_to(3, 16, false);
        t.assert_cursor(&[pos(3, 16)]);
        t.type_text("\n");
        assert_eq!(t.line(3), "    if (true) {");
        t.assert_cursor(&[second]);
    }
}

#[test]
fn enter_supports_intentional_indentation() {
    let mut t = rules(
        &[
            "\tif (true) {",
            "\t\tswitch(true) {",
            "\t\t\tcase true:",
            "\t\t\t\tbreak;",
            "\t\t}",
            "\t}",
        ],
        tabs(),
    );
    t.move_to(5, 4, false);
    t.type_text("\n");
    assert_eq!(t.line(5), "\t\t}");
    t.assert_cursor(&[pos(6, 3)]);
}

#[test]
fn enter_should_not_adjust_cursor_position_when_press_enter_in_the_middle_of_a_line() {
    let tabbed = ["if (true) {", "\tif (true) {", "\t\treturn true;", "\t}a}"];
    let spaced = ["if (true) {", "  if (true) {", "    return true;", "  }a}"];
    for (text, options, column, after, line) in [
        (tabbed, tabs(), 9, pos(4, 3), "\t\t true;"),
        (tabbed, tabs(), 3, pos(4, 3), "\t\treturn true;"),
        (spaced, Options::default(), 11, pos(4, 5), "     true;"),
    ] {
        let mut t = rules(&text, options);
        t.move_to(3, column, false);
        t.type_text("\n");
        t.assert_cursor(&[after]);
        assert_eq!(t.line(4), line, "001");
    }
}

#[test]
fn enter_should_adjust_cursor_position_when_press_enter_in_the_middle_of_leading_whitespaces_1_and_2()
 {
    for (text, column, after, line) in [
        (
            ["if (true) {", "\tif (true) {", "\t\treturn true;", "\t}a}"],
            2,
            pos(4, 2),
            "\t\treturn true;",
        ),
        (
            [
                "\tif (true) {",
                "\t\tif (true) {",
                "\t    \treturn true;",
                "\t\t}a}",
            ],
            4,
            pos(4, 3),
            "\t\t\treturn true;",
        ),
    ] {
        let mut t = rules(&text, tabs());
        t.move_to(3, column, false);
        t.type_text("\n");
        t.assert_cursor(&[after]);
        assert_eq!(t.line(4), line, "001");
        t.move_to(4, 1, false);
        t.type_text("\n");
        t.assert_cursor(&[pos(5, 1)]);
        assert_eq!(t.line(5), line, "002");
    }
}

#[test]
fn enter_should_adjust_cursor_position_when_press_enter_in_the_middle_of_leading_whitespaces_3() {
    let mut t = rules(
        &["if (true) {", "  if (true) {", "    return true;", "}a}"],
        Options::default(),
    );
    t.move_to(3, 2, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(4, 2)]);
    assert_eq!(t.line(4), "    return true;", "001");
    t.move_to(4, 3, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(5, 3)]);
    assert_eq!(t.line(5), "    return true;", "002");
}

#[test]
fn enter_should_adjust_cursor_position_when_press_enter_in_the_middle_of_leading_whitespaces_4() {
    let options = Options {
        tab_size: 2,
        indent_size: 2,
        ..Options::default()
    };
    let mut t = rules(
        &[
            "if (true) {",
            "  if (true) {",
            "\t  return true;",
            "}a}",
            "",
            "if (true) {",
            "  if (true) {",
            "\t  return true;",
            "}a}",
        ],
        options,
    );
    t.move_to(3, 3, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(4, 4)]);
    assert_eq!(t.line(4), "    return true;", "001");
    t.move_to(9, 4, false);
    t.type_text("\n");
    t.assert_cursor(&[pos(10, 5)]);
    assert_eq!(t.line(10), "    return true;", "001");
}

#[test]
fn enter_should_adjust_cursor_position_when_press_enter_in_the_middle_of_leading_whitespaces_5() {
    // `modelOpts: { tabSize: 2 }`: the indent size follows the tab size.
    let options = Options {
        tab_size: 2,
        indent_size: 2,
        ..Options::default()
    };
    let mut t = rules(
        &[
            "if (true) {",
            "  if (true) {",
            "    return true;",
            "    return true;",
            "",
        ],
        options,
    );
    t.move_to(3, 5, false);
    t.move_to(4, 3, true);
    t.assert_cursor(&[sel(3, 5, 4, 3)]);
    t.type_text("\n");
    t.assert_cursor(&[pos(4, 3)]);
    assert_eq!(t.line(4), "    return true;", "001");
}

#[test]
fn issue_monaco_editor_108_auto_indentation_on_enter_with_selection_is_half_broken() {
    for (from, to) in [((3, 8), (2, 12)), ((2, 12), (3, 8))] {
        let mut t = rules(
            &[
                "function baz() {",
                "\tvar x = 1;",
                "\t\t\t\t\t\t\treturn x;",
                "}",
            ],
            tabs(),
        );
        t.move_to(from.0, from.1, false);
        t.move_to(to.0, to.1, true);
        t.type_text("\n");
        assert_eq!(t.line(3), "\treturn x;");
        t.assert_cursor(&[pos(3, 2)]);
    }
}

#[test]
fn issue_115033_indent_and_append_text() {
    let configuration = r#"{ "onEnterRules": [{ "beforeText": ".*", "action": { "indent": "indent", "appendText": "x" } }] }"#;
    let mut t = with_language(language(configuration, "[]"), "text", Options::default());
    t.move_to(1, 5, false);
    t.type_text("\n");
    assert_eq!(t.line(1), "text");
    assert_eq!(t.line(2), "    x");
    t.assert_cursor(&[pos(2, 6)]);
}

#[test]
fn issue_6862_editor_removes_auto_inserted_indentation_when_formatting_on_type() {
    let text = "function foo (params: string) {}";
    let mut t = with_language(on_enter("indentOutdent"), text, Options::default());
    t.move_to(1, 32, false);
    t.type_text("\n");
    assert_eq!(t.value(), "function foo (params: string) {\n    \n}");
    // VS Code's formatter: a command of its own, here an outside edit.
    let (from, to) = (t.at(1, 13), t.at(1, 14));
    t.e.replace(from, to, "");
    assert_eq!(t.value(), "function foo(params: string) {\n    \n}");
}

#[test]
fn issue_111128_multicursor_enter_issue_with_indentation() {
    let mut t = rules(&["    let a, b, c;"], tabs());
    t.set_selections(&[pos(1, 11), pos(1, 14)]);
    t.type_text("\n");
    assert_eq!(t.value(), "    let a,\n\t b,\n\t c;");
}

#[test]
fn bug_16543_tab_should_indent_to_correct_indentation_spot_immediately() {
    let mut t = rules(
        &[
            "function baz() {",
            "\tfunction hello() { // something here",
            "\t",
            "",
            "\t}",
            "}",
        ],
        tabs(),
    );
    t.move_to(4, 1, false);
    t.run(Command::Tab);
    assert_eq!(t.line(4), "\t\t");
}

/// "bug #2938 (1)" to "(4)".
#[test]
fn bug_2938_when_pressing_tab_on_white_space_only_lines_indent_straight_to_the_right_spot() {
    for (blank, column, expected) in [
        ("\t", 2, "\t\t\t"),
        ("    ", 1, "\t\t\t"),
        ("\t\t\t", 3, "\t\t\t\t"),
        ("\t\t\t\t", 4, "\t\t\t\t\t"),
    ] {
        let mut t = rules(
            &[
                "\tfunction baz() {",
                "\t\tfunction hello() { // something here",
                "\t\t",
                blank,
                "\t\t}",
                "\t}",
            ],
            tabs(),
        );
        t.move_to(4, column, false);
        t.assert_cursor(&[pos(4, column)]);
        t.run(Command::Tab);
        assert_eq!(t.line(4), expected, "{blank:?}");
    }
}

#[test]
fn bug_31015_when_pressing_tab_on_lines_and_enter_rules_are_avail_indent_straight_to_the_right_spot()
 {
    let text = "    if (a) {\n        \n\n\n    }";
    let mut t = with_language(on_enter("indent"), text, Options::default());
    t.move_to(3, 1, false);
    t.run(Command::Tab);
    assert_eq!(t.value(), "    if (a) {\n        \n        \n\n    }");
}

#[test]
fn issue_38261_tab_key_results_in_bizarre_indentation_in_c_mode() {
    let configuration = r#"{
        "brackets": [["{", "}"], ["[", "]"], ["(", ")"]],
        "indentationRules": {
            "increaseIndentPattern": "(^.*\\{[^}]*$)",
            "decreaseIndentPattern": "^\\s*\\}"
        }
    }"#;
    let options = Options {
        tab_size: 2,
        indent_size: 2,
        auto_indent: AutoIndent::Advanced,
        ..Options::default()
    };
    let text = |eighth: &str| {
        [
            "int main() {",
            "  return 0;",
            "}",
            "",
            "bool Foo::bar(const string &a,",
            "              const string &b) {",
            "  foo();",
            eighth,
            ")",
        ]
        .join("\n")
    };
    let mut t = with_language(language(configuration, "[]"), &text(""), options);
    t.move_to(8, 1, false);
    t.run(Command::Tab);
    assert_eq!(t.value(), text("  "));
    t.assert_cursor(&[pos(8, 3)]);
}

/// Not VS Code's: what Enter does at each `editor.autoIndent`, each level
/// adding to the one before.
#[test]
fn auto_indent_levels() {
    let configuration = r#"{
        "brackets": [["{", "}"]],
        "onEnterRules": [{ "beforeText": "^ *>", "action": { "indent": "none", "appendText": "> " } }],
        "indentationRules": { "increaseIndentPattern": ":$", "decreaseIndentPattern": "^ *end" }
    }"#;
    let language = language(configuration, "[]");
    use AutoIndent::*;
    let levels = [None, Keep, Brackets, Advanced, Full];
    for (line, lines) in [
        ("  x", ["", "  ", "  ", "  ", "  "]),
        ("  {", ["", "  ", "    ", "    ", "    "]),
        ("  > x", ["", "  ", "  ", "  > ", "  > "]),
        ("  x:", ["", "  ", "  ", "  ", "    "]),
    ] {
        for (auto_indent, expected) in levels.into_iter().zip(lines) {
            let options = Options {
                auto_indent,
                ..Options::default()
            };
            let mut t = with_language(language, line, options);
            t.move_to(1, 99, false);
            t.type_text("\n");
            assert_eq!(t.line(2), expected, "{line:?} {auto_indent:?}");
        }
    }
}

/// Not VS Code's: a bracket in a string or a comment doesn't indent (its
/// `IndentationLineProcessor`).
#[test]
fn brackets_in_strings_and_comments_do_not_indent() {
    let patterns = r#"[
        { "match": "\"[^\"]*\"", "name": "string.quoted" },
        { "match": "//.*", "name": "comment.line" }
    ]"#;
    let language = language(r#"{ "brackets": [["{", "}"]] }"#, patterns);
    for (line, expected) in [("f {", "    "), ("\"a {\"", ""), ("x // {", "")] {
        let mut t = with_language(language, line, Options::default());
        t.move_to(1, 99, false);
        t.type_text("\n");
        assert_eq!(t.line(2), expected, "{line:?}");
    }
}

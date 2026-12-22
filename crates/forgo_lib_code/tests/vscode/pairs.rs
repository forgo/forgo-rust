//! VS Code's `cursor.test.ts`, "Editor Controller": typing by a
//! language's rules: pairs closed, typed over, surrounded and deleted,
//! closing brackets lined up (electric characters), and lines indented as
//! they're typed. Left out: input methods (composition), reentrant
//! listeners, pairs a snippet or suggestion puts in, and #122714 (below).

use crate::harness::*;
use forgo_lib_code::{
    AutoClosed, AutoClosing, AutoIndent, AutoSurround, Command, Language, Options,
};

/// VS Code's `autoClosingLanguage`.
const AUTO_CLOSING: &str = r###"{"comments": {"blockComment": ["/*", "*/"]}, "autoClosingPairs": [{"open": "{", "close": "}"}, {"open": "[", "close": "]"}, {"open": "(", "close": ")"}, {"open": "'", "close": "'", "notIn": ["string", "comment"]}, {"open": "\"", "close": "\"", "notIn": ["string"]}, {"open": "`", "close": "`", "notIn": ["string", "comment"]}, {"open": "/**", "close": " */", "notIn": ["string"]}, {"open": "begin", "close": "end", "notIn": ["string"]}]}"###;

/// Its tokenizer (`setupAutoClosingLanguageTokenization`), as a grammar's
/// patterns: strings with code in `${}`, and comments.
const TOKENS: &str = r###"[{ "include": "#code" }], "repository": { "code": { "patterns": [
    { "match": "//.*", "name": "comment.line" },
    { "begin": "/\\*", "end": "\\*/", "name": "comment.block" },
    { "begin": "(['\"`])", "end": "\\1", "name": "string.quoted", "patterns": [
        { "match": "\\\\." },
        { "begin": "\\$\\{", "end": "\\}", "name": "meta.embedded", "patterns": [{ "include": "#code" }] }
    ] }
] } }"###;

/// VS Code's `electricCharLanguage`: brackets, and doc comments closed.
const ELECTRIC: &str = r#"{
    "brackets": [["{", "}"], ["[", "]"], ["(", ")"]],
    "autoClosingPairs": [["{", "}"], ["[", "]"], ["(", ")"], ["/**", " */"]]
}"#;

/// VS Code's `indentRulesLanguage`.
const INDENT_RULES: &str = r###"{"indentationRules": {"decreaseIndentPattern": "^\\s*((?!\\S.*\\/[*]).*[*]\\/\\s*)?[})\\]]|^\\s*(case\\b.*|default):\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$", "increaseIndentPattern": "^((?!\\/\\/).)*(\\{[^}\"'`]*|\\([^)\"']*|\\[[^\\]\"']*|^\\s*(\\{\\}|\\(\\)|\\[\\]|(case\\b.*|default):))\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$", "indentNextLinePattern": "^\\s*(for|while|if|else)\\b(?!.*[;{}]\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)", "unIndentedLinePattern": "^(?!.*([;{}]|\\S:)\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)(?!.*(\\{[^}\"']*|\\([^)\"']*|\\[[^\\]\"']*|^\\s*(\\{\\}|\\(\\)|\\[\\]|(case\\b.*|default):))\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)(?!^\\s*((?!\\S.*\\/[*]).*[*]\\/\\s*)?[})\\]]|^\\s*(case\\b.*|default):\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$)(?!^\\s*(for|while|if|else)\\b(?!.*[;{}]\\s*(\\/\\/.*|\\/[*].*[*]\\/\\s*)?$))"}}"###;

/// The code VS Code's auto-closing cases type in.
const CODE: [&str; 8] = [
    "var a = [];",
    "var b = `asd`;",
    "var c = 'asd';",
    "var d = \"asd\";",
    "var e = /*3*/	3;",
    "var f = /** 3 */3;",
    "var g = (3+5);",
    "var h = { a: 'value' };",
];

fn auto_closing(text: &str, options: Options) -> Ed {
    with_language(language(AUTO_CLOSING, "[]"), text, options)
}

fn in_language(configuration: &str, text: &str) -> Ed {
    with_language(language(configuration, "[]"), text, Options::default())
}

/// VS Code's `assertType`: `ch` typed at a place puts `inserted` in there;
/// then undone.
#[track_caller]
fn assert_type(t: &mut Ed, line: usize, column: usize, ch: &str, inserted: &str) {
    let before = t.line(line).to_string();
    t.move_to(line, column, false);
    t.type_text(ch);
    let at = t.at(line, column).column;
    let expected = format!("{}{inserted}{}", &before[..at], &before[at..]);
    assert_eq!(t.line(line), expected, "{ch} at ({line}, {column})");
    t.undo();
    assert_eq!(t.line(line), before);
}

/// Types `ch` at every column of `CODE`'s first lines: it's closed where
/// `places` has a `|`, and not elsewhere (VS Code's
/// `extractAutoClosingSpecialColumns`).
#[track_caller]
fn assert_closes(t: &mut Ed, places: &[&str], ch: &str) {
    for (i, marked) in places.iter().enumerate() {
        let mut column = 1;
        let mut closes = Vec::new();
        for c in marked.chars() {
            if c == '|' {
                closes.push(column);
            } else {
                column += 1;
            }
        }
        assert_eq!(marked.replace('|', ""), t.line(i + 1));
        let pair = if ch == "(" {
            "()".to_string()
        } else {
            ch.repeat(2)
        };
        for column in 1..=column {
            let closed = closes.contains(&column);
            assert_type(t, i + 1, column, ch, if closed { &pair } else { ch });
        }
    }
}

#[test]
fn issue_47733_undo_mangles_unicode_characters() {
    let mut t = in_language(r#"{ "surroundingPairs": [["%", "%"]] }"#, "'👁'");
    t.set_selections(&[sel(1, 1, 1, 2)]);
    t.type_text("%");
    assert_eq!(t.value(), "%'%👁'", "assert1");
    t.undo();
    assert_eq!(t.value(), "'👁'", "assert2");
}

#[test]
fn bug_11476_double_bracket_surrounding_undo_is_broken() {
    let mut t = in_language(r#"{ "autoClosingPairs": [["(", ")"]] }"#, "hello");
    t.move_to(1, 3, false);
    t.move_to(1, 5, true);
    t.type_text("(");
    t.assert_cursor(&[sel(1, 4, 1, 6)]);
    t.type_text("(");
    t.assert_cursor(&[sel(1, 5, 1, 7)]);
}

#[test]
fn issue_206774_surround_selection_with_empty_char_after_selection_should_not_throw() {
    let mut t = in_language(r#"{ "surroundingPairs": [["<", ""]] }"#, "hello world");
    t.move_to(1, 1, false);
    t.move_to(1, 6, true);
    t.type_text("<");
    assert_eq!(t.value(), "<hello world");
}

#[test]
fn type_honors_decrease_indent_pattern() {
    let mut t = in_language(INDENT_RULES, "if (true) {\n\t");
    t.move_to(2, 2, false);
    t.type_text("}");
    t.assert_cursor(&[pos(2, 2)]);
    assert_eq!(t.line(2), "}", "001");
}

#[test]
fn type_honors_indentation_rules_ruby_keywords() {
    let rules = r###"{"indentationRules": {"increaseIndentPattern": "^\\s*((begin|class|def|else|elsif|ensure|for|if|module|rescue|unless|until|when|while)|(.*\\sdo\\b))\\b[^\\{;]*$", "decreaseIndentPattern": "^\\s*([}\\]]([,)]?\\s*(#|$)|\\.[a-zA-Z_]\\w*\\b)|(end|rescue|ensure|else|elsif|when)\\b)"}}"###;
    let mut t = in_language(
        rules,
        "class Greeter\n  def initialize(name)\n    @name = name\n    en",
    );
    t.move_to(4, 7, false);
    t.type_text("d");
    assert_eq!(t.line(4), "  end");
}

#[test]
fn auto_indent_on_type_increase_indent_pattern_has_higher_priority_than_decrease_when_inheriting() {
    let text = "\tif (true) {\n\t\tconsole.log();\n\t} else if {\n\t\tconsole.log()\n\t}";
    let mut t = in_language(INDENT_RULES, text);
    t.move_to(5, 3, false);
    t.type_text("e");
    t.assert_cursor(&[pos(5, 4)]);
    assert_eq!(t.line(5), "\t}e", "This line should not decrease indent");
}

#[test]
fn type_honors_users_indentation_adjustment() {
    let mut t = in_language(
        INDENT_RULES,
        "\tif (true ||\n\t ) {\n\t}\nif (true ||\n) {\n}",
    );
    t.move_to(2, 3, false);
    t.type_text(" ");
    t.assert_cursor(&[pos(2, 4)]);
    assert_eq!(t.line(2), "\t  ) {", "This line should not decrease indent");
}

#[test]
fn bug_29972_if_a_line_is_line_comment_open_bracket_should_not_indent_next_line() {
    let mut t = in_language(INDENT_RULES, "if (true) {\n\t// {\n\t\t");
    t.move_to(3, 3, false);
    t.type_text("}");
    t.assert_cursor(&[pos(3, 2)]);
    assert_eq!(t.line(3), "}");
}

#[test]
fn issue_57197_indent_rules_regex_should_be_stateless() {
    let rules = r###"{"indentationRules": {"decreaseIndentPattern": {"pattern": "^\\s*}$", "flags": "gm"}, "increaseIndentPattern": {"pattern": "^(?![^\\S\\n]*(?!--|\u2013\u2013|\u2014\u2014)(?:[-\u274d\u2751\u25a0\u2b1c\u25a1\u2610\u25aa\u25ab\u2013\u2014\u2261\u2192\u203a\u2718xX\u2714\u2713\u2611+]|\\[[ xX+-]?\\])\\s[^\\n]*)[^\\S\\n]*(.+:)[^\\S\\n]*(?:(?=@[^\\s*~(]+(?::\\/\\/[^\\s*~(:]+)?(?:\\([^)]*\\))?)|$)", "flags": "gm"}}}"###;
    let options = Options {
        insert_spaces: false,
        ..Options::default()
    };
    let mut t = with_language(language(rules, "[]"), "Project:", options);
    for _ in 0..2 {
        t.move_to(1, 9, false);
        t.type_text("\n");
        t.assert_cursor(&[pos(2, 2)]);
    }
}

#[test]
fn typing_in_json() {
    let configuration = r###"{"brackets": [["{", "}"], ["[", "]"], ["(", ")"]], "indentationRules": {"increaseIndentPattern": "({+(?=([^\"]*\"[^\"]*\")*[^\"}]*$))|(\\[+(?=([^\"]*\"[^\"]*\")*[^\"\\]]*$))", "decreaseIndentPattern": "^\\s*[}\\]],?\\s*$"}}"###;
    let options = Options {
        tab_size: 2,
        indent_size: 2,
        ..Options::default()
    };
    let text = [
        "{",
        "  \"scripts: {\"",
        "    \"watch\": \"a {\"",
        "    \"build{\": \"b\"",
        "    \"tasks\": []",
        "    \"tasks\": [\"a\"]",
        "  \"}\"",
        "\"}\"",
    ];
    let mut t = with_language(language(configuration, "[]"), &text.join("\n"), options);
    t.move_to(3, 19, false);
    t.type_text("\n");
    assert_eq!(t.line(4), "    ");
    t.move_to(5, 18, false);
    t.type_text("\n");
    assert_eq!(t.line(6), "    ");
    t.move_to(7, 15, false);
    t.type_text("\n");
    assert_eq!(t.line(8), "      ");
    assert_eq!(t.line(9), "    ]");
    t.move_to(10, 18, false);
    t.type_text("\n");
    assert_eq!(t.line(11), "    ]");
}

/// Not VS Code's "issue #122714" as it is: its case expects `\\end{}`, but
/// its language has no pairs, and nothing in VS Code's sources we follow
/// says what closes the brace. Ours checks what the issue was about, that
/// the brace is typed at all.
#[test]
fn typing_with_tab_size_1_in_a_line_that_outdents() {
    let rules = r###"{"indentationRules": {"increaseIndentPattern": "\\\\begin{(?!document)([^}]*)}(?!.*\\\\end{\\1})", "decreaseIndentPattern": "^\\s*\\\\end{(?!document)"}}"###;
    let options = Options {
        tab_size: 1,
        indent_size: 1,
        ..Options::default()
    };
    let mut t = with_language(language(rules, "[]"), "\\end", options);
    t.move_to(1, 5, false);
    t.type_text("{");
    assert_eq!(t.line(1), "\\end{");
}

#[test]
fn issue_125261_closing_brackets_respect_auto_indent() {
    use AutoIndent::*;
    let electric = language(ELECTRIC, "[]");
    for (auto_indent, kept) in [
        (None, true),
        (Keep, true),
        (Brackets, false),
        (Advanced, false),
        (Full, false),
    ] {
        for language in [Language::plain_text(), electric] {
            for (open, close) in [("{", "}"), ("(", ")")] {
                let options = Options {
                    auto_indent,
                    auto_closing_brackets: AutoClosing::Never,
                    ..Options::default()
                };
                let mut t = with_language(language, &format!("foo {open}\n  "), options);
                t.move_to(2, 3, false);
                t.type_text(close);
                let blanks = if kept { "  " } else { "" };
                assert_eq!(t.value(), format!("foo {open}\n{blanks}{close}"));
                t.assert_cursor(&[pos(2, blanks.len() + 2)]);
            }
        }
    }
}

#[test]
fn issue_125261_changing_auto_indent_updates_closing_bracket_behavior() {
    let options = |auto_indent| Options {
        auto_indent,
        auto_closing_brackets: AutoClosing::Never,
        ..Options::default()
    };
    let mut t = with_options("foo {\n  ", options(AutoIndent::Brackets));
    t.e.set_options(options(AutoIndent::Keep));
    t.move_to(2, 3, false);
    t.type_text("}");
    assert_eq!(t.value(), "foo {\n  }");
    t.undo();
    t.e.set_options(options(AutoIndent::Brackets));
    t.move_to(2, 3, false);
    t.type_text("}");
    assert_eq!(t.value(), "foo {\n}");
}

/// The twelve "ElectricCharacter" cases of a text, a place, a character
/// and the line it gives.
#[test]
fn electric_character() {
    for (text, line, column, ch, expected) in [
        (&["  if (a) {", ""][..], 2, 1, "*", "*"),
        (&["  if (a) {", ""][..], 2, 1, "}", "  }"),
        (&["  if (a) {", "    "][..], 2, 5, "}", "  }"),
        (
            &["  if (a) {", "    if (b) {", "    }", "    "][..],
            4,
            1,
            "}",
            "  }    ",
        ),
        (
            &["  if (a) {", "    if (b) {", "    }", "  }  "][..],
            4,
            6,
            "}",
            "  }  }",
        ),
        (&["  if (a) {", "// hello"][..], 2, 1, "}", "  }// hello"),
        (&["  if (a) {", "  "][..], 2, 3, "}", "  }"),
        (&["  if (a) {", "a"][..], 2, 2, "}", "a}"),
        (
            &["foo(() => {", "  ( 1 + 2 ) ", "})"][..],
            2,
            13,
            "*",
            "  ( 1 + 2 ) *",
        ),
        (&["Math.max(", "\t2", "\t3"][..], 3, 3, ")", "\t3)"),
        (&["  if (a) {", "/*"][..], 2, 3, "*", "/** */"),
        (&["  if (a) {", "  /*"][..], 2, 5, "*", "  /** */"),
    ] {
        let mut t = in_language(ELECTRIC, &text.join("\n"));
        t.move_to(line, column, false);
        t.type_text(ch);
        assert_eq!(t.line(line), expected, "{text:?}");
    }
}

#[test]
fn electric_character_is_no_op_if_matching_bracket_is_on_the_same_line() {
    let mut t = in_language(ELECTRIC, "(div");
    t.move_to(1, 5, false);
    t.type_text(")");
    assert_eq!(t.line(1), "(div)");
}

#[test]
fn electric_character_issue_23711_replacing_selected_text_fails_to_delete_old_text() {
    let mut t = in_language(ELECTRIC, "{\nword");
    t.move_to(2, 5, false);
    t.move_to(2, 1, true);
    t.type_text("}");
    assert_eq!(t.line(2), "}");
}

#[test]
fn issue_61070_backtick_should_auto_close_after_a_word_character() {
    let mut t = auto_closing("const markup = highlight", Options::default());
    assert_type(&mut t, 1, 25, "`", "``");
}

#[test]
fn issue_132912_quotes_should_not_auto_close_if_they_are_closing_a_string() {
    let language = language(AUTO_CLOSING, TOKENS);
    let mut t = with_language(language, "const t2 = `something ${t1}", Options::default());
    assert_type(&mut t, 1, 28, "`", "`");
}

#[test]
fn auto_closing_pairs_open_parens_default() {
    let mut t = auto_closing(&CODE.join("\n"), Options::default());
    assert_closes(
        &mut t,
        &[
            "var| a| |=| [|]|;|",
            "var| b| |=| |`asd|`|;|",
            "var| c| |=| |'asd|'|;|",
            "var| d| |=| |\"asd|\"|;|",
            "var| e| |=| /*3*/|	3|;|",
            "var| f| |=| /**| 3| */3|;|",
            "var| g| |=| (3+5|)|;|",
            "var| h| |=| {| a|:| |'value|'| |}|;|",
        ],
        "(",
    );
}

#[test]
fn auto_closing_pairs_open_parens_whitespace() {
    let options = Options {
        auto_closing_brackets: AutoClosing::BeforeWhitespace,
        ..Options::default()
    };
    let mut t = auto_closing(&CODE.join("\n"), options);
    assert_closes(
        &mut t,
        &[
            "var| a| =| [|];|",
            "var| b| =| `asd`;|",
            "var| c| =| 'asd';|",
            "var| d| =| \"asd\";|",
            "var| e| =| /*3*/|	3;|",
            "var| f| =| /**| 3| */3;|",
            "var| g| =| (3+5|);|",
            "var| h| =| {| a:| 'value'| |};|",
        ],
        "(",
    );
}

#[test]
fn auto_closing_pairs_open_parens_disabled_enabled_open_quotes_enabled_disabled() {
    let options = |auto_closing_brackets, auto_closing_quotes| Options {
        auto_closing_brackets,
        auto_closing_quotes,
        ..Options::default()
    };
    let (space, never) = (AutoClosing::BeforeWhitespace, AutoClosing::Never);
    let mut t = auto_closing("var a = [];", options(space, never));
    assert_closes(&mut t, &["var| a| =| [|];|"], "(");
    assert_closes(&mut t, &["var a = [];"], "'");
    let mut t = auto_closing("var b = [];", options(never, space));
    assert_closes(&mut t, &["var b =| [|];|"], "'");
    assert_closes(&mut t, &["var b = [];"], "(");
}

#[test]
fn auto_closing_pairs_configurable_open_parens() {
    let configuration = r###"{"autoCloseBefore": "abc", "autoClosingPairs": [{"open": "{", "close": "}"}, {"open": "[", "close": "]"}, {"open": "(", "close": ")"}, {"open": "'", "close": "'", "notIn": ["string", "comment"]}, {"open": "\"", "close": "\"", "notIn": ["string"]}, {"open": "`", "close": "`", "notIn": ["string", "comment"]}, {"open": "/**", "close": " */", "notIn": ["string"]}]}"###;
    let mut t = in_language(configuration, &CODE.join("\n"));
    assert_closes(
        &mut t,
        &[
            "v|ar |a = [|];|",
            "v|ar |b = `|asd`;|",
            "v|ar |c = '|asd';|",
            "v|ar d = \"|asd\";|",
            "v|ar e = /*3*/	3;|",
            "v|ar f = /** 3| */3;|",
            "v|ar g = (3+5|);|",
            "v|ar h = { |a: 'v|alue' |};|",
        ],
        "(",
    );
}

#[test]
fn auto_closing_pairs_auto_pairing_can_be_disabled() {
    let options = Options {
        auto_closing_brackets: AutoClosing::Never,
        auto_closing_quotes: AutoClosing::Never,
        ..Options::default()
    };
    let mut t = auto_closing(&CODE.join("\n"), options);
    assert_closes(&mut t, &CODE, "(");
    assert_closes(&mut t, &CODE, "\"");
}

#[test]
fn auto_closing_pairs_auto_wrapping_is_configurable() {
    let ed = |auto_surround| {
        let options = Options {
            auto_surround,
            ..Options::default()
        };
        let mut t = auto_closing("var a = asd", options);
        t.set_selections(&[sel(1, 1, 1, 4)]);
        t
    };
    let mut t = ed(AutoSurround::LanguageDefined);
    t.set_selections(&[sel(1, 1, 1, 4), sel(1, 9, 1, 12)]);
    t.type_text("`");
    assert_eq!(t.value(), "`var` a = `asd`");
    t.type_text("(");
    assert_eq!(t.value(), "`(var)` a = `(asd)`");
    let mut t = ed(AutoSurround::Never);
    t.type_text("`");
    assert_eq!(t.value(), "` a = asd");
    let mut t = ed(AutoSurround::Quotes);
    t.type_text("`");
    assert_eq!(t.value(), "`var` a = asd");
    t.type_text("(");
    assert_eq!(t.value(), "`(` a = asd");
    let mut t = ed(AutoSurround::Brackets);
    t.type_text("(");
    assert_eq!(t.value(), "(var) a = asd");
    t.type_text("`");
    assert_eq!(t.value(), "(`) a = asd");
}

#[test]
fn auto_closing_pairs_quote() {
    let mut t = auto_closing(&CODE.join("\n"), Options::default());
    assert_closes(
        &mut t,
        &[
            "var a |=| [|]|;|",
            "var b |=| `asd`|;|",
            "var c |=| 'asd'|;|",
            "var d |=| \"asd\"|;|",
            "var e |=| /*3*/|	3;|",
            "var f |=| /**| 3 */3;|",
            "var g |=| (3+5)|;|",
            "var h |=| {| a:| 'value'| |}|;|",
        ],
        "'",
    );
}

#[test]
fn auto_closing_pairs_multi_character_autoclose() {
    for (before, ch, after) in [("begi", "n", "beginend"), ("/*", "*", "/** */")] {
        let mut t = auto_closing(before, Options::default());
        t.move_to(1, before.len() + 1, false);
        t.type_text(ch);
        assert_eq!(t.line(1), after);
    }
}

#[test]
fn issue_338693_undo_after_multi_character_autoclose_first_removes_only_the_auto_closed_characters()
{
    let mut t = auto_closing("begi begi", Options::default());
    t.set_selections(&[pos(1, 5), pos(1, 10)]);
    t.type_text("n");
    assert_eq!(t.line(1), "beginend beginend");
    t.assert_cursor(&[pos(1, 6), pos(1, 15)]);
    t.undo();
    assert_eq!(t.line(1), "begin begin");
    t.assert_cursor(&[pos(1, 6), pos(1, 12)]);
    t.undo();
    assert_eq!(t.line(1), "begi begi");
    t.assert_cursor(&[pos(1, 5), pos(1, 10)]);
}

#[test]
fn issue_338693_undo_after_multi_character_autoclose_with_auto_indentation() {
    let configuration = r#"{
        "autoClosingPairs": [["begin", "end"]],
        "indentationRules": {
            "increaseIndentPattern": "^\\s*procedure\\b",
            "decreaseIndentPattern": "^\\s*begin\\b"
        }
    }"#;
    let mut t = in_language(configuration, "\tfoo\n\tbegi");
    t.set_selections(&[pos(2, 6)]);
    t.type_text("n");
    assert_eq!(t.line(2), "beginend");
    t.assert_cursor(&[pos(2, 6)]);
    t.undo();
    assert_eq!(t.line(2), "begin");
    t.assert_cursor(&[pos(2, 6)]);
    t.undo();
    assert_eq!(t.line(2), "\tbegi");
    t.assert_cursor(&[pos(2, 6)]);
}

#[test]
fn auto_closing_pairs_before_text() {
    let configuration = r#"{ "autoClosingPairs": [
        { "open": "begin", "close": "end", "beforeText": { "pattern": "(?:^|\\s)begin$", "flags": "g" } }
    ] }"#;
    for (before, carets, after) in [
        (
            "begi\nbegi",
            &[pos(1, 5), pos(2, 5)][..],
            "beginend\nbeginend",
        ),
        ("prefixbegi", &[pos(1, 11)], "prefixbegin"),
        ("prefix begi", &[pos(1, 12)], "prefix beginend"),
    ] {
        let mut t = in_language(configuration, before);
        t.set_selections(carets);
        t.type_text("n");
        assert_eq!(t.value(), after);
    }
}

#[test]
fn auto_closing_pairs_before_text_falls_back_to_a_shorter_pair() {
    let configuration = r#"{ "autoClosingPairs": [
        { "open": "begin", "close": "end", "beforeText": "(?:^|\\s)begin$" },
        { "open": "n", "close": "]" }
    ] }"#;
    let mut t = in_language(configuration, "prefixbegi");
    t.set_selections(&[pos(1, 11)]);
    t.type_text("n");
    assert_eq!(t.value(), "prefixbegin]");
}

#[test]
fn auto_closing_pairs_doc_comments_can_be_turned_off() {
    let options = Options {
        auto_closing_comments: AutoClosing::Never,
        ..Options::default()
    };
    let mut t = auto_closing("/*", options);
    t.set_selections(&[pos(1, 3)]);
    t.type_text("*");
    assert_eq!(t.line(1), "/**");
}

#[test]
fn issue_72177_multi_character_autoclose_with_conflicting_patterns() {
    let configuration =
        r#"{ "autoClosingPairs": [["(", ")"], ["(*", "*)"], ["<@", "@>"], ["<@@", "@@>"]] }"#;
    let mut t = in_language(configuration, "");
    t.type_text("(");
    assert_eq!(t.line(1), "()");
    t.type_text("*");
    assert_eq!(t.line(1), "(**)");
    let mut t = in_language(configuration, "(");
    t.set_selections(&[pos(1, 2)]);
    t.type_text("*");
    assert_eq!(t.line(1), "(**)");
    let mut t = in_language(configuration, "");
    t.type_text("<@");
    assert_eq!(t.line(1), "<@@>");
    t.type_text("@");
    assert_eq!(t.line(1), "<@@@@>");
    t.type_text("(");
    assert_eq!(t.line(1), "<@@()@@>");
}

#[test]
fn issue_55314_do_not_auto_close_when_ending_with_open() {
    let configuration = r###"{"autoClosingPairs": [{"open": "{", "close": "}"}, {"open": "[", "close": "]"}, {"open": "(", "close": ")"}, {"open": "'", "close": "'", "notIn": ["string", "comment"]}, {"open": "\"", "close": "\"", "notIn": ["string"]}, {"open": "`", "close": "`", "notIn": ["string", "comment"]}, {"open": "/**", "close": " */", "notIn": ["string"]}, {"open": "B\"", "close": "\"", "notIn": ["string", "comment"]}]}"###;
    let mut t = in_language(
        configuration,
        "little goat\nlittle LAMB\nlittle sheep\nBig LAMB",
    );
    for (line, column) in [(1, 4), (2, 4), (3, 4), (4, 2), (4, 3)] {
        assert_type(&mut t, line, column, "\"", "\"");
    }
}

#[test]
fn issue_27937_trying_to_add_an_item_to_the_front_of_a_list_is_cumbersome() {
    let mut t = auto_closing("var arr = [\"b\", \"c\"];", Options::default());
    assert_type(&mut t, 1, 12, "\"", "\"");
}

#[test]
fn issue_6841_auto_closing_brackets_should_balance_brackets() {
    let configuration = r#"{ "brackets": [["{", "}"], ["[", "]"], ["(", ")"]] }"#;
    for (text, at, ch, expected) in [
        ("\n}", pos(1, 1), "{", "{\n}"),
        ("", pos(1, 1), "{", "{}"),
        ("{}", pos(1, 2), "{", "{{}}"),
        ("{\n", pos(2, 1), "{", "{\n{}"),
        ("\n]", pos(1, 1), "{", "{}\n]"),
        (")\n", pos(2, 1), "(", ")\n()"),
        (
            "function foo() {\n\n}",
            pos(2, 1),
            "{",
            "function foo() {\n{}\n}",
        ),
        ("someFunction);", pos(1, 13), "(", "someFunction();"),
        ("someFunction;", pos(1, 13), "(", "someFunction();"),
        (
            "someFunctionsomeParam);",
            pos(1, 13),
            "(",
            "someFunction(someParam);",
        ),
    ] {
        let mut t = in_language(configuration, text);
        t.set_selections(&[at]);
        t.type_text(ch);
        assert_eq!(t.value(), expected);
    }
    let mut t = in_language(configuration, "\n}\n");
    t.set_selections(&[pos(1, 1), pos(3, 1)]);
    t.type_text("{");
    assert_eq!(t.value(), "{\n}\n{");
    let options = Options {
        auto_closing_brackets: AutoClosing::Always,
        ..Options::default()
    };
    let mut t = with_language(language(configuration, "[]"), "\n)", options);
    t.type_text("(");
    assert_eq!(t.value(), "()\n)");
    // Not a closing in a string or a comment.
    let braces = language(r#"{ "brackets": [["{", "}"]] }"#, TOKENS);
    for text in ["\n\"}\"", "\n\"}\"\n// }"] {
        let mut t = with_language(braces, text, Options::default());
        t.type_text("{");
        assert_eq!(t.value(), format!("{{}}{text}"));
    }
}

#[test]
fn issue_25658_do_not_auto_close_single_double_quotes_after_word_characters() {
    let mut t = auto_closing("", Options::default());
    for (i, (typed, line)) in [
        ("teste1 = teste' ok", "teste1 = teste' ok"),
        ("teste2 = teste 'ok", "teste2 = teste 'ok'"),
        ("teste3 = teste\" ok", "teste3 = teste\" ok"),
        ("teste4 = teste \"ok", "teste4 = teste \"ok\""),
        ("teste '", "teste ''"),
        ("teste \"", "teste \"\""),
        ("teste'", "teste'"),
        ("teste\"", "teste\""),
    ]
    .into_iter()
    .enumerate()
    {
        if i > 0 {
            t.set_selections(&[pos(i, 1000)]);
            t.type_text("\n");
        }
        t.type_text(typed);
        assert_eq!(t.line(i + 1), line);
    }
}

/// `(`typed, the line then`)` in turn, from an empty first line.
#[track_caller]
fn types(t: &mut Ed, steps: &[(&str, &str)]) {
    for (typed, line) in steps {
        t.type_text(typed);
        assert_eq!(t.line(1), *line, "after {typed}");
    }
}

#[test]
fn issue_37315_overtypes_only_those_characters_that_it_inserted() {
    let mut t = auto_closing("\ny=();", Options::default());
    types(
        &mut t,
        &[("x=(", "x=()"), ("asd", "x=(asd)"), (")", "x=(asd)")],
    );
    t.set_selections(&[pos(2, 4)]);
    t.type_text(")");
    assert_eq!(t.line(2), "y=());");
}

#[test]
fn issue_37315_stops_overtyping_once_cursor_leaves_area() {
    let mut t = auto_closing("\ny=();", Options::default());
    types(&mut t, &[("x=(", "x=()")]);
    t.set_selections(&[pos(1, 5)]);
    types(&mut t, &[(")", "x=())")]);
}

#[test]
fn issue_37315_it_overtypes_only_once() {
    let mut t = auto_closing("\ny=();", Options::default());
    types(&mut t, &[("x=(", "x=()"), (")", "x=()")]);
    t.set_selections(&[pos(1, 4)]);
    types(&mut t, &[(")", "x=())")]);
}

#[test]
fn issue_37315_it_can_remember_multiple_auto_closed_instances() {
    let mut t = auto_closing("\ny=();", Options::default());
    types(
        &mut t,
        &[
            ("x=(", "x=()"),
            ("(", "x=(())"),
            (")", "x=(())"),
            (")", "x=(())"),
        ],
    );
}

#[test]
fn issue_118270_auto_closing_deletes_only_those_characters_that_it_inserted() {
    let mut t = auto_closing("\ny=();", Options::default());
    types(&mut t, &[("x=(", "x=()"), ("asd", "x=(asd)")]);
    for _ in 0..3 {
        t.delete_left();
    }
    assert_eq!(t.line(1), "x=()");
    t.delete_left();
    assert_eq!(t.line(1), "x=");
    t.set_selections(&[pos(2, 4)]);
    t.delete_left();
    assert_eq!(t.line(2), "y=);");
}

#[test]
fn issue_78527_does_not_close_quote_on_odd_count() {
    let mut t = auto_closing("std::cout << '\"' << entryMap", Options::default());
    t.set_selections(&[pos(1, 29)]);
    for (ch, end) in [
        ("[", "[]"),
        ("\"", "[\"\"]"),
        ("a", "[\"a\"]"),
        ("\"", "[\"a\"]"),
        ("]", "[\"a\"]"),
    ] {
        t.type_text(ch);
        assert_eq!(t.line(1), format!("std::cout << '\"' << entryMap{end}"));
    }
}

#[test]
fn issue_85983_auto_closing_brackets_before_whitespace_is_incorrect_for_python() {
    let configuration = r###"{"autoClosingPairs": [{"open": "{", "close": "}"}, {"open": "[", "close": "]"}, {"open": "(", "close": ")"}, {"open": "\"", "close": "\"", "notIn": ["string"]}, {"open": "r\"", "close": "\"", "notIn": ["string", "comment"]}, {"open": "R\"", "close": "\"", "notIn": ["string", "comment"]}, {"open": "u\"", "close": "\"", "notIn": ["string", "comment"]}, {"open": "U\"", "close": "\"", "notIn": ["string", "comment"]}, {"open": "f\"", "close": "\"", "notIn": ["string", "comment"]}, {"open": "F\"", "close": "\"", "notIn": ["string", "comment"]}, {"open": "b\"", "close": "\"", "notIn": ["string", "comment"]}, {"open": "B\"", "close": "\"", "notIn": ["string", "comment"]}, {"open": "'", "close": "'", "notIn": ["string", "comment"]}, {"open": "r'", "close": "'", "notIn": ["string", "comment"]}, {"open": "R'", "close": "'", "notIn": ["string", "comment"]}, {"open": "u'", "close": "'", "notIn": ["string", "comment"]}, {"open": "U'", "close": "'", "notIn": ["string", "comment"]}, {"open": "f'", "close": "'", "notIn": ["string", "comment"]}, {"open": "F'", "close": "'", "notIn": ["string", "comment"]}, {"open": "b'", "close": "'", "notIn": ["string", "comment"]}, {"open": "B'", "close": "'", "notIn": ["string", "comment"]}, {"open": "`", "close": "`", "notIn": ["string"]}]}"###;
    let options = Options {
        auto_closing_brackets: AutoClosing::BeforeWhitespace,
        ..Options::default()
    };
    let mut t = with_language(language(configuration, "[]"), "foo'hello'", options);
    assert_type(&mut t, 1, 4, "(", "(");
}

#[test]
fn issue_78833_add_config_to_use_old_brackets_quotes_overtyping() {
    let options = Options {
        auto_closing_overtype: AutoClosed::Always,
        ..Options::default()
    };
    let mut t = auto_closing("\ny=();", options);
    types(&mut t, &[("x=(", "x=()"), (")", "x=()")]);
    t.set_selections(&[pos(1, 4)]);
    types(&mut t, &[(")", "x=()")]);
    t.set_selections(&[pos(2, 4)]);
    t.type_text(")");
    assert_eq!(t.line(2), "y=();");
}

#[test]
fn issue_53357_over_typing_ignores_characters_after_backslash() {
    let mut t = auto_closing("console.log();", Options::default());
    t.set_selections(&[pos(1, 13)]);
    types(
        &mut t,
        &[
            ("'", "console.log('');"),
            ("it", "console.log('it');"),
            ("\\", "console.log('it\\');"),
            ("'", "console.log('it\\'');"),
        ],
    );
}

#[test]
fn issue_84998_overtyping_brackets_doesnt_work_after_backslash() {
    let mut t = auto_closing("", Options::default());
    types(
        &mut t,
        &[
            ("\\", "\\"),
            ("(", "\\()"),
            ("abc", "\\(abc)"),
            ("\\", "\\(abc\\)"),
            (")", "\\(abc\\)"),
        ],
    );
}

#[test]
fn issue_20891_all_cursors_should_do_the_same_thing() {
    let mut t = auto_closing("var a = asd", Options::default());
    t.set_selections(&[pos(1, 9), pos(1, 12)]);
    t.type_text("`");
    assert_eq!(t.value(), "var a = `asd`");
}

#[test]
fn issue_41825_special_handling_of_quotes_in_surrounding_pairs() {
    let configuration = r#"{ "surroundingPairs": [["\"", "\""], ["'", "'"]] }"#;
    let mut t = in_language(configuration, "var x = 'hi';");
    for (quote, expected) in [("\"", "var x = \"hi\";"), ("'", "var x = 'hi';")] {
        t.set_selections(&[sel(1, 9, 1, 10), sel(1, 12, 1, 13)]);
        t.type_text(quote);
        assert_eq!(t.value(), expected);
    }
}

#[test]
fn all_cursors_should_do_the_same_thing_when_deleting_left() {
    let mut t = auto_closing("var a = ()", Options::default());
    t.set_selections(&[pos(1, 4), pos(1, 10)]);
    t.run(Command::DeleteLeft);
    assert_eq!(t.value(), "va a = )");
}

/// Not VS Code's: a pair closed at each cursor is typed over, deleted
/// whole, and still known after typing in it is undone.
#[test]
fn pairs_at_many_cursors() {
    let mut t = auto_closing("a\nb", Options::default());
    t.set_selections(&[pos(1, 2), pos(2, 2)]);
    t.type_text("(");
    assert_eq!(t.value(), "a()\nb()");
    t.delete_left();
    assert_eq!(t.value(), "a\nb");
    t.type_text("(");
    t.type_text(" ");
    t.undo();
    t.type_text(")");
    assert_eq!(t.value(), "a()\nb()");
    t.assert_cursor(&[pos(1, 4), pos(2, 4)]);
}

/// Not VS Code's: plain text has brackets there, so Enter indents after
/// one, and pairs close.
#[test]
fn plain_text_has_brackets() {
    let mut t = editor("");
    t.type_text("f {");
    assert_eq!(t.value(), "f {}");
    t.type_text("\n");
    assert_eq!(t.value(), "f {\n    \n}");
    t.assert_cursor(&[pos(2, 5)]);
}

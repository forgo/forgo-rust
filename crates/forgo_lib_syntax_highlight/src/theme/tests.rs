//! The theme tests of vscode-textmate (`src/tests/themes.test.ts`, MIT),
//! ported: matching and resolving, through what a match gives. Then VS
//! Code's layer (`ColorThemeData`), and the built-in themes.

use super::vscode::from_textmate_rules;
use super::*;

/// What `Theme.match` gives for a scope path (the outermost first): the
/// rule's own settings, unset ones `None`.
fn matched(theme: &Theme, path: &[&str]) -> (Option<FontStyle>, Option<Color>, Option<Color>) {
    let (last, parents) = path.split_last().unwrap();
    let r = theme.rule(last, parents.iter().rev().copied());
    (r.font_style, r.foreground, r.background)
}

fn hex(s: &str) -> Option<Color> {
    Some(Color::from_hex(s).unwrap())
}

fn fg(theme: &Theme, path: &[&str]) -> Option<Color> {
    matched(theme, path).1
}

const B: FontStyle = FontStyle::BOLD;
const I: FontStyle = FontStyle::ITALIC;
const U: FontStyle = FontStyle::UNDERLINE;

#[test]
fn deeper_matches_first() {
    let t = from_textmate_rules(
        r##"[
            { "settings": { "foreground": "#100000", "background": "#200000" } },
            { "scope": "punctuation.definition.string.begin.html", "settings": { "foreground": "#300000" } },
            { "scope": "meta.tag punctuation.definition.string", "settings": { "foreground": "#400000" } }
        ]"##,
    );
    assert_eq!(
        fg(&t, &["punctuation.definition.string.begin.html"]),
        hex("#300000")
    );
}

#[test]
fn parent_matches_first_1() {
    let t = from_textmate_rules(
        r##"[
            { "settings": { "foreground": "#100000", "background": "#200000" } },
            { "scope": "c a", "settings": { "foreground": "#300000" } },
            { "scope": "d a.b", "settings": { "foreground": "#400000" } },
            { "scope": "a", "settings": { "foreground": "#500000" } }
        ]"##,
    );
    assert_eq!(fg(&t, &["d", "a.b"]), hex("#400000"));
}

#[test]
fn parent_matches_first_2() {
    let t = from_textmate_rules(
        r##"[
            { "settings": { "foreground": "#100000", "background": "#200000" } },
            { "scope": "meta.tag entity", "settings": { "foreground": "#300000" } },
            { "scope": "meta.selector.css entity.name.tag", "settings": { "foreground": "#400000" } },
            { "scope": "entity", "settings": { "foreground": "#500000" } }
        ]"##,
    );
    let path = [
        "text.html.cshtml",
        "meta.tag.structure.any.html",
        "entity.name.tag.structure.any.html",
    ];
    assert_eq!(fg(&t, &path), hex("#300000"));
}

#[test]
fn can_match() {
    let t = from_textmate_rules(
        r##"[
            { "settings": { "foreground": "#F8F8F2", "background": "#272822" } },
            { "scope": "source, something", "settings": { "background": "#100000" } },
            { "scope": ["bar", "baz"], "settings": { "background": "#200000" } },
            { "scope": "source.css selector bar", "settings": { "fontStyle": "bold" } },
            { "scope": "constant", "settings": { "fontStyle": "italic", "foreground": "#300000" } },
            { "scope": "constant.numeric", "settings": { "foreground": "#400000" } },
            { "scope": "constant.numeric.hex", "settings": { "fontStyle": "bold" } },
            { "scope": "constant.numeric.oct", "settings": { "fontStyle": "bold italic underline" } },
            { "scope": "constant.numeric.dec", "settings": { "fontStyle": "", "foreground": "#500000" } },
            { "scope": "storage.object.bar", "settings": { "fontStyle": "", "foreground": "#600000" } }
        ]"##,
    );
    let n = FontStyle::NONE;
    /// A path, and the font style, foreground and background it matches.
    type Case<'a> = (
        &'a [&'a str],
        Option<FontStyle>,
        Option<&'a str>,
        Option<&'a str>,
    );
    let cases: &[Case] = &[
        (&["source"], None, None, Some("#100000")),
        (&["source.ts"], None, None, Some("#100000")),
        (&["source.tss"], None, None, Some("#100000")),
        (&["something"], None, None, Some("#100000")),
        (&["something.ts"], None, None, Some("#100000")),
        (&["something.tss"], None, None, Some("#100000")),
        (&["baz"], None, None, Some("#200000")),
        (&["baz.ts"], None, None, Some("#200000")),
        (&["baz.tss"], None, None, Some("#200000")),
        (&["constant"], Some(I), Some("#300000"), None),
        (&["constant.string"], Some(I), Some("#300000"), None),
        (&["constant.hex"], Some(I), Some("#300000"), None),
        (&["constant.numeric"], Some(I), Some("#400000"), None),
        (&["constant.numeric.baz"], Some(I), Some("#400000"), None),
        (&["constant.numeric.hex"], Some(B), Some("#400000"), None),
        (
            &["constant.numeric.hex.baz"],
            Some(B),
            Some("#400000"),
            None,
        ),
        (
            &["constant.numeric.oct"],
            Some(B | I | U),
            Some("#400000"),
            None,
        ),
        (
            &["constant.numeric.oct.baz"],
            Some(B | I | U),
            Some("#400000"),
            None,
        ),
        (&["constant.numeric.dec"], Some(n), Some("#500000"), None),
        (
            &["constant.numeric.dec.baz"],
            Some(n),
            Some("#500000"),
            None,
        ),
        (&["storage.object.bar"], Some(n), Some("#600000"), None),
        (&["storage.object.bar.baz"], Some(n), Some("#600000"), None),
        (&["storage.object.bart"], None, None, None),
        (&["storage.object"], None, None, None),
        (&["storage"], None, None, None),
        (&[""], None, None, None),
        (&["bazz"], None, None, None),
        (&["asdfg"], None, None, None),
        (&["bar"], None, None, Some("#200000")),
        (
            &["source.css", "selector", "bar"],
            Some(B),
            None,
            Some("#200000"),
        ),
    ];
    for &(path, font, foreground, background) in cases {
        assert_eq!(
            matched(&t, path),
            (font, foreground.and_then(hex), background.and_then(hex)),
            "{path:?}"
        );
    }
    assert_eq!(t.default_style().foreground, Color::rgb(0xf8, 0xf8, 0xf2));
    assert_eq!(t.default_style().background, Color::rgb(0x27, 0x28, 0x22));
}

#[test]
fn vscode_23460() {
    let t = from_textmate_rules(
        r##"[
            { "settings": { "foreground": "#aec2e0", "background": "#14191f" } },
            { "name": "JSON String", "scope": "meta.structure.dictionary.json string.quoted.double.json", "settings": { "foreground": "#FF410D" } },
            { "scope": "meta.structure.dictionary.json string.quoted.double.json", "settings": { "foreground": "#ffffff" } },
            { "scope": "meta.structure.dictionary.value.json string.quoted.double.json", "settings": { "foreground": "#FF410D" } }
        ]"##,
    );
    let path = [
        "source.json",
        "meta.structure.dictionary.json",
        "meta.structure.dictionary.value.json",
        "string.quoted.double.json",
    ];
    assert_eq!(fg(&t, &path), hex("#FF410D"));
}

#[test]
fn always_has_defaults() {
    let t = Theme::build(String::new(), ThemeKind::Dark, Vec::new());
    assert_eq!(
        t.default_style(),
        Style {
            foreground: Color::rgb(0, 0, 0),
            background: Color::rgb(0xff, 0xff, 0xff),
            font_style: FontStyle::NONE,
        }
    );
    assert_eq!(matched(&t, &["anything"]), (None, None, None));
}

fn parsed(
    scope: &str,
    parents: Option<&[&str]>,
    index: usize,
    font: Option<FontStyle>,
    fg: Option<&str>,
    bg: Option<&str>,
) -> Parsed {
    Parsed {
        scope: scope.into(),
        parents: parents.map(|p| p.iter().map(|s| s.to_string()).collect()),
        index,
        font_style: font,
        foreground: fg.and_then(hex),
        background: bg.and_then(hex),
    }
}

#[test]
fn incoming_defaults() {
    let defaults =
        |rules: Vec<Parsed>| Theme::build(String::new(), ThemeKind::Dark, rules).default_style();
    let style = |f, fg: &str, bg: &str| Style {
        foreground: Color::from_hex(fg).unwrap(),
        background: Color::from_hex(bg).unwrap(),
        font_style: f,
    };
    let n = FontStyle::NONE;
    assert_eq!(
        defaults(vec![parsed("", None, 0, None, None, None)]),
        style(n, "#000000", "#ffffff")
    );
    assert_eq!(
        defaults(vec![parsed("", None, 0, Some(n), None, None)]),
        style(n, "#000000", "#ffffff")
    );
    assert_eq!(
        defaults(vec![parsed("", None, 0, Some(B), None, None)]),
        style(B, "#000000", "#ffffff")
    );
    assert_eq!(
        defaults(vec![parsed("", None, 0, None, Some("#ff0000"), None)]),
        style(n, "#ff0000", "#ffffff")
    );
    assert_eq!(
        defaults(vec![parsed("", None, 0, None, None, Some("#ff0000"))]),
        style(n, "#000000", "#ff0000")
    );
    // Merged.
    assert_eq!(
        defaults(vec![
            parsed("", None, 0, None, None, Some("#ff0000")),
            parsed("", None, 0, None, Some("#00ff00"), None),
            parsed("", None, 0, Some(B), None, None),
        ]),
        style(B, "#00ff00", "#ff0000")
    );
}

#[test]
fn same_rules_merge_by_index() {
    let t = Theme::build(
        String::new(),
        ThemeKind::Dark,
        vec![
            parsed("", None, 0, None, Some("#F8F8F2"), Some("#272822")),
            parsed("var", None, 1, Some(B), None, None),
            parsed("var", None, 0, None, Some("#ff0000"), None),
        ],
    );
    assert_eq!(matched(&t, &["var"]), (Some(B), hex("#ff0000"), None));
}

#[test]
fn rules_are_inherited() {
    let t = Theme::build(
        String::new(),
        ThemeKind::Dark,
        vec![
            parsed("", None, 0, None, Some("#F8F8F2"), Some("#272822")),
            parsed("var", None, 0, Some(B), Some("#ff0000"), None),
            parsed("var.identifier", None, 0, None, Some("#00ff00"), None),
            parsed("constant", None, 4, Some(I), Some("#100000"), None),
            parsed("constant.numeric", None, 5, None, Some("#200000"), None),
            parsed("constant.numeric.hex", None, 6, Some(B), None, None),
            parsed("constant.numeric.oct", None, 7, Some(B | I | U), None, None),
            parsed(
                "constant.numeric.dec",
                None,
                8,
                Some(FontStyle::NONE),
                Some("#300000"),
                None,
            ),
        ],
    );
    assert_eq!(matched(&t, &["var"]), (Some(B), hex("#ff0000"), None));
    assert_eq!(
        matched(&t, &["var.identifier"]),
        (Some(B), hex("#00ff00"), None)
    );
    assert_eq!(
        matched(&t, &["constant.numeric"]),
        (Some(I), hex("#200000"), None)
    );
    assert_eq!(
        matched(&t, &["constant.numeric.hex"]),
        (Some(B), hex("#200000"), None)
    );
    assert_eq!(
        matched(&t, &["constant.numeric.oct"]),
        (Some(B | I | U), hex("#200000"), None)
    );
    assert_eq!(
        matched(&t, &["constant.numeric.dec"]),
        (Some(FontStyle::NONE), hex("#300000"), None)
    );
}

#[test]
fn rules_with_parent_scopes() {
    let t = Theme::build(
        String::new(),
        ThemeKind::Dark,
        vec![
            parsed("", None, 0, None, Some("#F8F8F2"), Some("#272822")),
            parsed("var", None, 0, Some(B), Some("#100000"), None),
            parsed("var.identifier", None, 0, None, Some("#200000"), None),
            parsed(
                "var",
                Some(&["source.css"]),
                1,
                Some(I),
                Some("#300000"),
                None,
            ),
            parsed("var", Some(&["source.css"]), 2, Some(U), None, None),
        ],
    );
    // The two `source.css var` rules merge; the later font style wins.
    let var = &t.nodes[t.nodes[0].children["var"] as usize];
    assert_eq!(var.with_parents.len(), 1);
    assert_eq!(var.with_parents[0].font_style, Some(U));
    assert_eq!(var.with_parents[0].depth, 1);
    assert_eq!(
        matched(&t, &["source.css", "var"]),
        (Some(U), hex("#300000"), None)
    );
    assert_eq!(matched(&t, &["var"]), (Some(B), hex("#100000"), None));
    // `var.identifier` copies the parent-scoped rule at depth 1, so its own
    // main rule (depth 2) ranks first.
    assert_eq!(
        matched(&t, &["source.css", "var.identifier"]),
        (Some(B), hex("#200000"), None)
    );
}

#[test]
fn child_combinator() {
    let t = from_textmate_rules(
        r##"[
            { "settings": { "foreground": "#100000" } },
            { "scope": "b a", "settings": { "foreground": "#200000" } },
            { "scope": "b > a", "settings": { "foreground": "#300000" } },
            { "scope": "c > b > a", "settings": { "foreground": "#400000" } },
            { "scope": "a", "settings": { "foreground": "#500000" } }
        ]"##,
    );
    assert_eq!(fg(&t, &["b", "a"]), hex("#300000"));
    assert_eq!(fg(&t, &["b", "c", "a"]), hex("#200000"));
    assert_eq!(fg(&t, &["c", "b", "a"]), hex("#400000"));
    assert_eq!(fg(&t, &["c", "b", "d", "a"]), hex("#200000"));
}

#[test]
fn deeper_scopes_are_more_specific_233() {
    let t = from_textmate_rules(
        r##"[
            { "settings": { "foreground": "#100000" } },
            { "scope": "y.z a.b", "settings": { "foreground": "#200000" } },
            { "scope": "x y a.b", "settings": { "foreground": "#300000" } }
        ]"##,
    );
    assert_eq!(fg(&t, &["x", "a.b"]), None);
    assert_eq!(fg(&t, &["y", "a.b"]), None);
    assert_eq!(fg(&t, &["y.z", "a"]), None);
    assert_eq!(fg(&t, &["x", "y", "a.b"]), hex("#300000"));
    assert_eq!(fg(&t, &["x", "y.z", "a.b"]), hex("#200000"));
}

#[test]
fn invalid_colors_are_ignored_38() {
    let t = from_textmate_rules(
        r##"[
            { "settings": { "background": "#222222", "foreground": "#cccccc" } },
            { "scope": "variable", "settings": { "fontStyle": "" } },
            { "scope": "variable.parameter", "settings": { "fontStyle": "italic", "foreground": "" } },
            { "scope": "support.other.variable", "settings": { "fontStyle": "" } },
            { "scope": "variable.other", "settings": { "foreground": "", "fontStyle": "normal" } },
            { "scope": "variable.parameter.function.coffee", "settings": { "foreground": "#F9D423", "fontStyle": "italic" } }
        ]"##,
    );
    let n = FontStyle::NONE;
    assert_eq!(matched(&t, &["variable"]), (Some(n), None, None));
    assert_eq!(matched(&t, &["variable.parameter"]), (Some(I), None, None));
    assert_eq!(
        matched(&t, &["support.other.variable"]),
        (Some(n), None, None)
    );
    assert_eq!(matched(&t, &["variable.other"]), (Some(n), None, None));
    assert_eq!(
        matched(&t, &["variable.parameter.function.coffee"]),
        (Some(I), hex("#F9D423"), None)
    );
    assert_eq!(t.default_style().foreground, Color::rgb(0xcc, 0xcc, 0xcc));
}

#[test]
fn trailing_comma_35() {
    let scope = [
        "meta.at-rule.return.scss,",
        "meta.at-rule.return.scss punctuation.definition,",
        "meta.at-rule.else.scss,",
        "meta.at-rule.else.scss punctuation.definition,",
        "meta.at-rule.if.scss,",
        "meta.at-rule.if.scss punctuation.definition,",
    ]
    .join("\\n");
    let t = from_textmate_rules(&format!(
        r##"[
            {{ "settings": {{ "background": "#25292C", "foreground": "#EFEFEF" }} }},
            {{ "scope": "{scope}", "settings": {{ "foreground": "#CC7832" }} }}
        ]"##
    ));
    for at in ["return", "else", "if"] {
        let rule = format!("meta.at-rule.{at}.scss");
        assert_eq!(fg(&t, &[&rule]), hex("#CC7832"));
        assert_eq!(fg(&t, &[&rule, "punctuation.definition.x"]), hex("#CC7832"));
    }
    assert_eq!(fg(&t, &["punctuation.definition"]), None);
}

#[test]
fn utf16_order() {
    // JavaScript sorts strings by UTF-16 code units: U+FF01 before
    // U+1F600 (a surrogate pair, from U+D83D), unlike UTF-8 bytes.
    assert_eq!(js_cmp("\u{ff01}", "\u{1f600}"), Ordering::Greater);
    assert_eq!(js_cmp("a", "b"), Ordering::Less);
    assert_eq!(js_len("\u{1f600}"), 2);
}

// VS Code's layer: `ColorThemeData`.

#[test]
fn editor_colors_are_the_defaults() {
    let t = Theme::from_vscode_json(
        r##"{
            "colors": { "editor.foreground": "#abcdef" },
            "tokenColors": [
                // Scopeless rules are dropped: the editor's colours win.
                { "settings": { "foreground": "#111111", "background": "#222222" } },
                { "scope": "", "settings": { "foreground": "#333333" } },
            ]
        }"##,
    )
    .unwrap();
    assert_eq!(t.foreground(), Color::rgb(0xab, 0xcd, 0xef));
    // Dark (no type, no background), so VS Code's dark background.
    assert_eq!(t.kind(), ThemeKind::Dark);
    assert_eq!(t.background(), Color::rgb(0x1e, 0x1e, 0x1e));
}

#[test]
fn defaults_by_kind() {
    for (kind, fg, bg) in [
        ("vs", "#333333", "#ffffff"),
        ("light", "#333333", "#ffffff"),
        ("vs-dark", "#bbbbbb", "#1e1e1e"),
        ("hc-black", "#ffffff", "#000000"),
        ("hc-light", "#292929", "#ffffff"),
    ] {
        let t = Theme::from_vscode_json(&format!(r#"{{"type": "{kind}"}}"#)).unwrap();
        assert_eq!(t.foreground(), Color::from_hex(fg).unwrap(), "{kind}");
        assert_eq!(t.background(), Color::from_hex(bg).unwrap(), "{kind}");
    }
    // Without a type, a light background makes a light theme.
    let t = Theme::from_vscode_json(r##"{"colors": {"editor.background": "#fafafa"}}"##).unwrap();
    assert_eq!(t.kind(), ThemeKind::Light);
}

#[test]
fn invalid_editor_colors_are_red() {
    // VS Code's `Color.fromHex` makes anything it can't read red.
    let t = Theme::from_vscode_json(
        r##"{"colors": {"editor.foreground": "blue", "editor.background": "default"}}"##,
    )
    .unwrap();
    assert_eq!(t.foreground(), Color::rgb(0xff, 0, 0));
    assert_eq!(t.background(), Color::rgb(0x1e, 0x1e, 0x1e));
}

#[test]
fn log_rules_are_added() {
    let t = Theme::from_vscode_json(r#"{"type": "dark"}"#).unwrap();
    assert_eq!(fg(&t, &["token.error-token"]), hex("#f44747"));
    let t = Theme::from_vscode_json(
        r##"{"type": "dark", "tokenColors": [{"scope": "token.info-token", "settings": {"foreground": "#010101"}}]}"##,
    )
    .unwrap();
    assert_eq!(fg(&t, &["token.info-token"]), hex("#010101"));
    assert_eq!(fg(&t, &["token.error-token"]), None);
}

#[test]
fn includes() {
    let base = r##"{"colors": {"editor.background": "#ffffff"}, "tokenColors": [
        {"scope": "a", "settings": {"foreground": "#100000"}},
        {"scope": "b", "settings": {"foreground": "#200000"}}
    ]}"##;
    let top = r##"{"include": "./base.json", "type": "light", "tokenColors": [
        {"scope": "b", "settings": {"foreground": "#300000"}}
    ]}"##;
    let t = Theme::from_vscode_json_with(top, |path| {
        (path == "./base.json").then(|| base.to_string())
    })
    .unwrap();
    assert_eq!(fg(&t, &["a"]), hex("#100000"));
    assert_eq!(fg(&t, &["b"]), hex("#300000"));
    assert_eq!(t.background(), Color::rgb(0xff, 0xff, 0xff));

    let err = Theme::from_vscode_json(top).unwrap_err();
    assert_eq!(err.kind(), crate::ErrorKind::Io);
    let err = Theme::from_vscode_json_with(top, |_| None).unwrap_err();
    assert!(err.message().contains("./base.json"), "{err}");
    // A theme that includes itself.
    let err = Theme::from_vscode_json_with(top, |_| Some(top.to_string())).unwrap_err();
    assert_eq!(err.kind(), crate::ErrorKind::Theme);
}

#[test]
fn textmate_form() {
    let t = Theme::from_vscode_json(
        r##"{"settings": [
            {"settings": {"foreground": "#eeeeee", "background": "#111111"}},
            {"scope": "keyword", "settings": {"foreground": "#ff0000"}},
            {"scope": "storage"}
        ]}"##,
    )
    .unwrap();
    assert_eq!(t.foreground(), Color::rgb(0xee, 0xee, 0xee));
    assert_eq!(t.background(), Color::rgb(0x11, 0x11, 0x11));
    assert_eq!(fg(&t, &["keyword.control"]), hex("#ff0000"));
}

#[test]
fn shapes_vscode_refuses() {
    let err = |json: &str| Theme::from_vscode_json(json).unwrap_err().to_string();
    assert_eq!(
        err(r#"{"colors": 5}"#),
        "`colors` is a number, not an object"
    );
    assert_eq!(
        err(r#"{"tokenColors": {}}"#),
        "`tokenColors` is an object, not an array of rules"
    );
    assert!(err(r#"{"tokenColors": "x.tmTheme"}"#).contains("x.tmTheme"));
    // What JavaScript tests as false is as if missing.
    for json in [
        r#"{"colors": 0, "tokenColors": ""}"#,
        r#"{"colors": [], "tokenColors": false}"#,
    ] {
        Theme::from_vscode_json(json).unwrap();
    }
}

#[test]
fn odd_entries() {
    let t = Theme::from_vscode_json(
        r##"{"type": "dark", "tokenColors": [
            "not a rule",
            {"scope": "a"},
            {"scope": "b", "settings": null},
            {"scope": "c", "settings": []},
            {"scope": ["d", 5, "e"], "settings": {"foreground": "#400000", "fontStyle": 3}},
            {"scope": 7, "settings": {"fontStyle": "bold"}}
        ]}"##,
    )
    .unwrap();
    assert_eq!(matched(&t, &["d"]), (None, hex("#400000"), None));
    assert_eq!(matched(&t, &["e"]), (None, hex("#400000"), None));
    // A scope that is neither a string nor a list is the empty one: the
    // defaults.
    assert_eq!(t.default_style().font_style, FontStyle::BOLD);
}

#[cfg(feature = "themes")]
#[test]
fn builtin_themes() {
    let names: Vec<_> = Theme::builtin_names().collect();
    assert_eq!(names.len(), 7);
    for name in names {
        let t = Theme::builtin(name).unwrap();
        assert_eq!(t.name(), name);
        assert!(t.nodes.len() > 20, "{name}");
    }
    assert!(Theme::builtin("nope").is_none());

    let s = |t: &Theme, path: &[&str]| {
        t.style(
            &path
                .iter()
                .map(|s| crate::Scope::new(s))
                .collect::<Vec<_>>(),
        )
    };
    let gh = Theme::github_dark_default();
    assert_eq!(gh.kind(), ThemeKind::Dark);
    assert_eq!(gh.background(), Color::rgb(0x0d, 0x11, 0x17));
    assert_eq!(
        s(gh, &["source.rust", "keyword.control.rust"]).foreground,
        Color::rgb(0xff, 0x7b, 0x72)
    );
    assert_eq!(
        s(gh, &["source.rust", "comment.line.double-slash.rust"]).foreground,
        Color::rgb(0x8b, 0x94, 0x9e)
    );
    assert_eq!(
        Theme::github_light_high_contrast().kind(),
        ThemeKind::HighContrastLight
    );
    assert_eq!(
        Theme::github_dark_high_contrast().kind(),
        ThemeKind::HighContrastDark
    );
    let od = Theme::one_dark_pro();
    assert_eq!(od.background(), Color::rgb(0x28, 0x2c, 0x34));
    assert_eq!(
        s(od, &["source.rust", "keyword.control.rust"]).foreground,
        Color::rgb(0xc6, 0x78, 0xdd)
    );
    assert_eq!(Theme::solarized_light().kind(), ThemeKind::Light);
    assert_eq!(
        Theme::solarized_dark().foreground(),
        Color::rgb(0x83, 0x94, 0x96)
    );
}

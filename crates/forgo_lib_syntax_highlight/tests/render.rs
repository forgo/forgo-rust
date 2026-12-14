//! Renderers on any sequence of scopes and text, balanced or not: the
//! text comes out whole, HTML tags balance, ANSI codes strip away, and
//! the highlighter's whole-text and line-by-line output agree.

use forgo_lib_syntax_highlight::{Highlighter, Language, Render, Scope, State, Theme, ansi, html};

/// xorshift64*, for sequences that are the same every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[derive(Clone, Debug)]
enum Step {
    Push(Scope),
    Pop,
    Text(String),
}

const SCOPES: &[&str] = &[
    "source.rust",
    "keyword.control.rust",
    "comment.line.double-slash.rust",
    "punctuation.definition.comment.rust",
    "string.quoted.double.rust",
    "constant.character.escape.rust",
    "markup.underline.link",
    "markup.bold",
    "entity.name.function",
    "meta.embedded",
    "invalid.illegal",
    "a\"<&>.odd",
];

const TEXTS: &[&str] = &[
    "fn",
    " ",
    "\n",
    "a\r\nb",
    "<&>\"",
    "é—😀",
    "\0",
    "",
    "\n\n",
    "x\n",
    "\x1b[2J",
];

fn program(rng: &mut Rng) -> Vec<Step> {
    let n = rng.below(40);
    (0..n)
        .map(|_| match rng.below(3) {
            0 => Step::Push(Scope::new(SCOPES[rng.below(SCOPES.len())])),
            1 => Step::Pop,
            _ => Step::Text(TEXTS[rng.below(TEXTS.len())].to_string()),
        })
        .collect()
}

fn run(steps: &[Step], out: &mut impl Render) {
    for s in steps {
        match s {
            Step::Push(scope) => out.push(*scope),
            Step::Pop => out.pop(),
            Step::Text(t) => out.text(t),
        }
    }
}

/// The text of HTML: tags removed, the four escapes undone.
fn html_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find('>').unwrap();
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

/// ANSI text with the escape codes removed.
fn ansi_text(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('\x1b') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find('m').unwrap();
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

#[test]
fn any_sequence() {
    let theme = Theme::from_vscode_json(
        r##"{"type": "dark", "tokenColors": [
            {"scope": "keyword", "settings": {"foreground": "#ff0000", "fontStyle": "bold"}},
            {"scope": "comment", "settings": {"foreground": "#00ff0080", "fontStyle": "italic"}},
            {"scope": "markup.underline", "settings": {"fontStyle": "underline strikethrough", "background": "#123456"}},
            {"scope": "string constant", "settings": {"foreground": "#abc"}}
        ]}"##,
    )
    .unwrap();
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    for _ in 0..3000 {
        let steps = program(&mut rng);
        let text: String = steps
            .iter()
            .filter_map(|s| match s {
                Step::Text(t) => Some(t.replace('\0', "\u{fffd}")),
                _ => None,
            })
            .collect();
        for options in [
            html::Options::scopes(),
            html::Options::short(),
            html::Options::inline(&theme),
            html::Options::scopes().with_lines(true),
            html::Options::short().with_lines(true).with_pre(false),
            html::Options::inline(&theme).with_lines(true),
        ] {
            let mut w = html::Writer::new(&options);
            run(&steps, &mut w);
            let out = w.finish();
            assert_eq!(
                out.matches("<span").count(),
                out.matches("</span>").count(),
                "{steps:?}\n{out}"
            );
            assert_eq!(html_text(&out), text, "{steps:?}\n{out}");
            // Spans close in the order they opened.
            let mut depth = 0i32;
            for (i, _) in out.match_indices('<') {
                if out[i..].starts_with("<span") {
                    depth += 1;
                } else if out[i..].starts_with("</span>") {
                    depth -= 1;
                    assert!(depth >= 0, "{out}");
                }
            }
        }
        for colors in [
            ansi::Colors::TrueColor,
            ansi::Colors::Ansi256,
            ansi::Colors::Ansi16,
        ] {
            for background in [false, true] {
                let options = ansi::Options::new(&theme)
                    .with_colors(colors)
                    .with_background(background);
                let mut w = ansi::Writer::new(&options);
                run(&steps, &mut w);
                let out = w.finish();
                let shown = text.replace('\x1b', "\u{241b}");
                assert_eq!(
                    ansi_text(&out).replace('\0', "\u{fffd}"),
                    shown,
                    "{steps:?}"
                );
                // Each line ends reset.
                for line in out.split('\n') {
                    let line = line.strip_suffix('\r').unwrap_or(line);
                    if line.contains('\x1b') {
                        assert!(line.ends_with("\x1b[0m"), "{line:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn whole_and_line_by_line_agree() {
    let mut h = Highlighter::new(Language::plain_text());
    let code = "first line\nsecond <line>\n\nlast";
    let whole = h.to_html(code, &html::Options::scopes().with_pre(false));
    assert_eq!(
        whole,
        "<span class=\"hl-text.plain\">first line\nsecond &lt;line&gt;\n\nlast</span>"
    );
    let mut state = State::default();
    let mut lines = String::new();
    for line in code.split_inclusive('\n') {
        let mut w = html::Writer::new(&html::Options::scopes().with_pre(false));
        h.render_line(&mut state, line, &mut w);
        lines.push_str(&html_text(&w.finish()));
    }
    assert_eq!(lines, code);
    assert_eq!(state, Language::plain_text().start());

    let theme = Theme::from_vscode_json(r#"{"type": "light"}"#).unwrap();
    let ansi = h.to_ansi("a\nb", &ansi::Options::new(&theme));
    assert_eq!(
        ansi,
        "\x1b[38;2;51;51;51ma\x1b[0m\n\x1b[38;2;51;51;51mb\x1b[0m"
    );
}

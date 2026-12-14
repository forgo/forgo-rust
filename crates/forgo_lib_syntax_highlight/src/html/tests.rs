use super::*;
use crate::Theme;

fn s(name: &str) -> Scope {
    Scope::new(name)
}

/// Feeds a little program: `(` pushes the scope named up to the next
/// space, `)` pops, anything else is text.
fn write(options: &Options<'_>, program: &[&str]) -> String {
    let mut w = Writer::new(options);
    for &step in program {
        if let Some(name) = step.strip_prefix('(') {
            w.push(s(name));
        } else if step == ")" {
            w.pop();
        } else {
            w.text(step);
        }
    }
    w.finish()
}

#[test]
fn scopes_nest() {
    let html = write(
        &Options::scopes().with_pre(false),
        &[
            "(source.x",
            "(keyword.x",
            "if",
            ")",
            " ",
            "(string.x",
            "\"",
            "(constant.character.escape.x",
            "\\n",
            ")",
            "\"",
            ")",
            ")",
        ],
    );
    assert_eq!(
        html,
        "<span class=\"hl-source.x\"><span class=\"hl-keyword.x\">if</span> \
         <span class=\"hl-string.x\">&quot;<span class=\"hl-constant.character.escape.x\">\\n</span>&quot;</span></span>"
    );
}

#[test]
fn empty_scopes_write_nothing() {
    let html = write(
        &Options::scopes().with_pre(false),
        &["(a", "(b", ")", "(c", ")", "x", ")", "(d", ")"],
    );
    assert_eq!(html, "<span class=\"hl-a\">x</span>");
}

#[test]
fn unbalanced() {
    // Extra pops are ignored; scopes left open close at the end.
    let html = write(&Options::scopes(), &[")", "(a", "x", "(b", "y"]);
    assert_eq!(
        html,
        "<pre class=\"hl\"><code><span class=\"hl-a\">x<span class=\"hl-b\">y</span></span></code></pre>"
    );
}

#[test]
fn escaping() {
    let html = write(&Options::scopes().with_pre(false), &["(a\"<b>&", "<&>\"\0"]);
    assert_eq!(
        html,
        "<span class=\"hl-a&quot;&lt;b&gt;&amp;\">&lt;&amp;&gt;&quot;\u{fffd}</span>"
    );
}

#[test]
fn lines() {
    let html = write(
        &Options::scopes().with_pre(false).with_lines(true),
        &["(comment.block", "/* a\n\n b */", ")", "\nx\n"],
    );
    assert_eq!(
        html,
        "<span class=\"line\"><span class=\"hl-comment.block\">/* a</span></span>\n\
         <span class=\"line\"></span>\n\
         <span class=\"line\"><span class=\"hl-comment.block\"> b */</span></span>\n\
         <span class=\"line\">x</span>\n"
    );
    // No line break at the end: the last line closes at the end.
    let html = write(
        &Options::short().with_pre(false).with_lines(true),
        &["a\nb"],
    );
    assert_eq!(
        html,
        "<span class=\"line\">a</span>\n<span class=\"line\">b</span>"
    );
    assert_eq!(
        write(&Options::scopes().with_lines(true), &[]),
        "<pre class=\"hl\"><code></code></pre>"
    );
}

#[test]
fn short_classes() {
    let html = write(
        &Options::short().with_pre(false),
        &[
            "(source.rust",
            "(keyword.control.rust",
            "if",
            ")",
            " ",
            "(variable.other.rust",
            "x",
            ")",
            " ",
            "(comment.line.rust",
            "(punctuation.definition.comment.rust",
            "//",
            ")",
            " hi",
            ")",
            "\n",
            "(string.quoted.double.rust",
            "(punctuation.definition.string.begin.rust",
            "\"",
            ")",
            "a",
            "(constant.character.escape.rust",
            "\\n",
            ")",
            "(punctuation.definition.string.end.rust",
            "\"",
            ")",
            ")",
            ")",
        ],
    );
    assert_eq!(
        html,
        "<span class=\"k\">if</span> <span class=\"nv\">x</span> <span class=\"c1\">// hi</span>\n\
         <span class=\"s2\">&quot;a</span><span class=\"se\">\\n</span><span class=\"s2\">&quot;</span>"
    );
}

fn theme() -> Theme {
    Theme::from_vscode_json(
        r##"{"type": "dark", "colors": {"editor.foreground": "#cccccc", "editor.background": "#1e1e1e"},
        "tokenColors": [
            {"scope": "keyword", "settings": {"foreground": "#569cd6"}},
            {"scope": "keyword.bold", "settings": {"fontStyle": "bold"}},
            {"scope": "markup", "settings": {"fontStyle": "italic underline", "background": "#00000080"}},
            {"scope": "plain", "settings": {"foreground": "#cccccc"}}
        ]}"##,
    )
    .unwrap()
}

#[test]
fn inline_styles() {
    let t = theme();
    let html = write(
        &Options::inline(&t),
        &[
            "(source",
            "(keyword",
            "a",
            ")",
            "(keyword.x",
            "b",
            ")",
            "(plain",
            "c",
            ")",
            "d",
            "(keyword.bold",
            "e",
            ")",
            "(markup",
            "f",
            ")",
            ")",
        ],
    );
    assert_eq!(
        html,
        "<pre class=\"hl\" style=\"color:#cccccc;background-color:#1e1e1e\"><code>\
         <span style=\"color:#569cd6\">ab</span>cd\
         <span style=\"color:#569cd6;font-weight:bold\">e</span>\
         <span style=\"background-color:#00000080;font-style:italic;text-decoration:underline\">f</span>\
         </code></pre>"
    );
}

#[test]
fn inline_lines() {
    let t = theme();
    let html = write(
        &Options::inline(&t).with_pre(false).with_lines(true),
        &["(keyword", "a\nb", ")"],
    );
    assert_eq!(
        html,
        "<span class=\"line\"><span style=\"color:#569cd6\">a</span></span>\n\
         <span class=\"line\"><span style=\"color:#569cd6\">b</span></span>"
    );
}

#[test]
fn appends() {
    let mut w = Writer::with_output(&Options::scopes().with_pre(false), "before ".into());
    w.text("x");
    assert_eq!(w.finish(), "before x");
}

//! `forgo` run as a program: its commands, output and exit codes.

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn forgo(args: &[&str], stdin: &str) -> Output {
    forgo_with(args, stdin, &[])
}

fn forgo_with(args: &[&str], stdin: &str, env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_forgo"));
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("NO_COLOR")
        .env_remove("COLORTERM");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    // A command that fails before reading its input closes it first: the
    // write may find it closed.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}

/// A file under target/, for the tests to read.
fn file(name: &str, text: &str) -> String {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("forgo-cli");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn help_version_and_mistakes() {
    let o = forgo(&["--help"], "");
    assert!(o.status.success());
    assert!(
        stdout(&o).starts_with("The forgo libraries"),
        "{}",
        stdout(&o)
    );
    assert!(stdout(&forgo(&["--version"], "")).starts_with("forgo "));
    let o = forgo(&["nope"], "");
    assert_eq!(o.status.code(), Some(2));
    assert!(
        stderr(&o).contains("unknown command 'nope'"),
        "{}",
        stderr(&o)
    );
    let o = forgo(&["highlight", "--bogus"], "");
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(forgo(&["highlight", "--lang"], "").status.code(), Some(2));
}

#[test]
fn highlights_a_file_by_its_name() {
    let path = file("main.rs", "fn main() {}\n");
    let o = forgo(&["highlight", &path, "--format", "html", "--no-pre"], "");
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "<span style=\"color:#ff7b72\">fn</span> <span style=\"color:#d2a8ff\">main</span>() {}\n"
    );
}

#[test]
fn standard_input_with_a_language() {
    let o = forgo(&["highlight", "-l", "json", "-f", "classes"], "[true]");
    assert!(stdout(&o).starts_with("<pre class=\"hl\"><code>"));
    assert!(stdout(&o).contains("<span class=\"hl-constant.language.json\">true</span>"));
    // From the first line, without a name.
    let o = forgo(
        &["highlight", "-f", "short", "--no-pre"],
        "#!/bin/sh\necho hi\n",
    );
    assert!(
        stdout(&o).contains("<span class=\"c1\">#!/bin/sh</span>"),
        "{}",
        stdout(&o)
    );
}

#[test]
fn every_format() {
    let o = forgo(&["highlight", "-l", "rust", "-f", "tokens"], "let x");
    assert_eq!(
        stdout(&o),
        "1:1\t\"let\"\tsource.rust keyword.other.rust storage.type.rust\n\
         1:4\t\" \"\tsource.rust\n\
         1:5\t\"x\"\tsource.rust variable.other.rust\n"
    );
    let o = forgo(
        &["highlight", "-l", "rust", "-f", "ansi", "--colors", "16"],
        "let",
    );
    assert!(stdout(&o).starts_with("\u{1b}["));
    let o = forgo(&["highlight", "-f", "css", "-t", "one-dark-pro"], "");
    assert!(stdout(&o).starts_with(".hl{color:#abb2bf"));
    let o = forgo(&["highlight", "-l", "json", "-f", "classes", "--page"], "1");
    assert!(stdout(&o).starts_with("<!doctype html>"));
    assert!(stdout(&o).contains(":where(:is("));
    let o = forgo(&["highlight", "-l", "json", "-f", "pdf"], "1");
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn no_color() {
    let o = forgo_with(
        &["highlight", "-l", "rust", "-f", "ansi"],
        "let x",
        &[("NO_COLOR", "1")],
    );
    assert_eq!(stdout(&o), "let x\n");
}

#[test]
fn themes_by_name_or_file() {
    let o = forgo(
        &["highlight", "-l", "json", "-f", "html", "-t", "no-such"],
        "1",
    );
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("no theme"));
    let theme = file(
        "theme.json",
        r##"{ "colors": { "editor.foreground": "#000000" },
              "tokenColors": [{ "scope": "constant", "settings": { "foreground": "#123456" } }] }"##,
    );
    let o = forgo(
        &[
            "highlight",
            "-l",
            "json",
            "-f",
            "html",
            "--no-pre",
            "-t",
            &theme,
        ],
        "1",
    );
    assert_eq!(stdout(&o), "<span style=\"color:#123456\">1</span>\n");
}

#[test]
fn unknown_languages_and_files() {
    let o = forgo(&["highlight", "-l", "cobol"], "x");
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("no language \"cobol\""));
    let o = forgo(&["highlight", "/no/such/file.rs"], "");
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn lists_languages_and_themes() {
    let o = forgo(&["highlight", "--list"], "");
    let out = stdout(&o);
    assert!(out.contains("\n  rust: Rust, rust, rs, .rs\n"), "{out}");
    assert!(out.contains("\n  github-dark-default\n"));
}

#[test]
fn renders_markdown() {
    let md = "| a |\n|---|\n| 1 |\n\n<b>hi</b>\n";
    let o = forgo(&["markdown", "render"], md);
    assert!(stdout(&o).contains("<table>"));
    assert!(stdout(&o).contains("<b>hi</b>"));
    let o = forgo(&["markdown", "render", "--commonmark"], md);
    assert!(!stdout(&o).contains("<table>"));
    let o = forgo(&["markdown", "render", "--safe"], md);
    assert!(
        stdout(&o).contains("<!-- raw HTML omitted -->hi"),
        "{}",
        stdout(&o)
    );
    assert_eq!(forgo(&["markdown", "draw"], "").status.code(), Some(2));
}

#[test]
fn renders_markdown_with_its_code_highlighted() {
    let md = "```rust\nlet x = 1;\n```\n";
    let o = forgo(
        &["markdown", "render", "--highlight", "-t", "one-dark-pro"],
        md,
    );
    assert!(
        stdout(&o).starts_with("<pre class=\"hl\" style=\"color:#abb2bf;background-color:#282c34\"><code class=\"language-rust\">"),
        "{}",
        stdout(&o)
    );
    let o = forgo(&["markdown", "render", "--classes", "--page"], md);
    let page = stdout(&o);
    assert!(page.starts_with("<!doctype html>"));
    assert!(page.contains(":where(:is("));
    assert!(
        page.contains("<span class=\"hl-keyword.other.rust\">"),
        "{page}"
    );
    // Without, as Markdown writes it.
    let o = forgo(&["markdown", "render"], md);
    assert_eq!(
        stdout(&o),
        "<pre><code class=\"language-rust\">let x = 1;\n</code></pre>\n"
    );
}

#[test]
fn the_theme_from_config_or_the_environment() {
    let home = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("forgo-cli-home");
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/config.toml"),
        "[forgo]\ntheme = \"github-light-default\"\n",
    )
    .unwrap();
    let home = home.to_string_lossy().into_owned();
    let light = ".hl{color:#1f2328;background-color:#ffffff}";
    let dark = ".hl{color:#e6edf3;background-color:#0d1117}";
    let o = forgo_with(&["highlight", "-f", "css"], "", &[("FORGO_HOME", &home)]);
    assert!(stdout(&o).starts_with(light), "{}", stdout(&o));
    // The command line wins over config; the environment over config too.
    let o = forgo_with(
        &["highlight", "-f", "css", "-t", "github-dark-default"],
        "",
        &[("FORGO_HOME", &home)],
    );
    assert!(stdout(&o).starts_with(dark), "{}", stdout(&o));
    let o = forgo_with(
        &["highlight", "-f", "css"],
        "",
        &[
            ("FORGO_HOME", &home),
            ("FORGO_THEME", "github-dark-default"),
        ],
    );
    assert!(stdout(&o).starts_with(dark), "{}", stdout(&o));
}

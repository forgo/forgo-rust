//! forgo's own commands: `highlight` and `markdown render`.

use forgo_lib_cli::{Failure, Matches};
use forgo_lib_markdown::{Document, HtmlOptions, ParseOptions};
use forgo_lib_syntax_highlight::{
    CssOptions, Highlighter, Language, Render, Scope, Theme, ansi, html,
};
use std::borrow::Cow;
use std::io::{IsTerminal, Read};

type Result<T> = std::result::Result<T, Failure>;

/// The files' text, or standard input's: (name, text) pairs.
fn inputs(files: &[String]) -> Result<Vec<(String, String)>> {
    if files.is_empty() {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| Failure::Error(format!("standard input: {e}")))?;
        return Ok(vec![("-".into(), text)]);
    }
    files
        .iter()
        .map(|f| {
            let text = if f == "-" {
                let mut t = String::new();
                std::io::stdin().read_to_string(&mut t).map(|_| t)
            } else {
                std::fs::read_to_string(f)
            };
            text.map(|t| (f.clone(), t))
                .map_err(|e| Failure::Error(format!("{f}: {e}")))
        })
        .collect()
}

pub(crate) fn highlight(a: &Matches) -> Result<String> {
    if a.flag("list") {
        return Ok(list());
    }
    let theme = theme(a)?;
    let theme: &Theme = &theme;
    let terminal = std::io::stdout().is_terminal();
    let format = a
        .value("format")
        .unwrap_or(if terminal { "ansi" } else { "html" });
    if format == "css" {
        return Ok(theme.css(&CssOptions::scopes()));
    }
    let mut out = String::new();
    for (name, text) in inputs(a.values("files"))? {
        let language = language_of(a, &name, &text)?;
        let mut h = Highlighter::new(language);
        let (pre, lines) = (!a.flag("no-pre"), a.flag("lines"));
        let html_options = |o: html::Options<'static>| o.with_pre(pre).with_lines(lines);
        match format {
            "ansi" => {
                if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
                    out.push_str(&text);
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                    continue;
                }
                let colors = match a.value("colors") {
                    Some("truecolor" | "24bit") => ansi::Colors::TrueColor,
                    Some("256") => ansi::Colors::Ansi256,
                    Some("16") => ansi::Colors::Ansi16,
                    Some(other) => {
                        return Err(Failure::Usage(format!(
                            "--colors {other:?}: truecolor, 256 or 16"
                        )));
                    }
                    None => match std::env::var("COLORTERM").as_deref() {
                        Ok("truecolor" | "24bit") => ansi::Colors::TrueColor,
                        _ => ansi::Colors::Ansi256,
                    },
                };
                let options = ansi::Options::new(theme)
                    .with_colors(colors)
                    .with_background(a.flag("background"));
                out.push_str(&h.to_ansi(&text, &options));
            }
            "html" | "inline" => {
                let options = html::Options::inline(theme).with_pre(pre).with_lines(lines);
                out.push_str(&h.to_html(&text, &options));
            }
            "classes" => out.push_str(&h.to_html(&text, &html_options(html::Options::scopes()))),
            "short" => out.push_str(&h.to_html(&text, &html_options(html::Options::short()))),
            "tokens" => out.push_str(&tokens(&mut h, &text)),
            other => {
                return Err(Failure::Usage(format!(
                    "no format {other:?}: ansi, html, classes, short, tokens or css"
                )));
            }
        }
        if format != "tokens" && !out.ends_with('\n') {
            out.push('\n');
        }
    }
    if a.flag("page") {
        let css = match format {
            "classes" => theme.css(&CssOptions::scopes()),
            "short" => theme.css(&CssOptions::short()),
            _ => String::new(),
        };
        out = format!("<!doctype html>\n<meta charset=\"utf-8\">\n<style>\n{css}</style>\n{out}");
    }
    Ok(out)
}

/// The theme `--theme` names: a built-in one (GitHub Dark by default), or
/// a VS Code theme file.
fn theme(a: &Matches) -> Result<Cow<'static, Theme>> {
    let name = a.value("theme").unwrap_or("github-dark-default");
    if let Some(t) = Theme::builtin(name) {
        return Ok(Cow::Borrowed(t));
    }
    if std::path::Path::new(name).exists() {
        return Theme::read(name)
            .map(Cow::Owned)
            .map_err(|e| Failure::Error(format!("{name}: {e}")));
    }
    Err(Failure::Error(format!(
        "no theme {name:?} (`forgo highlight --list` shows them)"
    )))
}

/// The language `--lang` names, else the file's, else its first line's,
/// else plain text.
fn language_of(a: &Matches, name: &str, text: &str) -> Result<&'static Language> {
    if let Some(lang) = a.value("lang") {
        return Language::find(lang).ok_or_else(|| {
            Failure::Error(format!(
                "no language {lang:?} (`forgo highlight --list` shows them)"
            ))
        });
    }
    let first = text.lines().next().unwrap_or("");
    Ok((name != "-")
        .then(|| Language::for_path(name))
        .flatten()
        .or_else(|| Language::for_first_line(first))
        .unwrap_or_else(Language::plain_text))
}

/// Each token on a line of its own: where it is, its text, its scopes.
fn tokens(h: &mut Highlighter<'_>, text: &str) -> String {
    struct Tokens {
        open: Vec<Scope>,
        line: usize,
        column: usize,
        out: String,
    }
    impl Render for Tokens {
        fn push(&mut self, scope: Scope) {
            self.open.push(scope);
        }
        fn pop(&mut self) {
            self.open.pop();
        }
        fn text(&mut self, text: &str) {
            for piece in text.split_inclusive('\n') {
                let shown = piece.trim_end_matches(['\n', '\r']);
                if !shown.is_empty() {
                    let scopes: Vec<&str> = self.open.iter().map(|s| s.as_str()).collect();
                    self.out.push_str(&format!(
                        "{}:{}\t{:?}\t{}\n",
                        self.line,
                        self.column,
                        shown,
                        scopes.join(" ")
                    ));
                }
                if piece.ends_with('\n') {
                    self.line += 1;
                    self.column = 1;
                } else {
                    self.column += piece.chars().count();
                }
            }
        }
    }
    let mut t = Tokens {
        open: Vec::new(),
        line: 1,
        column: 1,
        out: String::new(),
    };
    h.render(text, &mut t);
    t.out
}

fn list() -> String {
    let mut out = String::from("Languages (name: aliases and extensions):\n");
    for l in Language::all() {
        let mut names: Vec<String> = l.aliases().to_vec();
        names.extend(l.extensions().iter().cloned());
        out.push_str(&format!("  {}: {}\n", l.name(), names.join(", ")));
    }
    out.push_str("\nThemes:\n");
    for t in Theme::builtin_names() {
        out.push_str(&format!("  {t}\n"));
    }
    out
}

pub(crate) fn markdown(a: &Matches) -> Result<String> {
    let files: Vec<String> = a.value("file").map(str::to_string).into_iter().collect();
    let (_, text) = inputs(&files)?.remove(0);
    let parse = if a.flag("commonmark") {
        ParseOptions::commonmark()
    } else {
        ParseOptions::gfm()
    };
    let doc = Document::parse_with(&text, &parse);
    let options = if a.flag("safe") {
        HtmlOptions::safe()
    } else {
        HtmlOptions::default()
    };
    let theme = theme(a)?;
    let code = if a.flag("classes") {
        html::Options::scopes()
    } else {
        html::Options::inline(&theme)
    };
    let highlight = a.flag("highlight") || a.flag("classes");
    let body = if highlight {
        doc.to_html_with(&options.with_highlighter(&code))
    } else {
        doc.to_html_with(&options)
    };
    if !a.flag("page") {
        return Ok(body);
    }
    let css = if a.flag("classes") {
        theme.css(&CssOptions::scopes())
    } else {
        String::new()
    };
    Ok(format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<style>\n{css}</style>\n{body}"
    ))
}

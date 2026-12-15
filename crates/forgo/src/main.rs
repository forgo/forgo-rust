//! forgo: the forgo libraries on the command line.
//!
//! ```text
//! forgo highlight [FILE...] [--lang L] [--theme T] [--format F] ...
//! forgo markdown render [FILE] [--commonmark] [--safe]
//! ```

use forgo_lib_markdown::{Document, HtmlOptions, ParseOptions};
use forgo_lib_syntax_highlight::{
    CssOptions, Highlighter, Language, Render, Scope, Theme, ansi, html,
};
use std::borrow::Cow;
use std::io::{IsTerminal, Read, Write};
use std::process::ExitCode;

const USAGE: &str = "\
Usage:
  forgo highlight [FILE...] [OPTIONS]   Highlight code (standard input without FILE)
  forgo highlight --list                The languages and themes
  forgo markdown render [FILE] [OPTIONS]
  forgo --help | --version

Highlight options:
  -l, --lang NAME      The language (else from the file's name or first line)
  -t, --theme THEME    A built-in theme, or a VS Code theme file (github-dark-default)
  -f, --format FORMAT  ansi (the default for a terminal), html (inline styles,
                       the default otherwise), classes, short, tokens, css
      --colors DEPTH   truecolor, 256 or 16 (from COLORTERM by default)
      --background     Paint the theme's background (ANSI)
      --lines          Wrap each line in <span class=\"line\"> (HTML)
      --page           A whole HTML page, with the stylesheet it needs
      --no-pre         Leave out <pre><code> (HTML)

Markdown options:
      --highlight      Highlight code blocks (inline styles, from --theme)
      --classes        Highlight them with scope classes (--page adds the stylesheet)
      --page           A whole HTML page
  -t, --theme THEME    As for highlight
      --commonmark     CommonMark only (GitHub's extensions are on by default)
      --safe           Leave out raw HTML and unsafe links (for text from others)

NO_COLOR, when set, turns ANSI colours off.
";

enum Failure {
    /// A mistake on the command line: the usage follows.
    Usage(String),
    Error(String),
}

type Result<T> = std::result::Result<T, Failure>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(out) => match std::io::stdout().lock().write_all(out.as_bytes()) {
            // A reader that stopped early (`| head`) isn't an error.
            Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
                eprintln!("forgo: {e}");
                ExitCode::from(1)
            }
            _ => ExitCode::SUCCESS,
        },
        Err(Failure::Usage(m)) => {
            eprintln!("forgo: {m}\n\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Error(m)) => {
            eprintln!("forgo: {m}");
            ExitCode::from(1)
        }
    }
}

/// Runs a command: what it writes.
fn run(args: &[String]) -> Result<String> {
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => Ok(USAGE.to_string()),
        Some("-V" | "--version") => Ok(format!("forgo {}\n", env!("CARGO_PKG_VERSION"))),
        Some("highlight") => highlight(&args[1..]),
        Some("markdown") => match args.get(1).map(String::as_str) {
            Some("render") => markdown(&args[2..]),
            _ => Err(Failure::Usage(
                "markdown: the command is `markdown render`".into(),
            )),
        },
        Some(other) => Err(Failure::Usage(format!("no command {other:?}"))),
    }
}

/// The options and files of a command line.
struct Args {
    flags: Vec<(String, Option<String>)>,
    files: Vec<String>,
}

impl Args {
    /// Splits `args` into flags (those in `with_value` take the next
    /// argument) and files.
    fn parse(args: &[String], known: &[&str], with_value: &[&str]) -> Result<Args> {
        let mut flags = Vec::new();
        let mut files = Vec::new();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if a == "-" || !a.starts_with('-') {
                files.push(a.clone());
                continue;
            }
            let (name, inline) = match a.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (a.as_str(), None),
            };
            let name = match name {
                "-l" => "--lang",
                "-t" => "--theme",
                "-f" => "--format",
                n => n,
            };
            if with_value.contains(&name) {
                let value = match inline {
                    Some(v) => v,
                    None => it
                        .next()
                        .cloned()
                        .ok_or_else(|| Failure::Usage(format!("{name} needs a value")))?,
                };
                flags.push((name.to_string(), Some(value)));
            } else if known.contains(&name) && inline.is_none() {
                flags.push((name.to_string(), None));
            } else {
                return Err(Failure::Usage(format!("no option {a:?}")));
            }
        }
        Ok(Args { flags, files })
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.as_deref())
    }

    fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(n, _)| n == name)
    }
}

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

fn highlight(args: &[String]) -> Result<String> {
    let a = Args::parse(
        args,
        &["--list", "--background", "--lines", "--page", "--no-pre"],
        &["--lang", "--theme", "--format", "--colors"],
    )?;
    if a.has("--list") {
        return Ok(list());
    }
    let theme = theme(&a)?;
    let theme: &Theme = &theme;
    let terminal = std::io::stdout().is_terminal();
    let format = a
        .value("--format")
        .unwrap_or(if terminal { "ansi" } else { "html" });
    if format == "css" {
        return Ok(theme.css(&CssOptions::scopes()));
    }
    let mut out = String::new();
    for (name, text) in inputs(&a.files)? {
        let language = language_of(&a, &name, &text)?;
        let mut h = Highlighter::new(language);
        let (pre, lines) = (!a.has("--no-pre"), a.has("--lines"));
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
                let colors = match a.value("--colors") {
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
                    .with_background(a.has("--background"));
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
    if a.has("--page") {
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
fn theme(a: &Args) -> Result<Cow<'static, Theme>> {
    let name = a.value("--theme").unwrap_or("github-dark-default");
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
fn language_of(a: &Args, name: &str, text: &str) -> Result<&'static Language> {
    if let Some(lang) = a.value("--lang") {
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

fn markdown(args: &[String]) -> Result<String> {
    let a = Args::parse(
        args,
        &[
            "--commonmark",
            "--safe",
            "--highlight",
            "--classes",
            "--page",
        ],
        &["--theme"],
    )?;
    if a.files.len() > 1 {
        return Err(Failure::Usage("markdown render: one file at a time".into()));
    }
    let (_, text) = inputs(&a.files)?.remove(0);
    let parse = if a.has("--commonmark") {
        ParseOptions::commonmark()
    } else {
        ParseOptions::gfm()
    };
    let doc = Document::parse_with(&text, &parse);
    let options = if a.has("--safe") {
        HtmlOptions::safe()
    } else {
        HtmlOptions::default()
    };
    let theme = theme(&a)?;
    let code = if a.has("--classes") {
        html::Options::scopes()
    } else {
        html::Options::inline(&theme)
    };
    let highlight = a.has("--highlight") || a.has("--classes");
    let body = if highlight {
        doc.to_html_with(&options.with_highlighter(&code))
    } else {
        doc.to_html_with(&options)
    };
    if !a.has("--page") {
        return Ok(body);
    }
    let css = if a.has("--classes") {
        theme.css(&CssOptions::scopes())
    } else {
        String::new()
    };
    Ok(format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<style>\n{css}</style>\n{body}"
    ))
}

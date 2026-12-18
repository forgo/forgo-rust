//! [forgo_lib_syntax_highlight] in the browser: WebAssembly, and a
//! JavaScript wrapper (`js/`) over it.
//!
//! The functions here are the ones exported to JavaScript (with the `wasm`
//! feature, in camel case), callable from Rust too:
//!
//! ```
//! use forgo_lib_syntax_highlight_wasm as hl;
//!
//! let html = hl::highlight("[1, true]", "json", "classes", "", false, false).unwrap();
//! assert!(html.contains("<span class=\"hl-constant.language.json\">true</span>"));
//! ```
//!
//! Grammars beyond those compiled in are added at runtime with
//! [`add_grammar`] (the wrapper fetches them, and what they include, from
//! the minified `grammars/` of forgo_lib_languages). [`language`],
//! [`theme`] and [`RangeRender`] give other packages built on this one (as
//! forgo_lib_code_wasm, the editor's) the same languages, themes and
//! ranges.

// Our own code has no `unsafe`; what wasm-bindgen generates has.
#![cfg_attr(not(feature = "wasm"), forbid(unsafe_code))]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

#[cfg(feature = "wasm")]
pub mod js;

use forgo_lib_syntax_highlight::{
    Configuration, CssOptions, FontStyle, Grammars, Highlighter, Language, Render, Scope, Style,
    Theme, ansi, html,
};
use std::cell::RefCell;
use std::collections::HashMap;

/// Grammars added at runtime, and the names they were added under.
struct Added {
    grammars: Grammars,
    names: HashMap<String, String>,
    /// Each added grammar's language, made for the grammars as they were
    /// and kept for the program's life (documents hold them).
    languages: HashMap<String, &'static Language>,
    /// Configurations added, by scope.
    configurations: HashMap<String, Configuration>,
}

thread_local! {
    static ADDED: RefCell<Added> = RefCell::new(Added {
        grammars: Grammars::builtin(),
        names: HashMap::new(),
        languages: HashMap::new(),
        configurations: HashMap::new(),
    });
}

/// The language `name` names: a grammar added under that name or scope,
/// else a built-in language by name, alias or extension. An added
/// grammar's language is made once for the grammars added so far, and kept
/// for the program's life (adding a grammar makes it again; the one made
/// before stays, for the documents that hold it).
pub fn language(name: &str) -> Result<&'static Language, String> {
    let added = ADDED.with(|a| {
        let mut a = a.borrow_mut();
        let scope = a.names.get(name).cloned()?;
        if let Some(&language) = a.languages.get(&scope) {
            return Some(language);
        }
        let mut language = a.grammars.language(&scope)?;
        if let Some(c) = a.configurations.get(&scope) {
            language = language.with_configuration(c.clone());
        }
        let language: &'static Language = Box::leak(Box::new(language));
        a.languages.insert(scope, language);
        Some(language)
    });
    match added {
        Some(language) => Ok(language),
        None => Language::find(name)
            .ok_or_else(|| format!("no language named {name:?}: add its grammar first")),
    }
}

/// Runs `f` with the language `name` names (see [`language`]).
fn with_language<R>(name: &str, f: impl FnOnce(&Language) -> R) -> Result<R, String> {
    Ok(f(language(name)?))
}

/// The built-in theme `name` names (GitHub Dark Default if it's empty).
pub fn theme(name: &str) -> Result<&'static Theme, String> {
    let name = if name.is_empty() {
        "github-dark-default"
    } else {
        name
    };
    Theme::builtin(name).ok_or_else(|| format!("no built-in theme named {name:?}"))
}

/// Highlights `code` as `language`, as HTML or for a terminal.
///
/// `format` is `classes` (scope classes, for [`stylesheet`]), `short`
/// (Pygments' classes), `inline` (styles from `theme`, no stylesheet
/// needed) or `ansi`; `theme` is a built-in theme's name (GitHub Dark by
/// default), used by `inline` and `ansi`. `pre` wraps the HTML in
/// `<pre><code>`; `lines` wraps each line in `<span class="line">`.
pub fn highlight(
    code: &str,
    language: &str,
    format: &str,
    theme_name: &str,
    pre: bool,
    lines: bool,
) -> Result<String, String> {
    let options = match format {
        "classes" | "" => html::Options::scopes(),
        "short" => html::Options::short(),
        "inline" => html::Options::inline(theme(theme_name)?),
        "ansi" => {
            let options = ansi::Options::new(theme(theme_name)?);
            return with_language(language, |l| Highlighter::new(l).to_ansi(code, &options));
        }
        other => {
            return Err(format!(
                "no format {other:?}: classes, short, inline or ansi"
            ));
        }
    };
    let options = options.with_pre(pre).with_lines(lines);
    with_language(language, |l| Highlighter::new(l).to_html(code, &options))
}

/// A stylesheet for HTML with classes (`format` `classes` or `short`), as
/// `theme` colours it, its rules under `selector` (`.hl` by default).
pub fn stylesheet(theme_name: &str, format: &str, selector: &str) -> Result<String, String> {
    let options = match format {
        "classes" | "" => CssOptions::scopes(),
        "short" => CssOptions::short(),
        other => {
            return Err(format!(
                "no format {other:?} for a stylesheet: classes or short"
            ));
        }
    };
    let options = if selector.is_empty() {
        options
    } else {
        options.with_selector(selector)
    };
    Ok(theme(theme_name)?.css(&options))
}

/// The languages to highlight: the built-in ones, then the grammars
/// added, by scope.
pub fn languages() -> Vec<String> {
    let mut v: Vec<String> = Language::all().map(|l| l.name().to_string()).collect();
    ADDED.with(|a| {
        let a = a.borrow();
        let mut added: Vec<String> = a.names.values().cloned().collect();
        added.sort();
        added.dedup();
        v.extend(added);
    });
    v
}

/// A theme's default text and background colours (`#rrggbb`): for the
/// element around ranges, which style only what differs.
pub fn colors(theme_name: &str) -> Result<Vec<String>, String> {
    let style = theme(theme_name)?.default_style();
    Ok(vec![
        style.foreground.to_string(),
        style.background.to_string(),
    ])
}

/// The colours of an editor drawn with a built-in theme, as VS Code draws
/// it: pairs of a name and a colour (`#rrggbb` or `#rrggbbaa`), the
/// theme's or, where it sets none, VS Code's default for a light or dark
/// theme. Then `bracket.N` for the bracket colours in turn (those not
/// transparent).
pub fn editor_colors(theme_name: &str) -> Result<Vec<String>, String> {
    use forgo_lib_syntax_highlight::{Color, ThemeKind};
    let theme = theme(theme_name)?;
    let dark = matches!(theme.kind(), ThemeKind::Dark | ThemeKind::HighContrastDark);
    let hex = |c: Color| c.to_string();
    // VS Code's defaults (editorColorRegistry.ts), dark then light.
    let defaults: [(&str, &str, &str); 9] = [
        ("editorCursor.foreground", "#aeafad", "#000000"),
        ("editor.selectionBackground", "#264f78", "#add6ff"),
        ("editor.lineHighlightBackground", "#00000000", "#00000000"),
        ("editorLineNumber.foreground", "#858585", "#237893"),
        ("editorLineNumber.activeForeground", "#c6c6c6", "#0b216f"),
        ("editorBracketMatch.background", "#0064001a", "#0064001a"),
        ("editorBracketMatch.border", "#888888", "#b9b9b9"),
        (
            "editorBracketHighlight.unexpectedBracket.foreground",
            "#ff1212cc",
            "#ff1212cc",
        ),
        ("editorIndentGuide.background1", "#404040", "#d3d3d3"),
    ];
    let mut out = Vec::new();
    for (name, d, l) in defaults {
        out.push(name.to_string());
        out.push(
            theme
                .color(name)
                .map_or_else(|| (if dark { d } else { l }).to_string(), hex),
        );
    }
    let brackets: [(&str, &str); 6] = if dark {
        [
            ("1", "#ffd700"),
            ("2", "#da70d6"),
            ("3", "#179fff"),
            ("4", ""),
            ("5", ""),
            ("6", ""),
        ]
    } else {
        [
            ("1", "#0431fa"),
            ("2", "#319331"),
            ("3", "#7b3814"),
            ("4", ""),
            ("5", ""),
            ("6", ""),
        ]
    };
    let mut n = 0;
    for (i, d) in brackets {
        let color = theme
            .color(&format!("editorBracketHighlight.foreground{i}"))
            .map(hex)
            .unwrap_or_else(|| d.to_string());
        // Transparent ones aren't in the turn.
        if color.is_empty() || (color.len() == 9 && color.ends_with("00")) {
            continue;
        }
        out.push(format!("bracket.{n}"));
        out.push(color);
        n += 1;
    }
    Ok(out)
}

/// The built-in themes' names.
pub fn themes() -> Vec<String> {
    Theme::builtin_names().map(String::from).collect()
}

/// Adds a TextMate grammar (JSON, as VS Code's `.tmLanguage.json`), found
/// afterwards by its scope name and by each of `names`: its scope name.
pub fn add_grammar(json: &str, names: Vec<String>) -> Result<String, String> {
    ADDED.with(|a| {
        let mut a = a.borrow_mut();
        let scope = a.grammars.add_json(json).map_err(|e| e.to_string())?;
        // Languages made before hold the grammars as they were.
        a.languages.clear();
        a.names.insert(scope.clone(), scope.clone());
        for n in names {
            a.names.insert(n, scope.clone());
        }
        Ok(scope)
    })
}

/// Adds a language configuration (VS Code's `language-configuration.json`:
/// comments, brackets, pairs, on-enter rules) to the grammar added under
/// `name` (or its scope): documents made after it edit by it.
pub fn add_configuration(name: &str, json: &str) -> Result<(), String> {
    let configuration = Configuration::from_json(json).map_err(|e| e.to_string())?;
    ADDED.with(|a| {
        let mut a = a.borrow_mut();
        let scope = a
            .names
            .get(name)
            .cloned()
            .ok_or_else(|| format!("no grammar added as {name:?}: add it first"))?;
        a.configurations.insert(scope.clone(), configuration);
        // Made again, with it.
        a.languages.remove(&scope);
        Ok(())
    })
}

/// The grammars the grammar of `scope` includes, directly or through
/// others, that haven't been added: to fetch and add next.
pub fn missing(scope: &str) -> Vec<String> {
    ADDED.with(|a| a.borrow().grammars.missing(scope))
}

/// Ranges of `code` and their styles, for the CSS Custom Highlight API:
/// what [`ranges`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranges {
    /// Each range as three numbers: its start and end in UTF-16 code units
    /// (as the DOM counts), and its style's index in `names`.
    pub offsets: Vec<u32>,
    /// The highlight names, one per style: `hl-` and the style (the same
    /// style has the same name, whatever the code or theme).
    pub names: Vec<String>,
    /// A `::highlight()` rule for each name.
    pub css: String,
}

/// `code` highlighted as `language` with `theme`, as ranges for the CSS
/// Custom Highlight API. Text in the theme's default colours has no range.
/// The API styles colours and decorations, not italic or bold.
pub fn ranges(code: &str, language: &str, theme_name: &str) -> Result<Ranges, String> {
    let mut r = RangeRender::new(theme(theme_name)?);
    with_language(language, |l| Highlighter::new(l).render(code, &mut r))?;
    Ok(r.finish())
}

/// A [`Render`] that makes [`Ranges`]: what [`ranges`] uses, for text
/// rendered any other way (a document's lines).
pub struct RangeRender {
    theme: &'static Theme,
    default: Style,
    open: Vec<Scope>,
    /// Where the next text starts, in UTF-16 code units.
    at: u32,
    styles: HashMap<Style, u32>,
    out: Ranges,
}

impl RangeRender {
    /// Ranges in `theme`'s styles, from offset 0.
    pub fn new(theme: &'static Theme) -> RangeRender {
        RangeRender {
            theme,
            default: theme.default_style(),
            open: Vec::new(),
            at: 0,
            styles: HashMap::new(),
            out: Ranges {
                offsets: Vec::new(),
                names: Vec::new(),
                css: String::new(),
            },
        }
    }

    /// The ranges made.
    pub fn finish(self) -> Ranges {
        self.out
    }
}

impl Render for RangeRender {
    fn push(&mut self, scope: Scope) {
        self.open.push(scope);
    }

    fn pop(&mut self) {
        self.open.pop();
    }

    fn text(&mut self, text: &str) {
        let start = self.at;
        self.at += text.encode_utf16().count() as u32;
        let style = self.theme.style(&self.open);
        if style.foreground == self.default.foreground
            && style.background == self.default.background
            && style.font_style.is_empty()
        {
            return;
        }
        let index = match self.styles.get(&style) {
            Some(&i) => i,
            None => {
                let i = self.out.names.len() as u32;
                let name = highlight_name(&style);
                self.out.css.push_str(&highlight_rule(&name, &style));
                self.out.names.push(name);
                self.styles.insert(style, i);
                i
            }
        };
        // Joined to the range before when that ends here in the same
        // style.
        let o = &mut self.out.offsets;
        if o.len() >= 3 && o[o.len() - 2] == start && o[o.len() - 1] == index {
            let n = o.len();
            o[n - 2] = self.at;
        } else {
            o.extend([start, self.at, index]);
        }
    }
}

/// `hl-` and the style: its colours as hex, `u` and `s` for the
/// decorations.
fn highlight_name(style: &Style) -> String {
    let hex =
        |c: forgo_lib_syntax_highlight::Color| c.to_string().trim_start_matches('#').to_string();
    let mut name = format!("hl-{}", hex(style.foreground));
    if style.background.a != 0 {
        name.push_str(&format!("-on-{}", hex(style.background)));
    }
    if style.font_style.contains(FontStyle::UNDERLINE) {
        name.push_str("-u");
    }
    if style.font_style.contains(FontStyle::STRIKETHROUGH) {
        name.push_str("-s");
    }
    name
}

fn highlight_rule(name: &str, style: &Style) -> String {
    let mut rule = format!("::highlight({name}){{color:{}", style.foreground);
    if style.background.a != 0 {
        rule.push_str(&format!(";background-color:{}", style.background));
    }
    let mut lines = Vec::new();
    if style.font_style.contains(FontStyle::UNDERLINE) {
        lines.push("underline");
    }
    if style.font_style.contains(FontStyle::STRIKETHROUGH) {
        lines.push("line-through");
    }
    if !lines.is_empty() {
        rule.push_str(&format!(";text-decoration:{}", lines.join(" ")));
    }
    rule.push_str("}\n");
    rule
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_in_each_format() {
        let code = "fn main() {}";
        let classes = highlight(code, "rust", "classes", "", true, false).unwrap();
        assert!(classes.starts_with("<pre class=\"hl\"><code><span class=\"hl-source.rust\">"));
        let short = highlight(code, "rs", "short", "", false, false).unwrap();
        assert!(short.contains("<span class=\"k\">fn</span>"), "{short}");
        let inline = highlight(code, "rust", "inline", "one-dark-pro", false, false).unwrap();
        assert!(inline.contains("style=\"color:#"), "{inline}");
        let ansi = highlight(code, "rust", "ansi", "solarized-dark", false, false).unwrap();
        assert!(ansi.contains("\u{1b}["));
        assert!(highlight(code, "cobol", "classes", "", false, false).is_err());
        assert!(highlight(code, "rust", "pdf", "", false, false).is_err());
        assert!(highlight(code, "rust", "inline", "no-such-theme", false, false).is_err());
    }

    #[test]
    fn stylesheets() {
        let css = stylesheet("github-light-default", "classes", "").unwrap();
        assert!(css.starts_with(".hl{"));
        let css = stylesheet("github-light-default", "short", ".light .hl").unwrap();
        assert!(css.starts_with(".light .hl{"));
    }

    #[test]
    fn grammars_added_at_runtime() {
        let toml = r#"{
            "scopeName": "source.demo-toml",
            "patterns": [
                { "match": "^\\w+", "name": "variable.other.key.toml" },
                { "include": "source.demo-strings" }
            ]
        }"#;
        assert!(highlight("a = 1", "toml", "classes", "", false, false).is_err());
        let scope = add_grammar(toml, vec!["toml".into()]).unwrap();
        assert_eq!(scope, "source.demo-toml");
        assert_eq!(missing("source.demo-toml"), ["source.demo-strings"]);
        let html = highlight("a = 1", "toml", "classes", "", false, false).unwrap();
        assert!(
            html.contains("<span class=\"hl-variable.other.key.toml\">a</span>"),
            "{html}"
        );
        add_grammar(
            r#"{ "scopeName": "source.demo-strings", "patterns": [{ "match": "\\d+", "name": "constant.numeric.toml" }] }"#,
            vec![],
        )
        .unwrap();
        assert!(missing("source.demo-toml").is_empty());
        let html = highlight("a = 1", "toml", "classes", "", false, false).unwrap();
        assert!(
            html.contains("<span class=\"hl-constant.numeric.toml\">1</span>"),
            "{html}"
        );
        assert!(languages().contains(&"source.demo-toml".to_string()));
        assert!(add_grammar("[1]", vec![]).is_err());
    }

    #[test]
    fn configurations_added_at_runtime() {
        add_grammar(
            r#"{ "scopeName": "source.conf-demo", "patterns": [] }"#,
            vec!["conf-demo".into()],
        )
        .unwrap();
        assert!(add_configuration("no-such", "{}").is_err());
        add_configuration(
            "conf-demo",
            r##"{ "brackets": [["{", "}"]], "comments": { "lineComment": "#" } }"##,
        )
        .unwrap();
        let c = language("conf-demo").unwrap().configuration().unwrap();
        assert_eq!(c.line_comment(), Some("#"));
        assert_eq!(c.brackets(), &[("{".to_string(), "}".to_string())]);
    }

    #[test]
    fn ranges_count_utf16() {
        let r = ranges("[\"é😀\", true]", "json", "github-dark-default").unwrap();
        assert_eq!(r.offsets.len() % 3, 0);
        // `true` starts after `["é😀", ` (1 + 1 + 1 + 2 + 1 + 2 code units).
        let trues: Vec<_> = r.offsets.chunks(3).filter(|c| c[0] == 8).collect();
        assert_eq!(trues.len(), 1, "{r:?}");
        assert_eq!(trues[0][1], 12);
        assert!(r.css.contains("::highlight(hl-"));
        assert_eq!(r.names.len(), r.css.lines().count());
        // The same style, the same name.
        let again = ranges("true", "json", "github-dark-default").unwrap();
        assert!(r.names.contains(&again.names[0]));
    }

    #[test]
    fn editor_colors_with_defaults() {
        let get = |theme: &str| {
            let v = editor_colors(theme).unwrap();
            v.chunks(2)
                .map(|c| (c[0].clone(), c[1].clone()))
                .collect::<HashMap<_, _>>()
        };
        let dark = get("github-dark-default");
        assert_eq!(dark["editorCursor.foreground"], "#2f81f7");
        // GitHub Dark sets no selection colour: VS Code's dark default.
        assert_eq!(dark["editor.selectionBackground"], "#264f78");
        assert_eq!(dark["bracket.0"], "#79c0ff");
        assert!(dark.contains_key("bracket.5"));
        // Solarized Light sets no bracket colours: VS Code's three.
        let light = get("solarized-light");
        assert_eq!(light["bracket.0"], "#0431fa");
        assert!(!light.contains_key("bracket.3"));
    }

    #[test]
    fn lists() {
        assert!(languages().contains(&"rust".to_string()));
        assert!(themes().contains(&"github-dark-default".to_string()));
        assert_eq!(
            colors("github-dark-default").unwrap(),
            ["#e6edf3", "#0d1117"]
        );
    }
}

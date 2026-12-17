//! Reading VS Code colour themes: the JSON, as VS Code's
//! `_loadColorTheme` and `ColorThemeData.tokenColors` read it, then each
//! rule as vscode-textmate's `parseTheme` reads it.

use super::{Parsed, Theme, ThemeKind};
use crate::error::{Error, ErrorKind, Result};
use crate::style::{Color, FontStyle};
use forgo_lib_json::{Document, ParseOptions, Value};
use std::path::Path;

/// A theme as its JSON has it: the built-in themes are stored this way.
#[cfg(feature = "themes")]
pub(crate) struct RawTheme<'a> {
    pub(crate) name: &'a str,
    #[allow(dead_code)]
    pub(crate) display_name: &'a str,
    /// `uiTheme` (`vs`, `vs-dark`, `hc-black`, `hc-light`) or `type`.
    pub(crate) kind: Option<&'a str>,
    /// `colors["editor.foreground"]`.
    pub(crate) foreground: Option<&'a str>,
    /// `colors["editor.background"]`.
    pub(crate) background: Option<&'a str>,
    /// The editor's colours (`colors["editor…"]`), by name.
    pub(crate) colors: &'a [(&'a str, &'a str)],
    /// `tokenColors`.
    pub(crate) rules: &'a [RawRule<'a>],
}

/// One `tokenColors` entry: its scope, and the settings VS Code reads
/// (strings only).
#[cfg(feature = "themes")]
pub(crate) struct RawRule<'a> {
    pub(crate) scope: RawScope<'a>,
    pub(crate) foreground: Option<&'a str>,
    pub(crate) background: Option<&'a str>,
    pub(crate) font_style: Option<&'a str>,
}

/// A rule's `scope`: absent, a string (a comma-separated list), or a list.
#[cfg(feature = "themes")]
pub(crate) enum RawScope<'a> {
    None,
    One(&'a str),
    List(&'a [&'a str]),
}

/// A theme being read, merged over its `include`s.
#[derive(Default)]
struct Loaded {
    name: Option<String>,
    kind: Option<String>,
    foreground: Option<Setting>,
    background: Option<Setting>,
    /// Every colour in `colors`, a later one (an including theme's) over
    /// an earlier.
    colors: Vec<(String, Color)>,
    rules: Vec<Entry>,
}

/// An editor colour, as the theme sets it.
#[derive(Clone)]
enum Setting {
    Color(Color),
    /// `"default"`: as if unset (a later file can undo an included one).
    Default,
}

/// A `tokenColors` entry, owned.
struct Entry {
    scope: EntryScope,
    foreground: Option<String>,
    background: Option<String>,
    font_style: Option<String>,
}

enum EntryScope {
    None,
    One(String),
    List(Vec<String>),
    /// Any other value: a rule for every scope (vscode-textmate reads a
    /// scope that is neither a string nor a list as the empty one).
    Other,
}

impl EntryScope {
    /// JavaScript's truthiness, which VS Code tests rules for: a missing or
    /// empty string scope makes the rule a default one, which is dropped.
    fn truthy(&self) -> bool {
        match self {
            EntryScope::None => false,
            EntryScope::One(s) => !s.is_empty(),
            EntryScope::List(_) | EntryScope::Other => true,
        }
    }
}

/// VS Code's `Color.fromHex`: an invalid colour is red.
fn editor_color(s: &str) -> Setting {
    if s == "default" {
        return Setting::Default;
    }
    Setting::Color(Color::from_hex(s).unwrap_or(Color::rgb(0xff, 0, 0)))
}

const MAX_INCLUDES: usize = 16;

/// Loads a theme; `kind` (VS Code's `uiTheme`) over its JSON's `type`.
pub(crate) fn load(
    json: &str,
    include: &mut dyn FnMut(&str) -> Result<String>,
    kind: Option<ThemeKind>,
) -> Result<Theme> {
    let mut loaded = Loaded::default();
    load_into(json, include, &mut loaded, 0)?;
    Ok(finish(loaded, kind))
}

/// Reads a theme file's text, following `include`s from `dir`.
pub(crate) fn read(json: &str, dir: &Path, kind: Option<ThemeKind>) -> Result<Theme> {
    load(
        json,
        &mut |path| {
            let file = dir.join(path);
            std::fs::read_to_string(&file).map_err(|e| Error::io(e, &file))
        },
        kind,
    )
}

fn type_name(v: &Value<'_>) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

fn load_into(
    json: &str,
    include: &mut dyn FnMut(&str) -> Result<String>,
    out: &mut Loaded,
    depth: usize,
) -> Result<()> {
    let doc = Document::parse_with(json, &ParseOptions::jsonc()).map_err(Error::json)?;
    let root = doc.root();
    let Some(theme) = root.as_object() else {
        return Err(Error::new(
            ErrorKind::Theme,
            format!("a theme is a JSON object, not {}", type_name(&root)),
        ));
    };
    if let Some(path) = theme.get("include").and_then(|v| v.as_str())
        && !path.is_empty()
    {
        if depth >= MAX_INCLUDES {
            return Err(Error::new(
                ErrorKind::Theme,
                format!("themes include each other more than {MAX_INCLUDES} deep (a cycle?)"),
            ));
        }
        let text = include(path)?;
        load_into(&text, include, out, depth + 1).map_err(|e| e.with_file(path))?;
    }
    // The file's own name and type, over an included one's.
    if let Some(name) = theme.get("name").and_then(|v| v.as_str()) {
        out.name = Some(name.to_string());
    }
    if let Some(kind) = theme.get("type").and_then(|v| v.as_str()) {
        out.kind = Some(kind.to_string());
    }

    // TextMate's form: a `settings` array, whose scopeless entry has the
    // editor's colours. Nothing else in the file is read.
    if let Some(settings) = theme.get("settings").and_then(|v| v.as_array()) {
        for v in settings.iter() {
            // An entry without settings gets empty ones here.
            let Some(rule) = entry(&v, true) else {
                continue;
            };
            if !rule.scope.truthy() {
                if let Some(c) = &rule.foreground {
                    out.foreground = Some(editor_color(c));
                }
                if let Some(c) = &rule.background {
                    out.background = Some(editor_color(c));
                }
            }
            out.rules.push(rule);
        }
        return Ok(());
    }

    match theme.get("colors") {
        None | Some(Value::Null) => {}
        // An array is an object to JavaScript, with no colours in it.
        Some(Value::Array(_)) => {}
        Some(Value::Object(colors)) => {
            for (key, v) in colors.iter() {
                if let Some(Setting::Color(c)) = v.as_str().map(editor_color) {
                    out.colors.retain(|(k, _)| k != key);
                    out.colors.push((key.to_string(), c));
                }
                let slot = match key {
                    "editor.foreground" => &mut out.foreground,
                    "editor.background" => &mut out.background,
                    _ => continue,
                };
                if let Some(s) = v.as_str() {
                    *slot = Some(editor_color(s));
                }
            }
        }
        Some(Value::Bool(false)) | Some(Value::String("")) => {}
        Some(other) if is_falsy_number(&other) => {}
        Some(other) => {
            return Err(Error::new(
                ErrorKind::Theme,
                format!("`colors` is {}, not an object", type_name(&other)),
            ));
        }
    }

    match theme.get("tokenColors") {
        None | Some(Value::Null) | Some(Value::Bool(false)) | Some(Value::String("")) => {}
        Some(other) if is_falsy_number(&other) => {}
        Some(Value::Array(rules)) => {
            out.rules
                .extend(rules.iter().filter_map(|v| entry(&v, false)));
        }
        Some(Value::String(path)) => {
            return Err(Error::new(
                ErrorKind::Theme,
                format!(
                    "`tokenColors` names a TextMate theme file (`{path}`); only JSON themes are read"
                ),
            ));
        }
        Some(other) => {
            return Err(Error::new(
                ErrorKind::Theme,
                format!(
                    "`tokenColors` is {}, not an array of rules",
                    type_name(&other)
                ),
            ));
        }
    }
    Ok(())
}

/// Zero, which JavaScript tests as false.
fn is_falsy_number(v: &Value<'_>) -> bool {
    matches!(v, Value::Number(n) if n.as_f64() == 0.0)
}

/// A rule entry. VS Code reads only string settings. In `tokenColors`, an
/// entry whose `settings` is missing (or false, in JavaScript's sense) is
/// skipped (`None`); in a TextMate `settings` array it gets empty ones.
fn entry(v: &Value<'_>, textmate: bool) -> Option<Entry> {
    let o = v.as_object()?;
    let settings = o.get("settings").unwrap_or(Value::Null);
    let falsy = matches!(
        settings,
        Value::Null | Value::Bool(false) | Value::String("")
    ) || is_falsy_number(&settings);
    if falsy && !textmate {
        return None;
    }
    // A truthy `settings` that isn't an object (an array, a string) has
    // no fields to read.
    let s = settings.as_object();
    let text = |key: &str| {
        s.and_then(|s| s.get(key))
            .and_then(|v| v.as_str())
            .map(str::to_string)
    };
    let scope = match o.get("scope") {
        Some(Value::String(s)) if !s.is_empty() => EntryScope::One(s.to_string()),
        Some(Value::Array(a)) => EntryScope::List(
            // A non-string element can't be matched; JavaScript would
            // fail on it, so it's dropped.
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
        ),
        None | Some(Value::Null) | Some(Value::Bool(false)) | Some(Value::String("")) => {
            EntryScope::None
        }
        Some(n) if is_falsy_number(&n) => EntryScope::None,
        Some(_) => EntryScope::Other,
    };
    Some(Entry {
        scope,
        foreground: text("foreground"),
        background: text("background"),
        font_style: text("fontStyle"),
    })
}

/// A theme from the built-in data.
#[cfg(feature = "themes")]
pub(crate) fn from_raw(raw: &RawTheme<'_>) -> Theme {
    let owned = |s: Option<&str>| s.map(str::to_string);
    let loaded = Loaded {
        name: Some(raw.name.to_string()),
        kind: owned(raw.kind),
        foreground: raw.foreground.map(editor_color),
        background: raw.background.map(editor_color),
        colors: raw
            .colors
            .iter()
            .filter_map(|(k, v)| match editor_color(v) {
                Setting::Color(c) => Some((k.to_string(), c)),
                Setting::Default => None,
            })
            .collect(),
        rules: raw
            .rules
            .iter()
            .map(|r| Entry {
                scope: match r.scope {
                    RawScope::None => EntryScope::None,
                    RawScope::One(s) => EntryScope::One(s.to_string()),
                    RawScope::List(l) => {
                        EntryScope::List(l.iter().map(|s| s.to_string()).collect())
                    }
                },
                foreground: owned(r.foreground),
                background: owned(r.background),
                font_style: owned(r.font_style),
            })
            .collect(),
    };
    finish(loaded, None)
}

fn kind_of(kind: Option<&str>, background: Option<Color>) -> ThemeKind {
    match kind {
        Some("vs" | "light") => ThemeKind::Light,
        Some("vs-dark" | "dark") => ThemeKind::Dark,
        Some("hc-black" | "hc" | "hcDark" | "hc-dark" | "hc_black") => ThemeKind::HighContrastDark,
        Some("hc-light" | "hcLight" | "hc_light") => ThemeKind::HighContrastLight,
        // Unknown or missing: by the background, else dark (VS Code's
        // default).
        _ => match background {
            Some(c) if c.luminance() > 0.5 => ThemeKind::Light,
            _ => ThemeKind::Dark,
        },
    }
}

/// VS Code's default editor colours, by kind (`editorColors.ts`).
fn default_colors(kind: ThemeKind) -> (Color, Color) {
    match kind {
        ThemeKind::Light => (Color::rgb(0x33, 0x33, 0x33), Color::rgb(0xff, 0xff, 0xff)),
        ThemeKind::Dark => (Color::rgb(0xbb, 0xbb, 0xbb), Color::rgb(0x1e, 0x1e, 0x1e)),
        ThemeKind::HighContrastDark => (Color::rgb(0xff, 0xff, 0xff), Color::rgb(0, 0, 0)),
        ThemeKind::HighContrastLight => {
            (Color::rgb(0x29, 0x29, 0x29), Color::rgb(0xff, 0xff, 0xff))
        }
    }
}

/// The rules VS Code adds for log files' tokens, unless a theme sets them
/// (`defaultThemeColors` in `colorThemeData.ts`).
fn default_rules(kind: ThemeKind) -> [(&'static str, &'static str); 4] {
    let (info, warn, error, debug) = match kind {
        ThemeKind::Light | ThemeKind::HighContrastLight => {
            ("#316bcd", "#cd9731", "#cd3131", "#800080")
        }
        ThemeKind::Dark => ("#6796e6", "#cd9731", "#f44747", "#b267e6"),
        ThemeKind::HighContrastDark => ("#6796e6", "#008000", "#FF0000", "#b267e6"),
    };
    [
        ("token.info-token", info),
        ("token.warn-token", warn),
        ("token.error-token", error),
        ("token.debug-token", debug),
    ]
}

/// JavaScript's `trim`: white space and line terminators, which include
/// U+FEFF but not U+0085.
fn js_trim(s: &str) -> &str {
    let ws = |c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}';
    s.trim_matches(ws)
}

fn finish(loaded: Loaded, kind: Option<ThemeKind>) -> Theme {
    let set = |s: &Option<Setting>| match s {
        Some(Setting::Color(c)) => Some(*c),
        _ => None,
    };
    let (fg, bg) = (set(&loaded.foreground), set(&loaded.background));
    let kind = kind.unwrap_or_else(|| kind_of(loaded.kind.as_deref(), bg));
    let (default_fg, default_bg) = default_colors(kind);

    let mut parsed = Vec::new();
    // The first rule: the editor's colours.
    parsed.push(Parsed {
        scope: String::new(),
        parents: None,
        index: 0,
        font_style: None,
        foreground: Some(fg.unwrap_or(default_fg)),
        background: Some(bg.unwrap_or(default_bg)),
    });
    let mut index = 1;
    let mut has_log_rules = false;
    for rule in &loaded.rules {
        if !rule.scope.truthy() {
            continue;
        }
        if matches!(&rule.scope, EntryScope::One(s) if s == "token.info-token") {
            has_log_rules = true;
        }
        parse_rule(rule, index, &mut parsed);
        index += 1;
    }
    if !has_log_rules {
        for (scope, color) in default_rules(kind) {
            let rule = Entry {
                scope: EntryScope::One(scope.to_string()),
                foreground: Some(color.to_string()),
                background: None,
                font_style: None,
            };
            parse_rule(&rule, index, &mut parsed);
            index += 1;
        }
    }
    let mut theme = Theme::build(loaded.name.unwrap_or_default(), kind, parsed);
    let mut colors = loaded.colors;
    colors.sort_by(|a, b| a.0.cmp(&b.0));
    theme.colors = colors
        .into_iter()
        .map(|(k, c)| (k.into_boxed_str(), c))
        .collect();
    theme
}

/// vscode-textmate's `parseTheme`, for one rule: a rule per scope
/// selector, each with its parent scopes.
fn parse_rule(rule: &Entry, index: usize, out: &mut Vec<Parsed>) {
    // VS Code normalizes colours and drops invalid ones; vscode-textmate
    // then checks them again. Both accept the same four forms.
    let color = |s: &Option<String>| s.as_deref().and_then(Color::from_hex);
    let foreground = color(&rule.foreground);
    let background = color(&rule.background);
    let font_style = rule.font_style.as_deref().map(FontStyle::parse);
    let selectors: Vec<&str> = match &rule.scope {
        EntryScope::One(s) => s.trim_matches(',').split(',').collect(),
        EntryScope::List(l) => l.iter().map(String::as_str).collect(),
        EntryScope::None | EntryScope::Other => vec![""],
    };
    for selector in selectors {
        let mut segments: Vec<&str> = js_trim(selector).split(' ').collect();
        let scope = segments.pop().unwrap_or("").to_string();
        let parents =
            (!segments.is_empty()).then(|| segments.iter().rev().map(|s| s.to_string()).collect());
        out.push(Parsed {
            scope,
            parents,
            index,
            font_style,
            foreground,
            background,
        });
    }
}

/// vscode-textmate's `Theme.createFromRawTheme`, without VS Code's layer
/// around it (no rule from the editor's colours, none for logs): for the
/// tests ported from vscode-textmate. `json` is the `settings` array.
#[cfg(test)]
pub(crate) fn from_textmate_rules(json: &str) -> Theme {
    let doc = Document::parse_with(json, &ParseOptions::jsonc()).unwrap();
    let mut parsed = Vec::new();
    let rules = doc.root().as_array().unwrap();
    for (i, v) in rules.iter().enumerate() {
        // `parseTheme` skips an entry without settings, keeping the index.
        if let Some(e) = entry(&v, false) {
            parse_rule(&e, i, &mut parsed);
        }
    }
    Theme::build(String::new(), ThemeKind::Dark, parsed)
}

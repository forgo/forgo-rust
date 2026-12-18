//! VS Code's colorize tests (`extensions/vscode-colorize-tests`, fetched by
//! forgo_lib_languages' `scripts/fetch-vscode.sh`): each fixture tokenized with VS Code's
//! grammars, set up as VS Code sets them up (languages, injections), and
//! compared with the tokens VS Code records for it, scope by scope.

use super::{RawGrammar, Registry, Stack, Tokenizer, scope_names, vscode_tokens};
use forgo_lib_json::{Document, ParseOptions, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn data_dir() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../forgo_lib_languages/vscode-data");
    if dir.join(".pinned-commit").exists() {
        return Some(dir);
    }
    assert!(
        std::env::var_os("VSCODE_DATA_REQUIRED").is_none(),
        "vscode-data/ is missing: run crates/forgo_lib_languages/scripts/fetch-vscode.sh"
    );
    eprintln!(
        "skipped: run crates/forgo_lib_languages/scripts/fetch-vscode.sh for VS Code's colorize tests"
    );
    None
}

fn read_json(path: &Path) -> Document {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Document::parse_with(&text, &ParseOptions::jsonc())
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[derive(Default, Debug)]
struct LanguageInfo {
    extensions: Vec<String>,
    filenames: Vec<String>,
    patterns: Vec<String>,
    first_line: Option<String>,
}

/// VS Code's built-in extensions, as the colorize tests see them: the
/// grammars and injections, the languages and the grammar of each.
pub(crate) struct Setup {
    pub(crate) registry: Registry,
    languages: BTreeMap<String, LanguageInfo>,
    grammar_of: BTreeMap<String, String>,
}

pub(crate) fn setup(dir: &Path) -> Setup {
    let mut registry = Registry::default();
    let mut languages: BTreeMap<String, LanguageInfo> = BTreeMap::new();
    let mut grammar_of = BTreeMap::new();
    let mut manifests: Vec<PathBuf> = std::fs::read_dir(dir.join("extensions"))
        .unwrap()
        .filter_map(|e| Some(e.ok()?.path().join("package.json")))
        .filter(|p| p.exists())
        .collect();
    manifests.sort();
    for manifest in manifests {
        let ext_dir = manifest.parent().unwrap().to_path_buf();
        let doc = read_json(&manifest);
        let Some(contributes) = doc.root().as_object().and_then(|o| o.get("contributes")) else {
            continue;
        };
        let Some(contributes) = contributes.as_object() else {
            continue;
        };
        if let Some(grammars) = contributes.get("grammars").and_then(|v| v.as_array()) {
            for g in grammars.iter() {
                let Some(g) = g.as_object() else { continue };
                let s = |k: &str| g.get(k).and_then(|v| v.as_str());
                let (Some(scope), Some(path)) = (s("scopeName"), s("path")) else {
                    continue;
                };
                let file = ext_dir.join(path);
                let Ok(text) = std::fs::read_to_string(&file) else {
                    continue;
                };
                let raw = if path.ends_with(".json") {
                    RawGrammar::from_json(&text)
                } else {
                    RawGrammar::from_plist(&text)
                };
                let raw = raw.unwrap_or_else(|e| panic!("{}: {e:?}", file.display()));
                registry.add(raw);
                if let Some(Value::Array(targets)) = g.get("injectTo") {
                    for t in targets.iter() {
                        if let Some(t) = t.as_str() {
                            registry.inject(t, scope);
                        }
                    }
                }
                if let Some(lang) = s("language") {
                    grammar_of.insert(lang.to_string(), scope.to_string());
                }
            }
        }
        if let Some(langs) = contributes.get("languages").and_then(|v| v.as_array()) {
            for l in langs.iter() {
                let Some(l) = l.as_object() else { continue };
                let Some(id) = l.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let info = languages.entry(id.to_string()).or_default();
                let list = |k: &str| -> Vec<String> {
                    l.get(k)
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|v| v.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default()
                };
                info.extensions.extend(list("extensions"));
                info.filenames.extend(list("filenames"));
                info.patterns.extend(list("filenamePatterns"));
                if let Some(f) = l.get("firstLine").and_then(|v| v.as_str()) {
                    info.first_line = Some(f.to_string());
                }
            }
        }
    }
    Setup {
        registry,
        languages,
        grammar_of,
    }
}

/// A glob with `*` and `?`, ignoring case.
fn glob(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    fn go(p: &[char], n: &[char]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some('*') => (0..=n.len()).any(|i| go(&p[1..], &n[i..])),
            Some('?') => !n.is_empty() && go(&p[1..], &n[1..]),
            Some(c) => n.first() == Some(c) && go(&p[1..], &n[1..]),
        }
    }
    go(&p, &n)
}

impl Setup {
    /// VS Code's guess of a file's language: its name, then a pattern, then
    /// the longest extension, then the first line.
    fn language(&self, name: &str, first_line: &str) -> Option<&str> {
        let lower = name.to_lowercase();
        for (id, l) in &self.languages {
            if l.filenames.iter().any(|f| f.to_lowercase() == lower) {
                return Some(id);
            }
        }
        for (id, l) in &self.languages {
            if l.patterns.iter().any(|p| glob(p, name)) {
                return Some(id);
            }
        }
        let mut best: Option<(&str, usize)> = None;
        for (id, l) in &self.languages {
            for e in &l.extensions {
                if lower.ends_with(&e.to_lowercase()) && best.is_none_or(|(_, len)| e.len() > len) {
                    best = Some((id, e.len()));
                }
            }
        }
        if let Some((id, _)) = best {
            return Some(id);
        }
        for (id, l) in &self.languages {
            if let Some(f) = &l.first_line
                && let Ok(re) = crate::regex::Regex::new(f)
                && re
                    .search(first_line, 0, &mut crate::regex::Cache::default())
                    .ok()
                    .flatten()
                    .is_some()
            {
                return Some(id);
            }
        }
        None
    }
}

/// `splitLines`.
fn split_lines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\r' || b[i] == b'\n' {
            out.push(&s[start..i]);
            i += if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') {
                2
            } else {
                1
            };
            start = i;
        } else {
            i += 1;
        }
    }
    out.push(&s[start..]);
    out
}

/// A fixture's tokens as the colorize test records them: (text, scopes).
fn tokens_of(grammar: &super::Grammar, content: &str) -> Vec<(String, String, Vec<crate::Scope>)> {
    let mut tokenizer = Tokenizer::new(grammar);
    let mut state: Option<Stack> = None;
    let mut out: Vec<(String, String, Vec<crate::Scope>)> = Vec::new();
    for line in split_lines(content) {
        let (tokens, stack) = tokenizer.tokenize_line(line, state.as_ref());
        let tokens = vscode_tokens(tokens, &stack, line.len() + 1);
        let mut last: Option<String> = None;
        for t in tokens {
            let s = t.start.min(line.len());
            let e = t.end.min(line.len());
            let text = &line[s..e.max(s)];
            let list = scope_names(&t.scopes);
            let names: Vec<&str> = list.iter().map(|s| s.as_str()).collect();
            let scopes = names.join(" ");
            if last.as_deref() == Some(scopes.as_str()) {
                if let Some(l) = out.last_mut() {
                    l.0.push_str(text);
                }
            } else {
                last = Some(scopes.clone());
                out.push((text.to_string(), scopes, list));
            }
        }
        state = Some(stack);
    }
    out.retain(|(c, _, _)| !c.is_empty());
    out
}

#[test]
fn colorize_fixtures() {
    let Some(dir) = data_dir() else { return };
    let setup = setup(&dir);
    let tests = dir.join("extensions/vscode-colorize-tests/test");
    let mut names: Vec<String> = std::fs::read_dir(tests.join("colorize-fixtures"))
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    let mut failures = Vec::new();
    let mut passed = 0;
    // One grammar per language, as VS Code keeps them.
    let mut grammars: BTreeMap<String, super::Grammar> = BTreeMap::new();
    // VS Code's default themes, by the names the results use, each read
    // as its extension contributes it.
    let theme_dir = dir.join("extensions/theme-defaults/themes");
    let mut themes = BTreeMap::new();
    for (key, kind) in [
        ("dark_plus", crate::ThemeKind::Dark),
        ("light_plus", crate::ThemeKind::Light),
        ("dark_vs", crate::ThemeKind::Dark),
        ("light_vs", crate::ThemeKind::Light),
        ("hc_black", crate::ThemeKind::HighContrastDark),
        ("hc_light", crate::ThemeKind::HighContrastLight),
        ("dark_modern", crate::ThemeKind::Dark),
        ("light_modern", crate::ThemeKind::Light),
        ("2026-dark", crate::ThemeKind::Dark),
        ("2026-light", crate::ThemeKind::Light),
    ] {
        let t = crate::Theme::read_as(theme_dir.join(format!("{key}.json")), kind).unwrap();
        themes.insert(key, t);
    }
    let mut missing_themes = std::collections::BTreeSet::new();
    let mut checked_colors = 0usize;
    let mut color_failures: Vec<String> = Vec::new();
    for name in &names {
        let content = std::fs::read_to_string(tests.join("colorize-fixtures").join(name)).unwrap();
        let first = split_lines(&content)[0];
        let Some(lang) = setup.language(name, first) else {
            failures.push(format!("{name}: no language"));
            continue;
        };
        let Some(scope) = setup.grammar_of.get(lang) else {
            failures.push(format!("{name}: no grammar for {lang}"));
            continue;
        };
        let result_name = format!("{}.json", name.replacen('.', "_", 1));
        let expected = read_json(&tests.join("colorize-results").join(&result_name));
        let mut colors: Vec<Vec<(String, String)>> = Vec::new();
        let expected: Vec<(String, String)> = expected
            .root()
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                let o = t.as_object().unwrap();
                // Each theme's colour: "rule: #RRGGBB".
                let r = o.get("r").and_then(|v| v.as_object());
                colors.push(
                    r.map(|r| {
                        r.iter()
                            .filter_map(|(k, v)| {
                                let c = v.as_str()?.rsplit(": ").next()?.to_string();
                                Some((k.to_string(), c))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                );
                (
                    o.get("c")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    o.get("t")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                )
            })
            .collect();
        let grammar = grammars
            .entry(scope.clone())
            .or_insert_with(|| setup.registry.grammar(scope).unwrap());
        let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            tokens_of(grammar, &content)
        }));
        let Ok(got) = got else {
            failures.push(format!("{name}: panic"));
            continue;
        };
        let same = |(a, b): (&(String, String, Vec<crate::Scope>), &(String, String))| {
            a.0 == b.0 && a.1 == b.1
        };
        match got.iter().zip(&expected).position(|p| !same(p)) {
            None if got.len() == expected.len() => {
                passed += 1;
                // The colours, with VS Code's default themes.
                for ((_, _, scopes), want) in got.iter().zip(&colors) {
                    for (theme, color) in want {
                        let Some(t) = themes.get(theme.as_str()) else {
                            missing_themes.insert(theme.clone());
                            continue;
                        };
                        let ours = t.style(scopes).foreground.to_string().to_uppercase();
                        checked_colors += 1;
                        if ours != color.to_uppercase() {
                            color_failures.push(format!(
                                "{name} {theme}: {:?}: ours {ours}, VS Code {color}",
                                scopes
                                    .iter()
                                    .map(|s| s.as_str())
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            ));
                        }
                    }
                }
            }
            at => {
                let i = at.unwrap_or(got.len().min(expected.len()));
                failures.push(format!(
                    "{name} ({lang}): token {i} of {}: got {:?}, VS Code {:?}",
                    expected.len(),
                    got.get(i),
                    expected.get(i)
                ));
            }
        }
    }
    eprintln!(
        "colorize fixtures: {} of {} as VS Code",
        passed,
        names.len()
    );
    eprintln!(
        "colours: {checked_colors} checked, {} differ; themes not loaded: {missing_themes:?}",
        color_failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let shown: Vec<_> = color_failures.iter().take(40).collect();
    assert!(color_failures.is_empty(), "{shown:#?}");
    assert!(missing_themes.is_empty());
}

/// Collects rendered text with the scopes open around it.
#[derive(Default)]
struct Collect {
    open: Vec<crate::Scope>,
    pieces: Vec<(String, Vec<crate::Scope>)>,
}

impl crate::Render for Collect {
    fn push(&mut self, scope: crate::Scope) {
        self.open.push(scope);
    }
    fn pop(&mut self) {
        self.open.pop();
    }
    fn text(&mut self, text: &str) {
        self.pieces.push((text.to_string(), self.open.clone()));
    }
}

/// The public API on the same fixtures: each fixture's language found
/// from its name (or first line) by `Language::for_path`, and highlighted
/// by a `Highlighter` with the built-in (generated, minified) grammars,
/// gives VS Code's tokens too.
#[test]
fn highlighter_on_colorize_fixtures() {
    let Some(dir) = data_dir() else { return };
    let setup = setup(&dir);
    let tests = dir.join("extensions/vscode-colorize-tests/test");
    let mut names: Vec<String> = std::fs::read_dir(tests.join("colorize-fixtures"))
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    let mut failures = Vec::new();
    for name in &names {
        let content = std::fs::read_to_string(tests.join("colorize-fixtures").join(name)).unwrap();
        let first = split_lines(&content)[0];
        let vscode = setup.language(name, first);
        let ours =
            crate::Language::for_path(name).or_else(|| crate::Language::for_first_line(first));
        if ours.map(|l| l.name()) != vscode {
            failures.push(format!(
                "{name}: language {:?}, VS Code {vscode:?}",
                ours.map(|l| l.name())
            ));
            continue;
        }
        let Some(language) = ours else { continue };
        let mut h = crate::Highlighter::new(language);
        let mut c = Collect::default();
        h.render(&content, &mut c);
        // Into lines, then tokens as the colorize test records them.
        let mut lines: Vec<Vec<(String, String)>> = vec![Vec::new()];
        for (text, scopes) in c.pieces {
            let names: Vec<&str> = scopes.iter().map(|s| s.as_str()).collect();
            let joined = names.join(" ");
            let mut rest = text.as_str();
            loop {
                let cut = rest.find(['\r', '\n']);
                let piece = &rest[..cut.unwrap_or(rest.len())];
                let line = lines.last_mut().unwrap();
                match line.last_mut() {
                    Some(last) if last.1 == joined => last.0.push_str(piece),
                    _ => line.push((piece.to_string(), joined.clone())),
                }
                let Some(i) = cut else { break };
                let len = if rest[i..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[i + len..];
                lines.push(Vec::new());
            }
        }
        let got: Vec<(String, String)> = lines
            .into_iter()
            .flatten()
            .filter(|(c, _)| !c.is_empty())
            .collect();
        let result_name = format!("{}.json", name.replacen('.', "_", 1));
        let expected = read_json(&tests.join("colorize-results").join(&result_name));
        let expected: Vec<(String, String)> = expected
            .root()
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                let o = t.as_object().unwrap();
                let s = |k: &str| o.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                (s("c"), s("t"))
            })
            .collect();
        if got != expected {
            let i = got
                .iter()
                .zip(&expected)
                .position(|(a, b)| a != b)
                .unwrap_or(got.len().min(expected.len()));
            failures.push(format!(
                "{name}: token {i}: got {:?}, VS Code {:?}",
                got.get(i),
                expected.get(i)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

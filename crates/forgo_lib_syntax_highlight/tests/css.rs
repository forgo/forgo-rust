//! The stylesheet for scope classes gives each scope the style the theme
//! gives it. A small CSS cascade (the selectors and properties `Theme::css`
//! writes, matched as browsers match them) runs over nested spans, and
//! each span's colours and font are compared with `Theme::style`, for
//! every built-in theme and thousands of scope stacks.

#![cfg(feature = "themes")]

use forgo_lib_syntax_highlight::{Color, CssOptions, FontStyle, Scope, Style, Theme};

/// One compound in a selector: a scope (matching it and the scopes that
/// start with it), or a child combinator.
#[derive(Debug, Clone, PartialEq)]
enum Part {
    Scope(String),
    Child,
}

#[derive(Debug)]
struct CssRule {
    parts: Vec<Part>,
    decls: Vec<(String, String)>,
}

fn parse(css: &str) -> (Vec<(String, String)>, Vec<CssRule>) {
    let mut lines = css.lines();
    let root = lines.next().unwrap();
    let body = root
        .strip_prefix(".hl{")
        .unwrap()
        .strip_suffix('}')
        .unwrap();
    let root_decls = decls(body);
    let mut rules = Vec::new();
    for line in lines {
        let rest = line.strip_prefix(".hl :where(").unwrap();
        let (sel, body) = rest.split_once("){").unwrap();
        let body = body.strip_suffix('}').unwrap();
        let mut parts = Vec::new();
        for token in sel.split(' ') {
            if token == ">" {
                parts.push(Part::Child);
                continue;
            }
            let name = token
                .strip_prefix(":is([class=\"hl-")
                .and_then(|t| t.split_once("\"],[class^=\"hl-"))
                .map(|(a, _)| a.to_string())
                .unwrap_or_else(|| panic!("selector part {token:?}"));
            assert!(token.ends_with(&format!("{name}.\"])")), "{token}");
            parts.push(Part::Scope(name));
        }
        rules.push(CssRule {
            parts,
            decls: decls(body),
        });
    }
    (root_decls, rules)
}

fn decls(body: &str) -> Vec<(String, String)> {
    body.split(';')
        .map(|d| {
            let (k, v) = d.split_once(':').unwrap();
            (k.to_string(), v.to_string())
        })
        .collect()
}

fn prefix_of(pattern: &str, name: &str) -> bool {
    name == pattern || (name.starts_with(pattern) && name.as_bytes()[pattern.len()] == b'.')
}

/// Whether the selector `parts` matches the element at the end of
/// `chain` (the scopes of the spans around it, the outermost first), as
/// CSS matches: right to left, trying every ancestor for a descendant
/// combinator.
fn matches(parts: &[Part], chain: &[&str]) -> bool {
    let Some((Part::Scope(last), rest)) = parts.split_last() else {
        panic!("{parts:?}")
    };
    let Some((element, ancestors)) = chain.split_last() else {
        return false;
    };
    if !prefix_of(last, element) {
        return false;
    }
    match rest.split_last() {
        None => true,
        Some((Part::Child, rest)) => !ancestors.is_empty() && matches(rest, ancestors),
        Some((Part::Scope(_), _)) => (1..=ancestors.len()).any(|n| matches(rest, &ancestors[..n])),
    }
}

/// The computed values of an element.
#[derive(Clone, Debug, PartialEq)]
struct Computed {
    color: String,
    background: String,
    italic: bool,
    bold: bool,
    /// Decorations drawn: an ancestor's carry on into its descendants.
    underline: bool,
    strike: bool,
}

fn cascade(root: &[(String, String)], rules: &[CssRule], chain: &[&str]) -> Computed {
    let mut parent = Computed {
        color: String::new(),
        background: String::new(),
        italic: false,
        bold: false,
        underline: false,
        strike: false,
    };
    for (k, v) in root {
        match k.as_str() {
            "color" => parent.color = v.clone(),
            "background-color" => parent.background = v.clone(),
            _ => panic!("{k}"),
        }
    }
    for depth in 1..=chain.len() {
        let mut props: std::collections::HashMap<&str, &str> = Default::default();
        for rule in rules {
            if matches(&rule.parts, &chain[..depth]) {
                for (k, v) in &rule.decls {
                    props.insert(k, v);
                }
            }
        }
        let get = |k: &str| props.get(k).copied().unwrap_or("inherit");
        let mut el = parent.clone();
        if get("color") != "inherit" {
            el.color = get("color").to_string();
        }
        // An unset background is transparent: the parent's shows.
        if get("background-color") != "inherit" {
            el.background = get("background-color").to_string();
        }
        match get("font-style") {
            "italic" => el.italic = true,
            "normal" => el.italic = false,
            _ => {}
        }
        match get("font-weight") {
            "bold" => el.bold = true,
            "normal" => el.bold = false,
            _ => {}
        }
        // Decorations propagate: an element adds to its parent's, and
        // can't take them away.
        let d = get("text-decoration");
        el.underline = parent.underline || d.contains("underline");
        el.strike = parent.strike || d.contains("line-through");
        parent = el;
    }
    parent
}

fn expected(style: Style) -> Computed {
    let hex = |c: Color| c.to_string();
    Computed {
        color: hex(style.foreground),
        background: hex(style.background),
        italic: style.font_style.contains(FontStyle::ITALIC),
        bold: style.font_style.contains(FontStyle::BOLD),
        underline: style.font_style.contains(FontStyle::UNDERLINE),
        strike: style.font_style.contains(FontStyle::STRIKETHROUGH),
    }
}

/// xorshift64*, for stacks that are the same every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn pick<'a>(&mut self, v: &'a [String]) -> &'a str {
        &v[(self.next() % v.len() as u64) as usize]
    }
}

/// Scope names to build stacks from: those the theme's CSS names, each
/// with a longer variant, and scopes grammars use.
fn vocabulary(rules: &[CssRule]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for r in rules {
        for p in &r.parts {
            if let Part::Scope(s) = p {
                v.push(s.clone());
                v.push(format!("{s}.rust"));
            }
        }
    }
    for s in [
        "source.rust",
        "source.js",
        "text.html.basic",
        "meta.function.rust",
        "meta.embedded.block",
        "string.quoted.double.json",
        "punctuation.definition.string.begin.json",
        "comment.line.double-slash.rust",
        "keyword.control.rust",
        "entity.name.function.rust",
        "variable.other.rust",
        "markup.heading.markdown",
        "unknown.scope",
    ] {
        v.push(s.to_string());
    }
    v.sort();
    v.dedup();
    v
}

#[test]
fn css_matches_the_theme() {
    for name in Theme::builtin_names() {
        let theme = Theme::builtin(name).unwrap();
        let css = theme.css(&CssOptions::scopes());
        let (root, rules) = parse(&css);
        let words = vocabulary(&rules);
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let mut differences = Vec::new();
        for _ in 0..4000 {
            let depth = 1 + (rng.next() % 5) as usize;
            let chain: Vec<&str> = (0..depth).map(|_| rng.pick(&words)).collect();
            let scopes: Vec<Scope> = chain.iter().map(|s| Scope::new(s)).collect();
            let want = expected(theme.style(&scopes));
            let got = cascade(&root, &rules, &chain);
            if want != got {
                differences.push((chain.join(" "), want, got));
            }
        }
        // Underlines and strikethroughs can't be taken away by a scope
        // inside in CSS, as they can in VS Code; nothing else differs.
        for (chain, want, got) in &differences {
            let mut want_lines = want.clone();
            want_lines.underline = got.underline;
            want_lines.strike = got.strike;
            assert_eq!(&want_lines, got, "{name}: {chain}");
            assert!(
                (got.underline && !want.underline) || (got.strike && !want.strike),
                "{name}: {chain}"
            );
        }
        eprintln!(
            "{name}: {} of 4000 stacks differ in decorations",
            differences.len()
        );
        assert!(
            differences.len() < 100,
            "{name}: {} decoration differences",
            differences.len()
        );
    }
}

#[test]
fn css_sizes() {
    for name in Theme::builtin_names() {
        let css = Theme::builtin(name).unwrap().css(&CssOptions::scopes());
        assert!(css.len() < 120_000, "{name}: {} bytes", css.len());
        let short = Theme::builtin(name).unwrap().css(&CssOptions::short());
        assert!(short.lines().count() > 10, "{name}");
    }
}

#[test]
fn child_combinators_and_specificity() {
    let theme = Theme::from_vscode_json(
        r##"{"type": "dark", "tokenColors": [
            {"settings": {"foreground": "#100000"}},
            {"scope": "b a", "settings": {"foreground": "#200000"}},
            {"scope": "b > a", "settings": {"foreground": "#300000"}},
            {"scope": "c > b > a", "settings": {"foreground": "#400000"}},
            {"scope": "a", "settings": {"foreground": "#500000"}},
            {"scope": "y.z a.b", "settings": {"foreground": "#600000"}},
            {"scope": "x y a.b", "settings": {"foreground": "#700000"}},
            {"scope": "q", "settings": {"fontStyle": "underline"}},
            {"scope": "q.r", "settings": {"fontStyle": "bold"}}
        ]}"##,
    )
    .unwrap();
    let (root, rules) = parse(&theme.css(&CssOptions::scopes()));
    for chain in [
        &["b", "a"][..],
        &["b", "c", "a"],
        &["c", "b", "a"],
        &["c", "b", "d", "a"],
        &["x", "a.b"],
        &["x", "y", "a.b"],
        &["x", "y.z", "a.b"],
        &["q.r"],
        &["z", "q.r.s"],
    ] {
        let scopes: Vec<Scope> = chain.iter().map(|s| Scope::new(s)).collect();
        assert_eq!(
            cascade(&root, &rules, chain),
            expected(theme.style(&scopes)),
            "{chain:?}"
        );
    }
}

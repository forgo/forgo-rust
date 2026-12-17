//! [`Theme`]: VS Code colour themes, matched against scopes exactly as VS
//! Code matches them.
//!
//! The rules follow vscode-textmate's `theme.ts` step by step (rules sorted
//! by scope, then merged into a trie of scope atoms that inherits from
//! broader rules, then the most specific candidate whose parent scopes
//! match), and the theme's rules are assembled as VS Code's
//! `ColorThemeData` assembles them (`vscode.rs`).

mod css;
mod vscode;

#[cfg(feature = "themes")]
mod builtin;

use crate::error::Result;
use crate::scope::{Scope, prefix_of};
use crate::style::{Color, FontStyle, Style};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;

pub use css::CssOptions;

/// A colour theme: the colours and font styles code is drawn with, by
/// scope.
///
/// Any VS Code colour theme loads ([`Theme::from_vscode_json`],
/// [`Theme::read`]) and gives each scope the style VS Code gives it. Seven
/// themes are built in (feature `themes`, on by default).
///
/// ```
/// use forgo_lib_syntax_highlight::{Color, FontStyle, Scope, Theme};
///
/// let theme = Theme::from_vscode_json(r##"{
///     "name": "demo",
///     "type": "dark",
///     "colors": { "editor.foreground": "#cccccc", "editor.background": "#1e1e1e" },
///     "tokenColors": [
///         { "scope": "keyword", "settings": { "foreground": "#569cd6" } },
///         { "scope": "keyword.control", "settings": { "fontStyle": "italic" } },
///     ]
/// }"##)?;
///
/// let style = theme.style(&[Scope::new("source.rust"), Scope::new("keyword.control.rust")]);
/// assert_eq!(style.foreground, Color::rgb(0x56, 0x9c, 0xd6));
/// assert_eq!(style.font_style, FontStyle::ITALIC);
/// assert_eq!(style.background, theme.background());
/// # Ok::<(), forgo_lib_syntax_highlight::Error>(())
/// ```
#[derive(Clone)]
pub struct Theme {
    name: String,
    kind: ThemeKind,
    defaults: Style,
    nodes: Vec<Node>,
    /// The editor's colours the theme sets (`colors`), by name.
    colors: Vec<(Box<str>, Color)>,
}

/// Whether a theme is light or dark, and whether it is high contrast.
///
/// VS Code reads this from the extension that contributes a theme; a
/// theme's JSON says it in `type`. It picks the colours a theme doesn't
/// set.
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ThemeKind {
    /// Dark text on a light background.
    Light,
    /// Light text on a dark background.
    Dark,
    /// High contrast, light background.
    HighContrastLight,
    /// High contrast, dark background.
    HighContrastDark,
}

impl ThemeKind {
    /// Whether the background is dark.
    pub fn is_dark(self) -> bool {
        matches!(self, ThemeKind::Dark | ThemeKind::HighContrastDark)
    }

    /// Whether it is a high-contrast theme.
    pub fn is_high_contrast(self) -> bool {
        matches!(
            self,
            ThemeKind::HighContrastLight | ThemeKind::HighContrastDark
        )
    }
}

/// A rule in the trie: what a scope matching it gets, the settings it
/// leaves unset coming from broader rules. Colours and font style `None`
/// are unset: the enclosing scope's stay.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rule {
    /// How many atoms of the scope it matched (its specificity).
    pub(crate) depth: u32,
    /// The scopes that must enclose the scope, the nearest first; `>`
    /// makes the next one the direct parent.
    pub(crate) parents: Box<[Box<str>]>,
    pub(crate) font_style: Option<FontStyle>,
    pub(crate) foreground: Option<Color>,
    pub(crate) background: Option<Color>,
}

#[derive(Clone, Debug)]
struct Node {
    main: Rule,
    with_parents: Vec<Rule>,
    children: HashMap<Box<str>, u32>,
    /// `with_parents` and `main`, the most specific first: the rules a
    /// scope ending at this node is tried against.
    candidates: Box<[Rule]>,
}

/// One rule as read from a theme, before it goes into the trie.
pub(crate) struct Parsed {
    pub(crate) scope: String,
    /// The nearest first; `None` without any.
    pub(crate) parents: Option<Vec<String>>,
    pub(crate) index: usize,
    pub(crate) font_style: Option<FontStyle>,
    pub(crate) foreground: Option<Color>,
    pub(crate) background: Option<Color>,
}

impl Rule {
    fn accept_overwrite(&mut self, depth: u32, p: &Parsed) {
        // vscode-textmate logs and keeps the depth when it would shrink,
        // which the sort order rules out.
        self.depth = self.depth.max(depth);
        if p.font_style.is_some() {
            self.font_style = p.font_style;
        }
        if p.foreground.is_some() {
            self.foreground = p.foreground;
        }
        if p.background.is_some() {
            self.background = p.background;
        }
    }

    /// `style` with this rule's settings over it.
    #[inline]
    pub(crate) fn apply(&self, style: &mut Style) {
        if let Some(f) = self.font_style {
            style.font_style = f;
        }
        if let Some(c) = self.foreground {
            style.foreground = c;
        }
        if let Some(c) = self.background {
            style.background = c;
        }
    }
}

impl Node {
    fn new(main: Rule, with_parents: Vec<Rule>) -> Node {
        Node {
            main,
            with_parents,
            children: HashMap::new(),
            candidates: Box::new([]),
        }
    }
}

/// JavaScript's `<` on strings: by UTF-16 code units.
fn js_cmp(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return a.cmp(b);
    }
    a.encode_utf16().cmp(b.encode_utf16())
}

/// JavaScript's `length` of a string.
fn js_len(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

/// vscode-textmate's `strArrCmp`: `None` first, then by length, then
/// element by element.
fn js_cmp_lists(a: Option<&[String]>, b: Option<&[String]>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(a), Some(b)) => {
            if a.len() != b.len() {
                return a.len().cmp(&b.len());
            }
            for (x, y) in a.iter().zip(b) {
                let o = js_cmp(x, y);
                if o != Ordering::Equal {
                    return o;
                }
            }
            Ordering::Equal
        }
    }
}

fn same_parents(a: &[Box<str>], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| **x == **y)
}

/// vscode-textmate's `_cmpBySpecificity`: deeper scope matches first, then
/// longer parent scopes (nearest first), then more parent scopes.
fn cmp_specificity(a: &Rule, b: &Rule) -> Ordering {
    if a.depth != b.depth {
        return b.depth.cmp(&a.depth);
    }
    let (mut ai, mut bi) = (0, 0);
    loop {
        // A child combinator doesn't count.
        if a.parents.get(ai).is_some_and(|p| &**p == ">") {
            ai += 1;
        }
        if b.parents.get(bi).is_some_and(|p| &**p == ">") {
            bi += 1;
        }
        if ai >= a.parents.len() || bi >= b.parents.len() {
            break;
        }
        let diff = js_len(&b.parents[bi]).cmp(&js_len(&a.parents[ai]));
        if diff != Ordering::Equal {
            return diff;
        }
        ai += 1;
        bi += 1;
    }
    b.parents.len().cmp(&a.parents.len())
}

/// A stable insertion sort. The specificity order isn't a total order in
/// every case (child combinators can make it intransitive), so this
/// avoids the standard sorts, which may panic on such orders; lists are a
/// few rules long.
fn insertion_sort(v: &mut [Rule]) {
    for i in 1..v.len() {
        let mut j = i;
        while j > 0 && cmp_specificity(&v[j - 1], &v[j]) == Ordering::Greater {
            v.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// vscode-textmate's `_scopePathMatchesParentScopes`: whether the
/// enclosing scopes (`path`, the nearest first) contain `parents` in order.
pub(crate) fn parents_match<'s>(
    path: impl Iterator<Item = &'s str> + Clone,
    parents: &[Box<str>],
) -> bool {
    let mut path = path;
    let mut i = 0;
    while i < parents.len() {
        let mut pattern = &*parents[i];
        let mut must = false;
        if pattern == ">" {
            if i == parents.len() - 1 {
                return false;
            }
            i += 1;
            pattern = &parents[i];
            must = true;
        }
        loop {
            let Some(scope) = path.next() else {
                return false;
            };
            if prefix_of(pattern, scope) {
                break;
            }
            if must {
                return false;
            }
        }
        i += 1;
    }
    true
}

/// The defaults when no rule sets them.
const DEFAULT_FOREGROUND: Color = Color::rgb(0, 0, 0);
const DEFAULT_BACKGROUND: Color = Color::rgb(0xff, 0xff, 0xff);

impl Theme {
    /// Builds the trie from parsed rules, as vscode-textmate's
    /// `resolveParsedThemeRules` does.
    pub(crate) fn build(name: String, kind: ThemeKind, mut rules: Vec<Parsed>) -> Theme {
        rules.sort_by(|a, b| {
            js_cmp(&a.scope, &b.scope)
                .then_with(|| js_cmp_lists(a.parents.as_deref(), b.parents.as_deref()))
                .then(a.index.cmp(&b.index))
        });

        // Rules for the empty scope set the defaults.
        let mut defaults = Style {
            foreground: DEFAULT_FOREGROUND,
            background: DEFAULT_BACKGROUND,
            font_style: FontStyle::NONE,
        };
        let first = rules.iter().take_while(|r| r.scope.is_empty()).count();
        for r in &rules[..first] {
            if let Some(f) = r.font_style {
                defaults.font_style = f;
            }
            if let Some(c) = r.foreground {
                defaults.foreground = c;
            }
            if let Some(c) = r.background {
                defaults.background = c;
            }
        }

        let root = Rule {
            depth: 0,
            parents: Box::new([]),
            font_style: None,
            foreground: None,
            background: None,
        };
        let mut theme = Theme {
            name,
            kind,
            defaults,
            nodes: vec![Node::new(root, Vec::new())],
            colors: Vec::new(),
        };
        for r in &rules[first..] {
            theme.insert(r);
        }
        for node in &mut theme.nodes {
            let mut c: Vec<Rule> = node.with_parents.clone();
            c.push(node.main.clone());
            insertion_sort(&mut c);
            node.candidates = c.into_boxed_slice();
        }
        theme
    }

    fn insert(&mut self, p: &Parsed) {
        let mut node = 0usize;
        let mut depth = 0u32;
        let mut scope = p.scope.as_str();
        while !scope.is_empty() {
            let (head, tail) = scope.split_once('.').unwrap_or((scope, ""));
            node = match self.nodes[node].children.get(head) {
                Some(&child) => child as usize,
                None => {
                    // A new node starts as a copy of its parent's rules.
                    let parent = &self.nodes[node];
                    let child = Node::new(parent.main.clone(), parent.with_parents.clone());
                    let id = self.nodes.len();
                    self.nodes.push(child);
                    self.nodes[node].children.insert(head.into(), id as u32);
                    id
                }
            };
            depth += 1;
            scope = tail;
        }
        let n = &mut self.nodes[node];
        let Some(parents) = &p.parents else {
            n.main.accept_overwrite(depth, p);
            return;
        };
        if let Some(rule) = n
            .with_parents
            .iter_mut()
            .find(|r| same_parents(&r.parents, parents))
        {
            rule.accept_overwrite(depth, p);
            return;
        }
        // A new rule takes what it doesn't set from the main rule.
        n.with_parents.push(Rule {
            depth,
            parents: parents.iter().map(|s| s.as_str().into()).collect(),
            font_style: p.font_style.or(n.main.font_style),
            foreground: p.foreground.or(n.main.foreground),
            background: p.background.or(n.main.background),
        });
    }

    /// The node a scope's match ends at: the longest prefix of its atoms
    /// with rules.
    fn node_of(&self, scope: &str) -> &Node {
        let mut node = &self.nodes[0];
        let mut scope = scope;
        while !scope.is_empty() {
            let (head, tail) = scope.split_once('.').unwrap_or((scope, ""));
            match node.children.get(head) {
                Some(&child) => node = &self.nodes[child as usize],
                None => break,
            }
            scope = tail;
        }
        node
    }

    /// The rule for `scope` inside `path` (the enclosing scopes, the
    /// nearest first): vscode-textmate's `Theme.match`.
    pub(crate) fn rule<'s>(
        &self,
        scope: &str,
        path: impl Iterator<Item = &'s str> + Clone,
    ) -> &Rule {
        let node = self.node_of(scope);
        node.candidates
            .iter()
            .find(|r| parents_match(path.clone(), &r.parents))
            .unwrap_or(&node.main)
    }

    /// The theme's name: `name` in its JSON, or a built-in theme's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Light or dark, high contrast or not.
    pub fn kind(&self) -> ThemeKind {
        self.kind
    }

    /// A colour the theme sets for the editor around the code, by VS Code's
    /// name: `editorCursor.foreground`, `editor.selectionBackground`,
    /// `editorLineNumber.foreground`, `editorBracketHighlight.foreground1`.
    /// The built-in themes keep the `editor…` ones; a theme read from its
    /// JSON keeps all.
    ///
    /// ```
    /// use forgo_lib_syntax_highlight::{Color, Theme};
    ///
    /// let theme = Theme::from_vscode_json(r##"{ "colors": { "editorCursor.foreground": "#ff0000" } }"##)?;
    /// assert_eq!(theme.color("editorCursor.foreground"), Some(Color::rgb(0xff, 0, 0)));
    /// assert_eq!(theme.color("editor.selectionBackground"), None);
    /// # Ok::<(), forgo_lib_syntax_highlight::Error>(())
    /// ```
    pub fn color(&self, name: &str) -> Option<Color> {
        self.colors
            .binary_search_by(|(k, _)| (**k).cmp(name))
            .ok()
            .map(|i| self.colors[i].1)
    }

    /// The style of text no rule matches: the editor's colours.
    pub fn default_style(&self) -> Style {
        self.defaults
    }

    /// The editor's text colour.
    pub fn foreground(&self) -> Color {
        self.defaults.foreground
    }

    /// The editor's background colour.
    pub fn background(&self) -> Color {
        self.defaults.background
    }

    /// The style of text inside `scopes`, the outermost first (the
    /// grammar's own scope, such as `source.rust`, then the scopes inside
    /// it). Each scope's matching rule is laid over the style of the scopes
    /// around it, as VS Code does.
    pub fn style(&self, scopes: &[Scope]) -> Style {
        let mut style = self.defaults;
        for (i, s) in scopes.iter().enumerate() {
            let path = scopes[..i].iter().rev().map(|s| s.as_str());
            self.rule(s.as_str(), path).apply(&mut style);
        }
        style
    }

    /// Loads a VS Code colour theme from its JSON. `include`s (another
    /// theme file this one builds on) can't be followed without files; use
    /// [`Theme::read`] or [`Theme::from_vscode_json_with`] for those.
    ///
    /// Comments and trailing commas are allowed, as in VS Code. A theme in
    /// TextMate's JSON form (a `settings` array) loads too.
    pub fn from_vscode_json(json: &str) -> Result<Theme> {
        vscode::load(
            json,
            &mut |path| {
                Err(crate::Error::new(
                    crate::ErrorKind::Io,
                    format!(
                        "the theme includes `{path}`, which needs Theme::read or Theme::from_vscode_json_with"
                    ),
                ))
            },
            None,
        )
    }

    /// Loads a VS Code colour theme from its JSON, reading the files it
    /// `include`s with `include` (given the path as written, relative to the
    /// theme's file).
    pub fn from_vscode_json_with(
        json: &str,
        mut include: impl FnMut(&str) -> Option<String>,
    ) -> Result<Theme> {
        vscode::load(
            json,
            &mut |path| {
                include(path).ok_or_else(|| {
                    crate::Error::new(
                        crate::ErrorKind::Io,
                        format!("can't read `{path}`, which the theme includes"),
                    )
                })
            },
            None,
        )
    }

    /// Reads a VS Code colour theme file, and the files it `include`s.
    pub fn read(path: impl AsRef<Path>) -> Result<Theme> {
        Theme::read_inner(path.as_ref(), None)
    }

    /// Reads a VS Code colour theme file as `kind`: VS Code takes a theme's
    /// kind from the extension that contributes it (`uiTheme`), not from
    /// the file, and the kind picks the colours the theme doesn't set.
    pub fn read_as(path: impl AsRef<Path>, kind: ThemeKind) -> Result<Theme> {
        Theme::read_inner(path.as_ref(), Some(kind))
    }

    fn read_inner(path: &Path, kind: Option<ThemeKind>) -> Result<Theme> {
        let text = std::fs::read_to_string(path).map_err(|e| crate::Error::io(e, path))?;
        let dir = path.parent().unwrap_or(Path::new(""));
        vscode::read(&text, dir, kind).map_err(|e| e.with_file(path))
    }
}

impl std::fmt::Debug for Theme {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Theme")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("defaults", &self.defaults)
            .field("rules", &self.nodes.len())
            .finish()
    }
}

#[cfg(feature = "themes")]
macro_rules! builtin_themes {
    ($($(#[$doc:meta])* $fn:ident = $raw:ident;)*) => {
        impl Theme {
            $(
                $(#[$doc])*
                pub fn $fn() -> &'static Theme {
                    static THEME: std::sync::OnceLock<Theme> = std::sync::OnceLock::new();
                    THEME.get_or_init(|| vscode::from_raw(&builtin::$raw))
                }
            )*

            /// The built-in theme with this name (its name in Shiki and
            /// VS Code's marketplace, such as `github-dark-default`).
            ///
            /// ```
            /// use forgo_lib_syntax_highlight::Theme;
            ///
            /// let theme = Theme::builtin("one-dark-pro").unwrap();
            /// assert_eq!(theme.name(), "one-dark-pro");
            /// assert!(theme.kind().is_dark());
            /// assert_eq!(Theme::builtin_names().count(), 7);
            /// ```
            pub fn builtin(name: &str) -> Option<&'static Theme> {
                $(
                    if name == builtin::$raw.name {
                        return Some(Theme::$fn());
                    }
                )*
                None
            }
        }
    };
}

#[cfg(feature = "themes")]
builtin_themes! {
    /// GitHub Light Default (`github-light-default`), from
    /// primer/github-vscode-theme: github.com's light theme.
    github_light_default = GITHUB_LIGHT_DEFAULT;
    /// GitHub Dark Default (`github-dark-default`), from
    /// primer/github-vscode-theme: github.com's dark theme.
    github_dark_default = GITHUB_DARK_DEFAULT;
    /// GitHub Light High Contrast (`github-light-high-contrast`), from
    /// primer/github-vscode-theme.
    github_light_high_contrast = GITHUB_LIGHT_HIGH_CONTRAST;
    /// GitHub Dark High Contrast (`github-dark-high-contrast`), from
    /// primer/github-vscode-theme.
    github_dark_high_contrast = GITHUB_DARK_HIGH_CONTRAST;
    /// One Dark Pro (`one-dark-pro`), from Binaryify/OneDark-Pro: Atom's
    /// One Dark, for VS Code.
    one_dark_pro = ONE_DARK_PRO;
    /// Solarized Light (`solarized-light`), as VS Code ships it.
    solarized_light = SOLARIZED_LIGHT;
    /// Solarized Dark (`solarized-dark`), as VS Code ships it.
    solarized_dark = SOLARIZED_DARK;
}

#[cfg(feature = "themes")]
impl Theme {
    /// The built-in themes' names, for [`Theme::builtin`].
    pub fn builtin_names() -> impl Iterator<Item = &'static str> {
        builtin::ALL.iter().map(|t| t.name)
    }
}

#[cfg(test)]
mod tests;

//! [`Language`], [`Grammars`] and [`State`]: what to highlight code as, the
//! TextMate grammars it can be, and where a line leaves off.

use crate::error::{Error, ErrorKind, Result};
use crate::scope::Scope;
use crate::textmate::{self, RawGrammar, Registry};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// A language code can be highlighted as: its names, the files it is for,
/// and its grammar.
///
/// The built-in languages are VS Code's (each behind a `lang-*` feature,
/// all on by default), found by name ([`Language::find`]) or by file
/// ([`Language::for_path`]). Plain text is always there. Other TextMate
/// grammars load at runtime through [`Grammars`].
///
/// ```
/// use forgo_lib_syntax_highlight::Language;
///
/// let text = Language::find("Text").unwrap();
/// assert_eq!(text.name(), "plaintext");
/// assert_eq!(text.scope().as_str(), "text.plain");
/// assert_eq!(Language::for_path("notes.txt").map(|l| l.name()), Some("plaintext"));
/// assert!(Language::find("cobol").is_none());
/// ```
pub struct Language {
    name: String,
    aliases: Vec<String>,
    extensions: Vec<String>,
    filenames: Vec<String>,
    patterns: Vec<String>,
    first_line: Option<String>,
    scope: String,
    pub(crate) grammar: Grammar,
    /// Its configuration's JSON, and that read when first wanted.
    configuration: Option<&'static str>,
    read: OnceLock<Option<crate::Configuration>>,
}

/// How a language's lines are turned into scopes.
pub(crate) enum Grammar {
    /// No scopes but the language's own.
    Plain,
    /// A fast lexer, written in Rust.
    #[cfg(feature = "fast")]
    Fast(&'static crate::fast::Lexer),
    /// A TextMate grammar (and the grammars it includes), compiled on first
    /// use.
    TextMate {
        /// `None`: the built-in grammars' (made when first wanted).
        registry: Option<Arc<Registry>>,
        compiled: OnceLock<Option<Box<textmate::Grammar>>>,
    },
}

/// Plain text, as the built-in languages are described.
const PLAIN: textmate::BuiltinLanguage = textmate::BuiltinLanguage {
    id: "plaintext",
    aliases: &["text", "plain", "txt", "Plain Text"],
    extensions: &[".txt"],
    filenames: &[],
    patterns: &[],
    first_line: None,
    scope: "text.plain",
    configuration: None,
};

impl Language {
    /// Plain text: no scopes but `text.plain`.
    pub fn plain_text() -> &'static Language {
        builtin_at(0)
    }

    /// The language with this name, ignoring ASCII case: its id (`rust`,
    /// `shellscript`), an alias (`Rust`, `bash`, `sh`), a name VS Code's
    /// Markdown grammar knows a code block by (`shell`, `golang`, `py3`),
    /// or one of its extensions without the dot (`rs`). Plain text is
    /// `plaintext`, `text` or `txt`.
    ///
    /// ```
    /// use forgo_lib_syntax_highlight::Language;
    ///
    /// # #[cfg(feature = "languages")] {
    /// assert_eq!(Language::find("Rust").map(|l| l.name()), Some("rust"));
    /// assert_eq!(Language::find("shell").map(|l| l.name()), Some("shellscript"));
    /// assert_eq!(Language::find("yml").map(|l| l.name()), Some("yaml"));
    /// assert_eq!(Language::find("c++").map(|l| l.name()), Some("cpp"));
    /// # }
    /// assert_eq!(Language::find("txt").map(|l| l.name()), Some("plaintext"));
    /// ```
    pub fn find(name: &str) -> Option<&'static Language> {
        // Found by the languages' descriptions: only the one found is made.
        let all = &builtins().described;
        let name = name.trim();
        let ext = format!(".{name}");
        all.iter()
            .position(|l| l.id.eq_ignore_ascii_case(name))
            .or_else(|| {
                all.iter()
                    .position(|l| l.aliases.iter().any(|a| a.eq_ignore_ascii_case(name)))
            })
            .or_else(|| {
                all.iter()
                    .position(|l| l.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext)))
            })
            .map(builtin_at)
    }

    /// The language for a file, as VS Code picks it: by its whole name
    /// (`Dockerfile`, `Makefile`), then a name pattern, then its longest
    /// matching extension (`.d.ts` over `.ts`), ignoring case.
    pub fn for_path(path: impl AsRef<Path>) -> Option<&'static Language> {
        let name = path.as_ref().file_name()?.to_str()?;
        let all: Vec<&Language> = builtin().collect();
        let lower = name.to_lowercase();
        if let Some(&l) = all
            .iter()
            .find(|l| l.filenames.iter().any(|f| f.to_lowercase() == lower))
        {
            return Some(l);
        }
        if let Some(&l) = all
            .iter()
            .find(|l| l.patterns.iter().any(|p| glob(p, name)))
        {
            return Some(l);
        }
        let mut best: Option<(&Language, usize)> = None;
        for l in all {
            for e in &l.extensions {
                if lower.ends_with(&e.to_lowercase()) && best.is_none_or(|(_, n)| e.len() > n) {
                    best = Some((l, e.len()));
                }
            }
        }
        best.map(|(l, _)| l)
    }

    /// The language a file's first line says it is (`#!/bin/bash`,
    /// `<?xml`), as VS Code's languages recognize them.
    pub fn for_first_line(line: &str) -> Option<&'static Language> {
        let mut cache = crate::regex::Cache::default();
        builtin().find(|l| {
            l.first_line.as_deref().is_some_and(|f| {
                crate::regex::Regex::new(f)
                    .ok()
                    .and_then(|re| re.search(line, 0, &mut cache).ok().flatten())
                    .is_some()
            })
        })
    }

    /// Every built-in language this build has (plain text first).
    pub fn all() -> impl Iterator<Item = &'static Language> {
        builtin()
    }

    /// The language's name (VS Code's language id: `rust`, `javascript`,
    /// `shellscript`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Other names it is found by.
    pub fn aliases(&self) -> &[String] {
        &self.aliases
    }

    /// The file extensions it is for, with their dots (`.rs`).
    pub fn extensions(&self) -> &[String] {
        &self.extensions
    }

    /// How VS Code edits it (comments, brackets, pairs closed as they're
    /// typed, indentation and folding rules): its
    /// `language-configuration.json`, read the first time it's wanted. A
    /// built-in language's, if VS Code has one.
    pub fn configuration(&self) -> Option<&crate::Configuration> {
        self.read
            .get_or_init(|| crate::Configuration::from_json(self.configuration?).ok())
            .as_ref()
    }

    /// The language with `configuration` as its configuration: for a
    /// language made from grammars added at runtime ([`Grammars`]), whose
    /// `language-configuration.json` comes separately.
    ///
    /// ```
    /// use forgo_lib_syntax_highlight::{Configuration, Grammars};
    ///
    /// let mut grammars = Grammars::new();
    /// grammars.add_json(r#"{ "scopeName": "source.demo", "patterns": [] }"#)?;
    /// let demo = grammars
    ///     .language("source.demo")
    ///     .unwrap()
    ///     .with_configuration(Configuration::from_json(r#"{ "comments": { "lineComment": "--" } }"#)?);
    /// assert_eq!(demo.configuration().unwrap().line_comment(), Some("--"));
    /// # Ok::<(), forgo_lib_syntax_highlight::Error>(())
    /// ```
    pub fn with_configuration(self, configuration: crate::Configuration) -> Language {
        Language {
            configuration: None,
            read: OnceLock::from(Some(configuration)),
            ..self
        }
    }

    /// The scope of all its code: `source.rust`, `text.plain`.
    pub fn scope(&self) -> Scope {
        Scope::new(&self.scope)
    }

    /// The state before the first line.
    pub fn start(&self) -> State {
        State::default()
    }

    /// The compiled TextMate grammar, if it has one (and it compiles).
    pub(crate) fn textmate(&self) -> Option<&textmate::Grammar> {
        match &self.grammar {
            Grammar::Plain => None,
            #[cfg(feature = "fast")]
            Grammar::Fast(_) => None,
            Grammar::TextMate { registry, compiled } => compiled
                .get_or_init(|| {
                    let registry = registry.as_ref().unwrap_or_else(|| builtin_registry());
                    registry.grammar(&self.scope).map(Box::new)
                })
                .as_deref(),
        }
    }
}

impl Language {
    /// The fast lexer, if the language has one.
    #[cfg(feature = "fast")]
    pub(crate) fn fast(&self) -> Option<&'static crate::fast::Lexer> {
        match self.grammar {
            Grammar::Fast(l) => Some(l),
            _ => None,
        }
    }
}

impl std::fmt::Debug for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Language")
            .field("name", &self.name)
            .field("scope", &self.scope)
            .finish()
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

/// The built-in grammars, each read when first wanted.
fn builtin_registry() -> &'static Arc<Registry> {
    static REGISTRY: OnceLock<Arc<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut r = Registry::default();
        for g in textmate::builtin_grammars() {
            r.add_json_lazily(g.scope, g.json);
            for target in g.inject_to {
                r.inject(target, g.scope);
            }
        }
        Arc::new(r)
    })
}

/// How a built-in language is lexed: by its fast lexer, if the build has
/// one, else by its TextMate grammar.
fn builtin_grammar(id: &str) -> Grammar {
    #[cfg(feature = "fast")]
    if let Some(l) = crate::fast::lexer(id) {
        return Grammar::Fast(l);
    }
    let _ = id;
    Grammar::TextMate {
        registry: None,
        compiled: OnceLock::new(),
    }
}

/// The built-in languages, described (plain text, then VS Code's), and
/// each made the first time it's wanted.
struct Builtins {
    described: Vec<textmate::BuiltinLanguage>,
    made: Vec<OnceLock<Language>>,
}

fn builtins() -> &'static Builtins {
    static BUILTINS: OnceLock<Builtins> = OnceLock::new();
    BUILTINS.get_or_init(|| {
        let mut described = vec![PLAIN];
        described.extend(textmate::builtin_languages());
        let made = described.iter().map(|_| OnceLock::new()).collect();
        Builtins { described, made }
    })
}

/// The built-in language at `i` (plain text at 0), made if need be.
fn builtin_at(i: usize) -> &'static Language {
    let b = builtins();
    b.made[i].get_or_init(|| {
        let l = &b.described[i];
        let owned = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        Language {
            name: l.id.to_string(),
            aliases: owned(l.aliases),
            extensions: owned(l.extensions),
            filenames: owned(l.filenames),
            patterns: owned(l.patterns),
            first_line: l.first_line.map(String::from),
            scope: l.scope.to_string(),
            grammar: if i == 0 {
                Grammar::Plain
            } else {
                builtin_grammar(l.id)
            },
            configuration: l.configuration,
            read: OnceLock::new(),
        }
    })
}

/// The built-in languages: plain text, then VS Code's.
fn builtin() -> impl Iterator<Item = &'static Language> {
    (0..builtins().described.len()).map(builtin_at)
}

/// TextMate grammars to highlight with: your own (any `.tmLanguage.json`
/// or `.tmLanguage`), with the built-in ones or without.
///
/// Grammars include each other by scope name (an HTML grammar's `<style>`
/// is CSS), so add all a grammar needs, then make a [`Language`] of it.
///
/// ```
/// use forgo_lib_syntax_highlight::{Grammars, Highlighter, html};
///
/// let mut grammars = Grammars::new();
/// let scope = grammars.add_json(r#"{
///     "scopeName": "source.demo",
///     "patterns": [{ "match": "\\b(if|else)\\b", "name": "keyword.control.demo" }]
/// }"#)?;
/// let demo = grammars.language(&scope).unwrap();
/// let html = Highlighter::new(&demo).to_html("if x", &html::Options::scopes().with_pre(false));
/// assert_eq!(
///     html,
///     "<span class=\"hl-source.demo\"><span class=\"hl-keyword.control.demo\">if</span> x</span>"
/// );
/// # Ok::<(), forgo_lib_syntax_highlight::Error>(())
/// ```
#[derive(Clone, Default)]
pub struct Grammars {
    registry: Registry,
}

impl Grammars {
    /// No grammars yet.
    pub fn new() -> Grammars {
        Grammars::default()
    }

    /// The built-in grammars this build has, to add to.
    pub fn builtin() -> Grammars {
        Grammars {
            registry: (**builtin_registry()).clone(),
        }
    }

    /// Adds a grammar written as JSON (`.tmLanguage.json`, as VS Code's):
    /// its scope name, by which it's found and included.
    pub fn add_json(&mut self, json: &str) -> Result<String> {
        let raw = RawGrammar::from_json(json).map_err(|e| Error::new(ErrorKind::Grammar, e.0))?;
        Ok(self.add_raw(raw))
    }

    /// Adds a grammar written as a property list (`.tmLanguage`, as
    /// TextMate's): its scope name.
    pub fn add_plist(&mut self, xml: &str) -> Result<String> {
        let raw = RawGrammar::from_plist(xml).map_err(|e| Error::new(ErrorKind::Grammar, e.0))?;
        Ok(self.add_raw(raw))
    }

    fn add_raw(&mut self, raw: RawGrammar) -> String {
        let scope = raw.scope_name.clone();
        self.registry.add(raw);
        scope
    }

    /// Injects the grammar `injector` into grammars of `target` (VS Code's
    /// `injectTo`): its rules apply where its `injectionSelector` matches.
    pub fn inject(&mut self, target: &str, injector: &str) {
        self.registry.inject(target, injector);
    }

    /// Whether a grammar with this scope name has been added.
    pub fn contains(&self, scope: &str) -> bool {
        self.registry.contains(scope)
    }

    /// The grammars the grammar of `scope` includes, and those include, that
    /// haven't been added (HTML's CSS and JavaScript): what to add for all
    /// of it to highlight, as when grammars are fetched on demand. Empty if
    /// `scope` itself hasn't been added.
    ///
    /// ```
    /// use forgo_lib_syntax_highlight::Grammars;
    ///
    /// let mut grammars = Grammars::new();
    /// grammars.add_json(r#"{
    ///     "scopeName": "text.demo",
    ///     "patterns": [{ "include": "source.js" }, { "include": "source.css#rules" }]
    /// }"#)?;
    /// assert_eq!(grammars.missing("text.demo"), ["source.css", "source.js"]);
    /// # Ok::<(), forgo_lib_syntax_highlight::Error>(())
    /// ```
    pub fn missing(&self, scope: &str) -> Vec<String> {
        let mut seen = vec![scope.to_string()];
        let mut todo = vec![scope.to_string()];
        let mut out = Vec::new();
        while let Some(s) = todo.pop() {
            let Some(raw) = self.registry.raw(&s) else {
                out.push(s);
                continue;
            };
            for inc in raw.included_scopes() {
                if !seen.contains(&inc) {
                    seen.push(inc.clone());
                    todo.push(inc);
                }
            }
        }
        out.sort();
        out
    }

    /// A language of the grammar with this scope name, if added.
    pub fn language(&self, scope: &str) -> Option<Language> {
        let raw = self.registry.raw(scope)?;
        Some(Language {
            name: scope.to_string(),
            aliases: Vec::new(),
            extensions: raw.file_types.iter().map(|e| format!(".{e}")).collect(),
            filenames: Vec::new(),
            patterns: Vec::new(),
            first_line: raw.first_line_match.clone(),
            scope: scope.to_string(),
            grammar: Grammar::TextMate {
                registry: Some(Arc::new(self.registry.clone())),
                compiled: OnceLock::new(),
            },
            configuration: None,
            read: OnceLock::new(),
        })
    }
}

impl std::fmt::Debug for Grammars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Grammars").finish_non_exhaustive()
    }
}

/// Where highlighting stands at the end of a line: what the line leaves
/// open (a block comment, a string, a here-document) for the next.
///
/// Keep one per line to highlight an edited line again without the lines
/// before it, and stop at the first line whose state comes out unchanged:
/// the lines after it are as they were.
#[derive(Clone, Default)]
pub struct State {
    /// The scopes open at the end of the line, inside the language's own,
    /// the outermost first.
    pub(crate) scopes: Vec<Scope>,
    /// A TextMate grammar's rule stack.
    pub(crate) stack: Option<textmate::Stack>,
    /// A fast lexer's contexts.
    pub(crate) contexts: Vec<u32>,
}

impl State {
    /// The scopes open at the end of the line, inside the language's own,
    /// the outermost first.
    pub fn scopes(&self) -> &[Scope] {
        &self.scopes
    }
}

impl PartialEq for State {
    fn eq(&self, other: &State) -> bool {
        self.scopes == other.scopes
            && self.contexts == other.contexts
            && match (&self.stack, &other.stack) {
                (None, None) => true,
                (Some(a), Some(b)) => textmate::stacks_equal(a, b),
                _ => false,
            }
    }
}

impl Eq for State {}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("scopes", &self.scopes)
            .field("contexts", &self.contexts)
            .field("rules", &self.stack.as_ref().map_or(0, |s| s.depth))
            .finish()
    }
}

impl Hash for State {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.scopes.hash(h);
        self.contexts.hash(h);
        if let Some(s) = &self.stack {
            textmate::hash_stack(s, h);
        }
    }
}

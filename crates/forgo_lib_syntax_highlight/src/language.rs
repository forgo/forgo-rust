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
    scope: String,
    pub(crate) grammar: Grammar,
    /// Its entry in forgo_lib_languages, for a built-in language.
    info: Option<&'static forgo_lib_languages::Language>,
    /// Its configuration, when given one ([`Language::with_configuration`]).
    own: Option<Box<crate::Configuration>>,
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
        // Found by the registry: only the one found is made.
        forgo_lib_languages::find(name).map(built)
    }

    /// The language for a file, as VS Code picks it: by its whole name
    /// (`Dockerfile`, `Makefile`), then a name pattern, then its longest
    /// matching extension (`.d.ts` over `.ts`), ignoring case.
    pub fn for_path(path: impl AsRef<Path>) -> Option<&'static Language> {
        forgo_lib_languages::for_path(path).map(built)
    }

    /// The language a file's first line says it is (`#!/bin/bash`,
    /// `<?xml`), as VS Code's languages recognize them.
    pub fn for_first_line(line: &str) -> Option<&'static Language> {
        forgo_lib_languages::for_first_line(line).map(built)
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
        self.own.as_deref().or_else(|| self.info?.configuration())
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
            own: Some(Box::new(configuration)),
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

/// The built-in languages (forgo_lib_languages': plain text, then VS
/// Code's), each made the first time it's wanted.
fn builtins() -> &'static [OnceLock<Language>] {
    static MADE: OnceLock<Vec<OnceLock<Language>>> = OnceLock::new();
    MADE.get_or_init(|| {
        forgo_lib_languages::all()
            .iter()
            .map(|_| OnceLock::new())
            .collect()
    })
}

/// The built-in language at `i` (plain text at 0), made if need be.
fn builtin_at(i: usize) -> &'static Language {
    builtins()[i].get_or_init(|| {
        let l = &forgo_lib_languages::all()[i];
        let owned = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        Language {
            name: l.id().to_string(),
            aliases: owned(l.aliases()),
            extensions: owned(l.extensions()),
            scope: l.scope().to_string(),
            grammar: if i == 0 {
                Grammar::Plain
            } else {
                builtin_grammar(l.id())
            },
            info: Some(l),
            own: None,
        }
    })
}

/// The highlighter's language for a registry entry.
fn built(info: &'static forgo_lib_languages::Language) -> &'static Language {
    let i = forgo_lib_languages::all()
        .iter()
        .position(|l| std::ptr::eq(l, info))
        .expect("an entry of the registry");
    builtin_at(i)
}

/// The built-in languages: plain text, then VS Code's.
fn builtin() -> impl Iterator<Item = &'static Language> {
    (0..builtins().len()).map(builtin_at)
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
            scope: scope.to_string(),
            grammar: Grammar::TextMate {
                registry: Some(Arc::new(self.registry.clone())),
                compiled: OnceLock::new(),
            },
            info: None,
            own: None,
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

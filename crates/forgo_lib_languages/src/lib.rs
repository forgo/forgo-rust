//! The languages code is written in, as VS Code knows them: their names,
//! file extensions and first lines, the TextMate grammars that colour them,
//! and the configurations that say how to edit them (comments, brackets,
//! pairs, indentation, folding). VS Code's own data (release 1.150.0), one
//! feature per language; no dependencies outside this repository.
//!
//! ```
//! use forgo_lib_languages as languages;
//!
//! # #[cfg(feature = "languages")] {
//! let rust = languages::find("rs").unwrap();
//! assert_eq!(rust.id(), "rust");
//! assert_eq!(rust.scope(), "source.rust");
//! assert_eq!(rust.configuration().unwrap().line_comment(), Some("//"));
//! assert!(rust.grammar().unwrap().json.starts_with('{'));
//!
//! assert_eq!(languages::for_path("Dockerfile").map(|l| l.id()), Some("dockerfile"));
//! assert_eq!(languages::for_first_line("#!/bin/bash").map(|l| l.id()), Some("shellscript"));
//! # }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod builtin;
mod configuration;

pub use configuration::{
    AutoClosingPair, Configuration, Indent, IndentationRules, OnEnterRule, Pattern,
};

use std::path::Path;
use std::sync::OnceLock;

/// A language, as VS Code's extensions contribute it: how it's named and
/// found, the scope of its grammar, and its configuration.
pub struct Language {
    id: &'static str,
    aliases: &'static [&'static str],
    extensions: &'static [&'static str],
    filenames: &'static [&'static str],
    patterns: &'static [&'static str],
    first_line: Option<&'static str>,
    scope: &'static str,
    /// Its configuration's JSON, and that read when first wanted (boxed:
    /// the languages stay small until then).
    configuration: Option<&'static str>,
    read: OnceLock<Option<Box<Configuration>>>,
}

impl Language {
    /// A built-in language (what `builtin.rs` lists).
    #[allow(clippy::too_many_arguments)]
    pub(crate) const fn builtin(
        id: &'static str,
        aliases: &'static [&'static str],
        extensions: &'static [&'static str],
        filenames: &'static [&'static str],
        patterns: &'static [&'static str],
        first_line: Option<&'static str>,
        scope: &'static str,
        configuration: Option<&'static str>,
    ) -> Language {
        Language {
            id,
            aliases,
            extensions,
            filenames,
            patterns,
            first_line,
            scope,
            configuration,
            read: OnceLock::new(),
        }
    }

    /// Its id: `rust`, `javascript`, `shellscript`, `plaintext`.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// Other names for it: `Rust`, `bash`, `sh`.
    pub fn aliases(&self) -> &'static [&'static str] {
        self.aliases
    }

    /// Its file extensions, with the dot: `.rs`, `.d.ts`.
    pub fn extensions(&self) -> &'static [&'static str] {
        self.extensions
    }

    /// Whole file names it's for: `Dockerfile`, `Makefile`.
    pub fn filenames(&self) -> &'static [&'static str] {
        self.filenames
    }

    /// Patterns of file names it's for (`*` and `?`): `**/.github/agents/*.md`.
    pub fn filename_patterns(&self) -> &'static [&'static str] {
        self.patterns
    }

    /// A regex (Oniguruma's) its files' first line matches, if it has one:
    /// `^#!.*\bbash\b`.
    pub fn first_line(&self) -> Option<&'static str> {
        self.first_line
    }

    /// The scope of its grammar: `source.rust`, `text.plain`.
    pub fn scope(&self) -> &'static str {
        self.scope
    }

    /// Its grammar, if this build has one (plain text has none).
    pub fn grammar(&self) -> Option<&'static Grammar> {
        grammar(self.scope)
    }

    /// How VS Code edits it: its `language-configuration.json`, read the
    /// first time it's wanted. `None` if VS Code has none for it.
    pub fn configuration(&self) -> Option<&Configuration> {
        self.read
            .get_or_init(|| {
                Configuration::from_json(self.configuration?)
                    .ok()
                    .map(Box::new)
            })
            .as_deref()
    }
}

impl std::fmt::Debug for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Language")
            .field("id", &self.id)
            .field("scope", &self.scope)
            .finish()
    }
}

/// A TextMate grammar (minified JSON, as VS Code ships it), by its scope.
#[derive(Debug)]
pub struct Grammar {
    /// Its scope name: `source.rust`.
    pub scope: &'static str,
    /// Its JSON.
    pub json: &'static str,
    /// The scopes it's injected into (VS Code's `injectTo`).
    pub inject_to: &'static [&'static str],
}

/// Plain text: no grammar, scope `text.plain`.
pub(crate) const fn plain() -> Language {
    Language::builtin(
        "plaintext",
        &["text", "plain", "txt", "Plain Text"],
        &[".txt"],
        &[],
        &[],
        None,
        "text.plain",
        Some(PLAIN),
    )
}

/// How VS Code edits plain text (`languageConfigurationRegistry.ts`): the
/// brackets pair, none of them coloured, and folding goes by indentation
/// off-side.
const PLAIN: &str = r#"{
    "brackets": [["(", ")"], ["[", "]"], ["{", "}"]],
    "surroundingPairs": [
        ["{", "}"], ["[", "]"], ["(", ")"], ["<", ">"], ["\"", "\""], ["'", "'"], ["`", "`"]
    ],
    "colorizedBracketPairs": [],
    "folding": { "offSide": true }
}"#;

/// Every language this build has: plain text, then VS Code's, by id.
pub fn all() -> &'static [Language] {
    &builtin::LANGUAGES
}

/// Every grammar this build has, by scope (including those of no language
/// of their own, injected or included by others).
pub fn grammars() -> &'static [Grammar] {
    builtin::GRAMMARS
}

/// The grammar with this scope, if this build has it.
pub fn grammar(scope: &str) -> Option<&'static Grammar> {
    grammars().iter().find(|g| g.scope == scope)
}

/// The language with this name, ignoring ASCII case: its id (`rust`,
/// `shellscript`), an alias (`Rust`, `bash`, `sh`), or one of its
/// extensions without the dot (`rs`). Plain text is `plaintext`, `text` or
/// `txt`.
pub fn find(name: &str) -> Option<&'static Language> {
    let all = all();
    let name = name.trim();
    let ext = format!(".{name}");
    all.iter()
        .find(|l| l.id.eq_ignore_ascii_case(name))
        .or_else(|| {
            all.iter()
                .find(|l| l.aliases.iter().any(|a| a.eq_ignore_ascii_case(name)))
        })
        .or_else(|| {
            all.iter()
                .find(|l| l.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext)))
        })
}

/// The language for a file, as VS Code picks it: by its whole name
/// (`Dockerfile`, `Makefile`), then a name pattern, then its longest
/// matching extension (`.d.ts` over `.ts`), ignoring case.
pub fn for_path(path: impl AsRef<Path>) -> Option<&'static Language> {
    let name = path.as_ref().file_name()?.to_str()?;
    let all = all();
    let lower = name.to_lowercase();
    if let Some(l) = all
        .iter()
        .find(|l| l.filenames.iter().any(|f| f.to_lowercase() == lower))
    {
        return Some(l);
    }
    if let Some(l) = all
        .iter()
        .find(|l| l.patterns.iter().any(|p| glob(p, name)))
    {
        return Some(l);
    }
    let mut best: Option<(&Language, usize)> = None;
    for l in all {
        for e in l.extensions {
            if lower.ends_with(&e.to_lowercase()) && best.is_none_or(|(_, n)| e.len() > n) {
                best = Some((l, e.len()));
            }
        }
    }
    best.map(|(l, _)| l)
}

/// The language a file's first line says it is (`#!/bin/bash`, `<?xml`),
/// as VS Code's languages recognize them.
pub fn for_first_line(line: &str) -> Option<&'static Language> {
    let mut cache = forgo_lib_regex::Cache::default();
    all().iter().find(|l| {
        l.first_line.is_some_and(|f| {
            forgo_lib_regex::Regex::new(f)
                .ok()
                .and_then(|re| re.search(line, 0, &mut cache).ok().flatten())
                .is_some()
        })
    })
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

/// Why a configuration's JSON can't be read: it isn't JSON (with
/// comments), and where.
#[derive(Clone, Debug)]
pub struct Error {
    json: forgo_lib_json::Error,
}

impl Error {
    pub(crate) fn json(json: forgo_lib_json::Error) -> Error {
        Error { json }
    }

    /// What went wrong, without where.
    pub fn message(&self) -> &str {
        self.json.message()
    }

    /// The line (from 1) it went wrong on, if known.
    pub fn line(&self) -> Option<usize> {
        self.json.line()
    }

    /// The column (from 1, in characters) it went wrong at, if known.
    pub fn column(&self) -> Option<usize> {
        self.json.column()
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.line(), self.column()) {
            (Some(line), Some(column)) => {
                write!(f, "{} at line {line}, column {column}", self.message())
            }
            _ => f.write_str(self.message()),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.json)
    }
}

// Everything public can be shared and sent between threads.
const _: () = {
    const fn shareable<T: Send + Sync>() {}
    shareable::<Language>();
    shareable::<Grammar>();
    shareable::<Configuration>();
    shareable::<Error>();
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding() {
        assert_eq!(find("txt").map(|l| l.id()), Some("plaintext"));
        assert_eq!(all()[0].id(), "plaintext");
        assert!(all()[0].grammar().is_none());
        assert!(glob("tsconfig.*.json", "tsconfig.app.JSON"));
        assert!(glob("?.md", "a.md"));
        assert!(!glob("tsconfig.*.json", "tsconfig.json"));
        #[cfg(feature = "languages")]
        {
            assert_eq!(find("Rust").map(|l| l.id()), Some("rust"));
            assert_eq!(find("yml").map(|l| l.id()), Some("yaml"));
            assert_eq!(find("c++").map(|l| l.id()), Some("cpp"));
            assert_eq!(for_path("a.d.ts").map(|l| l.id()), Some("typescript"));
            assert_eq!(for_path("Makefile").map(|l| l.id()), Some("makefile"));
            assert!(grammars().len() >= 80);
            // Every language's grammar is here.
            for l in &all()[1..] {
                assert!(l.grammar().is_some(), "{}", l.id());
            }
        }
    }
}

//! [`Language`] and [`State`]: what to highlight code as, and where a line
//! leaves off.

use crate::scope::Scope;
use std::path::Path;

/// A language code can be highlighted as: its names, the files it is for,
/// and its grammar.
///
/// Plain text is the only language so far; the grammars come next.
///
/// ```
/// use forgo_lib_syntax_highlight::Language;
///
/// let text = Language::find("Text").unwrap();
/// assert_eq!(text.name(), "text");
/// assert_eq!(text.scope().as_str(), "text.plain");
/// assert_eq!(Language::for_path("notes.txt").map(|l| l.name()), Some("text"));
/// assert!(Language::find("cobol").is_none());
/// ```
pub struct Language {
    name: &'static str,
    aliases: &'static [&'static str],
    extensions: &'static [&'static str],
    scope: &'static str,
    pub(crate) grammar: Grammar,
}

/// How a language's lines are turned into scopes.
pub(crate) enum Grammar {
    /// No scopes but the language's own.
    Plain,
}

static PLAIN_TEXT: Language = Language {
    name: "text",
    aliases: &["plaintext", "plain", "txt"],
    extensions: &["txt", "text"],
    scope: "text.plain",
    grammar: Grammar::Plain,
};

static ALL: [&Language; 1] = [&PLAIN_TEXT];

impl Language {
    /// Plain text: no scopes but `text.plain`.
    pub fn plain_text() -> &'static Language {
        &PLAIN_TEXT
    }

    /// The language with this name or alias, ignoring ASCII case (as a
    /// Markdown code block names it: `rust`, `js`, `text`).
    pub fn find(name: &str) -> Option<&'static Language> {
        ALL.iter().copied().find(|l| {
            l.name.eq_ignore_ascii_case(name)
                || l.aliases.iter().any(|a| a.eq_ignore_ascii_case(name))
        })
    }

    /// The language for a file, by its extension (ignoring ASCII case).
    pub fn for_path(path: impl AsRef<Path>) -> Option<&'static Language> {
        let ext = path.as_ref().extension()?.to_str()?;
        ALL.iter()
            .copied()
            .find(|l| l.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)))
    }

    /// Every language this build has.
    pub fn all() -> impl Iterator<Item = &'static Language> {
        ALL.iter().copied()
    }

    /// The language's name.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Other names it is found by.
    pub fn aliases(&self) -> &'static [&'static str] {
        self.aliases
    }

    /// The file extensions it is for, without dots.
    pub fn extensions(&self) -> &'static [&'static str] {
        self.extensions
    }

    /// The scope of all its code: `source.rust`, `text.plain`.
    pub fn scope(&self) -> Scope {
        Scope::new(self.scope)
    }

    /// The state before the first line.
    pub fn start(&self) -> State {
        State::default()
    }
}

impl std::fmt::Debug for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Language")
            .field("name", &self.name)
            .finish()
    }
}

/// Where highlighting stands at the end of a line: what the line leaves
/// open (a block comment, a string, a here-document) for the next.
///
/// Keep one per line to highlight an edited line again without the lines
/// before it, and stop at the first line whose state comes out unchanged:
/// the lines after it are as they were.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct State {
    /// The scopes open at the end of the line, inside the language's own,
    /// the outermost first.
    pub(crate) scopes: Vec<Scope>,
}

impl State {
    /// The scopes open at the end of the line, inside the language's own,
    /// the outermost first.
    pub fn scopes(&self) -> &[Scope] {
        &self.scopes
    }
}

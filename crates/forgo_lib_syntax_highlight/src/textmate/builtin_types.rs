//! What `builtin.rs` (generated) lists.

/// A built-in grammar: its scope, its JSON, its patterns compiled ahead
/// (see `stored`), and the scopes it's injected into.
pub(crate) struct BuiltinGrammar {
    pub(crate) scope: &'static str,
    pub(crate) json: &'static str,
    pub(crate) programs: &'static [u8],
    pub(crate) inject_to: &'static [&'static str],
}

/// A built-in language, as VS Code's extensions contribute it.
pub(crate) struct BuiltinLanguage {
    pub(crate) id: &'static str,
    pub(crate) aliases: &'static [&'static str],
    pub(crate) extensions: &'static [&'static str],
    pub(crate) filenames: &'static [&'static str],
    pub(crate) patterns: &'static [&'static str],
    pub(crate) first_line: Option<&'static str>,
    pub(crate) scope: &'static str,
    /// Its `language-configuration.json`, minified.
    pub(crate) configuration: Option<&'static str>,
}

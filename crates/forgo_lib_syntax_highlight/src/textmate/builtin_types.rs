//! A built-in grammar, as the tokenizer takes it: forgo_lib_languages'
//! grammar, with its patterns compiled ahead (`builtin.rs`, generated).

/// A built-in grammar: its scope, its JSON, its patterns compiled ahead
/// (see `stored`), and the scopes it's injected into.
pub(crate) struct BuiltinGrammar {
    pub(crate) scope: &'static str,
    pub(crate) json: &'static str,
    pub(crate) programs: &'static [u8],
    pub(crate) inject_to: &'static [&'static str],
}

/// The built-in grammars: each of forgo_lib_languages', with its stored
/// programs (none if `builtin.rs` has none for it).
pub(crate) fn grammars() -> Vec<BuiltinGrammar> {
    // Both by scope: each grammar's programs found by a binary search.
    let programs = super::builtin::PROGRAMS;
    forgo_lib_languages::grammars()
        .iter()
        .map(|g| BuiltinGrammar {
            scope: g.scope,
            json: g.json,
            programs: programs
                .binary_search_by(|(s, _)| s.cmp(&g.scope))
                .map_or(&[][..], |i| programs[i].1),
            inject_to: g.inject_to,
        })
        .collect()
}

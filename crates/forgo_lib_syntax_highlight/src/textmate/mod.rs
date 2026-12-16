//! The `textmate` backend: TextMate grammars (VS Code's and any other),
//! tokenized as vscode-textmate tokenizes them, on the regex engine.
//!
//! - `raw.rs` and `plist.rs` read grammars (JSON and property lists).
//! - `grammar.rs` compiles their rules (vscode-textmate's `RuleFactory`),
//!   with includes across grammars and injections.
//! - `rule.rs` holds the rules and their patterns (`RegExpSource`).
//! - `tokenize.rs` tokenizes lines (`_tokenizeString`).
//! - `matcher.rs` parses injection selectors.

mod builtin;
mod builtin_types;
mod grammar;
mod matcher;
mod plist;
mod raw;
mod rule;
mod stored;
mod tokenize;

#[cfg(test)]
mod golden;

#[allow(unused_imports)]
pub(crate) use grammar::{Grammar, Registry};
#[allow(unused_imports)]
pub(crate) use raw::RawGrammar;
#[cfg(test)]
pub(crate) use tokenize::vscode_tokens;
#[allow(unused_imports)]
pub(crate) use tokenize::{
    ScopeNode, Scopes, Stack, Token, Tokenizer, hash_stack, scope_names, scope_names_into,
    stacks_equal,
};

pub(crate) use builtin::{grammars as builtin_grammars, languages as builtin_languages};
pub(crate) use builtin_types::BuiltinLanguage;

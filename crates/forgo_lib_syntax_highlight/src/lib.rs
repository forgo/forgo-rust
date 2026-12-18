//! Syntax highlighting: code coloured as VS Code colours it, written as
//! HTML (with classes or inline styles) or for a terminal (ANSI).
//!
//! ```
//! use forgo_lib_syntax_highlight::{Highlighter, Language, Theme, html};
//!
//! // Rust, with a built-in theme, as inline styles.
//! let rust = Language::find("rust").unwrap();
//! let options = html::Options::inline(Theme::github_dark_default()).with_pre(false);
//! assert_eq!(
//!     Highlighter::new(rust).to_html("match", &options),
//!     "<span style=\"color:#ff7b72\">match</span>"
//! );
//! ```
//!
//! # Where to start
//!
//! | To | Use |
//! |---|---|
//! | highlight code in a language | [`Highlighter`], [`Language::find`], [`Language::for_path`] |
//! | highlight with your own TextMate grammars | [`Grammars`] |
//! | write HTML: scope classes, Pygments' classes, or inline styles | [`html::Writer`], [`html::Options`] |
//! | write for a terminal | [`ansi::Writer`], [`ansi::Options`] |
//! | use a built-in theme | [`Theme::github_dark_default`] and the others, [`Theme::builtin`] |
//! | load a VS Code theme | [`Theme::from_vscode_json`], [`Theme::read`] |
//! | a stylesheet for HTML with classes | [`Theme::css`], [`CssOptions`] |
//! | the style of some scopes | [`Theme::style`], [`Style`] |
//! | draw your own scopes, or take them | [`Render`], [`Scope`] |
//! | keep an edited text highlighted, for a live editor | [`Document`], [`Position`] |
//! | an outline: functions, classes, types, headings, with the lines each spans | [`Document::symbols`] |
//! | brackets as VS Code colours and matches them | [`Document::brackets`], [`Document::matching_bracket`] |
//! | edit as VS Code does in the language: pairs closed, Enter indented, comments toggled | [`Document::typing`], [`Document::enter`], [`Document::backspace`], [`Document::toggle_line_comment`] |
//! | highlight line by line yourself | [`Highlighter::render_line`], [`State`] |
//! | how VS Code edits a language: comments, brackets, indentation | [`Language::configuration`], [`Configuration`] |
//! | handle errors loading a theme or grammar | [`Error`], [`ErrorKind`] |
//!
//! # Features
//!
//! | Feature | Default | Adds |
//! |---|---|---|
//! | `themes` | on | the built-in themes: GitHub Light and Dark (default and high contrast), One Dark Pro, Solarized Light and Dark |
//! | `languages` | on | all of VS Code's built-in languages (72), each a `lang-*` feature below |
//! | `markdown` | off | [`html::Options`] as a [`forgo_lib_markdown::Highlighter`]: Markdown's code blocks highlighted |
//! | `fast` | on | fast lexers of our own for the languages that have one (JSON, JSON with comments, JSON Lines and Rust so far): VS Code's scopes, character for character, without a regex engine; without it, every language runs its TextMate grammar |
//! | `lang-<id>` | with `languages` | one language, named by its VS Code id (`lang-rust`, `lang-javascript`, `lang-shellscript`), with the grammars it includes (HTML's CSS and JavaScript) |
//!
//! Code is tokenized exactly as VS Code tokenizes it (vscode-textmate's
//! rules, on a regex engine with Oniguruma's meaning), and themes match
//! scopes as VS Code matches them. No dependencies outside this
//! repository, no `unsafe`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

pub mod ansi;
mod document;
mod editing;
mod error;
mod escape;
#[cfg(feature = "fast")]
// The lexers share a toolkit: a build without all of them leaves some of it
// unused (the build with every feature still checks it all).
#[cfg_attr(
    not(all(
        feature = "lang-json",
        feature = "lang-jsonc",
        feature = "lang-jsonl",
        feature = "lang-rust"
    )),
    allow(dead_code, unused_macros, unused_imports)
)]
mod fast;
mod highlight;
pub mod html;
mod language;
#[cfg(feature = "markdown")]
mod markdown;
mod outline;
mod paint;
/// The regex engine the tokenizer runs (its own crate).
use forgo_lib_regex as regex;
mod render;
mod scope;
mod style;
mod swar;
mod textmate;
mod theme;

pub use document::{Bracket, Document};
pub use editing::Typing;
pub use error::{Error, ErrorKind, Result};
pub use forgo_lib_languages::{
    AutoClosingPair, Configuration, Indent, IndentationRules, OnEnterRule, Pattern,
};
pub use forgo_lib_text::{Edit, Position, Text};
pub use highlight::Highlighter;
pub use language::{Grammars, Language, State};
pub use outline::{Symbol, SymbolKind};
pub use render::Render;
pub use scope::Scope;
pub use style::{Color, FontStyle, Style};
pub use theme::{CssOptions, Theme, ThemeKind};

// Every public type can be shared and sent between threads.
const _: () = {
    const fn shareable<T: Send + Sync>() {}
    shareable::<Document<'static>>();
    shareable::<Edit>();
    shareable::<Symbol>();
    shareable::<Typing>();
    shareable::<Error>();
    shareable::<Highlighter<'static>>();
    shareable::<Language>();
    shareable::<State>();
    shareable::<Scope>();
    shareable::<Style>();
    shareable::<Theme>();
    shareable::<CssOptions<'static>>();
    shareable::<html::Options<'static>>();
    shareable::<html::Writer<'static>>();
    shareable::<ansi::Options<'static>>();
    shareable::<ansi::Writer<'static>>();
};

//! Syntax highlighting: code coloured as VS Code colours it, written as
//! HTML (with classes or inline styles) or for a terminal (ANSI).
//!
//! ```
//! use forgo_lib_syntax_highlight::{Render, Scope, Theme, html};
//!
//! // Draw scopes with a built-in theme, as inline styles.
//! let theme = Theme::github_dark_default();
//! let mut w = html::Writer::new(&html::Options::inline(theme).with_pre(false));
//! w.push(Scope::new("keyword.control.rust"));
//! w.text("match");
//! w.pop();
//! assert_eq!(w.finish(), "<span style=\"color:#ff7b72\">match</span>");
//! ```
//!
//! # Where to start
//!
//! | To | Use |
//! |---|---|
//! | highlight code in a language | [`Highlighter`], [`Language`] |
//! | write HTML: scope classes, Pygments' classes, or inline styles | [`html::Writer`], [`html::Options`] |
//! | write for a terminal | [`ansi::Writer`], [`ansi::Options`] |
//! | use a built-in theme | [`Theme::github_dark_default`] and the others, [`Theme::builtin`] |
//! | load a VS Code theme | [`Theme::from_vscode_json`], [`Theme::read`] |
//! | a stylesheet for HTML with classes | [`Theme::css`], [`CssOptions`] |
//! | the style of some scopes | [`Theme::style`], [`Style`] |
//! | draw your own scopes, or take them | [`Render`], [`Scope`] |
//! | highlight line by line, as an editor does | [`Highlighter::render_line`], [`State`] |
//! | handle errors loading a theme | [`Error`], [`ErrorKind`] |
//!
//! # Features
//!
//! | Feature | Default | Adds |
//! |---|---|---|
//! | `themes` | on | the built-in themes: GitHub Light and Dark (default and high contrast), One Dark Pro, Solarized Light and Dark |
//!
//! Themes match scopes exactly as VS Code does (vscode-textmate's rules,
//! and VS Code's way of reading a theme file). No dependencies outside
//! this repository, no `unsafe`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

pub mod ansi;
mod error;
mod escape;
mod highlight;
pub mod html;
mod language;
mod paint;
#[allow(dead_code)]
mod regex;
mod render;
mod scope;
mod style;
mod swar;
#[allow(dead_code)]
mod textmate;
mod theme;

pub use error::{Error, ErrorKind, Result};
pub use highlight::Highlighter;
pub use language::{Language, State};
pub use render::Render;
pub use scope::Scope;
pub use style::{Color, FontStyle, Style};
pub use theme::{CssOptions, Theme, ThemeKind};

// Every public type can be shared and sent between threads.
const _: () = {
    const fn shareable<T: Send + Sync>() {}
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

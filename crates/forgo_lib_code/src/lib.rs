//! A headless code editor core: a document kept highlighted as it's
//! edited, with what an editor shows over it (brackets, folding, an
//! outline) and VS Code's editing rules for its language (pairs closed as
//! they're typed, Enter indented, comments toggled). No UI: a browser, a
//! terminal or a native app draws it.
//!
//! ```
//! use forgo_lib_code::{Document, Language, Position};
//!
//! let rust = Language::find("rust").unwrap();
//! let mut doc = Document::new(rust, "fn main() {\n    let x = f;\n}\n");
//!
//! // Typing `(` before the `;` closes the pair, as VS Code does in Rust.
//! let at = Position::new(1, 13);
//! let typed = doc.typing(at, at, "(", &[]);
//! assert_eq!(typed.edit.text, "()");
//! doc.edit(typed.edit.from, typed.edit.to, &typed.edit.text);
//! assert_eq!(doc.line(1), "    let x = f();");
//!
//! // Its brackets, folding and outline.
//! assert_eq!(doc.folding_ranges(4), vec![(0, 1)]);
//! assert_eq!(doc.symbols(4)[0].name, "main");
//! ```
//!
//! # Where to start
//!
//! | To | Use |
//! |---|---|
//! | edit with many cursors, as VS Code does: its commands, undo | [`Editor`], [`Command`] |
//! | keep an edited text highlighted, for a live editor | [`Document`], [`Document::edit`], [`Document::render_line`] |
//! | edit as VS Code does in the language: pairs closed, Enter indented, comments toggled | [`Document::typing`], [`Document::enter`], [`Document::backspace`], [`Document::toggle_line_comment`] |
//! | brackets as VS Code colours and matches them | [`Document::brackets`], [`Document::matching_bracket`] |
//! | folding, by indentation and markers | [`Document::folding_ranges`] |
//! | an outline: functions, classes, types, headings, with the lines each spans | [`Document::symbols`] |
//!
//! # Features
//!
//! | Feature | Default | Adds |
//! |---|---|---|
//! | `languages` | on | the highlighter's built-in languages (VS Code's 72); `forgo_lib_syntax_highlight`'s `lang-<id>` features turn on one at a time |
//! | `fast` | on | the highlighter's fast lexers (JSON and Rust so far) |

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod case;
mod comments;
mod document;
mod editing;
mod editor;
mod edits;
mod find;
mod ids;
mod indent;
mod lines;
mod mouse;
mod moves;
mod multicursor;
mod outline;
mod pairs;
mod rules;
mod words;

pub use case::Case;
pub use document::{Bracket, Document, Edited};
pub use editing::Typing;
pub use editor::{
    AutoClosed, AutoClosing, AutoIndent, AutoSurround, Command, Direction, Editor, Options, Unit,
};
pub use edits::Clipboard;
pub use forgo_lib_syntax_highlight::{Language, Render, Scope};
pub use forgo_lib_text::{Cursor, Cursors, Edit, Position, Selection, Text};
pub use multicursor::ColumnMove;
pub use outline::{Symbol, SymbolKind};
pub use words::Stop;

// Everything public can be shared and sent between threads.
const _: () = {
    const fn shareable<T: Send + Sync>() {}
    shareable::<Document<'static>>();
    shareable::<Bracket>();
    shareable::<Typing>();
    shareable::<Symbol>();
    shareable::<Editor<'static>>();
    shareable::<Command>();
};

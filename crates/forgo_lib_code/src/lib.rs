//! A headless code editor core: a document kept highlighted as it's
//! edited, with what an editor shows over it (brackets, folding, an
//! outline) and VS Code's editing rules for its language (pairs closed as
//! they're typed, Enter indented, comments toggled). No UI: a browser, a
//! terminal or a native app draws it.
//!
//! ```
//! use forgo_lib_code::{Command, Editor, Language, Position, Selection};
//!
//! let rust = Language::find("rust").unwrap();
//! let mut editor = Editor::new(rust, "fn main() {\n    let x = f;\n}\n");
//!
//! // Typing `(` before the `;` closes the pair, as VS Code does in Rust.
//! editor.set_selections(&[Selection::caret(Position::new(1, 13))]);
//! editor.run(Command::Type("(".into()));
//! assert_eq!(editor.text().line(1), "    let x = f();");
//!
//! // Its brackets, folding and outline.
//! let doc = editor.document_mut();
//! assert_eq!(doc.folding_ranges(4), vec![(0, 1)]);
//! assert_eq!(doc.symbols(4)[0].name, "main");
//! ```
//!
//! # Where to start
//!
//! | To | Use |
//! |---|---|
//! | edit with many cursors, as VS Code does in the language: its commands (pairs closed, Enter indented, comments toggled), undo | [`Editor`], [`Command`] |
//! | keep an edited text highlighted, for a live editor | [`Document`], [`Document::edit`], [`Document::render_line`] |
//! | a line in pieces with their roles, for a palette of your own | [`Document::tokens`], [`Role`] |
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
mod role;
mod rules;
mod words;

pub use case::Case;
pub use document::{Bracket, Document, Edited};
pub use editor::{
    AutoClosed, AutoClosing, AutoIndent, AutoSurround, Command, Direction, Editor, Options, Unit,
};
pub use edits::Clipboard;
pub use forgo_lib_syntax_highlight::{Language, Render, Scope};
pub use forgo_lib_text::{Cursor, Cursors, Edit, Position, Selection, Text};
pub use multicursor::ColumnMove;
pub use outline::{Symbol, SymbolKind};
pub use role::Role;
pub use words::Stop;

// Everything public can be shared and sent between threads.
const _: () = {
    const fn shareable<T: Send + Sync>() {}
    shareable::<Document<'static>>();
    shareable::<Bracket>();
    shareable::<Symbol>();
    shareable::<Editor<'static>>();
    shareable::<Command>();
};

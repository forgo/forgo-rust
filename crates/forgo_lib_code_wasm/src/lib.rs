//! [forgo_lib_code] in the browser: the engine an editor in the page
//! drives. [`Document`] keeps a text highlighted as it's edited, with VS
//! Code's editing rules, brackets, folding and an outline, in UTF-16
//! columns as JavaScript counts them.
//!
//! [`Engine`] is a whole editor's core: many cursors, undo, and VS Code's
//! commands by their IDs.
//!
//! It is built on [forgo_lib_syntax_highlight_wasm], whose languages
//! (built in, or added at runtime), themes and exports it shares: one
//! WebAssembly module does both.
//!
//! ```
//! use forgo_lib_code_wasm::Document;
//!
//! let mut doc = Document::new("let x = f;\n", "rust").unwrap();
//! // Typing `(` before the `;` closes the pair, as VS Code does.
//! let k = doc.typing([0, 9], [0, 9], "(", &[]).unwrap();
//! assert_eq!(k.text, "()");
//! assert_eq!(doc.line(0).unwrap(), "let x = f();");
//! ```

// Our own code has no `unsafe`; what wasm-bindgen generates has.
#![cfg_attr(not(feature = "wasm"), forbid(unsafe_code))]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod document;
mod engine;
#[cfg(feature = "wasm")]
mod js;

pub use document::{Document, Keystroke};
pub use engine::Engine;
pub use forgo_lib_code::{Clipboard, Edited};

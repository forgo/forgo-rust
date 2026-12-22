//! [forgo_lib_code] in the browser: the engine an editor in the page
//! drives, in UTF-16 columns as JavaScript counts them. [`Engine`] is a
//! whole editor's core: a text kept highlighted as it's edited, many
//! cursors, undo, and VS Code's commands by their IDs, with its brackets,
//! folding and outline. [`Document`] is the text alone.
//!
//! It is built on [forgo_lib_syntax_highlight_wasm], whose languages
//! (built in, or added at runtime), themes and exports it shares: one
//! WebAssembly module does both.
//!
//! ```
//! use forgo_lib_code_wasm::Engine;
//!
//! let mut engine = Engine::new("let x = f;\n", "rust").unwrap();
//! // Typing `(` before the `;` closes the pair, as VS Code does.
//! engine.set_selections(&[0, 9, 0, 9]);
//! engine.command("type", r#"{ "text": "(" }"#).unwrap();
//! assert_eq!(engine.line(0).unwrap(), "let x = f();");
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

pub use document::Document;
pub use engine::Engine;
pub use forgo_lib_code::{Clipboard, Edited};

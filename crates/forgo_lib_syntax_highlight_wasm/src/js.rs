//! The exports to JavaScript (wasm-bindgen): the crate's functions, with
//! errors as JavaScript `Error`s and names in camel case.

use wasm_bindgen::prelude::*;

/// A `Result` with a message as one with a JavaScript `Error`.
pub fn js<T>(r: Result<T, String>) -> Result<T, JsError> {
    r.map_err(|e| JsError::new(&e))
}

/// `code` highlighted as `language`: see [`crate::highlight`].
#[wasm_bindgen]
pub fn highlight(
    code: &str,
    language: &str,
    format: &str,
    theme: &str,
    pre: bool,
    lines: bool,
) -> Result<String, JsError> {
    js(crate::highlight(code, language, format, theme, pre, lines))
}

/// A stylesheet for HTML with classes: see [`crate::stylesheet`].
#[wasm_bindgen]
pub fn stylesheet(theme: &str, format: &str, selector: &str) -> Result<String, JsError> {
    js(crate::stylesheet(theme, format, selector))
}

/// The languages to highlight: see [`crate::languages`].
#[wasm_bindgen]
pub fn languages() -> Vec<String> {
    crate::languages()
}

/// A theme's default text and background colours: see [`crate::colors`].
#[wasm_bindgen]
pub fn colors(theme: &str) -> Result<Vec<String>, JsError> {
    js(crate::colors(theme))
}

/// An editor's colours with a theme: see [`crate::editor_colors`].
#[wasm_bindgen(js_name = editorColors)]
pub fn editor_colors(theme: &str) -> Result<Vec<String>, JsError> {
    js(crate::editor_colors(theme))
}

/// The built-in themes' names.
#[wasm_bindgen]
pub fn themes() -> Vec<String> {
    crate::themes()
}

/// Adds a TextMate grammar: see [`crate::add_grammar`].
#[wasm_bindgen(js_name = addGrammar)]
pub fn add_grammar(json: &str, names: Vec<String>) -> Result<String, JsError> {
    js(crate::add_grammar(json, names))
}

/// Adds a language configuration to a grammar added: see
/// [`crate::add_configuration`].
#[wasm_bindgen(js_name = addConfiguration)]
pub fn add_configuration(name: &str, json: &str) -> Result<(), JsError> {
    js(crate::add_configuration(name, json))
}

/// The grammars still to add for a grammar's includes: see
/// [`crate::missing`].
#[wasm_bindgen]
pub fn missing(scope: &str) -> Vec<String> {
    crate::missing(scope)
}

/// Ranges for the CSS Custom Highlight API: see [`crate::ranges`].
#[wasm_bindgen]
pub fn ranges(code: &str, language: &str, theme: &str) -> Result<HighlightRanges, JsError> {
    js(crate::ranges(code, language, theme)).map(HighlightRanges)
}

/// [`crate::Ranges`], for JavaScript.
#[wasm_bindgen]
pub struct HighlightRanges(crate::Ranges);

impl From<crate::Ranges> for HighlightRanges {
    fn from(r: crate::Ranges) -> HighlightRanges {
        HighlightRanges(r)
    }
}

#[wasm_bindgen]
impl HighlightRanges {
    /// Each range as its start, end (UTF-16 code units) and style's index
    /// in `names`.
    #[wasm_bindgen(getter)]
    pub fn offsets(&self) -> Vec<u32> {
        self.0.offsets.clone()
    }

    /// The highlight names, one per style.
    #[wasm_bindgen(getter)]
    pub fn names(&self) -> Vec<String> {
        self.0.names.clone()
    }

    /// A `::highlight()` rule for each name.
    #[wasm_bindgen(getter)]
    pub fn css(&self) -> String {
        self.0.css.clone()
    }
}

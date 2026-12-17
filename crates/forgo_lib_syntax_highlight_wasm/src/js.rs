//! The exports to JavaScript (wasm-bindgen): the crate's functions, with
//! errors as JavaScript `Error`s and names in camel case.

use wasm_bindgen::prelude::*;

fn js<T>(r: Result<T, String>) -> Result<T, JsError> {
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

/// A text being edited, highlighted as it changes: see
/// [`crate::Document`]. Columns are in UTF-16 code units.
#[wasm_bindgen]
pub struct Document(crate::Document);

#[wasm_bindgen]
impl Document {
    /// A document of `code` in `language`.
    #[wasm_bindgen(constructor)]
    pub fn new(code: &str, language: &str) -> Result<Document, JsError> {
        js(crate::Document::new(code, language)).map(Document)
    }

    /// How many lines it has.
    #[wasm_bindgen(getter, js_name = lineCount)]
    pub fn line_count(&self) -> usize {
        self.0.line_count()
    }

    /// Line `i`, without its line break.
    pub fn line(&self, i: usize) -> Result<String, JsError> {
        js(self.0.line(i))
    }

    /// The whole text.
    pub fn text(&self) -> String {
        self.0.text()
    }

    /// Replaces the text between two places (line, UTF-16 column) with
    /// `text`.
    pub fn edit(
        &mut self,
        from_line: usize,
        from_column: usize,
        to_line: usize,
        to_column: usize,
        text: &str,
    ) -> Result<(), JsError> {
        js(self
            .0
            .edit(from_line, from_column, to_line, to_column, text))
    }

    /// Highlights up to `lines` more lines; whether all are highlighted.
    pub fn highlight(&mut self, lines: usize) -> bool {
        self.0.highlight(lines)
    }

    /// The lines whose highlighting changed, `[start, end]`, or empty.
    #[wasm_bindgen(js_name = takeChanged)]
    pub fn take_changed(&mut self) -> Vec<u32> {
        self.0.take_changed()
    }

    /// Line `i` as HTML: see [`crate::Document::line_html`].
    #[wasm_bindgen(js_name = lineHtml)]
    pub fn line_html(&mut self, i: usize, format: &str, theme: &str) -> Result<String, JsError> {
        js(self.0.line_html(i, format, theme))
    }

    /// Line `i` as ranges for the CSS Custom Highlight API.
    #[wasm_bindgen(js_name = lineRanges)]
    pub fn line_ranges(&mut self, i: usize, theme: &str) -> Result<HighlightRanges, JsError> {
        js(self.0.line_ranges(i, theme)).map(HighlightRanges)
    }
}

//! The exports to JavaScript (wasm-bindgen): [`crate::Document`] and what
//! it gives, with errors as JavaScript `Error`s and names in camel case.
//! forgo_lib_syntax_highlight_wasm's exports come along with them.

use forgo_lib_syntax_highlight_wasm::js::{HighlightRanges, js};
use wasm_bindgen::prelude::*;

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

    /// Typing `text`: see [`crate::Document::typing`]. `closed` holds
    /// `[line, column, …]`.
    pub fn typing(
        &mut self,
        anchor_line: usize,
        anchor_column: usize,
        head_line: usize,
        head_column: usize,
        text: &str,
        closed: Vec<usize>,
    ) -> Result<Keystroke, JsError> {
        js(self.0.typing(
            [anchor_line, anchor_column],
            [head_line, head_column],
            text,
            &closed,
        ))
        .map(Keystroke)
    }

    /// Enter: see [`crate::Document::enter`].
    pub fn enter(
        &mut self,
        anchor_line: usize,
        anchor_column: usize,
        head_line: usize,
        head_column: usize,
        indent: &str,
    ) -> Result<Keystroke, JsError> {
        js(self.0.enter(
            [anchor_line, anchor_column],
            [head_line, head_column],
            indent,
        ))
        .map(Keystroke)
    }

    /// Backspace: see [`crate::Document::backspace`].
    pub fn backspace(
        &mut self,
        anchor_line: usize,
        anchor_column: usize,
        head_line: usize,
        head_column: usize,
        closed: Vec<usize>,
        indent: usize,
    ) -> Result<Keystroke, JsError> {
        js(self.0.backspace(
            [anchor_line, anchor_column],
            [head_line, head_column],
            &closed,
            indent,
        ))
        .map(Keystroke)
    }

    /// Lines commented or uncommented: see
    /// [`crate::Document::toggle_line_comment`].
    #[wasm_bindgen(js_name = toggleLineComment)]
    pub fn toggle_line_comment(
        &mut self,
        anchor_line: usize,
        anchor_column: usize,
        head_line: usize,
        head_column: usize,
    ) -> Result<Option<Keystroke>, JsError> {
        js(self
            .0
            .toggle_line_comment([anchor_line, anchor_column], [head_line, head_column]))
        .map(|k| k.map(Keystroke))
    }

    /// Line `i` as HTML with its brackets marked: see
    /// [`crate::Document::line_html_with`].
    #[wasm_bindgen(js_name = lineHtmlWith)]
    pub fn line_html_with(
        &mut self,
        i: usize,
        format: &str,
        theme: &str,
        brackets: bool,
    ) -> Result<String, JsError> {
        js(self.0.line_html_with(i, format, theme, brackets))
    }

    /// The document's outline: see [`crate::Document::symbols`].
    pub fn symbols(&mut self, tab_size: usize) -> Outline {
        let (names, kinds, places) = self.0.symbols(tab_size);
        Outline {
            names,
            kinds,
            places,
        }
    }

    /// The ranges of lines that fold: see
    /// [`crate::Document::folding_ranges`].
    #[wasm_bindgen(js_name = foldingRanges)]
    pub fn folding_ranges(&mut self, tab_size: usize) -> Vec<usize> {
        self.0.folding_ranges(tab_size)
    }

    /// The bracket at a place and its pair: see
    /// [`crate::Document::matching_bracket`].
    #[wasm_bindgen(js_name = matchingBracket)]
    pub fn matching_bracket(&mut self, line: usize, column: usize) -> Result<Vec<usize>, JsError> {
        js(self.0.matching_bracket(line, column))
    }

    /// Line `i` as ranges for the CSS Custom Highlight API.
    #[wasm_bindgen(js_name = lineRanges)]
    pub fn line_ranges(&mut self, i: usize, theme: &str) -> Result<HighlightRanges, JsError> {
        js(self.0.line_ranges(i, theme)).map(HighlightRanges::from)
    }
}

/// What a keystroke did: see [`crate::Keystroke`].
#[wasm_bindgen]
pub struct Keystroke(crate::Keystroke);

#[wasm_bindgen]
impl Keystroke {
    /// `[fromLine, fromColumn, toLine, toColumn, anchorLine, anchorColumn,
    /// headLine, headColumn, closedLine, closedColumn]` (closed: -1 if
    /// none), columns in UTF-16.
    pub fn places(&self) -> Vec<i32> {
        let k = &self.0;
        let n = |x: usize| x as i32;
        let (cl, cc) = k.closed.map_or((-1, -1), |[l, c]| (n(l), n(c)));
        vec![
            n(k.from[0]),
            n(k.from[1]),
            n(k.to[0]),
            n(k.to[1]),
            n(k.anchor[0]),
            n(k.anchor[1]),
            n(k.head[0]),
            n(k.head[1]),
            cl,
            cc,
        ]
    }

    /// The text put in.
    #[wasm_bindgen(getter)]
    pub fn text(&self) -> String {
        self.0.text.clone()
    }

    /// The text taken out.
    #[wasm_bindgen(getter)]
    pub fn removed(&self) -> String {
        self.0.removed.clone()
    }
}

/// A document's outline: see [`crate::Document::symbols`].
#[wasm_bindgen]
pub struct Outline {
    names: Vec<String>,
    kinds: Vec<String>,
    places: Vec<usize>,
}

#[wasm_bindgen]
impl Outline {
    /// Each symbol's name.
    #[wasm_bindgen(getter)]
    pub fn names(&self) -> Vec<String> {
        self.names.clone()
    }

    /// Each symbol's kind.
    #[wasm_bindgen(getter)]
    pub fn kinds(&self) -> Vec<String> {
        self.kinds.clone()
    }

    /// `[line, column, last line, depth]` for each symbol, flat.
    #[wasm_bindgen(getter)]
    pub fn places(&self) -> Vec<usize> {
        self.places.clone()
    }
}

//! [`Document`]: a text being edited in the page, its highlighting kept up
//! to date line by line, with positions as JavaScript counts them (UTF-16
//! code units).

use forgo_lib_code::Position;
use forgo_lib_syntax_highlight::{FontStyle, Render, Scope, Theme, html};
use forgo_lib_syntax_highlight_wasm::{RangeRender, Ranges, theme};

/// A text being edited, highlighted as it changes: forgo_lib_code's
/// `Document` with columns in UTF-16 code units (as the DOM and JavaScript
/// strings count), in the languages forgo_lib_syntax_highlight_wasm has
/// (built in, or added at runtime).
///
/// ```
/// use forgo_lib_code_wasm::Document;
///
/// let mut doc = Document::new("[\"é\", 1]\n", "json").unwrap();
/// assert!(doc.highlight(100));
/// assert_eq!(doc.take_changed(), [0, 2]); // all of it, the first time
/// // After `["é` (3 UTF-16 code units): typing inside the string.
/// doc.edit(0, 3, 0, 3, "x").unwrap();
/// assert_eq!(doc.line(0).unwrap(), "[\"éx\", 1]");
/// assert!(doc.highlight(100));
/// assert_eq!(doc.take_changed(), [0, 1]);
/// let html = doc.line_html(0, "classes", "").unwrap();
/// assert!(html.contains("<span class=\"hl-constant.numeric.json\">1</span>"));
/// ```
pub struct Document {
    doc: forgo_lib_code::Document<'static>,
}

impl Document {
    /// A document of `code` in `language` (a name, alias or extension, or
    /// a grammar added under that name), not yet highlighted.
    pub fn new(code: &str, language: &str) -> Result<Document, String> {
        Ok(Document {
            doc: forgo_lib_code::Document::new(
                forgo_lib_syntax_highlight_wasm::language(language)?,
                code,
            ),
        })
    }

    /// How many lines it has (an empty text has one).
    pub fn line_count(&self) -> usize {
        self.doc.line_count()
    }

    /// Line `i` (from 0), without its line break.
    pub fn line(&self, i: usize) -> Result<String, String> {
        self.check(i)?;
        Ok(self.doc.line(i).to_string())
    }

    /// The whole text.
    pub fn text(&self) -> String {
        self.doc.text()
    }

    /// Replaces the text from line `from_line`, column `from_column` to
    /// line `to_line`, column `to_column` (columns in UTF-16 code units)
    /// with `text`.
    pub fn edit(
        &mut self,
        from_line: usize,
        from_column: usize,
        to_line: usize,
        to_column: usize,
        text: &str,
    ) -> Result<(), String> {
        let from = self.position(from_line, from_column)?;
        let to = self.position(to_line, to_column)?;
        if to < from {
            return Err(format!(
                "an edit from {from_line}:{from_column} back to {to_line}:{to_column}"
            ));
        }
        self.doc.edit(from, to, text);
        Ok(())
    }

    /// Highlights up to `lines` more lines; whether all are highlighted.
    /// For slices of time between frames.
    pub fn highlight(&mut self, lines: usize) -> bool {
        self.doc.highlight(lines)
    }

    /// The lines whose highlighting changed since this was last asked, as
    /// `[start, end]` (end not included), or empty: to paint again.
    pub fn take_changed(&mut self) -> Vec<u32> {
        self.doc
            .take_changed()
            .map_or_else(Vec::new, |r| vec![r.start as u32, r.end as u32])
    }

    /// Line `i` as HTML (highlighting the lines before it first, if they
    /// aren't), without its line break (an editor puts each line in its own
    /// element): `format` is `classes` (scope classes, for `stylesheet`),
    /// `short` (Pygments' classes) or `inline` (styles from `theme`).
    pub fn line_html(
        &mut self,
        i: usize,
        format: &str,
        theme_name: &str,
    ) -> Result<String, String> {
        self.line_html_with(i, format, theme_name, false)
    }

    /// [`line_html`](Document::line_html), with each bracket in the code
    /// (if `brackets`) in a span of class `hl-editor.bracket.N`, `N` its
    /// depth (how many are open around it) modulo 30 (VS Code's levels),
    /// or `hl-editor.bracket.unexpected` for a closing that closes nothing.
    pub fn line_html_with(
        &mut self,
        i: usize,
        format: &str,
        theme_name: &str,
        brackets: bool,
    ) -> Result<String, String> {
        View(&mut self.doc).line_html_with(i, format, theme_name, brackets)
    }

    /// Line `i` in pieces: `[end, role]` for each, flat, the end in UTF-16
    /// and the role's index in [`Role::ALL`](forgo_lib_code::Role::ALL).
    pub fn line_tokens(&mut self, i: usize) -> Result<Vec<u32>, String> {
        View(&mut self.doc).line_tokens(i)
    }

    /// Line `i` in pieces in a built-in theme's styles, flat: each one's CSS
    /// declarations (empty for the theme's default), then its text. A
    /// bracket's are `bracket.N`, by its depth modulo 30, or
    /// `bracket.unexpected`, for the caller to colour.
    pub fn line_styles(&mut self, i: usize, theme_name: &str) -> Result<Vec<String>, String> {
        View(&mut self.doc).line_styles(i, theme_name)
    }

    /// The document's outline: each symbol's name, kind (`function`,
    /// `class`, …), and `[line, column (UTF-16), last line, depth]`, flat.
    pub fn symbols(&mut self, tab_size: usize) -> (Vec<String>, Vec<String>, Vec<usize>) {
        View(&mut self.doc).symbols(tab_size)
    }

    /// The ranges of lines that fold (VS Code's indentation and folding
    /// markers), flat: `[first, last, first, last, …]`, outermost first.
    pub fn folding_ranges(&mut self, tab_size: usize) -> Vec<usize> {
        View(&mut self.doc).folding_ranges(tab_size)
    }

    /// The bracket touching `[line, column]` (UTF-16) and its pair, each
    /// `[line, column, length]` in UTF-16, flat; empty if there's none.
    pub fn matching_bracket(&mut self, line: usize, column: usize) -> Result<Vec<usize>, String> {
        View(&mut self.doc).matching_bracket(line, column)
    }

    /// Line `i` as ranges for the CSS Custom Highlight API, from the line's
    /// start (as [`forgo_lib_syntax_highlight_wasm::ranges`] gives them for a whole text), its line
    /// break left out.
    pub fn line_ranges(&mut self, i: usize, theme_name: &str) -> Result<Ranges, String> {
        View(&mut self.doc).line_ranges(i, theme_name)
    }

    fn check(&self, i: usize) -> Result<(), String> {
        check(&self.doc, i)
    }

    fn position(&self, line: usize, column: usize) -> Result<Position, String> {
        position(&self.doc, line, column)
    }
}

/// A byte position as UTF-16 `[line, column]`.
pub(crate) fn utf16(doc: &forgo_lib_code::Document<'_>, p: Position) -> [usize; 2] {
    [p.line, doc.as_text().utf16_column(p)]
}

pub(crate) fn check(doc: &forgo_lib_code::Document<'_>, i: usize) -> Result<(), String> {
    let lines = doc.line_count();
    if i < lines {
        Ok(())
    } else {
        Err(format!("no line {i}: the document has {lines}"))
    }
}

/// Line `line`, UTF-16 column `column`, as a byte position.
pub(crate) fn position(
    doc: &forgo_lib_code::Document<'_>,
    line: usize,
    column: usize,
) -> Result<Position, String> {
    let text = doc.as_text();
    text.from_utf16(line, column).map_err(|e| e.to_string())
}

/// A document as the page shows it: what [`Document`] and
/// [`Engine`](crate::Engine) both give of theirs.
pub(crate) struct View<'a>(pub &'a mut forgo_lib_code::Document<'static>);

impl View<'_> {
    pub(crate) fn line_html_with(
        &mut self,
        i: usize,
        format: &str,
        theme_name: &str,
        brackets: bool,
    ) -> Result<String, String> {
        check(self.0, i)?;
        let options = match format {
            "classes" | "" => html::Options::scopes(),
            "short" => html::Options::short(),
            "inline" => html::Options::inline(theme(theme_name)?),
            other => return Err(format!("no format {other:?}: classes, short or inline")),
        };
        let mut w = html::Writer::new(&options.with_pre(false));
        if brackets {
            self.render_marked(i, &mut w);
        } else {
            self.0.render_line(i, &mut NoBreak(&mut w));
        }
        Ok(w.finish())
    }

    /// Line `i` into `out`, each bracket in its code in a scope of its own:
    /// `editor.bracket.N` by its depth, or `editor.bracket.unexpected`.
    fn render_marked(&mut self, i: usize, out: &mut impl Render) {
        let marks = self
            .0
            .brackets(i)
            .into_iter()
            .map(|b| {
                let name = match b.depth {
                    Some(d) => format!("editor.bracket.{}", d % 30),
                    None => "editor.bracket.unexpected".to_string(),
                };
                (b.column, b.column + b.len, Scope::new(&name))
            })
            .collect();
        let mut marked = Marked { out, marks, at: 0 };
        self.0.render_line(i, &mut NoBreak(&mut marked));
    }

    pub(crate) fn line_styles(
        &mut self,
        i: usize,
        theme_name: &str,
    ) -> Result<Vec<String>, String> {
        check(self.0, i)?;
        let mut styled = Styled {
            theme: theme(theme_name)?,
            open: Vec::new(),
            out: Vec::new(),
        };
        self.render_marked(i, &mut styled);
        Ok(styled.out)
    }

    pub(crate) fn line_tokens(&mut self, i: usize) -> Result<Vec<u32>, String> {
        check(self.0, i)?;
        let tokens = self.0.tokens(i);
        let line = self.0.line(i);
        let mut end = 0;
        let flat = tokens.into_iter().flat_map(|(r, role)| {
            end += line[r].encode_utf16().count();
            [end as u32, role as u32]
        });
        Ok(flat.collect())
    }

    pub(crate) fn symbols(&mut self, tab_size: usize) -> (Vec<String>, Vec<String>, Vec<usize>) {
        let symbols = self.0.symbols(tab_size);
        let mut names = Vec::with_capacity(symbols.len());
        let mut kinds = Vec::with_capacity(symbols.len());
        let mut places = Vec::with_capacity(symbols.len() * 4);
        for s in symbols {
            let column = utf16(self.0, Position::new(s.line, s.column))[1];
            places.extend([s.line, column, s.end, s.depth]);
            names.push(s.name);
            kinds.push(s.kind.name().to_string());
        }
        (names, kinds, places)
    }

    pub(crate) fn folding_ranges(&mut self, tab_size: usize) -> Vec<usize> {
        self.0
            .folding_ranges(tab_size)
            .into_iter()
            .flat_map(|(a, b)| [a, b])
            .collect()
    }

    pub(crate) fn matching_bracket(
        &mut self,
        line: usize,
        column: usize,
    ) -> Result<Vec<usize>, String> {
        let at = position(self.0, line, column)?;
        let Some(pair) = self.0.matching_bracket(at, 2000) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(6);
        for (p, len) in pair {
            let [l, c] = utf16(self.0, p);
            let text = &self.0.line(p.line)[p.column..p.column + len];
            out.extend([l, c, text.encode_utf16().count()]);
        }
        Ok(out)
    }

    pub(crate) fn line_ranges(&mut self, i: usize, theme_name: &str) -> Result<Ranges, String> {
        check(self.0, i)?;
        let mut r = RangeRender::new(theme(theme_name)?);
        self.0.render_line(i, &mut NoBreak(&mut r));
        Ok(r.finish())
    }
}

/// A line's text in pieces, each after its style in a theme.
struct Styled {
    theme: &'static Theme,
    open: Vec<Scope>,
    out: Vec<String>,
}

impl Render for Styled {
    fn push(&mut self, scope: Scope) {
        self.open.push(scope);
    }

    fn pop(&mut self) {
        self.open.pop();
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let bracket = self.open.last().and_then(|s| {
            let name = s.as_str().strip_prefix("editor.bracket.");
            name.map(|n| format!("bracket.{n}"))
        });
        let style = bracket.unwrap_or_else(|| declarations(self.theme, &self.open));
        // Joined to the piece before in the same style.
        match self.out.as_mut_slice() {
            [.., last, piece] if *last == style => piece.push_str(text),
            _ => self.out.extend([style, text.to_string()]),
        }
    }
}

/// The CSS declarations of `theme`'s style inside `scopes`; empty for its
/// default style.
fn declarations(theme: &Theme, scopes: &[Scope]) -> String {
    let (style, default) = (theme.style(scopes), theme.default_style());
    let mut out = Vec::new();
    if style.foreground != default.foreground {
        out.push(format!("color:{}", style.foreground));
    }
    if style.background != default.background && style.background.a != 0 {
        out.push(format!("background-color:{}", style.background));
    }
    let has = |f| style.font_style.contains(f);
    if has(FontStyle::BOLD) {
        out.push("font-weight:bold".to_string());
    }
    if has(FontStyle::ITALIC) {
        out.push("font-style:italic".to_string());
    }
    match (has(FontStyle::UNDERLINE), has(FontStyle::STRIKETHROUGH)) {
        (true, true) => out.push("text-decoration:underline line-through".to_string()),
        (true, false) => out.push("text-decoration:underline".to_string()),
        (false, true) => out.push("text-decoration:line-through".to_string()),
        (false, false) => {}
    }
    out.join(";")
}

/// A line's scopes and text, with byte ranges of it (`marks`) in scopes of
/// their own.
struct Marked<'a, R> {
    out: &'a mut R,
    /// (start, end, scope), in order.
    marks: Vec<(usize, usize, Scope)>,
    /// Where the next text starts.
    at: usize,
}

impl<R: Render> Render for Marked<'_, R> {
    fn push(&mut self, scope: Scope) {
        self.out.push(scope);
    }

    fn pop(&mut self) {
        self.out.pop();
    }

    fn text(&mut self, mut text: &str) {
        while !text.is_empty() {
            let end = self.at + text.len();
            match self.marks.iter().find(|(a, b, _)| *b > self.at && *a < end) {
                Some(&(a, b, scope)) => {
                    if a > self.at {
                        let n = a - self.at;
                        self.out.text(&text[..n]);
                        text = &text[n..];
                        self.at = a;
                    }
                    let n = (b - self.at).min(text.len());
                    self.out.push(scope);
                    self.out.text(&text[..n]);
                    self.out.pop();
                    text = &text[n..];
                    self.at += n;
                }
                None => {
                    self.out.text(text);
                    self.at = end;
                    text = "";
                }
            }
        }
    }
}

/// A line's scopes and text, its line break left out (it's the end of the
/// line's last text).
struct NoBreak<'a, R>(&'a mut R);

impl<R: Render> Render for NoBreak<'_, R> {
    fn push(&mut self, scope: Scope) {
        self.0.push(scope);
    }

    fn pop(&mut self) {
        self.0.pop();
    }

    fn text(&mut self, text: &str) {
        let text = text
            .strip_suffix("\r\n")
            .or_else(|| text.strip_suffix('\n'))
            .unwrap_or(text);
        if !text.is_empty() {
            self.0.text(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_in_utf16_columns() {
        let mut doc = Document::new("a😀b\nc", "json").unwrap();
        assert_eq!(doc.line_count(), 2);
        // 😀 is two code units: column 3 is after it.
        doc.edit(0, 3, 1, 0, "-").unwrap();
        assert_eq!(doc.text(), "a😀-c");
        assert!(doc.edit(0, 2, 0, 2, "x").is_err(), "inside 😀");
        assert!(doc.edit(0, 9, 0, 9, "x").is_err(), "past the end");
        assert!(doc.edit(0, 3, 0, 1, "x").is_err(), "backwards");
        assert!(doc.edit(5, 0, 5, 0, "x").is_err(), "no such line");
        assert!(doc.line(1).is_err());
        assert!(Document::new("", "cobol").is_err());
    }

    #[test]
    fn lines_as_html_and_ranges() {
        let mut doc = Document::new("[1,\n \"é\", true]", "json").unwrap();
        let html = doc.line_html(1, "classes", "").unwrap();
        assert!(
            html.contains("<span class=\"hl-constant.language.json\">true</span>"),
            "{html}"
        );
        let first = doc.line_html(0, "classes", "").unwrap();
        assert!(!first.contains('\n'), "{first}");
        assert!(
            doc.line_html(1, "inline", "")
                .unwrap()
                .contains("style=\"color:#")
        );
        assert!(doc.line_html(1, "pdf", "").is_err());
        assert!(doc.line_html(2, "classes", "").is_err());
        // `true` starts after ` "é", ` (6 code units) on line 1.
        let r = doc.line_ranges(1, "github-dark-default").unwrap();
        assert!(
            r.offsets.chunks(3).any(|c| c[0] == 6 && c[1] == 10),
            "{r:?}"
        );
        assert_eq!(doc.take_changed(), [0, 2]);
        assert!(doc.take_changed().is_empty());
    }

    #[test]
    fn symbols() {
        // `f` after `é` (two bytes, one UTF-16 unit): column 11.
        let mut doc = Document::new("/* é */ fn f() {\n    fn g() {}\n}\n", "rust").unwrap();
        let (names, kinds, places) = doc.symbols(4);
        assert_eq!(names, ["f", "g"]);
        assert_eq!(kinds, ["function", "function"]);
        assert_eq!(places, [0, 11, 1, 0, 1, 7, 1, 1]);
    }

    #[test]
    fn brackets() {
        let mut doc = Document::new("[{\"a\": \"]\"}]", "json").unwrap();
        let html = doc.line_html_with(0, "classes", "", true).unwrap();
        assert!(
            html.contains("<span class=\"hl-editor.bracket.0\">[</span>"),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"hl-editor.bracket.1\">{</span>"),
            "{html}"
        );
        // The `]` in the string isn't marked.
        assert_eq!(html.matches("hl-editor.bracket").count(), 4, "{html}");
        assert_eq!(doc.matching_bracket(0, 1).unwrap(), [0, 0, 1, 0, 11, 1]);
        assert!(doc.matching_bracket(0, 5).unwrap().is_empty());
    }

    #[test]
    fn styles_in_a_theme() {
        let mut doc = Document::new("[\"a\", 1]\n]", "json").unwrap();
        let line = doc.line_styles(0, "one-dark-pro").unwrap();
        let text: String = line.iter().skip(1).step_by(2).map(String::as_str).collect();
        assert_eq!(text, "[\"a\", 1]");
        assert_eq!(line[..2], ["bracket.0", "["]);
        let at = line.iter().position(|p| p == "\"a\"").unwrap();
        assert_eq!(line[at - 1], "color:#98c379");
        assert_eq!(
            doc.line_styles(1, "one-dark-pro").unwrap()[0],
            "bracket.unexpected"
        );
        assert!(doc.line_styles(0, "nope").is_err());
    }

    #[test]
    fn added_grammars() {
        forgo_lib_syntax_highlight_wasm::add_grammar(
            r#"{ "scopeName": "source.doc-demo", "patterns": [{ "match": "\\d+", "name": "constant.numeric.demo" }] }"#,
            vec!["doc-demo".into()],
        )
        .unwrap();
        let mut doc = Document::new("a 12", "doc-demo").unwrap();
        let html = doc.line_html(0, "classes", "").unwrap();
        assert!(
            html.contains("<span class=\"hl-constant.numeric.demo\">12</span>"),
            "{html}"
        );
    }
}

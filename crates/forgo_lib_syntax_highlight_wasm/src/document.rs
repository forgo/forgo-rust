//! [`Document`]: a text being edited in the page, its highlighting kept up
//! to date line by line, with positions as JavaScript counts them (UTF-16
//! code units).

use crate::{RangeRender, Ranges, static_language, theme};
use forgo_lib_syntax_highlight::{Position, Render, Scope, html};

/// A text being edited, highlighted as it changes: forgo_lib_syntax_highlight's
/// `Document` with columns in UTF-16 code units (as the DOM and
/// JavaScript strings count).
///
/// ```
/// use forgo_lib_syntax_highlight_wasm::Document;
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
    doc: forgo_lib_syntax_highlight::Document<'static>,
}

impl Document {
    /// A document of `code` in `language` (a name, alias or extension, or
    /// a grammar added under that name), not yet highlighted.
    pub fn new(code: &str, language: &str) -> Result<Document, String> {
        Ok(Document {
            doc: forgo_lib_syntax_highlight::Document::new(static_language(language)?, code),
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
        self.check(i)?;
        let options = match format {
            "classes" | "" => html::Options::scopes(),
            "short" => html::Options::short(),
            "inline" => html::Options::inline(theme(theme_name)?),
            other => return Err(format!("no format {other:?}: classes, short or inline")),
        };
        let mut w = html::Writer::new(&options.with_pre(false));
        self.doc.render_line(i, &mut NoBreak(&mut w));
        Ok(w.finish())
    }

    /// Line `i` as ranges for the CSS Custom Highlight API, from the line's
    /// start (as [`crate::ranges`] gives them for a whole text), its line
    /// break left out.
    pub fn line_ranges(&mut self, i: usize, theme_name: &str) -> Result<Ranges, String> {
        self.check(i)?;
        let mut r = RangeRender::new(theme(theme_name)?);
        self.doc.render_line(i, &mut NoBreak(&mut r));
        Ok(r.out)
    }

    fn check(&self, i: usize) -> Result<(), String> {
        if i < self.doc.line_count() {
            Ok(())
        } else {
            Err(format!(
                "no line {i}: the document has {}",
                self.doc.line_count()
            ))
        }
    }

    /// Line `line`, UTF-16 column `column`, as a byte position.
    fn position(&self, line: usize, column: usize) -> Result<Position, String> {
        self.check(line)?;
        let text = self.doc.line(line);
        let mut units = 0;
        for (byte, c) in text.char_indices() {
            if units == column {
                return Ok(Position::new(line, byte));
            }
            units += c.len_utf16();
            if units > column {
                return Err(format!(
                    "column {column} of line {line} is inside a character"
                ));
            }
        }
        if units == column {
            Ok(Position::new(line, text.len()))
        } else {
            Err(format!(
                "column {column} is past line {line}'s end ({units})"
            ))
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
    fn added_grammars() {
        crate::add_grammar(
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

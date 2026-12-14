//! [`Highlighter`]: a language's grammar, run over code, into a renderer.

use crate::ansi;
use crate::html;
use crate::language::{Grammar, Language, State};
use crate::render::Render;

/// Highlights code in one language, into any [`Render`]: HTML, ANSI, or
/// your own. Keep one to highlight many pieces of code: it keeps its
/// buffers.
///
/// ```
/// use forgo_lib_syntax_highlight::{Highlighter, Language, Theme, html};
///
/// let mut h = Highlighter::new(Language::plain_text());
/// assert_eq!(
///     h.to_html("a < b\n", &html::Options::scopes()),
///     "<pre class=\"hl\"><code><span class=\"hl-text.plain\">a &lt; b\n</span></code></pre>"
/// );
/// ```
pub struct Highlighter<'l> {
    language: &'l Language,
}

impl<'l> Highlighter<'l> {
    /// A highlighter for `language`.
    pub fn new(language: &'l Language) -> Highlighter<'l> {
        Highlighter { language }
    }

    /// The language it highlights.
    pub fn language(&self) -> &'l Language {
        self.language
    }

    /// Highlights `code` into `out`: the language's scope, and inside it
    /// every line's scopes and text. Scopes that span lines stay open
    /// across them.
    pub fn render(&mut self, code: &str, out: &mut impl Render) {
        let mut state = self.language.start();
        out.push(self.language.scope());
        for line in code.split_inclusive('\n') {
            self.line(&mut state, line, out);
        }
        for _ in &state.scopes {
            out.pop();
        }
        out.pop();
    }

    /// Highlights one line (with its line break, if any) after the lines
    /// that left `state`, and updates `state` for the next line. Every
    /// scope it opens is closed again: the scopes the line starts inside
    /// (from `state`) open first, inside the language's scope.
    pub fn render_line(&mut self, state: &mut State, line: &str, out: &mut impl Render) {
        out.push(self.language.scope());
        for &s in &state.scopes {
            out.push(s);
        }
        self.line(state, line, out);
        for _ in &state.scopes {
            out.pop();
        }
        out.pop();
    }

    /// One line, inside the scopes `state` has open.
    fn line(&mut self, _state: &mut State, line: &str, out: &mut impl Render) {
        match self.language.grammar {
            Grammar::Plain => out.text(line),
        }
    }

    /// `code` as HTML.
    pub fn to_html(&mut self, code: &str, options: &html::Options<'_>) -> String {
        let mut w = html::Writer::new(options);
        self.render(code, &mut w);
        w.finish()
    }

    /// `code` with ANSI escape codes, for a terminal.
    pub fn to_ansi(&mut self, code: &str, options: &ansi::Options<'_>) -> String {
        let mut w = ansi::Writer::new(options);
        self.render(code, &mut w);
        w.finish()
    }
}

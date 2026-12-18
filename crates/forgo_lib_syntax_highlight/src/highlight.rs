//! [`Highlighter`]: a language's grammar, run over code, into a renderer.

use crate::ansi;
use crate::html;
use crate::language::{Language, State};
use crate::render::Render;
use crate::scope::Scope;
use crate::textmate::{ScopeNode, Scopes, Token, Tokenizer, scope_names_into};
use std::sync::Arc;

/// Highlights code in one language, into any [`Render`]: HTML, ANSI, or
/// your own. Keep one to highlight many pieces of code: it keeps its
/// buffers.
///
/// ```
/// use forgo_lib_syntax_highlight::{Highlighter, Language, html};
///
/// let mut h = Highlighter::new(Language::find("python").unwrap());
/// assert_eq!(
///     h.to_html("pass\n", &html::Options::scopes()),
///     "<pre class=\"hl\"><code><span class=\"hl-source.python\">\
///      <span class=\"hl-keyword.control.flow.python\">pass</span>\n</span></code></pre>"
/// );
/// ```
pub struct Highlighter<'l> {
    language: &'l Language,
    /// The TextMate grammar's tokenizer, made on first use.
    tokenizer: Option<Tokenizer<'l>>,
    /// Scopes, kept between tokens so comparing them doesn't allocate.
    scratch: Vec<Scope>,
    /// A line's tokens, kept from line to line.
    tokens: Vec<Token>,
    /// A token's scopes, kept from token to token.
    names: Vec<Scope>,
}

impl<'l> Highlighter<'l> {
    /// A highlighter for `language`.
    pub fn new(language: &'l Language) -> Highlighter<'l> {
        Highlighter {
            language,
            tokenizer: None,
            scratch: Vec::new(),
            tokens: Vec::new(),
            names: Vec::new(),
        }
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
            self.render_inside(&mut state, line, out);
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
    ///
    /// ```
    /// use forgo_lib_syntax_highlight::{Highlighter, Language, State, html};
    ///
    /// let c = Language::find("c").unwrap();
    /// let mut h = Highlighter::new(c);
    /// // The state after each line, kept to highlight an edited line again.
    /// let mut states: Vec<State> = vec![c.start()];
    /// let mut lines = Vec::new();
    /// for line in ["/* a\n", "b */ int x;\n"] {
    ///     let mut state = states.last().unwrap().clone();
    ///     let mut w = html::Writer::new(&html::Options::scopes().with_pre(false));
    ///     h.render_line(&mut state, line, &mut w);
    ///     lines.push(w.finish());
    ///     states.push(state);
    /// }
    /// assert_eq!(
    ///     lines[1],
    ///     "<span class=\"hl-source.c\"><span class=\"hl-comment.block.c\">b \
    ///      <span class=\"hl-punctuation.definition.comment.end.c\">*/</span></span> \
    ///      <span class=\"hl-storage.type.built-in.primitive.c\">int</span> x\
    ///      <span class=\"hl-punctuation.terminator.statement.c\">;</span>\n</span>"
    /// );
    /// // Edit the first line without ending its comment: the state after it
    /// // is the same, so the second line stays as it is.
    /// let mut state = states[0].clone();
    /// h.render_line(&mut state, "/* b\n", &mut html::Writer::new(&html::Options::scopes()));
    /// assert_eq!(state, states[1]);
    /// ```
    pub fn render_line(&mut self, state: &mut State, line: &str, out: &mut impl Render) {
        out.push(self.language.scope());
        for &s in &state.scopes {
            out.push(s);
        }
        self.render_inside(state, line, out);
        for _ in &state.scopes {
            out.pop();
        }
        out.pop();
    }

    /// One line, inside the scopes `state` has open: it doesn't open them
    /// (nor the language's own scope) first, and leaves open the scopes the
    /// line ends inside, recording them in `state`. For keeping each
    /// line's events apart from the scopes around it, as an editor's
    /// document does; [`Highlighter::render_line`] opens and closes them.
    pub fn render_inside(&mut self, state: &mut State, line: &str, out: &mut impl Render) {
        #[cfg(feature = "fast")]
        if let Some(lexer) = self.language.fast() {
            let (content, ending) = split_ending(line);
            crate::fast::line(
                lexer,
                &mut state.contexts,
                &mut state.scopes,
                content,
                ending,
                out,
            );
            return;
        }
        let Some(grammar) = self.language.textmate() else {
            out.text(line);
            return;
        };
        let tokenizer = self
            .tokenizer
            .get_or_insert_with(|| Tokenizer::new(grammar));
        let (content, ending) = split_ending(line);
        let stack = tokenizer.tokenize_line_into(content, state.stack.as_ref(), &mut self.tokens);
        let tokens = &self.tokens;
        // The scopes of the token before: tokens share their scopes'
        // outer part, so each needs comparing only below it.
        let mut before: Option<&Scopes> = None;
        for t in tokens {
            // The text of the token; the one for the newline the tokenizer
            // adds is the line's own ending.
            let text = if t.start >= content.len() {
                ending
            } else {
                &content[t.start..t.end.min(content.len())]
            };
            if text.is_empty() {
                continue;
            }
            match before {
                Some(b)
                    if reopen_below(b, &t.scopes, &mut state.scopes, &mut self.scratch, out) => {}
                _ => {
                    scope_names_into(&t.scopes, &mut self.names);
                    // The first is the grammar's own scope, open already.
                    reopen(&mut state.scopes, self.names.get(1..).unwrap_or(&[]), out);
                }
            }
            before = Some(&t.scopes);
            out.text(text);
            if t.end > content.len() && t.start < content.len() {
                // A token over the last character and the newline.
                out.text(ending);
            }
        }
        state.stack = Some(stack);
    }

    /// Lets go of the buffers kept between lines past a small size (a long
    /// line's tokens, what the tokenizer remembers): for a highlighter kept
    /// while idle.
    pub fn trim(&mut self) {
        if let Some(t) = &mut self.tokenizer {
            t.trim();
        }
        if self.tokens.capacity() > IDLE_TOKENS {
            self.tokens = Vec::new();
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

/// A line's tokens kept, when idle, up to this many.
const IDLE_TOKENS: usize = 1 << 10;

/// A line and its ending (`\n`, `\r\n`, or none).
fn split_ending(line: &str) -> (&str, &str) {
    if let Some(c) = line.strip_suffix("\r\n") {
        (c, &line[c.len()..])
    } else if let Some(c) = line.strip_suffix('\n') {
        (c, &line[c.len()..])
    } else {
        (line, "")
    }
}

/// As [`reopen`], from the scopes `before` (whose names are the language's
/// scope and then `open`) to `now`, walking the two lists only up to where
/// they meet. False if they don't (so `open` is left as it is).
fn reopen_below(
    before: &Scopes,
    now: &Scopes,
    open: &mut Vec<Scope>,
    tail: &mut Vec<Scope>,
    out: &mut impl Render,
) -> bool {
    let depth = |n: Option<&Arc<ScopeNode>>| n.map_or(0, |n| n.depth);
    let (mut a, mut b) = (now.as_ref(), before.as_ref());
    // The scopes of `now` below where they meet, the innermost first.
    tail.clear();
    while depth(a) > depth(b) {
        let n = a.unwrap();
        tail.push(n.scope);
        a = n.parent.as_ref();
    }
    while depth(b) > depth(a) {
        b = b.unwrap().parent.as_ref();
    }
    loop {
        match (a, b) {
            (Some(x), Some(y)) if Arc::ptr_eq(x, y) => break,
            (Some(x), Some(y)) => {
                tail.push(x.scope);
                a = x.parent.as_ref();
                b = y.parent.as_ref();
            }
            _ => return false,
        }
    }
    // `open` doesn't hold the language's own scope.
    let Some(keep) = (depth(a) as usize).checked_sub(1) else {
        return false;
    };
    tail.reverse();
    let same = open[keep..]
        .iter()
        .zip(tail.iter())
        .take_while(|(x, y)| x == y)
        .count();
    for _ in keep + same..open.len() {
        out.pop();
    }
    open.truncate(keep + same);
    for &s in &tail[same..] {
        out.push(s);
        open.push(s);
    }
    true
}

/// Closes and opens scopes so that `open` becomes `want`.
fn reopen(open: &mut Vec<Scope>, want: &[Scope], out: &mut impl Render) {
    let common = open.iter().zip(want).take_while(|(a, b)| a == b).count();
    for _ in common..open.len() {
        out.pop();
    }
    open.truncate(common);
    for &s in &want[common..] {
        out.push(s);
        open.push(s);
    }
}

//! HTML output: [`Writer`], in one of three [modes](Mode).
//!
//! - [`Mode::Scopes`] (the default) writes a `<span>` for every scope, its
//!   class the scope's name (`hl-keyword.control.rust`), nested as the
//!   scopes nest. A stylesheet from [`Theme::css`] colours them as VS Code
//!   would, so one page can switch themes, light and dark, with CSS alone.
//! - [`Mode::Short`] writes Pygments' short classes (`k`, `s2`, `nf`),
//!   one `<span>` per piece of text: the smallest HTML, and stylesheets
//!   written for Pygments, Rouge, Chroma or Hugo work with it. The classes
//!   are coarser than scopes, so a theme looks a little less like VS Code.
//! - [`Mode::Inline`] writes each piece's style in a `style` attribute,
//!   from a theme: exactly VS Code's colours with no stylesheet, for email,
//!   feeds and anywhere CSS can't go.
//!
//! ```
//! use forgo_lib_syntax_highlight::{Render, Scope, Theme, html};
//!
//! let mut w = html::Writer::new(&html::Options::scopes());
//! w.push(Scope::new("keyword.other.rust"));
//! w.text("fn");
//! w.pop();
//! w.text(" main() {}");
//! assert_eq!(
//!     w.finish(),
//!     "<pre class=\"hl\"><code><span class=\"hl-keyword.other.rust\">fn</span> main() {}</code></pre>"
//! );
//! ```

mod short;

use crate::escape;
use crate::paint::Painter;
use crate::render::Render;
use crate::scope::Scope;
use crate::style::{FontStyle, Style};
use crate::theme::Theme;
use short::Class;
use std::collections::HashMap;

pub(crate) use short::examples as short_examples;

/// How a [`Writer`] marks up scopes; see the [module docs](self).
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Mode<'t> {
    /// A `<span class="hl-SCOPE">` for every scope, nested. Colour it with
    /// [`Theme::css`] and [`CssOptions::scopes`](crate::CssOptions::scopes).
    Scopes,
    /// Pygments' short classes, one `<span>` per piece of text. Colour it
    /// with [`Theme::css`] and [`CssOptions::short`](crate::CssOptions::short),
    /// or any Pygments stylesheet.
    Short,
    /// Inline styles from the theme.
    Inline(&'t Theme),
}

/// How to write HTML: a [mode](Mode), and whether to wrap the code in
/// `<pre><code>` and each line in a `<span class="line">`.
#[derive(Clone, Copy, Debug)]
pub struct Options<'t> {
    mode: Mode<'t>,
    pre: bool,
    lines: bool,
}

impl<'t> Options<'t> {
    /// Classes named for scopes ([`Mode::Scopes`]).
    pub fn scopes() -> Options<'t> {
        Options {
            mode: Mode::Scopes,
            pre: true,
            lines: false,
        }
    }

    /// Pygments' short classes ([`Mode::Short`]).
    pub fn short() -> Options<'t> {
        Options {
            mode: Mode::Short,
            ..Options::scopes()
        }
    }

    /// Inline styles from `theme` ([`Mode::Inline`]).
    pub fn inline(theme: &'t Theme) -> Options<'t> {
        Options {
            mode: Mode::Inline(theme),
            ..Options::scopes()
        }
    }

    /// Whether to wrap the code in `<pre class="hl"><code>` (on by
    /// default). With inline styles, the `<pre>` has the theme's colours.
    pub fn with_pre(mut self, pre: bool) -> Options<'t> {
        self.pre = pre;
        self
    }

    /// Whether to wrap each line in `<span class="line">`, for line
    /// numbers or highlighted lines (off by default). Scopes that go on to
    /// the next line are closed at its end and opened again.
    pub fn with_lines(mut self, lines: bool) -> Options<'t> {
        self.lines = lines;
        self
    }

    /// The mode.
    pub fn mode(&self) -> Mode<'t> {
        self.mode
    }
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options::scopes()
    }
}

/// The span open in flat output (short classes, inline styles).
#[derive(Clone, Copy, PartialEq)]
enum Flat {
    None,
    Class(&'static str),
    Style(Style),
}

/// Writes highlighted code as HTML. Give it scopes and text through
/// [`Render`] (or have a [`Highlighter`](crate::Highlighter) do it), then
/// take the HTML with [`finish`](Writer::finish).
pub struct Writer<'t> {
    out: String,
    options: Options<'t>,
    /// The open scopes.
    open: Vec<Scope>,
    /// How many of them have their `<span>` written (scope classes).
    written: usize,
    /// For short classes: the class inside each open scope, the root
    /// first.
    classes: Vec<Class>,
    painter: Option<Painter<'t>>,
    /// Each style's `style` attribute (inline styles).
    styles: HashMap<Style, Box<str>>,
    flat: Flat,
    line_open: bool,
}

impl<'t> Writer<'t> {
    /// A writer with these options.
    pub fn new(options: &Options<'t>) -> Writer<'t> {
        Writer::with_output(options, String::new())
    }

    /// A writer that appends to `out`.
    pub fn with_output(options: &Options<'t>, mut out: String) -> Writer<'t> {
        let painter = match options.mode {
            Mode::Inline(theme) => Some(Painter::new(theme)),
            _ => None,
        };
        if options.pre {
            out.push_str("<pre class=\"hl\"");
            if let Mode::Inline(theme) = options.mode {
                let d = theme.default_style();
                out.push_str(" style=\"");
                out.push_str("color:");
                d.foreground.push_hex(&mut out);
                out.push_str(";background-color:");
                d.background.push_hex(&mut out);
                font_css(d.font_style, FontStyle::NONE, &mut out);
                out.push('"');
            }
            out.push_str("><code>");
        }
        Writer {
            out,
            options: *options,
            open: Vec::new(),
            written: 0,
            classes: vec![Class::ROOT],
            painter,
            styles: HashMap::new(),
            flat: Flat::None,
            line_open: false,
        }
    }

    /// The HTML written: with `<pre>`, closed.
    pub fn finish(mut self) -> String {
        self.close_spans();
        if self.line_open {
            self.out.push_str("</span>");
        }
        if self.options.pre {
            self.out.push_str("</code></pre>");
        }
        self.out
    }

    /// Closes every span written (not the line's).
    fn close_spans(&mut self) {
        for _ in 0..self.written {
            self.out.push_str("</span>");
        }
        self.written = 0;
        if self.flat != Flat::None {
            self.out.push_str("</span>");
            self.flat = Flat::None;
        }
    }

    /// What the text written now is inside, for flat output.
    fn flat_now(&mut self) -> Flat {
        match self.options.mode {
            Mode::Scopes => Flat::None,
            Mode::Short => match self.classes.last().and_then(|c| c.class) {
                Some(c) => Flat::Class(c),
                None => Flat::None,
            },
            Mode::Inline(theme) => {
                let style = self
                    .painter
                    .as_ref()
                    .map_or(theme.default_style(), |p| p.style());
                if style == theme.default_style() {
                    Flat::None
                } else {
                    Flat::Style(style)
                }
            }
        }
    }

    /// Opens the spans text needs, then writes it (one line's piece).
    fn piece(&mut self, text: &str) {
        if self.options.lines && !self.line_open {
            self.out.push_str("<span class=\"line\">");
            self.line_open = true;
        }
        match self.options.mode {
            Mode::Scopes => {
                for &s in &self.open[self.written..] {
                    self.out.push_str("<span class=\"hl-");
                    escape::html(s.as_str(), &mut self.out);
                    self.out.push_str("\">");
                }
                self.written = self.open.len();
            }
            Mode::Short | Mode::Inline(_) => {
                let now = self.flat_now();
                if now != self.flat {
                    if self.flat != Flat::None {
                        self.out.push_str("</span>");
                    }
                    match now {
                        Flat::None => {}
                        Flat::Class(c) => {
                            self.out.push_str("<span class=\"");
                            self.out.push_str(c);
                            self.out.push_str("\">");
                        }
                        Flat::Style(style) => self.open_style(style),
                    }
                    self.flat = now;
                }
            }
        }
        escape::html(text, &mut self.out);
    }

    fn open_style(&mut self, style: Style) {
        let Some(painter) = &self.painter else { return };
        let defaults = painter.theme().default_style();
        let attr = self.styles.entry(style).or_insert_with(|| {
            let mut css = String::new();
            if style.foreground != defaults.foreground {
                css.push_str("color:");
                style.foreground.push_hex(&mut css);
            }
            if style.background != defaults.background {
                css.push_str(";background-color:");
                style.background.push_hex(&mut css);
            }
            font_css(style.font_style, defaults.font_style, &mut css);
            css.trim_start_matches(';').into()
        });
        self.out.push_str("<span style=\"");
        self.out.push_str(attr);
        self.out.push_str("\">");
    }
}

/// CSS for font style `f`, where `under` is in force: only what differs,
/// each property led by `;`.
fn font_css(f: FontStyle, under: FontStyle, out: &mut String) {
    if f.contains(FontStyle::ITALIC) != under.contains(FontStyle::ITALIC) {
        out.push_str(if f.contains(FontStyle::ITALIC) {
            ";font-style:italic"
        } else {
            ";font-style:normal"
        });
    }
    if f.contains(FontStyle::BOLD) != under.contains(FontStyle::BOLD) {
        out.push_str(if f.contains(FontStyle::BOLD) {
            ";font-weight:bold"
        } else {
            ";font-weight:normal"
        });
    }
    let lines = |f: FontStyle| {
        (
            f.contains(FontStyle::UNDERLINE),
            f.contains(FontStyle::STRIKETHROUGH),
        )
    };
    if lines(f) != lines(under) {
        out.push_str(match lines(f) {
            (true, true) => ";text-decoration:underline line-through",
            (true, false) => ";text-decoration:underline",
            (false, true) => ";text-decoration:line-through",
            (false, false) => ";text-decoration:none",
        });
    }
}

impl Render for Writer<'_> {
    fn push(&mut self, scope: Scope) {
        self.open.push(scope);
        if let (Mode::Short, Some(&c)) = (self.options.mode, self.classes.last()) {
            self.classes.push(c.inside(scope));
        }
        if let Some(p) = &mut self.painter {
            p.push(scope);
        }
    }

    fn pop(&mut self) {
        if self.open.pop().is_none() {
            return;
        }
        if self.written > self.open.len() {
            self.written -= 1;
            self.out.push_str("</span>");
        }
        if matches!(self.options.mode, Mode::Short) {
            self.classes.pop();
        }
        if let Some(p) = &mut self.painter {
            p.pop();
        }
    }

    fn text(&mut self, text: &str) {
        let mut rest = text;
        while !rest.is_empty() {
            let line_end = if self.options.lines {
                rest.find('\n')
            } else {
                None
            };
            let Some(nl) = line_end else {
                self.piece(rest);
                return;
            };
            if nl > 0 {
                self.piece(&rest[..nl]);
            }
            // The line ends: its spans close, to open again on the next.
            self.close_spans();
            if !self.line_open {
                self.out.push_str("<span class=\"line\">");
            }
            self.out.push_str("</span>\n");
            self.line_open = false;
            rest = &rest[nl + 1..];
        }
    }
}

#[cfg(test)]
mod tests;

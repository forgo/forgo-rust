//! Terminal output: [`Writer`] writes ANSI escape codes, in 24-bit
//! colour, the 256-colour palette or the 16 basic colours.
//!
//! Every line ends with a reset, so each line stands alone (for `less -R`,
//! `grep`, or a line printed without the ones before it). Escape
//! characters in the code itself are shown as `␛`, so code can't send
//! commands to the terminal.
//!
//! ```
//! use forgo_lib_syntax_highlight::{Render, Scope, Theme, ansi};
//!
//! let theme = Theme::from_vscode_json(r##"{"tokenColors": [
//!     {"scope": "keyword", "settings": {"foreground": "#ff0000", "fontStyle": "bold"}}
//! ]}"##)?;
//! let mut w = ansi::Writer::new(&ansi::Options::new(&theme));
//! w.push(Scope::new("keyword"));
//! w.text("fn");
//! w.pop();
//! w.text(" main\n");
//! assert_eq!(w.finish(), "\x1b[1;38;2;255;0;0mfn\x1b[0;38;2;187;187;187m main\x1b[0m\n");
//! # Ok::<(), forgo_lib_syntax_highlight::Error>(())
//! ```

use crate::paint::Painter;
use crate::render::Render;
use crate::scope::Scope;
use crate::style::{Color, FontStyle, Style};
use crate::theme::Theme;
use std::fmt::Write as _;

/// Which colours a terminal can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Colors {
    /// 24-bit colour: the theme's colours exactly. Most terminals today.
    TrueColor,
    /// The xterm 256-colour palette: each colour the nearest of its 240
    /// fixed colours (the 16 basic ones vary between terminals, so aren't
    /// used).
    Ansi256,
    /// The 16 basic colours, as the terminal's own palette shows them:
    /// each colour the nearest of xterm's defaults.
    Ansi16,
}

/// How to write ANSI: a theme, which colours to use, and whether to paint
/// the background.
#[derive(Clone, Copy, Debug)]
pub struct Options<'t> {
    theme: &'t Theme,
    colors: Colors,
    background: bool,
}

impl<'t> Options<'t> {
    /// The theme's colours, in 24-bit colour, on the terminal's own
    /// background.
    pub fn new(theme: &'t Theme) -> Options<'t> {
        Options {
            theme,
            colors: Colors::TrueColor,
            background: false,
        }
    }

    /// Which colours to use.
    pub fn with_colors(mut self, colors: Colors) -> Options<'t> {
        self.colors = colors;
        self
    }

    /// Whether to paint the theme's background behind the text (off by
    /// default: the terminal's own shows).
    pub fn with_background(mut self, background: bool) -> Options<'t> {
        self.background = background;
        self
    }
}

/// Writes highlighted code with ANSI escape codes. Give it scopes and text
/// through [`Render`] (or have a [`Highlighter`](crate::Highlighter) do
/// it), then take the text with [`finish`](Writer::finish).
pub struct Writer<'t> {
    out: String,
    options: Options<'t>,
    painter: Painter<'t>,
    /// The style the terminal is set to, if any.
    current: Option<Style>,
}

impl<'t> Writer<'t> {
    /// A writer with these options.
    pub fn new(options: &Options<'t>) -> Writer<'t> {
        Writer::with_output(options, String::new())
    }

    /// A writer that appends to `out`.
    pub fn with_output(options: &Options<'t>, out: String) -> Writer<'t> {
        Writer {
            out,
            options: *options,
            painter: Painter::new(options.theme),
            current: None,
        }
    }

    /// The text written, with the terminal reset at the end.
    pub fn finish(mut self) -> String {
        self.reset();
        self.out
    }

    fn reset(&mut self) {
        if self.current.take().is_some() {
            self.out.push_str("\x1b[0m");
        }
    }

    fn set(&mut self, style: Style) {
        if self.current == Some(style) {
            return;
        }
        let theme_bg = self.options.theme.background();
        self.out.push_str("\x1b[");
        // A reset first, unless nothing is set yet.
        let mut codes = String::new();
        if self.current.is_some() {
            codes.push_str("0;");
        }
        let f = style.font_style;
        for (bit, code) in [
            (FontStyle::BOLD, "1;"),
            (FontStyle::ITALIC, "3;"),
            (FontStyle::UNDERLINE, "4;"),
            (FontStyle::STRIKETHROUGH, "9;"),
        ] {
            if f.contains(bit) {
                codes.push_str(code);
            }
        }
        color(
            &mut codes,
            style.foreground.over(theme_bg),
            self.options.colors,
            false,
        );
        if self.options.background {
            codes.push(';');
            color(
                &mut codes,
                style.background.over(theme_bg),
                self.options.colors,
                true,
            );
        }
        self.out.push_str(&codes);
        self.out.push('m');
        self.current = Some(style);
    }
}

impl Render for Writer<'_> {
    fn push(&mut self, scope: Scope) {
        self.painter.push(scope);
    }

    fn pop(&mut self) {
        self.painter.pop();
    }

    fn text(&mut self, text: &str) {
        let mut pieces = text.split('\n').peekable();
        while let Some(piece) = pieces.next() {
            let ends_line = pieces.peek().is_some();
            // A `\r` before a line break goes after the reset, so nothing
            // is drawn past the end of the line.
            let (body, cr) = match piece.strip_suffix('\r') {
                Some(body) if ends_line => (body, true),
                _ => (piece, false),
            };
            if !body.is_empty() {
                self.set(self.painter.style());
                push_safe(body, &mut self.out);
            }
            if ends_line {
                self.reset();
                if cr {
                    self.out.push('\r');
                }
                self.out.push('\n');
            }
        }
    }
}

/// `text` with the characters that start escape sequences (ESC, and CSI
/// as one character) shown as `␛` instead: code being highlighted can't
/// send its own commands to the terminal.
fn push_safe(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some(i) = rest.find(['\x1b', '\u{9b}']) {
        out.push_str(&rest[..i]);
        out.push('\u{241b}');
        let len = rest[i..].chars().next().map_or(1, char::len_utf8);
        rest = &rest[i + len..];
    }
    out.push_str(rest);
}

/// Appends the SGR parameters for colour `c`.
fn color(out: &mut String, c: Color, colors: Colors, background: bool) {
    match colors {
        Colors::TrueColor => {
            let lead = if background { "48" } else { "38" };
            let _ = write!(out, "{lead};2;{};{};{}", c.r, c.g, c.b);
        }
        Colors::Ansi256 => {
            let lead = if background { "48" } else { "38" };
            let _ = write!(out, "{lead};5;{}", nearest_256(c));
        }
        Colors::Ansi16 => {
            let i = nearest_16(c);
            let base = match (background, i < 8) {
                (false, true) => 30,
                (false, false) => 90 - 8,
                (true, true) => 40,
                (true, false) => 100 - 8,
            };
            let _ = write!(out, "{}", base + i);
        }
    }
}

/// xterm's levels for each channel of its 6×6×6 colour cube.
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// Squared distance, weighted for how the eye sees red, green and blue
/// (the "redmean" approximation).
fn distance(a: Color, b: Color) -> u32 {
    let rmean = (a.r as i32 + b.r as i32) / 2;
    let dr = a.r as i32 - b.r as i32;
    let dg = a.g as i32 - b.g as i32;
    let db = a.b as i32 - b.b as i32;
    ((((512 + rmean) * dr * dr) >> 8) + 4 * dg * dg + (((767 - rmean) * db * db) >> 8)) as u32
}

/// The nearest colour of xterm's palette, from 16 to 255.
fn nearest_256(c: Color) -> u8 {
    let level = |v: u8| -> usize {
        // The nearest cube level for one channel.
        (0..6)
            .min_by_key(|&i| (CUBE[i] as i32 - v as i32).abs())
            .unwrap_or(0)
    };
    let (r, g, b) = (level(c.r), level(c.g), level(c.b));
    let cube = Color::rgb(CUBE[r], CUBE[g], CUBE[b]);
    let cube_index = 16 + 36 * r + 6 * g + b;
    // The grey ramp: 232 to 255, levels 8, 18, ..., 238.
    let grey_level = ((c.r as u32 + c.g as u32 + c.b as u32) / 3) as i32;
    let step = ((grey_level - 8 + 5) / 10).clamp(0, 23);
    let grey_value = (8 + 10 * step) as u8;
    let grey = Color::rgb(grey_value, grey_value, grey_value);
    if distance(c, grey) < distance(c, cube) {
        232 + step as u8
    } else {
        cube_index as u8
    }
}

/// xterm's default 16 colours.
const BASIC: [Color; 16] = [
    Color::rgb(0, 0, 0),
    Color::rgb(205, 0, 0),
    Color::rgb(0, 205, 0),
    Color::rgb(205, 205, 0),
    Color::rgb(0, 0, 238),
    Color::rgb(205, 0, 205),
    Color::rgb(0, 205, 205),
    Color::rgb(229, 229, 229),
    Color::rgb(127, 127, 127),
    Color::rgb(255, 0, 0),
    Color::rgb(0, 255, 0),
    Color::rgb(255, 255, 0),
    Color::rgb(92, 92, 255),
    Color::rgb(255, 0, 255),
    Color::rgb(0, 255, 255),
    Color::rgb(255, 255, 255),
];

fn nearest_16(c: Color) -> u8 {
    (0..16u8)
        .min_by_key(|&i| distance(c, BASIC[i as usize]))
        .unwrap_or(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes() {
        assert_eq!(nearest_256(Color::rgb(0, 0, 0)), 16);
        assert_eq!(nearest_256(Color::rgb(255, 255, 255)), 231);
        assert_eq!(nearest_256(Color::rgb(255, 0, 0)), 196);
        assert_eq!(nearest_256(Color::rgb(0x80, 0x80, 0x80)), 244);
        assert_eq!(nearest_256(Color::rgb(0x1e, 0x1e, 0x1e)), 234);
        assert_eq!(nearest_256(Color::rgb(95, 135, 175)), 16 + 36 + 12 + 3);
        assert_eq!(nearest_16(Color::rgb(250, 10, 10)), 9);
        assert_eq!(nearest_16(Color::rgb(10, 10, 10)), 0);
        assert_eq!(nearest_16(Color::rgb(0xd4, 0xd4, 0xd4)), 7);
    }

    #[test]
    fn escapes_are_shown() {
        let theme = Theme::from_vscode_json(r#"{"type": "dark"}"#).unwrap();
        let mut w = Writer::new(&Options::new(&theme));
        w.text("a\x1b[31mb\u{9b}2Jc");
        assert_eq!(
            w.finish(),
            "\x1b[38;2;187;187;187ma\u{241b}[31mb\u{241b}2Jc\x1b[0m"
        );
    }

    #[test]
    fn lines_reset() {
        let theme = Theme::from_vscode_json(
            r##"{"type": "dark", "colors": {"editor.foreground": "#ffffff"}}"##,
        )
        .unwrap();
        let mut w = Writer::new(&Options::new(&theme).with_colors(Colors::Ansi16));
        w.text("a\r\n\nb");
        assert_eq!(w.finish(), "\x1b[97ma\x1b[0m\r\n\n\x1b[97mb\x1b[0m");
    }
}

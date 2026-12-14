//! [`Style`], [`Color`] and [`FontStyle`]: how a piece of code looks.

use std::fmt;
use std::ops::{BitOr, BitOrAssign};

/// A colour, with an alpha channel (255 is opaque).
///
/// Written as `#rrggbb`, or `#rrggbbaa` when not opaque.
///
/// ```
/// use forgo_lib_syntax_highlight::Color;
///
/// let c = Color::from_hex("#f80").unwrap();
/// assert_eq!(c, Color::rgb(0xff, 0x88, 0x00));
/// assert_eq!(c.to_string(), "#ff8800");
/// assert_eq!(Color::from_hex("#11223380").unwrap().to_string(), "#11223380");
/// assert_eq!(Color::from_hex("red"), None);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Alpha: 0 is transparent, 255 opaque.
    pub a: u8,
}

impl Color {
    /// An opaque colour.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b, a: 255 }
    }

    /// A colour with an alpha channel.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color { r, g, b, a }
    }

    /// A colour written as CSS hex: `#rgb`, `#rgba`, `#rrggbb` or
    /// `#rrggbbaa`, in either case. Anything else is `None`.
    pub fn from_hex(s: &str) -> Option<Color> {
        let hex = s.strip_prefix('#')?.as_bytes();
        let mut d = [0u8; 8];
        for (i, &c) in hex.iter().enumerate().take(8) {
            d[i] = (c as char).to_digit(16)? as u8;
        }
        let (r, g, b, a) = match hex.len() {
            3 => (d[0] * 17, d[1] * 17, d[2] * 17, 255),
            4 => (d[0] * 17, d[1] * 17, d[2] * 17, d[3] * 17),
            6 => (d[0] << 4 | d[1], d[2] << 4 | d[3], d[4] << 4 | d[5], 255),
            8 => (
                d[0] << 4 | d[1],
                d[2] << 4 | d[3],
                d[4] << 4 | d[5],
                d[6] << 4 | d[7],
            ),
            _ => return None,
        };
        Some(Color { r, g, b, a })
    }

    /// Whether it is opaque.
    pub const fn is_opaque(self) -> bool {
        self.a == 255
    }

    /// This colour painted over `under`, as an opaque colour: how it looks
    /// on that background.
    ///
    /// ```
    /// use forgo_lib_syntax_highlight::Color;
    ///
    /// let half_white = Color::rgba(255, 255, 255, 128);
    /// assert_eq!(half_white.over(Color::rgb(0, 0, 0)), Color::rgb(128, 128, 128));
    /// ```
    pub fn over(self, under: Color) -> Color {
        let a = self.a as u32;
        let mix =
            |top: u8, bottom: u8| ((top as u32 * a + bottom as u32 * (255 - a) + 127) / 255) as u8;
        Color::rgb(
            mix(self.r, under.r),
            mix(self.g, under.g),
            mix(self.b, under.b),
        )
    }

    /// Relative luminance from 0 (black) to 1 (white), as WCAG defines it.
    pub fn luminance(self) -> f64 {
        let channel = |c: u8| {
            let c = c as f64 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// Writes `#rrggbb` (or `#rrggbbaa`) onto `out`.
    pub(crate) fn push_hex(self, out: &mut String) {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        out.push('#');
        let channels = [self.r, self.g, self.b, self.a];
        let n = if self.is_opaque() { 3 } else { 4 };
        for &c in &channels[..n] {
            out.push(HEX[(c >> 4) as usize] as char);
            out.push(HEX[(c & 15) as usize] as char);
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::with_capacity(9);
        self.push_hex(&mut s);
        f.write_str(&s)
    }
}

/// Italic, bold, underline and strikethrough, in any combination.
///
/// ```
/// use forgo_lib_syntax_highlight::FontStyle;
///
/// let s = FontStyle::BOLD | FontStyle::ITALIC;
/// assert!(s.contains(FontStyle::BOLD));
/// assert!(!s.contains(FontStyle::UNDERLINE));
/// assert!(FontStyle::NONE.is_empty());
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FontStyle(u8);

impl FontStyle {
    /// Plain.
    pub const NONE: FontStyle = FontStyle(0);
    /// Italic.
    pub const ITALIC: FontStyle = FontStyle(1);
    /// Bold.
    pub const BOLD: FontStyle = FontStyle(2);
    /// Underlined.
    pub const UNDERLINE: FontStyle = FontStyle(4);
    /// Struck through.
    pub const STRIKETHROUGH: FontStyle = FontStyle(8);

    /// Whether every style in `other` is in this one.
    pub const fn contains(self, other: FontStyle) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether it is plain.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// A theme's `fontStyle` setting, read as VS Code reads it: words
    /// separated by single spaces, unknown ones ignored. An empty string
    /// is plain (it turns off the styles of broader rules).
    pub fn parse(s: &str) -> FontStyle {
        let mut style = FontStyle::NONE;
        for word in s.split(' ') {
            style |= match word {
                "italic" => FontStyle::ITALIC,
                "bold" => FontStyle::BOLD,
                "underline" => FontStyle::UNDERLINE,
                "strikethrough" => FontStyle::STRIKETHROUGH,
                _ => FontStyle::NONE,
            };
        }
        style
    }
}

impl BitOr for FontStyle {
    type Output = FontStyle;
    fn bitor(self, other: FontStyle) -> FontStyle {
        FontStyle(self.0 | other.0)
    }
}

impl BitOrAssign for FontStyle {
    fn bitor_assign(&mut self, other: FontStyle) {
        self.0 |= other.0;
    }
}

impl fmt::Debug for FontStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("NONE");
        }
        let names = [
            (FontStyle::ITALIC, "ITALIC"),
            (FontStyle::BOLD, "BOLD"),
            (FontStyle::UNDERLINE, "UNDERLINE"),
            (FontStyle::STRIKETHROUGH, "STRIKETHROUGH"),
        ];
        let mut first = true;
        for (style, name) in names {
            if self.contains(style) {
                if !first {
                    f.write_str(" | ")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        Ok(())
    }
}

/// How a piece of code looks: its colours and font style, as a
/// [`Theme`](crate::Theme) gives them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Style {
    /// The text's colour.
    pub foreground: Color,
    /// The background's colour.
    pub background: Color,
    /// Italic, bold, underline, strikethrough.
    pub font_style: FontStyle,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex() {
        assert_eq!(
            Color::from_hex("#ABCDEF"),
            Some(Color::rgb(0xab, 0xcd, 0xef))
        );
        assert_eq!(
            Color::from_hex("#abcd"),
            Some(Color::rgba(0xaa, 0xbb, 0xcc, 0xdd))
        );
        for bad in [
            "",
            "#",
            "#12",
            "#12345",
            "#1234567",
            "#123456789",
            "123456",
            "#12345g",
            "#+1+2+3",
        ] {
            assert_eq!(Color::from_hex(bad), None, "{bad}");
        }
        assert_eq!(Color::rgba(1, 2, 3, 255).to_string(), "#010203");
        assert_eq!(Color::rgba(1, 2, 3, 0).to_string(), "#01020300");
    }

    #[test]
    fn font_styles() {
        assert_eq!(FontStyle::parse(""), FontStyle::NONE);
        assert_eq!(
            FontStyle::parse("bold italic"),
            FontStyle::BOLD | FontStyle::ITALIC
        );
        // Words are separated by one space, as VS Code splits them.
        assert_eq!(
            FontStyle::parse("bold  italic"),
            FontStyle::BOLD | FontStyle::ITALIC
        );
        assert_eq!(FontStyle::parse(" bold"), FontStyle::BOLD);
        assert_eq!(FontStyle::parse("Bold"), FontStyle::NONE);
        assert_eq!(FontStyle::parse("bold\titalic"), FontStyle::NONE);
        assert_eq!(
            format!("{:?}", FontStyle::BOLD | FontStyle::STRIKETHROUGH),
            "BOLD | STRIKETHROUGH"
        );
    }

    #[test]
    fn blending() {
        let c = Color::rgba(200, 100, 0, 0).over(Color::rgb(10, 20, 30));
        assert_eq!(c, Color::rgb(10, 20, 30));
        let c = Color::rgb(200, 100, 0).over(Color::rgb(10, 20, 30));
        assert_eq!(c, Color::rgb(200, 100, 0));
        assert!(Color::rgb(0, 0, 0).luminance() < 0.01);
        assert!(Color::rgb(255, 255, 255).luminance() > 0.99);
    }
}

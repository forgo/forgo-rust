//! Text in and out: entity and numeric character references, backslash
//! escapes, HTML and URL escaping, and the character classes CommonMark
//! uses for emphasis.

use crate::entities::ENTITIES;
use crate::swar;
use crate::unicode::{PUNCTUATION, PUNCTUATION_P};

/// The longest entity name (`CounterClockwiseContourIntegral`), in bytes.
const MAX_ENTITY_NAME: usize = 31;

/// A character reference at the start of `s` (a `&`): `&name;`, `&#123;`
/// or `&#x1F;`. Its length and what it stands for (an invalid code point
/// stands for U+FFFD).
pub(crate) fn entity(s: &str) -> Option<(usize, Decoded)> {
    let b = s.as_bytes();
    if b.first() != Some(&b'&') {
        return None;
    }
    if b.get(1) == Some(&b'#') {
        let (digits_at, radix, max) = match b.get(2) {
            Some(b'x' | b'X') => (3, 16, 6),
            _ => (2, 10, 7),
        };
        let n = b[digits_at..]
            .iter()
            .take_while(|c| (*c).is_ascii_hexdigit() && (radix == 16 || c.is_ascii_digit()))
            .count();
        if n == 0 || n > max || b.get(digits_at + n) != Some(&b';') {
            return None;
        }
        let code = u32::from_str_radix(&s[digits_at..digits_at + n], radix).ok()?;
        let c = match char::from_u32(code) {
            Some(c) if code != 0 => c,
            _ => '\u{fffd}',
        };
        return Some((digits_at + n + 1, Decoded::Char(c)));
    }
    let n = b[1..]
        .iter()
        .take(MAX_ENTITY_NAME + 1)
        .take_while(|c| c.is_ascii_alphanumeric())
        .count();
    if n == 0 || n > MAX_ENTITY_NAME || b.get(1 + n) != Some(&b';') {
        return None;
    }
    let name = &s[1..1 + n];
    let i = ENTITIES.binary_search_by(|(e, _)| e.cmp(&name)).ok()?;
    Some((n + 2, Decoded::Str(ENTITIES[i].1)))
}

/// What a character reference stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decoded {
    Char(char),
    Str(&'static str),
}

impl Decoded {
    pub(crate) fn push_to(self, out: &mut String) {
        match self {
            Decoded::Char(c) => out.push(c),
            Decoded::Str(s) => out.push_str(s),
        }
    }
}

/// Whether `s` has a `\\` or `&`, which may start an escape or a
/// character reference. Eight bytes at a time.
pub(crate) fn has_escapes(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while let Some(x) = swar::word(b, i) {
        if swar::eq(x, b'\\') | swar::eq(x, b'&') != 0 {
            return true;
        }
        i += 8;
    }
    b[i..].iter().any(|&c| c == b'\\' || c == b'&')
}

/// `s` with its backslash escapes and character references decoded, in
/// one pass (so `\\&amp;` is `&amp;`, not `&`), onto the end of `out`.
pub(crate) fn unescape_into(s: &str, out: &mut String) {
    let b = s.as_bytes();
    let (mut i, mut from) = (0, 0);
    while i < b.len() {
        match b[i] {
            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                out.push_str(&s[from..i]);
                out.push(char::from(b[i + 1]));
                i += 2;
                from = i;
            }
            b'&' => match entity(&s[i..]) {
                Some((len, decoded)) => {
                    out.push_str(&s[from..i]);
                    decoded.push_to(out);
                    i += len;
                    from = i;
                }
                None => i += 1,
            },
            _ => i += 1,
        }
    }
    out.push_str(&s[from..]);
}

/// `s` with HTML's special characters escaped (and NUL replaced).
pub(crate) fn html(s: &str, out: &mut String) {
    let b = s.as_bytes();
    let (mut from, mut i) = (0, 0);
    loop {
        // Eight bytes at a time to the next special one, then one by one
        // at the end.
        while let Some(x) = swar::word(b, i) {
            let m = swar::eq(x, b'&')
                | swar::eq(x, b'<')
                | swar::eq(x, b'>')
                | swar::eq(x, b'"')
                | swar::eq(x, 0);
            if m != 0 {
                i += swar::first(m);
                break;
            }
            i += 8;
        }
        while i < b.len() && !matches!(b[i], b'&' | b'<' | b'>' | b'"' | 0) {
            i += 1;
        }
        let Some(&c) = b.get(i) else {
            break;
        };
        out.push_str(&s[from..i]);
        // Each a fixed length, so each copy is a store or two.
        match c {
            b'&' => out.push_str("&amp;"),
            b'<' => out.push_str("&lt;"),
            b'>' => out.push_str("&gt;"),
            b'"' => out.push_str("&quot;"),
            _ => out.push('\u{fffd}'),
        }
        i += 1;
        from = i;
    }
    out.push_str(&s[from..]);
}

/// Bytes that may stand in an `href` as they are: letters, digits, and
/// `-_.+!*(),%#@?=;:/$~` (as the reference implementation keeps them).
const HREF_SAFE: [bool; 256] = {
    let mut t = [false; 256];
    let mut c = 0;
    while c < 128 {
        t[c] = (c as u8).is_ascii_alphanumeric();
        c += 1;
    }
    let others = b"-_.+!*(),%#@?=;:/$~";
    let mut i = 0;
    while i < others.len() {
        t[others[i] as usize] = true;
        i += 1;
    }
    t
};

fn href_safe(c: u8) -> bool {
    HREF_SAFE[usize::from(c)]
}

/// `s` as a URL in an HTML attribute: `&` and `'` as entities, other
/// unsafe bytes (spaces, quotes, brackets, backslashes, non-ASCII) as
/// `%XX`, and the rest (with existing `%XX`) as written.
pub(crate) fn href(s: &str, out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut from = 0;
    for (i, c) in s.bytes().enumerate() {
        if href_safe(c) {
            continue;
        }
        // A run of safe bytes is ASCII, so it starts on a character
        // boundary (an empty one may not: inside a character's bytes).
        if from < i {
            out.push_str(&s[from..i]);
        }
        match c {
            b'&' => out.push_str("&amp;"),
            b'\'' => out.push_str("&#x27;"),
            c => {
                out.push('%');
                out.push(char::from(HEX[usize::from(c >> 4)]));
                out.push(char::from(HEX[usize::from(c & 0xf)]));
            }
        }
        from = i + 1;
    }
    out.push_str(&s[from..]);
}

/// Whether a link to `url` is one browsers would run, or that reaches
/// outside the web: `javascript:`, `vbscript:`, `file:`, or `data:` but
/// for PNG, GIF, JPEG and WebP images (as cmark's safe mode has it). The
/// URL is checked as it is written to `href` (where spaces and control
/// characters are escaped, so they can't hide a scheme).
pub(crate) fn is_unsafe_url(url: &str) -> bool {
    let b = url.as_bytes();
    let starts = |at: usize, s: &str| {
        b.len() >= at + s.len() && b[at..at + s.len()].eq_ignore_ascii_case(s.as_bytes())
    };
    if starts(0, "data:") {
        return !["image/png", "image/gif", "image/jpeg", "image/webp"]
            .iter()
            .any(|image| starts(5, image));
    }
    starts(0, "javascript:") || starts(0, "vbscript:") || starts(0, "file:")
}

/// Unicode whitespace as CommonMark defines it: the space separators
/// (Zs), tab, line feed, form feed and carriage return.
pub(crate) fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\n' | '\u{c}' | '\r' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

/// Unicode punctuation as CommonMark 0.31 defines it: the punctuation (P)
/// and symbol (S) general categories.
pub(crate) fn is_punctuation(c: char) -> bool {
    in_ranges(c, &PUNCTUATION)
}

/// Punctuation as GFM's autolinks (CommonMark 0.29) see it: ASCII
/// punctuation and the P categories, symbols not included.
pub(crate) fn is_punctuation_p(c: char) -> bool {
    in_ranges(c, &PUNCTUATION_P)
}

fn in_ranges(c: char, ranges: &[(u32, u32)]) -> bool {
    if c.is_ascii() {
        return c.is_ascii_punctuation();
    }
    let c = u32::from(c);
    ranges
        .binary_search_by(|&(a, b)| {
            if b < c {
                std::cmp::Ordering::Less
            } else if a > c {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(s: &str) -> Option<(usize, String)> {
        entity(s).map(|(n, d)| {
            let mut out = String::new();
            d.push_to(&mut out);
            (n, out)
        })
    }

    #[test]
    fn character_references() {
        assert_eq!(decode("&amp; x"), Some((5, "&".into())));
        assert_eq!(decode("&ouml;"), Some((6, "ö".into())));
        assert_eq!(decode("&ngE;"), Some((5, "\u{2267}\u{338}".into())));
        assert_eq!(decode("&#35;"), Some((5, "#".into())));
        assert_eq!(decode("&#X22;"), Some((6, "\"".into())));
        assert_eq!(decode("&#0;"), Some((4, "\u{fffd}".into())));
        assert_eq!(decode("&#xD800;"), Some((8, "\u{fffd}".into())));
        assert_eq!(decode("&#1234567;"), Some((10, "\u{fffd}".into())));
        assert_eq!(decode("&#12345678;"), None);
        assert_eq!(decode("&#x;"), None);
        assert_eq!(decode("&#87a;"), None);
        assert_eq!(decode("&copy"), None);
        assert_eq!(decode("&MadeUpEntity;"), None);
        assert_eq!(decode("&;"), None);
        assert_eq!(
            decode("&CounterClockwiseContourIntegral;").map(|d| d.0),
            Some(33)
        );
    }

    #[test]
    fn unescaping() {
        let unescape = |s: &str| {
            let mut out = String::from(">");
            unescape_into(s, &mut out);
            out
        };
        assert_eq!(unescape(r"a\*b&amp;c&ouml;"), ">a*b&cö");
        assert_eq!(unescape(r"\&amp; \a"), r">&amp; \a");
        assert_eq!(unescape("plain"), ">plain");
    }

    #[test]
    fn escaping() {
        let mut out = String::new();
        html("<a href=\"x\">&\0", &mut out);
        assert_eq!(out, "&lt;a href=&quot;x&quot;&gt;&amp;\u{fffd}");
        // Specials at every position of a word, and in the tail.
        for at in 0..21 {
            let mut text = "abcdéfghijklmnopqrst".to_string();
            if !text.is_char_boundary(at) {
                continue;
            }
            text.insert(at, '<');
            let mut out = String::new();
            html(&text, &mut out);
            assert_eq!(out, text.replace('<', "&lt;"), "{at}");
        }
        let mut out = String::new();
        html("plain text, long enough to take words", &mut out);
        assert_eq!(out, "plain text, long enough to take words");
        let mut out = String::new();
        href("/a b?c=1&d='e'#f%20ä[]\\", &mut out);
        assert_eq!(out, "/a%20b?c=1&amp;d=&#x27;e&#x27;#f%20%C3%A4%5B%5D%5C");
    }

    #[test]
    fn escape_checks() {
        assert!(!has_escapes("plain text, long enough for words"));
        assert!(has_escapes("plain text, long enough & for words"));
        assert!(has_escapes("tail \\"));
        assert!(!has_escapes(""));
        let mut out = String::new();
        href("https://example.com/a(b)_c~d", &mut out);
        assert_eq!(out, "https://example.com/a(b)_c~d");
    }

    #[test]
    fn unsafe_urls() {
        for url in [
            "javascript:alert(1)",
            "JavaScript:x",
            "vbscript:x",
            "file:///etc/passwd",
            "data:text/html,<script>",
            "DATA:image/svg+xml,x",
            "data:",
        ] {
            assert!(is_unsafe_url(url), "{url}");
        }
        for url in [
            "https://example.com",
            "/javascript:x",
            "data:image/png;base64,AAAA",
            "Data:Image/JPEG;base64,x",
            "data:image/webp,x",
            "mailto:a@b.c",
            "javascript",
            " javascript:x",
            "",
        ] {
            assert!(!is_unsafe_url(url), "{url}");
        }
    }

    #[test]
    fn character_classes() {
        assert!(is_punctuation('!') && is_punctuation('£') && is_punctuation('“'));
        assert!(is_punctuation('€') && is_punctuation('¬') && is_punctuation('〈'));
        assert!(!is_punctuation('a') && !is_punctuation('é') && !is_punctuation(' '));
        assert!(is_punctuation_p('“') && is_punctuation_p('!') && !is_punctuation_p('£'));
        assert!(!is_punctuation_p('🍄') && is_punctuation('🍄'));
        assert!(is_whitespace('\u{a0}') && is_whitespace('\u{3000}') && is_whitespace('\t'));
        assert!(!is_whitespace('\u{85}') && !is_whitespace('\u{200b}') && !is_whitespace('x'));
    }
}

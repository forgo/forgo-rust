//! HTML escaping, eight bytes at a time.

use crate::swar;

/// `s` with HTML's special characters escaped onto `out`, so it can stand
/// in text or in a quoted attribute. NUL becomes U+FFFD.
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

#[cfg(test)]
mod tests {
    #[test]
    fn escapes() {
        let mut out = String::new();
        super::html("a<b>&\"c\0 é and a longer tail <x>", &mut out);
        assert_eq!(
            out,
            "a&lt;b&gt;&amp;&quot;c\u{fffd} é and a longer tail &lt;x&gt;"
        );
        // Each special byte at each place in a word.
        for at in 0..20 {
            for c in ['&', '<', '>', '"'] {
                let mut s = "x".repeat(20);
                s.insert(at, c);
                let mut out = String::new();
                super::html(&s, &mut out);
                let naive = s
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('"', "&quot;");
                assert_eq!(out, naive);
            }
        }
    }
}

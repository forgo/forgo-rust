//! Link reference definitions (`[label]: destination "title"`), read from
//! the start of a paragraph's text, and link labels compared as CommonMark
//! compares them.

use crate::swar;

/// The longest link label, in bytes between its brackets.
const MAX_LABEL: usize = 999;

/// A definition's parts as written (escapes not yet decoded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawDefinition<'a> {
    pub(crate) label: &'a str,
    pub(crate) destination: &'a str,
    pub(crate) title: Option<&'a str>,
}

/// A definition at the start of `s` (lines joined by `\n`): how many bytes
/// it takes, through its line ending, and its parts.
pub(crate) fn definition(s: &str) -> Option<(usize, RawDefinition<'_>)> {
    let b = s.as_bytes();
    let (mut i, label) = link_label(s, 0)?;
    if b.get(i) != Some(&b':') {
        return None;
    }
    i = spaces_and_newline(b, i + 1);
    let (end, destination) = link_destination(s, i)?;
    i = end;
    let before_title = i;
    let mut title = None;
    let t = spaces_and_newline(b, i);
    if t > before_title
        && let Some((end, raw)) = link_title(s, t)
    {
        title = Some(raw);
        i = end;
    }
    let mut end = spaces(b, i);
    if !at_line_end(b, end) {
        // A title followed by more text: try the definition without it.
        title?;
        title = None;
        end = spaces(b, before_title);
        if !at_line_end(b, end) {
            return None;
        }
    }
    let consumed = if end < b.len() { end + 1 } else { end };
    Some((
        consumed,
        RawDefinition {
            label,
            destination,
            title,
        },
    ))
}

fn spaces(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t')) {
        i += 1;
    }
    i
}

/// Spaces and tabs, at most one line ending, and spaces and tabs again.
fn spaces_and_newline(b: &[u8], i: usize) -> usize {
    let i = spaces(b, i);
    if b.get(i) == Some(&b'\n') {
        spaces(b, i + 1)
    } else {
        i
    }
}

fn at_line_end(b: &[u8], i: usize) -> bool {
    matches!(b.get(i), None | Some(b'\n'))
}

/// A link label at `i` (a `[`): where it ends (after `]`) and what is
/// between the brackets. It holds no unescaped bracket, at most 999 bytes,
/// and something other than whitespace.
pub(crate) fn link_label(s: &str, i: usize) -> Option<(usize, &str)> {
    let b = s.as_bytes();
    if b.get(i) != Some(&b'[') {
        return None;
    }
    let mut j = i + 1;
    loop {
        match *b.get(j)? {
            b'[' => return None,
            b']' => break,
            b'\\' if b.get(j + 1).is_some_and(u8::is_ascii_punctuation) => j += 2,
            _ => j += 1,
        }
        if j - (i + 1) > MAX_LABEL {
            return None;
        }
    }
    let label = &s[i + 1..j];
    if label.trim_matches([' ', '\t', '\n']).is_empty() {
        return None;
    }
    Some((j + 1, label))
}

/// A link destination at `i`: in angle brackets (no line ending or
/// unescaped `<` inside), or bare (no spaces or control characters,
/// parentheses balanced). Where it ends, and the destination without its
/// brackets.
pub(crate) fn link_destination(s: &str, i: usize) -> Option<(usize, &str)> {
    let b = s.as_bytes();
    if b.get(i) == Some(&b'<') {
        let mut j = i + 1;
        loop {
            match *b.get(j)? {
                b'>' => return Some((j + 1, &s[i + 1..j])),
                b'\n' | b'<' => return None,
                b'\\' if b.get(j + 1).is_some_and(u8::is_ascii_punctuation) => j += 2,
                _ => j += 1,
            }
        }
    }
    let mut j = i;
    let mut depth = 0u32;
    loop {
        // Past what doesn't matter, eight bytes at a time.
        while let Some(x) = swar::word(b, j) {
            let m = swar::eq(x, b'\\')
                | swar::eq(x, b'(')
                | swar::eq(x, b')')
                | swar::less_than(x, b' ' + 1)
                | swar::eq(x, 0x7f);
            if m != 0 {
                j += swar::first(m);
                break;
            }
            j += 8;
        }
        let Some(&c) = b.get(j) else {
            break;
        };
        match c {
            b'\\' if b.get(j + 1).is_some_and(u8::is_ascii_punctuation) => j += 2,
            b'(' => {
                depth += 1;
                if depth > 32 {
                    return None;
                }
                j += 1;
            }
            b')' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                j += 1;
            }
            c if c <= b' ' || c == 0x7f => break,
            _ => j += 1,
        }
    }
    (j > i && depth == 0).then(|| (j, &s[i..j]))
}

/// A link title at `i`: in double quotes, single quotes or parentheses,
/// with its delimiter escaped inside. Where it ends, and the title
/// without its delimiters.
pub(crate) fn link_title(s: &str, i: usize) -> Option<(usize, &str)> {
    let b = s.as_bytes();
    let close = match *b.get(i)? {
        b'"' => b'"',
        b'\'' => b'\'',
        b'(' => b')',
        _ => return None,
    };
    let mut j = i + 1;
    loop {
        match *b.get(j)? {
            c if c == close => return Some((j + 1, &s[i + 1..j])),
            b'(' if close == b')' => return None,
            b'\\' if b.get(j + 1).is_some_and(u8::is_ascii_punctuation) => j += 2,
            _ => j += 1,
        }
    }
}

/// Link reference definitions by normalized label. The labels are kept
/// in the document's side text, and the table holds only numbers, so a
/// definition costs no allocation of its own. Hashed with std's randomly
/// keyed hasher: labels are the document's, and may be built to collide.
#[derive(Clone, Debug, Default)]
pub(crate) struct Labels {
    /// An entry's number + 1, or 0 for none; a power of two long (or
    /// empty), at most half full.
    slots: Vec<u32>,
    /// Each label (a range of the side text) and its definition.
    entries: Vec<(u32, u32, u32)>,
    hasher: std::hash::RandomState,
}

impl Labels {
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The definition of normalized label `key`, whose labels are in `side`.
    pub(crate) fn get(&self, key: &str, side: &str) -> Option<u32> {
        if self.slots.is_empty() {
            return None;
        }
        let mask = self.slots.len() - 1;
        let mut i = self.hash(key) & mask;
        loop {
            let slot = self.slots[i];
            if slot == 0 {
                return None;
            }
            let (a, b, def) = self.entries[slot as usize - 1];
            if &side[a as usize..b as usize] == key {
                return Some(def);
            }
            i = (i + 1) & mask;
        }
    }

    /// Add the label at `range` of `side` for definition `def` (not
    /// already there).
    pub(crate) fn insert(&mut self, (a, b): (u32, u32), def: u32, side: &str) {
        self.entries.push((a, b, def));
        if self.entries.len() * 2 > self.slots.len() {
            let len = (self.slots.len() * 2).max(16);
            self.slots = vec![0; len];
            for n in 0..self.entries.len() {
                self.place(n, side);
            }
        } else {
            self.place(self.entries.len() - 1, side);
        }
    }

    fn place(&mut self, n: usize, side: &str) {
        let (a, b, _) = self.entries[n];
        let mask = self.slots.len() - 1;
        let mut i = self.hash(&side[a as usize..b as usize]) & mask;
        while self.slots[i] != 0 {
            i = (i + 1) & mask;
        }
        self.slots[i] = n as u32 + 1;
    }

    fn hash(&self, key: &str) -> usize {
        use std::hash::BuildHasher;
        self.hasher.hash_one(key) as usize
    }
}

/// A label as labels are matched: surrounding whitespace removed, inner
/// whitespace one space, and case folded (as the reference implementation
/// does: lowercased, then uppercased, so `ẞ` matches `SS`).
pub(crate) fn normalize_label(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    normalize_label_into(label, &mut out);
    out
}

/// [`normalize_label`] into `out` (cleared first): without allocating when
/// the label is ASCII and `out` has room.
pub(crate) fn normalize_label_into(label: &str, out: &mut String) {
    out.clear();
    for word in label
        .split([' ', '\t', '\n', '\r'])
        .filter(|w| !w.is_empty())
    {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_ascii() {
        out.make_ascii_uppercase();
    } else {
        *out = out.to_lowercase().to_uppercase();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bytes taken, and (label, destination, title).
    type Parts<'a> = (usize, (&'a str, &'a str, Option<&'a str>));

    fn def(s: &str) -> Option<Parts<'_>> {
        definition(s).map(|(n, d)| (n, (d.label, d.destination, d.title)))
    }

    #[test]
    fn definitions() {
        assert_eq!(
            def("[foo]: /url \"title\""),
            Some((19, ("foo", "/url", Some("title"))))
        );
        assert_eq!(
            def("[foo]:\n/url\n'the title'\nnext"),
            Some((24, ("foo", "/url", Some("the title"))))
        );
        assert_eq!(
            def("[a]: <my url> (t)\n"),
            Some((18, ("a", "my url", Some("t"))))
        );
        assert_eq!(def("[a]: <>"), Some((7, ("a", "", None))));
        // A title with more after it: the definition without the title,
        // if the title is on its own line.
        assert_eq!(def("[a]: /u\n\"t\" x"), Some((8, ("a", "/u", None))));
        assert_eq!(def("[a]: /u \"t\" x"), None);
        assert_eq!(def("[a]:"), None);
        // Quotes may be part of a bare destination.
        assert_eq!(def("[a]: /u\"t\""), Some((10, ("a", "/u\"t\"", None))));
        assert_eq!(def("[ ]: /u"), None);
        assert_eq!(def("[a]: <b\nc>"), None);
        assert_eq!(def("[a]: /u(x(y)"), None);
        assert_eq!(def("[a\\]b]: /u"), Some((10, ("a\\]b", "/u", None))));
    }

    #[test]
    fn label_table() {
        let mut side = String::new();
        let mut labels = Labels::default();
        assert!(labels.is_empty() && labels.get("A", &side).is_none());
        for i in 0..100u32 {
            let a = side.len() as u32;
            side.push_str(&format!("LABEL {i}"));
            labels.insert((a, side.len() as u32), i, &side);
        }
        for i in 0..100u32 {
            assert_eq!(labels.get(&format!("LABEL {i}"), &side), Some(i));
        }
        assert_eq!(labels.get("LABEL 100", &side), None);
        assert!(!labels.is_empty());
    }

    #[test]
    fn labels_and_escapes() {
        assert_eq!(normalize_label("  Foo \n\t bar "), "FOO BAR");
        assert_eq!(normalize_label("ẞ"), normalize_label("SS"));
        let long = format!("[{}]: /u", "x".repeat(1000));
        assert!(definition(&long).is_none());
    }
}

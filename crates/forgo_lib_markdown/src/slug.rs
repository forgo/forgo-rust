//! Heading ids, as GitHub makes them.

use std::collections::HashMap;

use crate::unicode::WORD;

/// Makes ids for headings (for links to them, `#like-this`) as GitHub
/// does, and github-slugger: the text lowercased, spaces as `-`, and only
/// letters, marks, digits, `-` and `_` kept (as Unicode 16 classes them);
/// then `-1`, `-2` and so on after an id already given.
///
/// [`HtmlOptions::heading_ids`](crate::HtmlOptions::heading_ids) uses
/// one for each document, giving ids in the order headings are written
/// (footnotes last). It's here for a table of contents to match.
///
/// ```
/// use forgo_lib_markdown::Slugger;
///
/// let mut slugger = Slugger::new();
/// assert_eq!(slugger.slug("Hello, World!"), "hello-world");
/// assert_eq!(slugger.slug("Hello world"), "hello-world-1");
/// assert_eq!(slugger.slug("Über `code` & ünïcödé_2"), "über-code--ünïcödé_2");
/// assert_eq!(slugger.slug("hello-world-1"), "hello-world-1-1");
/// ```
#[derive(Clone, Debug, Default)]
pub struct Slugger {
    /// Each id given, and how many times its text's id was taken.
    seen: HashMap<String, u32>,
}

impl Slugger {
    /// A slugger that has given no ids.
    pub fn new() -> Slugger {
        Slugger::default()
    }

    /// The id for a heading whose text is `text`: one not given before.
    pub fn slug(&mut self, text: &str) -> String {
        let mut base = String::with_capacity(text.len());
        slug_into(text, &mut base);
        let mut id = base.clone();
        while self.seen.contains_key(&id) {
            let n = self.seen.get_mut(&base).map_or(1, |n| {
                *n += 1;
                *n
            });
            id = format!("{base}-{n}");
        }
        self.seen.insert(id.clone(), 0);
        id
    }
}

/// `text` as an id (without telling it from others), onto `out`.
fn slug_into(text: &str, out: &mut String) {
    let lower = text.to_lowercase();
    for c in lower.chars() {
        match c {
            ' ' | '-' => out.push('-'),
            c if is_word(c) => out.push(c),
            _ => {}
        }
    }
}

/// Alphabetic, a mark, a decimal digit or connector punctuation.
fn is_word(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric() || c == '_';
    }
    let c = u32::from(c);
    WORD.binary_search_by(|&(a, b)| {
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

    fn slug(text: &str) -> String {
        let mut out = String::new();
        slug_into(text, &mut out);
        out
    }

    #[test]
    fn github_slugs() {
        assert_eq!(slug("Hello World"), "hello-world");
        assert_eq!(slug("  Spaces  "), "--spaces--");
        assert_eq!(slug("a\tb\nc"), "abc");
        assert_eq!(slug("C++ & C#"), "c--c");
        assert_eq!(slug("snake_case-and-kebab"), "snake_case-and-kebab");
        assert_eq!(slug("ÀÉÎ ŒÆ"), "àéî-œæ");
        assert_eq!(slug("日本語 テキスト"), "日本語-テキスト");
        assert_eq!(slug("Ⓐ circled"), "ⓐ-circled");
        // Other numbers (No) go; letter numbers (Nl) are Alphabetic.
        assert_eq!(slug("x² ½ Ⅻ"), "x--ⅻ");
        assert_eq!(slug("emoji 🎉 time"), "emoji--time");
        assert_eq!(slug("नमस्ते"), "नमस्ते");
        assert_eq!(slug("ΣΑΣ"), "σας");
        assert_eq!(slug("a\u{a0}b\u{200d}c"), "abc");
        assert_eq!(slug(""), "");
    }

    #[test]
    fn repeats() {
        let mut s = Slugger::new();
        let ids: Vec<String> = ["a", "a", "a-1", "a", "", "", "A"]
            .iter()
            .map(|t| s.slug(t))
            .collect();
        assert_eq!(ids, ["a", "a-1", "a-1-1", "a-2", "", "-1", "a-3"]);
    }
}

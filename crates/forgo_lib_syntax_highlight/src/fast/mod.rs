//! The `fast` backend: lexers written in Rust for the most used languages.
//!
//! Each gives the scopes VS Code's grammar for its language gives, character
//! for character (the tests compare every lexer with the TextMate backend
//! on VS Code's fixtures and on random text), but without a regex engine:
//! a lexer is plain code over the line's bytes, so it is many times faster
//! and much smaller.
//!
//! A lexer works as the TextMate tokenizer does: the line is seen with a
//! `\n` at its end, and at each position the rules of the innermost
//! context are tried in the grammar's order, the earliest match taken.
//! Characters no rule matches take the scopes open around them.

use crate::render::Render;
use crate::scope::Scope;
use std::sync::OnceLock;

#[cfg(any(feature = "lang-json", feature = "lang-jsonc", feature = "lang-jsonl"))]
mod json;

#[cfg(feature = "lang-rust")]
mod rust;
#[cfg(test)]
mod tests;

/// A lexer's scope names: `NAMES`, and a constant for each one's index.
macro_rules! names {
    ($($id:ident = $name:literal,)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        enum Name { $($id,)* }
        $(const $id: u16 = Name::$id as u16;)*
        const NAMES: &[&str] = &[$($name,)*];
    };
}
pub(crate) use names;

/// A fast lexer: a language's scope names, and the code that gives them.
pub(crate) struct Lexer {
    /// The language's own scope (`source.json`).
    pub(crate) scope: &'static str,
    /// The scope names the lexer gives, by index.
    names: &'static [&'static str],
    /// For lexers that serve several copies of a grammar: names ending in
    /// `.0` are given with `.1` after them (`.json` and `.comments`).
    suffix: (&'static str, &'static str),
    /// The names, interned on first use.
    scopes: OnceLock<Vec<Scope>>,
    /// Lexes a line.
    line: fn(&mut Line<'_>),
}

impl Lexer {
    const fn new(
        scope: &'static str,
        names: &'static [&'static str],
        suffix: (&'static str, &'static str),
        line: fn(&mut Line<'_>),
    ) -> Lexer {
        Lexer {
            scope,
            names,
            suffix,
            scopes: OnceLock::new(),
            line,
        }
    }

    fn scopes(&self) -> &[Scope] {
        self.scopes.get_or_init(|| {
            let (end, add) = self.suffix;
            self.names
                .iter()
                .map(|n| {
                    if !add.is_empty() && n.ends_with(end) {
                        Scope::new(&format!("{n}{add}"))
                    } else {
                        Scope::new(n)
                    }
                })
                .collect()
        })
    }
}

impl std::fmt::Debug for Lexer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lexer").field("scope", &self.scope).finish()
    }
}

/// The fast lexer for a language, by its VS Code id, if there is one.
pub(crate) fn lexer(id: &str) -> Option<&'static Lexer> {
    match id {
        #[cfg(feature = "lang-json")]
        "json" => Some(&json::JSON),
        #[cfg(feature = "lang-jsonc")]
        "jsonc" => Some(&json::JSONC),
        #[cfg(feature = "lang-jsonl")]
        "jsonl" => Some(&json::JSONL),
        #[cfg(feature = "lang-rust")]
        "rust" => Some(&rust::RUST),
        _ => None,
    }
}

/// Lexes one line into `out`. `contexts` and `open` (the scopes open,
/// inside the language's own) are the state the line starts in, and are
/// left as the line ends.
pub(crate) fn line(
    lexer: &Lexer,
    contexts: &mut Vec<u32>,
    open: &mut Vec<Scope>,
    content: &str,
    ending: &str,
    out: &mut dyn Render,
) {
    let mut l = Line {
        src: content,
        text: content.as_bytes(),
        ending,
        written: 0,
        contexts,
        open,
        names: lexer.scopes(),
        out,
    };
    (lexer.line)(&mut l);
    let end = l.end();
    l.write_to(end);
}

/// A line being lexed, and where its scopes go.
pub(crate) struct Line<'a> {
    src: &'a str,
    /// The line, without its ending.
    pub(crate) text: &'a [u8],
    ending: &'a str,
    /// The text before this is written.
    written: usize,
    /// The lexer's contexts (its own numbers), the innermost last.
    pub(crate) contexts: &'a mut Vec<u32>,
    open: &'a mut Vec<Scope>,
    names: &'a [Scope],
    out: &'a mut dyn Render,
}

impl Line<'_> {
    /// The length of the line as the grammars see it: with a `\n` at the
    /// end.
    #[inline]
    pub(crate) fn end(&self) -> usize {
        self.text.len() + 1
    }

    /// Writes the line up to `to` (up to `end()`, for the line's ending)
    /// in the scopes open.
    pub(crate) fn write_to(&mut self, to: usize) {
        if to <= self.written {
            return;
        }
        let n = self.text.len();
        if self.written < n {
            self.out.text(&self.src[self.written..to.min(n)]);
        }
        if to > n && !self.ending.is_empty() {
            self.out.text(self.ending);
        }
        self.written = to;
    }

    /// Opens the scope `name` at `at`.
    #[inline]
    pub(crate) fn push(&mut self, at: usize, name: u16) {
        self.write_to(at);
        let s = self.names[name as usize];
        self.out.push(s);
        self.open.push(s);
    }

    /// Closes the innermost scope at `at`.
    #[inline]
    pub(crate) fn pop(&mut self, at: usize) {
        self.write_to(at);
        self.out.pop();
        self.open.pop();
    }

    /// `start..end` in the scope `name`.
    #[inline]
    pub(crate) fn token(&mut self, start: usize, end: usize, name: u16) {
        self.push(start, name);
        self.pop(end);
    }

    /// The character at `i` (a character boundary before `text.len()`)
    /// and its length.
    #[inline]
    pub(crate) fn char_at(&self, i: usize) -> (char, usize) {
        let b = self.text[i];
        if b < 0x80 {
            return (b as char, 1);
        }
        let c = self.src[i..].chars().next().unwrap_or('\0');
        (c, c.len_utf8())
    }

    /// The byte at `i`: the `\n` the grammars see at `text.len()`, and 0
    /// past it.
    #[inline]
    pub(crate) fn byte(&self, i: usize) -> u8 {
        match self.text.get(i) {
            Some(&b) => b,
            None if i == self.text.len() => b'\n',
            None => 0,
        }
    }

    /// Whether the character at `i` is in `\w` (the `\n` at the end isn't).
    #[inline]
    pub(crate) fn word_at(&self, i: usize) -> bool {
        match self.text.get(i) {
            Some(&b) if b < 0x80 => b.is_ascii_alphanumeric() || b == b'_',
            Some(_) => crate::regex::is_word(self.char_at(i).0),
            None => false,
        }
    }

    /// Whether the character before `i` is in `\w`.
    #[inline]
    pub(crate) fn word_before(&self, i: usize) -> bool {
        match i.checked_sub(1).map(|j| self.text[j]) {
            None => false,
            Some(b) if b < 0x80 => b.is_ascii_alphanumeric() || b == b'_',
            Some(_) => self.char_before(i).is_some_and(crate::regex::is_word),
        }
    }

    /// `\b` at `i`.
    #[inline]
    pub(crate) fn boundary(&self, i: usize) -> bool {
        self.word_before(i) != self.word_at(i)
    }

    /// The end of the `\s` characters from `i`, within the line (the `\n`
    /// at its end not counted).
    #[inline]
    pub(crate) fn spaces(&self, mut i: usize) -> usize {
        while i < self.text.len() {
            let b = self.text[i];
            if b < 0x80 {
                if !matches!(b, b'\t'..=b'\r' | b' ') {
                    break;
                }
                i += 1;
            } else {
                let (c, len) = self.char_at(i);
                if !crate::regex::is_space(c) {
                    break;
                }
                i += len;
            }
        }
        i
    }

    /// The end of the bytes from `i` that `f` takes.
    #[inline]
    pub(crate) fn run(&self, mut i: usize, f: impl Fn(u8) -> bool) -> usize {
        while i < self.text.len() && f(self.text[i]) {
            i += 1;
        }
        i
    }

    /// The end of the characters from `i` that `f` takes.
    #[inline]
    pub(crate) fn chars(&self, mut i: usize, f: impl Fn(char) -> bool) -> usize {
        while i < self.text.len() {
            let (c, len) = self.char_at(i);
            if !f(c) {
                break;
            }
            i += len;
        }
        i
    }

    /// The character before `i`, if any.
    #[inline]
    pub(crate) fn char_before(&self, i: usize) -> Option<char> {
        match i.checked_sub(1).map(|j| self.text[j]) {
            None => None,
            Some(b) if b < 0x80 => Some(b as char),
            Some(_) => self.src[..i].chars().next_back(),
        }
    }
}

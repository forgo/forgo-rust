//! JSON, JSON with comments and JSON Lines, as VS Code's grammars for them
//! tokenize them (`JSON.tmLanguage.json`, and its copies
//! `JSONC.tmLanguage.json` and `JSONL.tmLanguage.json`, which differ only
//! in their names' suffix).
//!
//! The grammar's rules, by context (each tried in this order at a
//! position, the earliest match taken):
//!
//! - the top level: a value;
//! - a value: `true`, `false` or `null` between word boundaries; a number
//!   (`-?(?:0|[1-9]\d*)(?:(?:\.\d+)?(?:[eE][+-]?\d+)?)?`, with Unicode
//!   digits); a string, array, object or comment;
//! - an array (`[`): its end `]`, a value, `,`, any other character but
//!   white space (invalid);
//! - an object (`{`): its end `}`, a key (a string of its own scopes), a
//!   comment, `:` (a value region, ended by `,` or before `}`), any other
//!   character but white space (invalid);
//! - a value region: its end, a value, any other character but white
//!   space and `,` (invalid);
//! - a string or key: its end `"`, an escape, `\` and any character but a
//!   line break (invalid);
//! - comments: `/**` (not before `/`), `/*`, each to `*/`, and `//` to the
//!   end of the line, its line break included.

use super::{Lexer, Line};
use crate::regex::{is_digit, is_space, is_word};

const NAMES: &[&str] = &[
    "meta.structure.array.json",
    "punctuation.definition.array.begin.json",
    "punctuation.definition.array.end.json",
    "punctuation.separator.array.json",
    "invalid.illegal.expected-array-separator.json",
    "comment.block.documentation.json",
    "comment.block.json",
    "punctuation.definition.comment.json",
    "comment.line.double-slash.js",
    "constant.language.json",
    "constant.numeric.json",
    "meta.structure.dictionary.json",
    "punctuation.definition.dictionary.begin.json",
    "punctuation.definition.dictionary.end.json",
    "meta.structure.dictionary.value.json",
    "punctuation.separator.dictionary.key-value.json",
    "punctuation.separator.dictionary.pair.json",
    "invalid.illegal.expected-dictionary-separator.json",
    "string.quoted.double.json",
    "punctuation.definition.string.begin.json",
    "punctuation.definition.string.end.json",
    "string.json",
    "support.type.property-name.json",
    "punctuation.support.type.property-name.begin.json",
    "punctuation.support.type.property-name.end.json",
    "constant.character.escape.json",
    "invalid.illegal.unrecognized-string-escape.json",
];

// Indexes into NAMES.
const ARRAY: u16 = 0;
const ARRAY_BEGIN: u16 = 1;
const ARRAY_END: u16 = 2;
const ARRAY_SEPARATOR: u16 = 3;
const ARRAY_INVALID: u16 = 4;
const DOC_COMMENT: u16 = 5;
const BLOCK_COMMENT: u16 = 6;
const COMMENT_PUNCTUATION: u16 = 7;
const LINE_COMMENT: u16 = 8;
const CONSTANT: u16 = 9;
const NUMBER: u16 = 10;
const OBJECT: u16 = 11;
const OBJECT_BEGIN: u16 = 12;
const OBJECT_END: u16 = 13;
const VALUE: u16 = 14;
const KEY_VALUE: u16 = 15;
const PAIR: u16 = 16;
const OBJECT_INVALID: u16 = 17;
const STRING: u16 = 18;
const STRING_BEGIN: u16 = 19;
const STRING_END: u16 = 20;
const KEY_STRING: u16 = 21;
const KEY: u16 = 22;
const KEY_BEGIN: u16 = 23;
const KEY_END: u16 = 24;
const ESCAPE: u16 = 25;
const INVALID_ESCAPE: u16 = 26;

#[cfg(feature = "lang-json")]
pub(super) static JSON: Lexer = Lexer::new("source.json", NAMES, (".json", ""), line);
#[cfg(feature = "lang-jsonc")]
pub(super) static JSONC: Lexer =
    Lexer::new("source.json.comments", NAMES, (".json", ".comments"), line);
#[cfg(feature = "lang-jsonl")]
pub(super) static JSONL: Lexer = Lexer::new("source.json.lines", NAMES, (".json", ".lines"), line);

// Contexts. The top level is no context.
const TOP: u32 = 0;
const IN_ARRAY: u32 = 1;
const IN_OBJECT: u32 = 2;
const IN_VALUE: u32 = 3;
const IN_STRING: u32 = 4;
const IN_KEY: u32 = 5;
const IN_DOC_COMMENT: u32 = 6;
const IN_BLOCK_COMMENT: u32 = 7;

fn line(l: &mut Line<'_>) {
    let n = l.text.len();
    let mut p = 0;
    while p < n {
        let context = l.contexts.last().copied().unwrap_or(TOP);
        p = match context {
            IN_STRING | IN_KEY => string(l, context, p),
            IN_DOC_COMMENT | IN_BLOCK_COMMENT => comment_end(l, p),
            _ => structure(l, context, p),
        };
    }
}

/// Inside a string or key: up to its end or an escape.
fn string(l: &mut Line<'_>, context: u32, p: usize) -> usize {
    let t = l.text;
    let Some(i) = t[p..].iter().position(|&b| b == b'"' || b == b'\\') else {
        return t.len();
    };
    let q = p + i;
    if t[q] == b'"' {
        if context == IN_KEY {
            l.token(q, q + 1, KEY_END);
            l.pop(q + 1);
        } else {
            l.token(q, q + 1, STRING_END);
        }
        l.pop(q + 1);
        l.contexts.pop();
        return q + 1;
    }
    let end = match t.get(q + 1) {
        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => q + 2,
        Some(b'u')
            if t.get(q + 2..q + 6)
                .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit)) =>
        {
            q + 6
        }
        Some(_) => {
            // `\\.`: any character but the line break.
            let (_, len) = l.char_at(q + 1);
            l.token(q, q + 1 + len, INVALID_ESCAPE);
            return q + 1 + len;
        }
        // A `\` before the line break matches nothing.
        None => return q + 1,
    };
    l.token(q, end, ESCAPE);
    end
}

/// Inside a block comment: up to its end.
fn comment_end(l: &mut Line<'_>, p: usize) -> usize {
    let t = l.text;
    match t[p..].windows(2).position(|w| w == b"*/") {
        Some(i) => {
            let q = p + i;
            l.token(q, q + 2, COMMENT_PUNCTUATION);
            l.pop(q + 2);
            l.contexts.pop();
            q + 2
        }
        None => t.len(),
    }
}

/// At the top level, or in an array, object or value region: from `p` to
/// the first match, which it writes; the line's end if none.
fn structure(l: &mut Line<'_>, context: u32, p: usize) -> usize {
    let t = l.text;
    let n = t.len();
    let mut q = p;
    while q < n {
        let b = t[q];
        match (context, b) {
            (IN_ARRAY, b']') => {
                l.token(q, q + 1, ARRAY_END);
                l.pop(q + 1);
                l.contexts.pop();
                return q + 1;
            }
            (IN_OBJECT, b'}') => {
                l.token(q, q + 1, OBJECT_END);
                l.pop(q + 1);
                l.contexts.pop();
                return q + 1;
            }
            (IN_VALUE, b',') => {
                l.token(q, q + 1, PAIR);
                l.pop(q + 1);
                l.contexts.pop();
                return q + 1;
            }
            (IN_VALUE, b'}') => {
                // `(?=\})`: the region ends before it, and the object
                // takes it.
                l.pop(q);
                l.contexts.pop();
                return q;
            }
            _ => {}
        }
        if context == IN_OBJECT {
            if b == b'"' {
                l.push(q, KEY_STRING);
                l.push(q, KEY);
                l.token(q, q + 1, KEY_BEGIN);
                l.contexts.push(IN_KEY);
                return q + 1;
            }
            if let Some(end) = comment(l, q) {
                return end;
            }
            if b == b':' {
                l.push(q, VALUE);
                l.token(q, q + 1, KEY_VALUE);
                l.contexts.push(IN_VALUE);
                return q + 1;
            }
            let (c, len) = l.char_at(q);
            if !is_space(c) {
                l.token(q, q + len, OBJECT_INVALID);
                return q + len;
            }
            q += len;
            continue;
        }
        if let Some(end) = value(l, q) {
            return end;
        }
        let (c, len) = l.char_at(q);
        match context {
            IN_ARRAY if b == b',' => {
                l.token(q, q + 1, ARRAY_SEPARATOR);
                return q + 1;
            }
            IN_ARRAY if !is_space(c) => {
                l.token(q, q + len, ARRAY_INVALID);
                return q + len;
            }
            IN_VALUE if !is_space(c) => {
                l.token(q, q + len, OBJECT_INVALID);
                return q + len;
            }
            _ => {}
        }
        q += len;
    }
    n
}

/// A value at `q`, if one starts there: its end.
fn value(l: &mut Line<'_>, q: usize) -> Option<usize> {
    match l.text[q] {
        b't' | b'f' | b'n' => constant(l, q),
        b'-' | b'0'..=b'9' => number(l, q),
        b'"' => {
            l.push(q, STRING);
            l.token(q, q + 1, STRING_BEGIN);
            l.contexts.push(IN_STRING);
            Some(q + 1)
        }
        b'[' => {
            l.push(q, ARRAY);
            l.token(q, q + 1, ARRAY_BEGIN);
            l.contexts.push(IN_ARRAY);
            Some(q + 1)
        }
        b'{' => {
            l.push(q, OBJECT);
            l.token(q, q + 1, OBJECT_BEGIN);
            l.contexts.push(IN_OBJECT);
            Some(q + 1)
        }
        b'/' => comment(l, q),
        _ => None,
    }
}

/// `\b(?:true|false|null)\b`.
fn constant(l: &mut Line<'_>, q: usize) -> Option<usize> {
    let t = l.text;
    let word: &[u8] = match t[q] {
        b't' => b"true",
        b'f' => b"false",
        _ => b"null",
    };
    if !t[q..].starts_with(word) || l.char_before(q).is_some_and(is_word) {
        return None;
    }
    let end = q + word.len();
    if end < t.len() && is_word(l.char_at(end).0) {
        return None;
    }
    l.token(q, end, CONSTANT);
    Some(end)
}

/// `-?(?:0|[1-9]\d*)(?:(?:\.\d+)?(?:[eE][+-]?\d+)?)?`.
fn number(l: &mut Line<'_>, q: usize) -> Option<usize> {
    let t = l.text;
    let digits = |l: &Line<'_>, mut i: usize| {
        while i < t.len() {
            let (c, len) = l.char_at(i);
            if !is_digit(c) {
                break;
            }
            i += len;
        }
        i
    };
    let mut i = q + usize::from(t[q] == b'-');
    match t.get(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => i = digits(l, i + 1),
        _ => return None,
    }
    if t.get(i) == Some(&b'.') {
        let after = digits(l, i + 1);
        if after > i + 1 {
            i = after;
        }
    }
    if matches!(t.get(i), Some(b'e' | b'E')) {
        let sign = i + 1 + usize::from(matches!(t.get(i + 1), Some(b'+' | b'-')));
        let after = digits(l, sign);
        if after > sign {
            i = after;
        }
    }
    l.token(q, i, NUMBER);
    Some(i)
}

/// A comment starting at `q`, if one does: where lexing goes on.
fn comment(l: &mut Line<'_>, q: usize) -> Option<usize> {
    let t = l.text;
    if t[q] != b'/' {
        return None;
    }
    match t.get(q + 1) {
        Some(b'*') if t.get(q + 2) == Some(&b'*') && t.get(q + 3) != Some(&b'/') => {
            l.push(q, DOC_COMMENT);
            l.token(q, q + 3, COMMENT_PUNCTUATION);
            l.contexts.push(IN_DOC_COMMENT);
            Some(q + 3)
        }
        Some(b'*') => {
            l.push(q, BLOCK_COMMENT);
            l.token(q, q + 2, COMMENT_PUNCTUATION);
            l.contexts.push(IN_BLOCK_COMMENT);
            Some(q + 2)
        }
        Some(b'/') => {
            // `(//).*$\n?`: to the end, the line break included.
            let end = l.end();
            l.push(q, LINE_COMMENT);
            l.token(q, q + 2, COMMENT_PUNCTUATION);
            l.pop(end);
            Some(t.len())
        }
        _ => None,
    }
}

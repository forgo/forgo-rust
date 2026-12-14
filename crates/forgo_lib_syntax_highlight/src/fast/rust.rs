//! Rust, as VS Code's grammar for it (`rust.tmLanguage.json`, from
//! dustypomerleau/rust-syntax) tokenizes it.
//!
//! Each rule of the grammar is a function here, named after its
//! repository entry, that matches at one position or not; the contexts try
//! them in the grammar's order. The grammar's regexes mostly match without
//! `\b` at their start, so a rule can match inside a word (`xmod a` is a
//! module); and their backtracking is followed where it can change the
//! match (`1.5a` is the float `1.`). Comments on each give the regex.

use super::{Lexer, Line, names};
use crate::regex::is_digit;

names! {
    ANGLE = "punctuation.brackets.angle.rust",
    SQUARE = "punctuation.brackets.square.rust",
    ROUND = "punctuation.brackets.round.rust",
    CURLY = "punctuation.brackets.curly.rust",
    COMMA = "punctuation.comma.rust",
    SEMI = "punctuation.semi.rust",
    META_TYPE_METAVARIABLE = "meta.macro.metavariable.type.rust",
    META_METAVARIABLE = "meta.macro.metavariable.rust",
    DOLLAR = "keyword.operator.macro.dollar.rust",
    CRATE = "keyword.other.crate.rust",
    TYPE_METAVARIABLE = "entity.name.type.metavariable.rust",
    KEY_VALUE = "keyword.operator.key-value.rust",
    SPECIFIER = "variable.other.metavariable.specifier.rust",
    METAVARIABLE = "variable.other.metavariable.name.rust",
    META_MACRO_RULES = "meta.macro.rules.rust",
    MACRO_RULES = "entity.name.function.macro.rules.rust",
    MACRO_FUNCTION = "entity.name.function.macro.rust",
    MACRO_TYPE = "entity.name.type.macro.rust",
    STORAGE_TYPE = "storage.type.rust",
    MODULE = "entity.name.module.rust",
    META_IMPORT = "meta.import.rust",
    META_USE = "meta.use.rust",
    KEYWORD_OTHER = "keyword.other.rust",
    BLOCK_COMMENT = "comment.block.rust",
    DOC_COMMENT = "comment.block.documentation.rust",
    LINE_DOC_COMMENT = "comment.line.documentation.rust",
    LINE_COMMENT = "comment.line.double-slash.rust",
    COMMENT_PUNCTUATION = "punctuation.definition.comment.rust",
    META_ATTRIBUTE = "meta.attribute.rust",
    ATTRIBUTE_PUNCTUATION = "punctuation.definition.attribute.rust",
    ATTRIBUTE_BRACKET = "punctuation.brackets.attribute.rust",
    SELF = "variable.language.self.rust",
    SUPER = "variable.language.super.rust",
    CAPS = "constant.other.caps.rust",
    DECIMAL = "constant.numeric.decimal.rust",
    MANTISSA = "constant.numeric.decimal.exponent.mantissa.rust",
    DECIMAL_DOT = "punctuation.separator.dot.decimal.rust",
    EXPONENT = "keyword.operator.exponent.rust",
    EXPONENT_SIGN = "keyword.operator.exponent.sign.rust",
    NUMERIC_TYPE = "storage.type.numeric.rust",
    HEX = "constant.numeric.hex.rust",
    OCT = "constant.numeric.oct.rust",
    BIN = "constant.numeric.bin.rust",
    BOOL = "constant.language.bool.rust",
    OPTION = "entity.name.type.option.rust",
    RESULT = "entity.name.type.result.rust",
    VISIBILITY = "storage.modifier.visibility.rust",
    META_FUNCTION_DEFINITION = "meta.function.definition.rust",
    FN = "keyword.other.fn.rust",
    FUNCTION = "entity.name.function.rust",
    META_FUNCTION_CALL = "meta.function.call.rust",
    TYPE = "entity.name.type.rust",
    PRIMITIVE = "storage.type.primitive.rust",
    DECLARATION_TRAIT = "keyword.declaration.trait.rust",
    DECLARATION_STRUCT = "keyword.declaration.struct.rust",
    DECLARATION_ENUM = "keyword.declaration.enum.rust",
    DECLARATION_TYPE = "keyword.declaration.type.rust",
    TRAIT_NAME = "entity.name.type.trait.rust",
    STRUCT_NAME = "entity.name.type.struct.rust",
    ENUM_NAME = "entity.name.type.enum.rust",
    TYPE_DECLARATION = "entity.name.type.declaration.rust",
    CONTROL = "keyword.control.rust",
    STORAGE_MODIFIER = "storage.modifier.rust",
    MUT = "storage.modifier.mut.rust",
    LOGICAL = "keyword.operator.logical.rust",
    BITWISE = "keyword.operator.bitwise.rust",
    BORROW_AND = "keyword.operator.borrow.and.rust",
    ASSIGNMENT = "keyword.operator.assignment.rust",
    ASSIGNMENT_EQUAL = "keyword.operator.assignment.equal.rust",
    COMPARISON = "keyword.operator.comparison.rust",
    MATH = "keyword.operator.math.rust",
    NAMESPACE_OPERATOR = "keyword.operator.namespace.rust",
    DEREFERENCE = "keyword.operator.dereference.rust",
    SUBPATTERN = "keyword.operator.subpattern.rust",
    DOT = "keyword.operator.access.dot.rust",
    RANGE = "keyword.operator.range.rust",
    ARROW_SKINNY = "keyword.operator.arrow.skinny.rust",
    ARROW_FAT = "keyword.operator.arrow.fat.rust",
    QUESTION = "keyword.operator.question.rust",
    LIFETIME_PUNCTUATION = "punctuation.definition.lifetime.rust",
    LIFETIME = "entity.name.type.lifetime.rust",
    BORROW = "keyword.operator.borrow.rust",
    META_MACRO = "meta.macro.rust",
    NAMESPACE = "entity.name.namespace.rust",
    C_STRING = "string.quoted.double.c.rust",
    C_STRING_PREFIX = "string.quoted.c.rust",
    STRING_PUNCTUATION = "punctuation.definition.string.rust",
    RAW_C_STRING = "string.quoted.double.c.raw.rust",
    RAW_C_STRING_PREFIX = "string.quoted.c.raw.rust",
    RAW_PUNCTUATION = "punctuation.definition.string.raw.rust",
    STRING = "string.quoted.double.rust",
    BYTE_PREFIX = "string.quoted.byte.raw.rust",
    CHAR = "string.quoted.single.char.rust",
    CHAR_PUNCTUATION = "punctuation.definition.char.rust",
    ESCAPE = "constant.character.escape.rust",
    ESCAPE_BACKSLASH = "constant.character.escape.backslash.rust",
    ESCAPE_BIT = "constant.character.escape.bit.rust",
    ESCAPE_UNICODE = "constant.character.escape.unicode.rust",
    ESCAPE_UNICODE_PUNCTUATION = "constant.character.escape.unicode.punctuation.rust",
    INTERPOLATION = "meta.interpolation.rust",
    INTERPOLATION_PUNCTUATION = "punctuation.definition.interpolation.rust",
    VARIABLE = "variable.other.rust",
}

pub(super) static RUST: Lexer = Lexer::new("source.rust", NAMES, ("", ""), line);

// Contexts: the low byte; raw strings keep their `#` count above it.
const TOP: u32 = 0;
const FUNCTION_DEFINITION: u32 = 1;
const FUNCTION_CALL: u32 = 2;
const GENERIC: u32 = 3;
const BOXED_SLICE: u32 = 4;
const ATTRIBUTE: u32 = 5;
const EXTERN_CRATE: u32 = 6;
const USE: u32 = 7;
const IN_C_STRING: u32 = 8;
const IN_RAW_C_STRING: u32 = 9;
const IN_STRING: u32 = 10;
const IN_RAW_STRING: u32 = 11;
const IN_CHAR: u32 = 12;
const IN_DOC_COMMENT: u32 = 13;
const IN_BLOCK_COMMENT: u32 = 14;

/// What the line knows once, for rules that look far ahead.
struct Rust<'l, 'a> {
    l: &'l mut Line<'a>,
    /// Where the last `>(` starts, for `::<.*>\(`.
    last_generic_call: Option<usize>,
    /// The last `\w` run measured: where it starts and ends.
    word: std::cell::Cell<(usize, usize)>,
    /// The last `[A-Za-z0-9_]` run measured.
    ident: std::cell::Cell<(usize, usize)>,
}

fn line(l: &mut Line<'_>) {
    let last_generic_call = l.text.windows(2).rposition(|w| w == b">(");
    let mut r = Rust {
        l,
        last_generic_call,
        word: std::cell::Cell::new((0, 0)),
        ident: std::cell::Cell::new((0, 0)),
    };
    let n = r.l.text.len();
    let mut q = 0;
    while q < n {
        let context = r.l.contexts.last().copied().unwrap_or(TOP);
        // White space starts no rule but the spaced comparison (`a < b`),
        // after a word, in the contexts with keywords.
        let b = r.l.text[q];
        if b.is_ascii_whitespace() || b == 0x0b {
            let code = matches!(
                context & 0xff,
                TOP | FUNCTION_DEFINITION
                    | FUNCTION_CALL
                    | GENERIC
                    | ATTRIBUTE
                    | EXTERN_CRATE
                    | USE
            );
            if !(code && (b == b' ' || b == b'\t') && r.l.word_before(q)) {
                q += 1;
                continue;
            }
        }
        let matched = match context & 0xff {
            TOP => r.top(q),
            FUNCTION_DEFINITION => r.function_definition(q),
            FUNCTION_CALL => r.function_call(q),
            GENERIC => r.generic(q),
            BOXED_SLICE => r.boxed_slice(q),
            ATTRIBUTE => r.attribute(q),
            EXTERN_CRATE => r.extern_crate(q),
            USE => r.use_(q),
            IN_C_STRING => r.c_string(q),
            IN_RAW_C_STRING | IN_RAW_STRING => r.raw_string(q, (context >> 8) as usize),
            IN_STRING => r.string(q),
            IN_CHAR => r.char(q),
            _ => r.block_comment(q),
        };
        q = match matched {
            Some(end) => end,
            None => q + r.l.char_at(q).1,
        };
    }
}

/// `r#(?!crate|[Ss]elf|super)` at `i`: where it ends.
fn raw_prefix(t: &[u8], i: usize) -> Option<usize> {
    let rest = t.get(i..)?;
    if !rest.starts_with(b"r#") {
        return None;
    }
    let after = &rest[2..];
    let reserved = [&b"crate"[..], b"Self", b"self", b"super"];
    if reserved.iter().any(|w| after.starts_with(w)) {
        return None;
    }
    Some(i + 2)
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// `[\d_]`, with Unicode's digits.
fn is_digit_(c: char) -> bool {
    c == '_' || is_digit(c)
}

/// `[\da-fA-F]`, with Unicode's digits.
fn is_hex(c: char) -> bool {
    c.is_ascii_hexdigit() || is_digit(c)
}

const INTEGER_SUFFIXES: [&[u8]; 12] = [
    b"i128", b"i16", b"i32", b"i64", b"i8", b"isize", b"u128", b"u16", b"u32", b"u64", b"u8",
    b"usize",
];
const FLOAT_SUFFIXES: [&[u8]; 4] = [b"f16", b"f32", b"f64", b"f128"];
const NUMERIC_TYPES: [&[u8]; 16] = [
    b"f16", b"f32", b"f64", b"f128", b"i128", b"i16", b"i32", b"i64", b"i8", b"isize", b"u128",
    b"u16", b"u32", b"u64", b"u8", b"usize",
];
const SPECIFIERS: [(&[u8], &[u8]); 13] = [
    (b"block", b""),
    (b"expr", b"_2021"),
    (b"ident", b""),
    (b"item", b""),
    (b"lifetime", b""),
    (b"literal", b""),
    (b"meta", b""),
    (b"pat", b"_param"),
    (b"path", b""),
    (b"stmt", b""),
    (b"tt", b""),
    (b"ty", b""),
    (b"vis", b""),
];

impl<'a> Rust<'_, 'a> {
    fn t(&self) -> &'a [u8] {
        self.l.text
    }

    /// The first of `words` at `i` followed by `\b`: its end.
    fn first_word(&self, i: usize, words: &[&[u8]]) -> Option<usize> {
        let rest = self.t().get(i..)?;
        let first = *rest.first()?;
        words
            .iter()
            .find(|w| w[0] == first && rest.starts_with(w) && !self.l.word_at(i + w.len()))
            .map(|w| i + w.len())
    }

    /// `\b(a|b|...)\b` at `q`: the word must be the whole `\w` run.
    fn keyword(&self, q: usize, words: &[&[u8]]) -> Option<usize> {
        if !self.t()[q].is_ascii_alphabetic() || self.l.word_before(q) {
            return None;
        }
        let end = self.word_end(q);
        let word = &self.t()[q..end];
        words
            .iter()
            .any(|w| w.len() == word.len() && w[0] == word[0] && *w == word)
            .then_some(end)
    }

    /// The end of the `\w` run from `i` (the same from anywhere in a run).
    fn word_end(&self, i: usize) -> usize {
        let (start, end) = self.word.get();
        if start <= i && i < end {
            return end;
        }
        let end = self.l.chars(i, crate::regex::is_word);
        self.word.set((i, end));
        end
    }

    /// The end of the `[A-Za-z0-9_]` run from `i`.
    fn ident_end(&self, i: usize) -> usize {
        let (start, end) = self.ident.get();
        if start <= i && i < end {
            return end;
        }
        let end = self.l.run(i, is_ident);
        self.ident.set((i, end));
        end
    }

    /// `\b(word)\s+` at `q`: where the spaces end, if there are any.
    fn word_and_spaces(&self, q: usize, word: &[u8]) -> Option<usize> {
        let end = self.keyword_prefix(q, word)?;
        let s = self.l.spaces(end);
        (s > end).then_some(s)
    }

    /// `\b(word)` at `q`, not necessarily ending a word: its end.
    fn keyword_prefix(&self, q: usize, word: &[u8]) -> Option<usize> {
        let t = self.t();
        (t[q] == word[0] && t[q..].starts_with(word) && !self.l.word_before(q))
            .then_some(q + word.len())
    }

    /// `_?[A-Z][A-Za-z0-9_]*` at `i`: its end.
    fn type_name(&self, i: usize) -> Option<usize> {
        let t = self.t();
        let x = i + usize::from(t.get(i) == Some(&b'_'));
        t.get(x)
            .is_some_and(u8::is_ascii_uppercase)
            .then(|| self.ident_end(x + 1))
    }

    fn push(&mut self, context: u32, at: usize, name: Option<u16>) {
        if let Some(name) = name {
            self.l.push(at, name);
        }
        self.l.contexts.push(context);
    }

    /// Leaves the innermost context at `at`.
    fn leave(&mut self, at: usize) {
        let context = self.l.contexts.pop().unwrap_or(TOP) & 0xff;
        if !matches!(context, GENERIC | BOXED_SLICE) {
            self.l.pop(at);
        }
    }

    // Contexts.

    fn top(&mut self, q: usize) -> Option<usize> {
        self.boxed_slice_begin(q)
            .or_else(|| self.metavariable_type(q))
            .or_else(|| self.metavariable(q))
            .or_else(|| self.macro_rules(q))
            .or_else(|| self.module(q))
            .or_else(|| self.extern_crate_begin(q))
            .or_else(|| self.use_begin(q))
            .or_else(|| self.block_comments(q))
            .or_else(|| self.comments(q))
            .or_else(|| self.attributes(q))
            .or_else(|| self.lvariables(q))
            .or_else(|| self.constants(q))
            .or_else(|| self.gtypes(q))
            .or_else(|| self.functions(q))
            .or_else(|| self.types(q))
            .or_else(|| self.keywords(q))
            .or_else(|| self.lifetimes(q))
            .or_else(|| self.macros(q))
            .or_else(|| self.namespaces(q))
            .or_else(|| self.punctuation(q))
            .or_else(|| self.strings(q))
            .or_else(|| self.variables(q))
    }

    /// `fn name(`, to `(\{)|(;)`.
    fn function_definition(&mut self, q: usize) -> Option<usize> {
        match self.t()[q] {
            b'{' => {
                self.l.token(q, q + 1, CURLY);
                self.leave(q + 1);
                return Some(q + 1);
            }
            b';' => {
                self.l.token(q, q + 1, SEMI);
                self.leave(q + 1);
                return Some(q + 1);
            }
            _ => {}
        }
        self.block_comments(q)
            .or_else(|| self.comments(q))
            .or_else(|| self.keywords(q))
            .or_else(|| self.lvariables(q))
            .or_else(|| self.constants(q))
            .or_else(|| self.gtypes(q))
            .or_else(|| self.functions(q))
            .or_else(|| self.lifetimes(q))
            .or_else(|| self.macros(q))
            .or_else(|| self.namespaces(q))
            .or_else(|| self.punctuation(q))
            .or_else(|| self.strings(q))
            .or_else(|| self.types(q))
            .or_else(|| self.variables(q))
    }

    /// `name(`, to `\)`.
    fn function_call(&mut self, q: usize) -> Option<usize> {
        if self.t()[q] == b')' {
            self.l.token(q, q + 1, ROUND);
            self.leave(q + 1);
            return Some(q + 1);
        }
        self.block_comments(q)
            .or_else(|| self.comments(q))
            .or_else(|| self.attributes(q))
            .or_else(|| self.keywords(q))
            .or_else(|| self.lvariables(q))
            .or_else(|| self.constants(q))
            .or_else(|| self.gtypes(q))
            .or_else(|| self.functions(q))
            .or_else(|| self.lifetimes(q))
            .or_else(|| self.macros(q))
            .or_else(|| self.namespaces(q))
            .or_else(|| self.punctuation(q))
            .or_else(|| self.strings(q))
            .or_else(|| self.types(q))
            .or_else(|| self.variables(q))
    }

    /// `Type<`, to `>`.
    fn generic(&mut self, q: usize) -> Option<usize> {
        if self.t()[q] == b'>' {
            self.l.token(q, q + 1, ANGLE);
            self.leave(q + 1);
            return Some(q + 1);
        }
        self.block_comments(q)
            .or_else(|| self.comments(q))
            .or_else(|| self.keywords(q))
            .or_else(|| self.lvariables(q))
            .or_else(|| self.lifetimes(q))
            .or_else(|| self.namespaces(q))
            .or_else(|| self.punctuation(q))
            .or_else(|| self.types(q))
            .or_else(|| self.variables(q))
    }

    /// `<[`, to `>`.
    fn boxed_slice(&mut self, q: usize) -> Option<usize> {
        if self.t()[q] == b'>' {
            self.l.token(q, q + 1, ANGLE);
            self.leave(q + 1);
            return Some(q + 1);
        }
        self.block_comments(q)
            .or_else(|| self.comments(q))
            .or_else(|| self.gtypes(q))
            .or_else(|| self.lvariables(q))
            .or_else(|| self.lifetimes(q))
            .or_else(|| self.punctuation(q))
            .or_else(|| self.types(q))
    }

    /// `#[` or `#![`, to `\]`.
    fn attribute(&mut self, q: usize) -> Option<usize> {
        if self.t()[q] == b']' {
            self.l.token(q, q + 1, ATTRIBUTE_BRACKET);
            self.leave(q + 1);
            return Some(q + 1);
        }
        self.block_comments(q)
            .or_else(|| self.comments(q))
            .or_else(|| self.keywords(q))
            .or_else(|| self.lifetimes(q))
            .or_else(|| self.punctuation(q))
            .or_else(|| self.strings(q))
            .or_else(|| self.gtypes(q))
            .or_else(|| self.types(q))
    }

    /// `extern crate`, to `;`.
    fn extern_crate(&mut self, q: usize) -> Option<usize> {
        if self.t()[q] == b';' {
            self.l.token(q, q + 1, SEMI);
            self.leave(q + 1);
            return Some(q + 1);
        }
        self.block_comments(q)
            .or_else(|| self.comments(q))
            .or_else(|| self.keywords(q))
            .or_else(|| self.punctuation(q))
    }

    /// `use`, to `;`.
    fn use_(&mut self, q: usize) -> Option<usize> {
        if self.t()[q] == b';' {
            self.l.token(q, q + 1, SEMI);
            self.leave(q + 1);
            return Some(q + 1);
        }
        self.block_comments(q)
            .or_else(|| self.comments(q))
            .or_else(|| self.keywords(q))
            .or_else(|| self.namespaces(q))
            .or_else(|| self.punctuation(q))
            .or_else(|| self.types(q))
            .or_else(|| self.lvariables(q))
    }

    fn c_string(&mut self, q: usize) -> Option<usize> {
        match self.t()[q] {
            b'"' => {
                self.l.token(q, q + 1, STRING_PUNCTUATION);
                self.leave(q + 1);
                Some(q + 1)
            }
            b'\\' => self.c_string_escape(q),
            _ => None,
        }
    }

    /// Raw strings end at `(")(\2)`: a quote and the `#`s they began with.
    fn raw_string(&mut self, q: usize, hashes: usize) -> Option<usize> {
        let t = self.t();
        if t[q] != b'"'
            || t.len() < q + 1 + hashes
            || t[q + 1..q + 1 + hashes].iter().any(|&b| b != b'#')
        {
            return None;
        }
        self.l.token(q, q + 1, STRING_PUNCTUATION);
        if hashes > 0 {
            self.l.token(q + 1, q + 1 + hashes, RAW_PUNCTUATION);
        }
        self.leave(q + 1 + hashes);
        Some(q + 1 + hashes)
    }

    fn string(&mut self, q: usize) -> Option<usize> {
        match self.t()[q] {
            b'"' => {
                self.l.token(q, q + 1, STRING_PUNCTUATION);
                self.leave(q + 1);
                Some(q + 1)
            }
            b'\\' => self.escape(q),
            b'{' => self.interpolation(q),
            _ => None,
        }
    }

    fn char(&mut self, q: usize) -> Option<usize> {
        match self.t()[q] {
            b'\'' => {
                self.l.token(q, q + 1, CHAR_PUNCTUATION);
                self.leave(q + 1);
                Some(q + 1)
            }
            b'\\' => self.escape(q),
            _ => None,
        }
    }

    /// Inside a block comment: `\*/`, then nested comments.
    fn block_comment(&mut self, q: usize) -> Option<usize> {
        if self.t()[q..].starts_with(b"*/") {
            self.leave(q + 2);
            return Some(q + 2);
        }
        self.block_comments(q)
    }

    // Rules at the top level only.

    /// `(<)(\[)`: a boxed slice, to `>`.
    fn boxed_slice_begin(&mut self, q: usize) -> Option<usize> {
        if !self.t()[q..].starts_with(b"<[") {
            return None;
        }
        self.l.token(q, q + 1, ANGLE);
        self.l.token(q + 1, q + 2, SQUARE);
        self.push(BOXED_SLICE, q + 2, None);
        Some(q + 2)
    }

    /// `(\s*(:)\s*(block|expr(?:_2021)?|...|vis)\b)?` at `i`: where the
    /// `:` and the specifier are.
    fn metavariable_specifier(&self, i: usize) -> Option<(usize, usize, usize)> {
        let t = self.t();
        let colon = self.l.spaces(i);
        if t.get(colon) != Some(&b':') {
            return None;
        }
        let s = self.l.spaces(colon + 1);
        let rest = t.get(s..)?;
        for (word, tail) in SPECIFIERS {
            if !rest.starts_with(word) {
                continue;
            }
            let end = s + word.len();
            if !tail.is_empty() && t[end..].starts_with(tail) && !self.l.word_at(end + tail.len()) {
                return Some((colon, s, end + tail.len()));
            }
            if !self.l.word_at(end) {
                return Some((colon, s, end));
            }
        }
        None
    }

    /// `(\$)((crate)|([A-Z]\w*))(\s*(:)\s*(...)\b)?`.
    fn metavariable_type(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        if t[q] != b'$' {
            return None;
        }
        let (name_end, crate_) = if t[q + 1..].starts_with(b"crate") {
            (q + 6, true)
        } else if t.get(q + 1).is_some_and(u8::is_ascii_uppercase) {
            (self.l.chars(q + 2, crate::regex::is_word), false)
        } else {
            return None;
        };
        let spec = self.metavariable_specifier(name_end);
        let end = spec.map_or(name_end, |s| s.2);
        self.l.push(q, META_TYPE_METAVARIABLE);
        self.l.token(q, q + 1, DOLLAR);
        self.l.token(
            q + 1,
            name_end,
            if crate_ { CRATE } else { TYPE_METAVARIABLE },
        );
        if let Some((colon, s, e)) = spec {
            self.l.token(colon, colon + 1, KEY_VALUE);
            self.l.token(s, e, SPECIFIER);
        }
        self.l.pop(end);
        Some(end)
    }

    /// `(\$)([a-z]\w*)(\s*(:)\s*(...)\b)?`.
    fn metavariable(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        if t[q] != b'$' || !t.get(q + 1).is_some_and(u8::is_ascii_lowercase) {
            return None;
        }
        let name_end = self.l.chars(q + 2, crate::regex::is_word);
        let spec = self.metavariable_specifier(name_end);
        let end = spec.map_or(name_end, |s| s.2);
        self.l.push(q, META_METAVARIABLE);
        self.l.token(q, q + 1, DOLLAR);
        self.l.token(q + 1, name_end, METAVARIABLE);
        if let Some((colon, s, e)) = spec {
            self.l.token(colon, colon + 1, KEY_VALUE);
            self.l.token(s, e, SPECIFIER);
        }
        self.l.pop(end);
        Some(end)
    }

    /// `\b(macro_rules!)\s+(([a-z0-9_]+)|([A-Z][a-z0-9_]*))\s+(\{)`.
    fn macro_rules(&mut self, q: usize) -> Option<usize> {
        let s = self.word_and_spaces(q, b"macro_rules!")?;
        let t = self.t();
        let lower = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
        let first = *t.get(s)?;
        let (name_end, kind) = if lower(first) {
            (self.l.run(s, lower), MACRO_FUNCTION)
        } else if first.is_ascii_uppercase() {
            (self.l.run(s + 1, lower), MACRO_TYPE)
        } else {
            return None;
        };
        let brace = self.l.spaces(name_end);
        if brace == name_end || t.get(brace) != Some(&b'{') {
            return None;
        }
        self.l.push(q, META_MACRO_RULES);
        self.l.token(q, q + 12, MACRO_RULES);
        self.l.token(s, name_end, kind);
        self.l.token(brace, brace + 1, CURLY);
        self.l.pop(brace + 1);
        Some(brace + 1)
    }

    /// `(mod)\s+((?:r#(?!crate|[Ss]elf|super))?[a-z][A-Za-z0-9_]*)`.
    fn module(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        if !t[q..].starts_with(b"mod") {
            return None;
        }
        let s = self.l.spaces(q + 3);
        if s == q + 3 {
            return None;
        }
        let name = |x: usize| {
            t.get(x)
                .is_some_and(u8::is_ascii_lowercase)
                .then(|| self.ident_end(x + 1))
        };
        let end = raw_prefix(t, s).and_then(name).or_else(|| name(s))?;
        self.l.token(q, q + 3, STORAGE_TYPE);
        self.l.token(s, end, MODULE);
        Some(end)
    }

    /// `\b(extern)\s+(crate)`, to `;`.
    fn extern_crate_begin(&mut self, q: usize) -> Option<usize> {
        let s = self.word_and_spaces(q, b"extern")?;
        if !self.t()[s..].starts_with(b"crate") {
            return None;
        }
        self.l.push(q, META_IMPORT);
        self.l.token(q, q + 6, STORAGE_TYPE);
        self.l.token(s, s + 5, CRATE);
        self.l.contexts.push(EXTERN_CRATE);
        Some(s + 5)
    }

    /// `\b(use)\s`, to `;`.
    fn use_begin(&mut self, q: usize) -> Option<usize> {
        let end = self.keyword_prefix(q, b"use")?;
        // One `\s`, which may be the line break.
        let after = if end == self.t().len() {
            end + 1
        } else {
            let s = self.l.spaces(end);
            if s == end {
                return None;
            }
            end + self.l.char_at(end).1
        };
        self.l.push(q, META_USE);
        self.l.token(q, q + 3, KEYWORD_OTHER);
        self.l.contexts.push(USE);
        Some(after)
    }

    // The repository's rules.

    /// `/\*\*/`; `/\*\*` and `/\*(?!\*)`, to `\*/`, nesting.
    fn block_comments(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        if !t[q..].starts_with(b"/*") {
            return None;
        }
        if t[q + 2..].starts_with(b"*/") {
            self.l.token(q, q + 4, BLOCK_COMMENT);
            return Some(q + 4);
        }
        if t.get(q + 2) == Some(&b'*') {
            self.push(IN_DOC_COMMENT, q, Some(DOC_COMMENT));
            return Some(q + 3);
        }
        self.push(IN_BLOCK_COMMENT, q, Some(BLOCK_COMMENT));
        Some(q + 2)
    }

    /// `(///).*$` and `(//).*$`.
    fn comments(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        if !t[q..].starts_with(b"//") {
            return None;
        }
        let n = t.len();
        let (name, slashes) = if t[q + 2..].starts_with(b"/") {
            (LINE_DOC_COMMENT, 3)
        } else {
            (LINE_COMMENT, 2)
        };
        self.l.push(q, name);
        self.l.token(q, q + slashes, COMMENT_PUNCTUATION);
        self.l.pop(n);
        Some(n)
    }

    /// `(#)(\!?)(\[)`, to `\]`.
    fn attributes(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        if t[q] != b'#' {
            return None;
        }
        let bracket = if t[q + 1..].starts_with(b"![") {
            q + 2
        } else if t.get(q + 1) == Some(&b'[') {
            q + 1
        } else {
            return None;
        };
        self.l.push(q, META_ATTRIBUTE);
        self.l.token(q, q + 1, ATTRIBUTE_PUNCTUATION);
        self.l.token(bracket, bracket + 1, ATTRIBUTE_BRACKET);
        self.l.contexts.push(ATTRIBUTE);
        Some(bracket + 1)
    }

    /// `\b[Ss]elf\b`, `\bsuper\b`.
    fn lvariables(&mut self, q: usize) -> Option<usize> {
        if let Some(end) = self.keyword(q, &[b"self", b"Self"]) {
            self.l.token(q, end, SELF);
            return Some(end);
        }
        let end = self.keyword(q, &[b"super"])?;
        self.l.token(q, end, SUPER);
        Some(end)
    }

    fn constants(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        let b = t[q];
        if b.is_ascii_uppercase() {
            // `\b[A-Z]{2}[A-Z0-9_]*\b`
            if self.l.word_before(q) || !t.get(q + 1).is_some_and(u8::is_ascii_uppercase) {
                return None;
            }
            let end = self.l.run(q + 2, |b| {
                b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'
            });
            if self.l.word_at(end) {
                return None;
            }
            self.l.token(q, end, CAPS);
            return Some(end);
        }
        if b == b'c' {
            // `\b(const)\s+([A-Z][A-Za-z0-9_]*)\b`
            let s = self.word_and_spaces(q, b"const")?;
            if !t.get(s).is_some_and(u8::is_ascii_uppercase) {
                return None;
            }
            let end = self.ident_end(s + 1);
            if self.l.word_at(end) {
                return None;
            }
            self.l.token(q, q + 5, STORAGE_TYPE);
            self.l.token(s, end, CAPS);
            return Some(end);
        }
        if b == b't' || b == b'f' {
            // `\b(true|false)\b`
            let end = self.keyword(q, &[b"true", b"false"])?;
            self.l.token(q, end, BOOL);
            return Some(end);
        }
        let (c, len) = self.l.char_at(q);
        if !is_digit(c) || self.l.word_before(q) {
            return None;
        }
        self.exponent_float(q, len)
            .or_else(|| self.float(q, len))
            .or_else(|| self.integer(q, len))
            .or_else(|| self.radix(q, b'x', HEX, is_hex))
            .or_else(|| self.radix(q, b'o', OCT, |c| matches!(c, '0'..='7' | '_')))
            .or_else(|| self.radix(q, b'b', BIN, |c| matches!(c, '0' | '1' | '_')))
    }

    /// The first of `suffixes` at `i` followed by `\b`: its end.
    fn suffix(&self, i: usize, suffixes: &[&[u8]]) -> Option<usize> {
        self.first_word(i, suffixes)
    }

    /// `\b(\d[\d_]*(?:(\.)[\d_]*)?)(E|e)([+-]?)([\d_]+)(f16|f32|f64|f128)?\b`.
    fn exponent_float(&mut self, q: usize, first: usize) -> Option<usize> {
        let l = &*self.l;
        let e1 = l.chars(q + first, is_digit_);
        let (dot, mantissa) = if l.byte(e1) == b'.' {
            (Some(e1), l.chars(e1 + 1, is_digit_))
        } else {
            (None, e1)
        };
        if !matches!(l.byte(mantissa), b'e' | b'E') {
            return None;
        }
        let sign = matches!(l.byte(mantissa + 1), b'+' | b'-').then_some(mantissa + 1);
        let digits = sign.map_or(mantissa + 1, |s| s + 1);
        let digits_end = l.chars(digits, is_digit_);
        if digits_end == digits {
            return None;
        }
        let suffix = self.suffix(digits_end, &FLOAT_SUFFIXES);
        if suffix.is_none() && self.l.word_at(digits_end) {
            return None;
        }
        let end = suffix.unwrap_or(digits_end);
        self.l.push(q, DECIMAL);
        self.l.push(q, MANTISSA);
        if let Some(d) = dot {
            self.l.token(d, d + 1, DECIMAL_DOT);
        }
        self.l.pop(mantissa);
        self.l.token(mantissa, mantissa + 1, EXPONENT);
        if let Some(s) = sign {
            self.l.token(s, s + 1, EXPONENT_SIGN);
        }
        if suffix.is_some() {
            self.l.token(digits_end, end, NUMERIC_TYPE);
        }
        self.l.pop(end);
        Some(end)
    }

    /// `\b(?=[\d_]*(?:\.[\d_]+|f(?:16|32|64|128)\b))\d[\d_]*(\.?)[\d_]*(f16|f32|f64|f128)?\b`.
    fn float(&mut self, q: usize, first: usize) -> Option<usize> {
        let l = &*self.l;
        let e1 = l.chars(q + first, is_digit_);
        // The look-ahead: `[\d_]*` ends where the run does.
        let dotted = l.byte(e1) == b'.' && l.chars(e1 + 1, is_digit_) > e1 + 1;
        if !dotted && self.suffix(e1, &FLOAT_SUFFIXES).is_none() {
            return None;
        }
        // With the dot: the digits after it and a suffix, or `\b` after
        // them, or (giving the digits back) `\b` after the dot.
        let mut found = None;
        if l.byte(e1) == b'.' {
            let e2 = l.chars(e1 + 1, is_digit_);
            if let Some(end) = self.suffix(e2, &FLOAT_SUFFIXES) {
                found = Some((Some(e1), Some(e2), end));
            } else if l.boundary(e2) {
                found = Some((Some(e1), None, e2));
            } else if e2 > e1 + 1 {
                found = Some((Some(e1), None, e1 + 1));
            }
        }
        // Without it.
        if found.is_none() {
            if let Some(end) = self.suffix(e1, &FLOAT_SUFFIXES) {
                found = Some((None, Some(e1), end));
            } else if l.boundary(e1) {
                found = Some((None, None, e1));
            }
        }
        let (dot, suffix, end) = found?;
        self.l.push(q, DECIMAL);
        if let Some(d) = dot {
            self.l.token(d, d + 1, DECIMAL_DOT);
        }
        if let Some(s) = suffix {
            self.l.token(s, end, NUMERIC_TYPE);
        }
        self.l.pop(end);
        Some(end)
    }

    /// `\b\d[\d_]*(i128|...|usize)?\b`.
    fn integer(&mut self, q: usize, first: usize) -> Option<usize> {
        let e = self.l.chars(q + first, is_digit_);
        self.number_end(q, e, DECIMAL)
    }

    /// `\b0x[\da-fA-F_]+(...)?\b`, and the octal and binary ones.
    fn radix(&mut self, q: usize, letter: u8, name: u16, digit: fn(char) -> bool) -> Option<usize> {
        let t = self.t();
        if t[q] != b'0' || t.get(q + 1) != Some(&letter) {
            return None;
        }
        let e = self.l.chars(q + 2, |c| c == '_' || digit(c));
        if e == q + 2 {
            return None;
        }
        self.number_end(q, e, name)
    }

    /// A number's integer suffix and `\b` at `e`.
    fn number_end(&mut self, q: usize, e: usize, name: u16) -> Option<usize> {
        let suffix = self.suffix(e, &INTEGER_SUFFIXES);
        if suffix.is_none() && self.l.word_at(e) {
            return None;
        }
        let end = suffix.unwrap_or(e);
        self.l.push(q, name);
        if suffix.is_some() {
            self.l.token(e, end, NUMERIC_TYPE);
        }
        self.l.pop(end);
        Some(end)
    }

    /// `\b(Some|None)\b`, `\b(Ok|Err)\b`.
    fn gtypes(&mut self, q: usize) -> Option<usize> {
        if let Some(end) = self.keyword(q, &[b"Some", b"None"]) {
            self.l.token(q, end, OPTION);
            return Some(end);
        }
        let end = self.keyword(q, &[b"Ok", b"Err"])?;
        self.l.token(q, end, RESULT);
        Some(end)
    }

    fn functions(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        // `\b(pub)\b` (and `\b(pub)(\()`, which it always takes first).
        if let Some(end) = self.keyword(q, &[b"pub"]) {
            self.l.token(q, end, VISIBILITY);
            return Some(end);
        }
        // `\b(fn)\s+((?:r#(?!crate|[Ss]elf|super))?[A-Za-z0-9_]+)((\()|(<))`
        if let Some(s) = self.word_and_spaces(q, b"fn") {
            let name = |x: usize| {
                let e = self.ident_end(x);
                (e > x && matches!(t.get(e), Some(b'(' | b'<'))).then_some(e)
            };
            if let Some(e) = raw_prefix(t, s).and_then(name).or_else(|| name(s)) {
                self.l.push(q, META_FUNCTION_DEFINITION);
                self.l.token(q, q + 2, FN);
                self.l.token(s, e, FUNCTION);
                self.l
                    .token(e, e + 1, if t[e] == b'(' { ROUND } else { ANGLE });
                self.l.contexts.push(FUNCTION_DEFINITION);
                return Some(e + 1);
            }
        }
        // `((?:r#(?!crate|[Ss]elf|super))?[A-Za-z0-9_]+)(\()`, and the same
        // name `(?=::<.*>\()`.
        let name_end = |x: usize| {
            let e = self.ident_end(x);
            (e > x).then_some(e)
        };
        let call = |x: usize| name_end(x).filter(|&e| t.get(e) == Some(&b'('));
        if let Some(e) = raw_prefix(t, q).and_then(call).or_else(|| call(q)) {
            self.l.push(q, META_FUNCTION_CALL);
            self.l.token(q, e, FUNCTION);
            self.l.token(e, e + 1, ROUND);
            self.l.contexts.push(FUNCTION_CALL);
            return Some(e + 1);
        }
        let last = self.last_generic_call;
        let generic = |x: usize| {
            name_end(x).filter(|&e| t[e..].starts_with(b"::<") && last.is_some_and(|g| g >= e + 3))
        };
        let e = raw_prefix(t, q).and_then(generic).or_else(|| generic(q))?;
        self.l.push(q, META_FUNCTION_CALL);
        self.l.token(q, e, FUNCTION);
        self.l.contexts.push(FUNCTION_CALL);
        Some(e)
    }

    fn types(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        // `(?<![A-Za-z])(f16|...|usize)\b`
        if matches!(t[q], b'f' | b'i' | b'u')
            && !q.checked_sub(1).is_some_and(|p| t[p].is_ascii_alphabetic())
            && let Some(end) = self.first_word(q, &NUMERIC_TYPES)
        {
            self.l.token(q, end, NUMERIC_TYPE);
            return Some(end);
        }
        let at_word = !self.l.word_before(q);
        // `\b(_?[A-Z][A-Za-z0-9_]*)(<)`, to `>`.
        if at_word
            && let Some(e) = self.type_name(q)
            && t.get(e) == Some(&b'<')
        {
            self.l.token(q, e, TYPE);
            self.l.token(e, e + 1, ANGLE);
            self.l.contexts.push(GENERIC);
            return Some(e + 1);
        }
        // `\b(bool|char|str)\b`
        if let Some(end) = self.keyword(q, &[b"bool", b"char", b"str"]) {
            self.l.token(q, end, PRIMITIVE);
            return Some(end);
        }
        // `\b(trait|struct|enum|type)\s+(_?[A-Z][A-Za-z0-9_]*)\b`
        for (word, declaration, name) in [
            (&b"trait"[..], DECLARATION_TRAIT, TRAIT_NAME),
            (b"struct", DECLARATION_STRUCT, STRUCT_NAME),
            (b"enum", DECLARATION_ENUM, ENUM_NAME),
            (b"type", DECLARATION_TYPE, TYPE_DECLARATION),
        ] {
            if let Some(s) = self.word_and_spaces(q, word)
                && let Some(e) = self.type_name(s)
                && !self.l.word_at(e)
            {
                self.l.push(q, declaration);
                self.l.token(q, q + word.len(), STORAGE_TYPE);
                self.l.pop(q + word.len());
                self.l.token(s, e, name);
                return Some(e);
            }
        }
        // `\b_?[A-Z][A-Za-z0-9_]*\b(?!!)`
        if at_word
            && let Some(e) = self.type_name(q)
            && !self.l.word_at(e)
            && t.get(e) != Some(&b'!')
        {
            self.l.token(q, e, TYPE);
            return Some(e);
        }
        None
    }

    fn keywords(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        let b = t[q];
        if b.is_ascii_alphabetic() && !self.l.word_before(q) {
            let end = self.word_end(q);
            let class = match &t[q..end] {
                b"await" | b"break" | b"continue" | b"do" | b"else" | b"for" | b"if" | b"loop"
                | b"match" | b"return" | b"try" | b"while" | b"yield" => Some((CONTROL, None)),
                b"extern" | b"let" | b"macro" | b"mod" => Some((KEYWORD_OTHER, Some(STORAGE_TYPE))),
                b"const" => Some((STORAGE_MODIFIER, None)),
                b"type" => Some((DECLARATION_TYPE, Some(STORAGE_TYPE))),
                b"enum" => Some((DECLARATION_ENUM, Some(STORAGE_TYPE))),
                b"trait" => Some((DECLARATION_TRAIT, Some(STORAGE_TYPE))),
                b"struct" => Some((DECLARATION_STRUCT, Some(STORAGE_TYPE))),
                b"abstract" | b"static" => Some((STORAGE_MODIFIER, None)),
                b"as" | b"async" | b"become" | b"box" | b"dyn" | b"move" | b"final" | b"gen"
                | b"impl" | b"in" | b"override" | b"priv" | b"ref" | b"typeof" | b"union"
                | b"unsafe" | b"unsized" | b"use" | b"virtual" | b"where" => {
                    Some((KEYWORD_OTHER, None))
                }
                b"fn" => Some((FN, None)),
                b"crate" => Some((CRATE, None)),
                b"mut" => Some((MUT, None)),
                _ => None,
            };
            if let Some((name, second)) = class {
                self.l.push(q, name);
                if let Some(second) = second {
                    self.l.token(q, end, second);
                }
                self.l.pop(end);
                return Some(end);
            }
        }
        let at = |i: usize| self.l.byte(i);
        let (b1, b2) = (at(q + 1), at(q + 2));
        let one = |name: u16, len: usize| Some((name, len));
        let found: Option<(u16, usize)> = 'op: {
            // `(\|\||&&|!)(?!=)`
            if (b == b'|' && b1 == b'|' || b == b'&' && b1 == b'&') && b2 != b'=' {
                break 'op one(LOGICAL, 2);
            }
            if b == b'!' && b1 != b'=' {
                break 'op one(LOGICAL, 1);
            }
            // `(<<|>>|\^|\|(?!\|))(?!=)`
            if (b == b'<' && b1 == b'<' || b == b'>' && b1 == b'>') && b2 != b'=' {
                break 'op one(BITWISE, 2);
            }
            if (b == b'^' || b == b'|' && b1 != b'|') && b1 != b'=' {
                break 'op one(BITWISE, 1);
            }
            // `&(?![&=])`
            if b == b'&' && b1 != b'&' && b1 != b'=' {
                break 'op one(BORROW_AND, 1);
            }
            // `(\+=|-=|\*=|/=|%=|\^=|&=|\|=|<<=|>>=)`
            if matches!(b, b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'&' | b'|') && b1 == b'=' {
                break 'op one(ASSIGNMENT, 2);
            }
            if (b == b'<' && b1 == b'<' || b == b'>' && b1 == b'>') && b2 == b'=' {
                break 'op one(ASSIGNMENT, 3);
            }
            // `(?<![<>])=(?!=|>)`
            let before = q.checked_sub(1).map(|p| t[p]);
            if b == b'=' && !matches!(before, Some(b'<' | b'>')) && b1 != b'=' && b1 != b'>' {
                break 'op one(ASSIGNMENT_EQUAL, 1);
            }
            // `(=(=)?(?!>)|!=|<=|(?<!=)>=)`
            if b == b'=' {
                if b1 == b'=' && b2 != b'>' {
                    break 'op one(COMPARISON, 2);
                }
                if b1 != b'>' {
                    break 'op one(COMPARISON, 1);
                }
            }
            if (b == b'!' || b == b'<') && b1 == b'=' {
                break 'op one(COMPARISON, 2);
            }
            if b == b'>' && b1 == b'=' && before != Some(b'=') {
                break 'op one(COMPARISON, 2);
            }
            // `(([+%]|(\*(?!\w)))(?!=))|(-(?!>))|(/(?!/))`
            if (b == b'+' || b == b'%' || b == b'*' && !self.l.word_at(q + 1)) && b1 != b'=' {
                break 'op one(MATH, 1);
            }
            if b == b'-' && b1 != b'>' || b == b'/' && b1 != b'/' {
                break 'op one(MATH, 1);
            }
            None
        };
        if let Some((name, len)) = found {
            self.l.token(q, q + len, name);
            return Some(q + len);
        }
        // `(?:\b|(?:(\))|(\])|(\})))[ \t]+([<>])[ \t]+(?:\b|(?:(\()|(\[)|(\{)))`
        if let Some(end) = self.spaced_comparison(q) {
            return Some(end);
        }
        let found: Option<(u16, usize)> = match (b, b1) {
            (b':', b':') => Some((NAMESPACE_OPERATOR, 2)),
            (b'*', _) if self.l.word_at(q + 1) => {
                // `(\*)(?=\w+)`
                self.l.token(q, q + 1, DEREFERENCE);
                return Some(q + 1);
            }
            (b'@', _) => Some((SUBPATTERN, 1)),
            (b'.', b'.') => Some((RANGE, if matches!(b2, b'=' | b'.') { 3 } else { 2 })),
            (b'.', _) => Some((DOT, 1)),
            (b':', _) => Some((KEY_VALUE, 1)),
            (b'-', b'>') | (b'<', b'-') => Some((ARROW_SKINNY, 2)),
            (b'=', b'>') => Some((ARROW_FAT, 2)),
            (b'$', _) => Some((DOLLAR, 1)),
            (b'?', _) => Some((QUESTION, 1)),
            _ => None,
        };
        let (name, len) = found?;
        self.l.token(q, q + len, name);
        Some(q + len)
    }

    /// `(?:\b|(?:(\))|(\])|(\})))[ \t]+([<>])[ \t]+(?:\b|(?:(\()|(\[)|(\{)))`.
    fn spaced_comparison(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        let blank = |b: u8| b == b' ' || b == b'\t';
        let b = t[q];
        let start = if blank(b) && self.l.word_before(q) {
            q
        } else if matches!(b, b')' | b']' | b'}') {
            q + 1
        } else {
            return None;
        };
        let op = self.l.run(start, blank);
        if op == start || !matches!(t.get(op), Some(b'<' | b'>')) {
            return None;
        }
        let after = self.l.run(op + 1, blank);
        if after == op + 1 {
            return None;
        }
        let close = matches!(t.get(after), Some(b'(' | b'[' | b'{'));
        if !self.l.word_at(after) && !close {
            return None;
        }
        let bracket = |b: u8| match b {
            b'(' | b')' => ROUND,
            b'[' | b']' => SQUARE,
            _ => CURLY,
        };
        if start > q {
            self.l.token(q, q + 1, bracket(b));
        }
        self.l.token(op, op + 1, COMPARISON);
        if self.l.word_at(after) {
            return Some(after);
        }
        self.l.token(after, after + 1, bracket(t[after]));
        Some(after + 1)
    }

    /// `(['])([a-zA-Z_][0-9a-zA-Z_]*)(?!['])\b`, and after `(\&)`.
    fn lifetimes(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        let quote = match t[q] {
            b'\'' => q,
            b'&' if t.get(q + 1) == Some(&b'\'') => q + 1,
            _ => return None,
        };
        let first = *t.get(quote + 1)?;
        if !(first.is_ascii_alphabetic() || first == b'_') {
            return None;
        }
        let end = self.ident_end(quote + 2);
        if t.get(end) == Some(&b'\'') || self.l.word_at(end) {
            return None;
        }
        if quote > q {
            self.l.token(q, quote, BORROW);
        }
        self.l.token(quote, quote + 1, LIFETIME_PUNCTUATION);
        self.l.token(quote + 1, end, LIFETIME);
        Some(end)
    }

    /// `(([a-z_][A-Za-z0-9_]*!)|([A-Z_][A-Za-z0-9_]*!))`.
    fn macros(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        let b = t[q];
        let name = if b.is_ascii_lowercase() || b == b'_' {
            MACRO_FUNCTION
        } else if b.is_ascii_uppercase() {
            MACRO_TYPE
        } else {
            return None;
        };
        let e = self.ident_end(q + 1);
        if t.get(e) != Some(&b'!') {
            return None;
        }
        self.l.push(q, META_MACRO);
        self.l.token(q, e + 1, name);
        self.l.pop(e + 1);
        Some(e + 1)
    }

    /// `(?<![A-Za-z0-9_])([A-Za-z0-9_]+)((?<!super|self)::)`.
    fn namespaces(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        if !is_ident(t[q]) || q.checked_sub(1).is_some_and(|p| is_ident(t[p])) {
            return None;
        }
        let e = self.ident_end(q);
        if !t[e..].starts_with(b"::") || t[..e].ends_with(b"super") || t[..e].ends_with(b"self") {
            return None;
        }
        self.l.token(q, e, NAMESPACE);
        self.l.token(e, e + 2, NAMESPACE_OPERATOR);
        Some(e + 2)
    }

    fn punctuation(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        let name = match t[q] {
            b',' => COMMA,
            b'{' | b'}' => CURLY,
            b'(' | b')' => ROUND,
            b';' => SEMI,
            b'[' | b']' => SQUARE,
            b'<' | b'>' if q.checked_sub(1).map(|p| t[p]) != Some(b'=') => ANGLE,
            _ => return None,
        };
        self.l.token(q, q + 1, name);
        Some(q + 1)
    }

    fn strings(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        let hashes = |i: usize| self.l.run(i, |b| b == b'#');
        // `(c)(")`
        if t[q..].starts_with(b"c\"") {
            self.l.push(q, C_STRING);
            self.l.token(q, q + 1, C_STRING_PREFIX);
            self.l.token(q + 1, q + 2, STRING_PUNCTUATION);
            self.l.contexts.push(IN_C_STRING);
            return Some(q + 2);
        }
        // `(cr)(#*)(")`
        if t[q..].starts_with(b"cr") {
            let h = hashes(q + 2);
            if t.get(h) == Some(&b'"') {
                self.l.push(q, RAW_C_STRING);
                self.l.token(q, q + 2, RAW_C_STRING_PREFIX);
                self.l.token(q + 2, h, RAW_PUNCTUATION);
                self.l.token(h, h + 1, STRING_PUNCTUATION);
                self.l
                    .contexts
                    .push(IN_RAW_C_STRING | ((h - q - 2) as u32) << 8);
                return Some(h + 1);
            }
        }
        // `(b?)(")`
        let quote = if t[q..].starts_with(b"b\"") { q + 1 } else { q };
        if t[quote] == b'"' {
            self.l.push(q, STRING);
            self.l.token(q, quote, BYTE_PREFIX);
            self.l.token(quote, quote + 1, STRING_PUNCTUATION);
            self.l.contexts.push(IN_STRING);
            return Some(quote + 1);
        }
        // `(b?r)(#*)(")`
        let r = if t[q..].starts_with(b"br") { q + 1 } else { q };
        if t[r] == b'r' {
            let h = hashes(r + 1);
            if t.get(h) == Some(&b'"') {
                self.l.push(q, STRING);
                self.l.token(q, r + 1, BYTE_PREFIX);
                self.l.token(r + 1, h, RAW_PUNCTUATION);
                self.l.token(h, h + 1, STRING_PUNCTUATION);
                self.l
                    .contexts
                    .push(IN_RAW_STRING | ((h - r - 1) as u32) << 8);
                return Some(h + 1);
            }
        }
        // `(b)?(')`
        let quote = if t[q..].starts_with(b"b'") { q + 1 } else { q };
        if t[quote] == b'\'' {
            self.l.push(q, CHAR);
            self.l.token(q, quote, BYTE_PREFIX);
            self.l.token(quote, quote + 1, CHAR_PUNCTUATION);
            self.l.contexts.push(IN_CHAR);
            return Some(quote + 1);
        }
        None
    }

    /// `\b(?<!(?<!\.)\.)(?:r#(?!(crate|[Ss]elf|super)))?[a-z0-9_]+\b`.
    fn variables(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        let lower = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
        if !lower(t[q]) || self.l.word_before(q) {
            return None;
        }
        if q >= 1 && t[q - 1] == b'.' && !(q >= 2 && t[q - 2] == b'.') {
            return None;
        }
        let name = |x: usize| {
            let e = self.l.run(x, lower);
            (e > x && !self.l.word_at(e)).then_some(e)
        };
        let end = raw_prefix(t, q).and_then(name).or_else(|| name(q))?;
        self.l.token(q, end, VARIABLE);
        Some(end)
    }

    /// `(\\)(?:(?:(x[0-7][\da-fA-F])|(u(\{)[\da-fA-F]{4,6}(\}))|.))`.
    fn escape(&mut self, q: usize) -> Option<usize> {
        let l = &*self.l;
        let t = l.text;
        let n = t.len();
        if q + 1 >= n {
            return None;
        }
        if t[q + 1] == b'x' && matches!(l.byte(q + 2), b'0'..=b'7') && q + 3 < n {
            let (c, len) = l.char_at(q + 3);
            if is_hex(c) {
                let end = q + 3 + len;
                self.l.push(q, ESCAPE);
                self.l.token(q, q + 1, ESCAPE_BACKSLASH);
                self.l.token(q + 1, end, ESCAPE_BIT);
                self.l.pop(end);
                return Some(end);
            }
        }
        if t[q + 1..].starts_with(b"u{") {
            let mut i = q + 3;
            let mut count = 0;
            while count < 6 && i < n {
                let (c, len) = l.char_at(i);
                if !is_hex(c) {
                    break;
                }
                i += len;
                count += 1;
            }
            if count >= 4 && t.get(i) == Some(&b'}') {
                self.unicode_escape(q, i);
                return Some(i + 1);
            }
        }
        let end = q + 1 + l.char_at(q + 1).1;
        self.l.push(q, ESCAPE);
        self.l.token(q, q + 1, ESCAPE_BACKSLASH);
        self.l.pop(end);
        Some(end)
    }

    /// A `\u{...}` escape from `q` to the `}` at `close`.
    fn unicode_escape(&mut self, q: usize, close: usize) {
        self.l.push(q, ESCAPE);
        self.l.token(q, q + 1, ESCAPE_BACKSLASH);
        self.l.push(q + 1, ESCAPE_UNICODE);
        self.l.token(q + 2, q + 3, ESCAPE_UNICODE_PUNCTUATION);
        self.l.token(close, close + 1, ESCAPE_UNICODE_PUNCTUATION);
        self.l.pop(close + 1);
        self.l.pop(close + 1);
    }

    /// `(\\)(?:(?:(x[\da-fA-F]{2})|(u(\{)(?:[\da-fA-F]_*){1,6}(\}))|.))`.
    fn c_string_escape(&mut self, q: usize) -> Option<usize> {
        let l = &*self.l;
        let t = l.text;
        let n = t.len();
        if q + 1 >= n {
            return None;
        }
        if t[q + 1] == b'x' {
            let mut i = q + 2;
            let mut ok = true;
            for _ in 0..2 {
                if i >= n || !is_hex(l.char_at(i).0) {
                    ok = false;
                    break;
                }
                i += l.char_at(i).1;
            }
            if ok {
                self.l.push(q, ESCAPE);
                self.l.token(q, q + 1, ESCAPE_BACKSLASH);
                self.l.token(q + 1, i, ESCAPE_BIT);
                self.l.pop(i);
                return Some(i);
            }
        }
        if t[q + 1..].starts_with(b"u{") {
            let mut i = q + 3;
            let mut count = 0;
            while count < 6 && i < n {
                let (c, len) = l.char_at(i);
                if !is_hex(c) {
                    break;
                }
                i = l.run(i + len, |b| b == b'_');
                count += 1;
            }
            if count >= 1 && t.get(i) == Some(&b'}') {
                self.unicode_escape(q, i);
                return Some(i + 1);
            }
        }
        let end = q + 1 + l.char_at(q + 1).1;
        self.l.push(q, ESCAPE);
        self.l.token(q, q + 1, ESCAPE_BACKSLASH);
        self.l.pop(end);
        Some(end)
    }

    /// `({)[^"{}]*(})`.
    fn interpolation(&mut self, q: usize) -> Option<usize> {
        let t = self.t();
        let i = q
            + 1
            + t[q + 1..]
                .iter()
                .position(|&b| matches!(b, b'"' | b'{' | b'}'))?;
        if t[i] != b'}' {
            return None;
        }
        self.l.push(q, INTERPOLATION);
        self.l.token(q, q + 1, INTERPOLATION_PUNCTUATION);
        self.l.token(i, i + 1, INTERPOLATION_PUNCTUATION);
        self.l.pop(i + 1);
        Some(i + 1)
    }
}

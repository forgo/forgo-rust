//! A regex engine for TextMate grammars: Oniguruma's syntax and meaning,
//! as VS Code runs them (vscode-oniguruma: `ONIG_SYNTAX_ONIGURUMA` with
//! `ONIG_OPTION_CAPTURE_GROUP`, UTF-8, Unicode 14.0).
//!
//! A pattern is parsed (`parse.rs`, after Oniguruma's `regparse.c`),
//! compiled (`compile.rs`) and run by a backtracking VM (`vm.rs`) that
//! keeps its own stack, so no input can overflow the call stack, and that
//! gives up past a limit on backtracking, so no input can hang it.

mod ast;
mod charset;
mod compile;
mod parse;
mod unicode;
mod vm;

#[cfg(test)]
mod tests;

pub(crate) use vm::Cache;

use compile::{Anchor, Prog};
use parse::Flags;
use std::fmt;

/// Whether `c` is in `\w` as Oniguruma has it (Unicode), for code that
/// must agree with the grammars on every character (the fast lexers).
pub(crate) fn is_word(c: char) -> bool {
    vm::is_word(c as u32, false)
}

/// Whether `c` is in `\d` as Oniguruma has it (Unicode's decimal digits).
pub(crate) fn is_digit(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_digit();
    }
    static DIGIT: std::sync::OnceLock<charset::CharSet> = std::sync::OnceLock::new();
    DIGIT
        .get_or_init(|| charset::CharSet::property(unicode::DIGIT))
        .contains(c as u32)
}

/// Whether `c` is in `\s` as Oniguruma has it (Unicode's white space).
pub(crate) fn is_space(c: char) -> bool {
    if c.is_ascii() {
        return matches!(c, '\t'..='\r' | ' ');
    }
    static SPACE: std::sync::OnceLock<charset::CharSet> = std::sync::OnceLock::new();
    SPACE
        .get_or_init(|| charset::CharSet::property(unicode::SPACE))
        .contains(c as u32)
}

/// How far a search may backtrack before giving up (Oniguruma's default
/// retry limit).
pub(crate) const DEFAULT_LIMIT: u64 = 10_000_000;

/// A compiled pattern.
pub(crate) struct Regex {
    prog: Prog,
    groups: usize,
    names: Vec<(String, Vec<usize>)>,
}

/// Options for a pattern as a whole.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Options {
    /// Whether groups without a name capture when there are named ones
    /// (`ONIG_OPTION_CAPTURE_GROUP`; on for TextMate).
    pub(crate) capture_group: bool,
    pub(crate) ignore_case: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            capture_group: true,
            ignore_case: false,
        }
    }
}

/// Why a pattern doesn't compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Error {
    pub(crate) kind: ErrorKind,
    /// Where in the pattern, in bytes (0 when not known).
    pub(crate) offset: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    EndAtEscape,
    EndAtControl,
    EndInGroup,
    MissingParen,
    UnmatchedParen,
    NothingToRepeat,
    InvalidRepeatTarget,
    TooBigRepeat,
    TooBigNumber,
    EmptyClass,
    PrematureEndOfClass,
    EmptyRangeInClass,
    UnmatchedRangeSpecifier,
    InvalidPosixBracket,
    InvalidProperty,
    InvalidCodePoint,
    InvalidWideChar,
    TooShortMultiByte,
    TooLongWideChar,
    InvalidBackref,
    InvalidGroupName,
    EmptyGroupName,
    UndefinedName,
    UndefinedGroup,
    UndefinedGroupOption,
    MultiplexCall,
    NumberedRefWithNames,
    InvalidConditionPattern,
    InvalidLookBehind,
    NeverEndingRecursion,
    TooDeep,
    TooBig,
    /// Oniguruma has it, but no grammar uses it: callouts, `\X`, `\y`,
    /// `\M-x`, absent expressions and range cutters, recursion levels.
    Unsupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} at {}", self.kind, self.offset)
    }
}

/// A match: each group's start and end, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Captures {
    slots: Vec<usize>,
}

impl Captures {
    /// Group `i`'s range (0: the whole match), if it matched.
    pub(crate) fn get(&self, i: usize) -> Option<(usize, usize)> {
        let s = *self.slots.get(2 * i)?;
        let e = *self.slots.get(2 * i + 1)?;
        (s != vm::NONE && e != vm::NONE).then_some((s, e))
    }

    /// How many groups, the whole match included.
    pub(crate) fn len(&self) -> usize {
        self.slots.len() / 2
    }
}

impl Regex {
    /// A pattern as TextMate grammars write it.
    pub(crate) fn new(pattern: &str) -> Result<Regex, Error> {
        Regex::with_options(pattern, Options::default())
    }

    pub(crate) fn with_options(pattern: &str, options: Options) -> Result<Regex, Error> {
        let flags = Flags {
            ignore_case: options.ignore_case,
            ..Flags::default()
        };
        let parsed = parse::parse(pattern, flags, options.capture_group)?;
        let prog = compile::compile(&parsed)?;
        Ok(Regex {
            prog,
            groups: parsed.groups.len() - 1,
            names: parsed.names,
        })
    }

    /// How many capture groups (not counting the whole match).
    pub(crate) fn groups(&self) -> usize {
        self.groups
    }

    /// The groups named `name`.
    #[allow(dead_code)]
    pub(crate) fn named(&self, name: &str) -> &[usize] {
        self.names
            .iter()
            .find(|(n, _)| n == name)
            .map_or(&[], |(_, g)| g.as_slice())
    }

    /// The first match in `text` starting at or after `start` (where `\G`
    /// matches). `Err` when the search backtracks past the limit.
    pub(crate) fn search(
        &self,
        text: &str,
        start: usize,
        cache: &mut Cache,
    ) -> Result<Option<Captures>, vm::Limit> {
        self.search_with_limit(text, start, cache, DEFAULT_LIMIT)
    }

    pub(crate) fn search_with_limit(
        &self,
        text: &str,
        start: usize,
        cache: &mut Cache,
        limit: u64,
    ) -> Result<Option<Captures>, vm::Limit> {
        let bytes = text.as_bytes();
        let mut run = vm::Run {
            prog: &self.prog,
            text: bytes,
            search_start: start,
            budget: limit,
        };
        let mut pos = start;
        loop {
            let try_here = match self.prog.anchor {
                Anchor::SearchStart => pos == start,
                Anchor::TextStart => pos == 0,
                Anchor::None => match &self.prog.first {
                    Some(first) => pos < bytes.len() && first[bytes[pos] as usize],
                    None => true,
                },
            };
            if try_here && run.run(self.prog.start, pos, cache)? {
                return Ok(Some(Captures {
                    slots: cache.slots.clone(),
                }));
            }
            if self.prog.anchor != Anchor::None || pos >= bytes.len() {
                return Ok(None);
            }
            pos += 1;
            while pos < bytes.len() && bytes[pos] & 0xC0 == 0x80 {
                pos += 1;
            }
        }
    }
}

//! Regular expressions with Oniguruma's syntax and meaning: lookaround,
//! back references, possessive and atomic groups, Unicode classes, as
//! VS Code's TextMate grammars use them (vscode-oniguruma: Oniguruma 6.9.8,
//! `ONIG_SYNTAX_ONIGURUMA` with `ONIG_OPTION_CAPTURE_GROUP`, UTF-8, Unicode
//! 14.0). Safe Rust, no dependencies.
//!
//! ```
//! use forgo_lib_regex::{Cache, Regex};
//!
//! let re = Regex::new(r"(?<=\bfn )\w+").unwrap();
//! let m = re.search("pub fn main() {}", 0, &mut Cache::default()).unwrap().unwrap();
//! assert_eq!(m.get(0), Some((7, 11)));
//! ```
//!
//! A pattern is parsed (`parse.rs`, after Oniguruma's `regparse.c`),
//! compiled (`compile.rs`) and run by a backtracking VM (`vm.rs`) that keeps
//! its own stack, so no input can overflow the call stack, and gives up past
//! a limit on backtracking, so no input can hang it. A lazy DFA
//! ([`dfa`]) over an approximation of each pattern skips the places it
//! can't match; [`dfa::Nfa::union`] makes one automaton of many patterns,
//! as a tokenizer asks at each place which of a context's patterns could
//! match. [`store`] writes compiled programs to bytes and back.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod ast;
mod charset;
mod compile;
pub mod dfa;
mod parse;
pub mod store;
mod swar;
#[allow(dead_code)] // Generated tables; not every one is used.
mod unicode;
mod vm;

#[cfg(test)]
mod tests;

pub use charset::CharSet;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
pub use vm::{Cache, Limit};

use compile::{Anchor, Prog};
use parse::Flags;
use std::fmt;

/// Whether `c` is in `\w` as Oniguruma has it (Unicode), for code that
/// must agree with the grammars on every character (the fast lexers).
pub fn is_word(c: char) -> bool {
    vm::is_word(c as u32, false)
}

/// Whether `c` is in `\d` as Oniguruma has it (Unicode's decimal digits).
pub fn is_digit(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_digit();
    }
    static DIGIT: std::sync::OnceLock<charset::CharSet> = std::sync::OnceLock::new();
    DIGIT
        .get_or_init(|| charset::CharSet::property(unicode::DIGIT))
        .contains(c as u32)
}

/// Whether `c` is in `\s` as Oniguruma has it (Unicode's white space).
pub fn is_space(c: char) -> bool {
    if c.is_ascii() {
        return matches!(c, '\t'..='\r' | ' ');
    }
    static SPACE: std::sync::OnceLock<charset::CharSet> = std::sync::OnceLock::new();
    SPACE
        .get_or_init(|| charset::CharSet::property(unicode::SPACE))
        .contains(c as u32)
}

/// Where each byte last occurs in `text` from `from` on: one past its
/// position, 0 if nowhere there (searches from `from` on need no more).
pub fn last_bytes(text: &str, from: usize, out: &mut [u32; 256]) {
    out.fill(0);
    let rest = text.as_bytes().get(from..).unwrap_or(&[]);
    for (i, &b) in rest.iter().enumerate() {
        out[b as usize] = (from + i) as u32 + 1;
    }
}

/// How far a search may backtrack before giving up (Oniguruma's default
/// retry limit).
pub const DEFAULT_LIMIT: u64 = 10_000_000;

/// A compiled pattern.
pub struct Regex {
    prog: Prog,
    groups: usize,
    names: Vec<(String, Vec<usize>)>,
    /// The pattern as written, and its options: its NFA is made from them
    /// if its searches turn out costly (see [`Filter`]).
    source: Box<str>,
    options: Options,
    /// What says where a match can't start (see [`dfa`]), made when first
    /// wanted, if the pattern isn't too big.
    nfa: OnceLock<Option<Arc<dfa::Nfa>>>,
    /// Whether its DFA is asked before the VM tries a place: [`WATCHING`]
    /// (its tries counted until it's known), [`ASKING`] or [`OFF`]; the
    /// same on every thread.
    mode: AtomicU8,
    /// While watching: the VM's tries and their steps.
    tries: AtomicU32,
    steps: AtomicU64,
    /// The steps a try took on average, when watching stopped.
    cost: AtomicU32,
    /// Which pattern it is, for its DFA in [`DFAS`].
    id: u64,
}

const WATCHING: u8 = 0;
const ASKING: u8 = 1;
const OFF: u8 = 2;

/// Tries watched before deciding whether a pattern's DFA is worth asking
/// (the first few of a text can be unlike the rest: imports, comments).
const WATCH: u32 = 1024;
/// The VM steps a try must take on average for its DFA to be asked.
const COSTLY: u64 = 6;
/// Questions a thread's DFA answers before it's judged.
const JUDGE: u32 = 512;

/// A thread's DFA of a pattern, and what it said since last judged: how
/// often asked, how often no, and the bytes it read; and the VM's tries
/// where it said maybe, and their steps.
struct Asking {
    dfa: dfa::Dfa,
    asked: u32,
    no: u32,
    read: u64,
    tries: u32,
    steps: u64,
}

impl Asking {
    fn new(nfa: Arc<dfa::Nfa>) -> Asking {
        Asking {
            dfa: dfa::Dfa::new(nfa),
            asked: 0,
            no: 0,
            read: 0,
            tries: 0,
            steps: 0,
        }
    }

    /// Whether its answers paid: what the VM's try costs, `cost` steps
    /// (about 4 ns each) and its start (about 20), for each no; against
    /// what asking cost (about 1.5 ns a byte read, and 5 a question).
    fn paid(&self, cost: u64) -> bool {
        u64::from(self.no) * (8 * cost + 40) >= 3 * self.read + 10 * u64::from(self.asked)
    }
}

/// How a search goes: the VM alone, its tries watched, or the DFA asked.
enum How<'a> {
    Alone,
    Watched,
    Asked(&'a mut Asking),
}

/// Hashes pattern ids (counters): spread by a multiply.
#[derive(Default)]
struct IdHasher(u64);

impl std::hash::Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

type Dfas = std::collections::HashMap<u64, Asking, std::hash::BuildHasherDefault<IdHasher>>;

thread_local! {
    /// The DFAs of the patterns asking them, on this thread.
    static DFAS: std::cell::RefCell<Dfas> = std::cell::RefCell::new(Dfas::default());
}

/// Patterns whose DFAs a thread keeps, before it starts again.
const MAX_DFAS: usize = 2048;

#[cfg(test)]
thread_local! {
    /// Search without the DFAs (what they're checked against).
    static NO_DFA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Keep asking a DFA, whatever it answers.
    static KEEP_ASKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Options for a pattern as a whole.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Whether groups without a name capture when there are named ones
    /// (`ONIG_OPTION_CAPTURE_GROUP`; on for TextMate).
    pub capture_group: bool,
    /// Whether letters match either case (`(?i)` for the whole pattern).
    pub ignore_case: bool,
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
pub struct Error {
    /// What is wrong.
    pub kind: ErrorKind,
    /// Where in the pattern, in bytes (0 when not known).
    pub offset: usize,
}

/// Why a pattern doesn't compile: Oniguruma's errors (`ONIGERR_*`), each
/// where Oniguruma gives it.
#[allow(missing_docs)] // Named as Oniguruma names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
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
pub struct Captures {
    slots: Slots,
}

/// Up to eight groups in place: a scanner finds and remembers a match for
/// most of its patterns on every line, so they mustn't each allocate.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Slots {
    Inline(u8, [usize; INLINE]),
    Shared(std::sync::Arc<[usize]>),
}

const INLINE: usize = 16;

impl Captures {
    fn new(slots: &[usize]) -> Captures {
        let slots = if slots.len() <= INLINE {
            let mut a = [vm::NONE; INLINE];
            a[..slots.len()].copy_from_slice(slots);
            Slots::Inline(slots.len() as u8, a)
        } else {
            Slots::Shared(slots.into())
        };
        Captures { slots }
    }

    fn slots(&self) -> &[usize] {
        match &self.slots {
            Slots::Inline(n, a) => &a[..*n as usize],
            Slots::Shared(s) => s,
        }
    }

    /// Group `i`'s range (0: the whole match), if it matched.
    pub fn get(&self, i: usize) -> Option<(usize, usize)> {
        let slots = self.slots();
        let s = *slots.get(2 * i)?;
        let e = *slots.get(2 * i + 1)?;
        (s != vm::NONE && e != vm::NONE).then_some((s, e))
    }

    /// How many groups, the whole match included.
    pub fn len(&self) -> usize {
        self.slots().len() / 2
    }

    /// Whether it has no groups (never: group 0 is the whole match).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Which of the 256 bytes, as bits.
fn bits(b: &[bool; 256]) -> [u64; 4] {
    let mut out = [0u64; 4];
    for (w, chunk) in out.iter_mut().zip(b.as_chunks::<64>().0) {
        *w = chunk
            .iter()
            .enumerate()
            .fold(0, |w, (i, &x)| w | u64::from(x) << i);
    }
    out
}

impl Regex {
    /// A pattern as TextMate grammars write it.
    pub fn new(pattern: &str) -> Result<Regex, Error> {
        Regex::with_options(pattern, Options::default())
    }

    /// A pattern with options for it as a whole.
    pub fn with_options(pattern: &str, options: Options) -> Result<Regex, Error> {
        let flags = Flags {
            ignore_case: options.ignore_case,
            ..Flags::default()
        };
        let parsed = parse::parse(pattern, flags, options.capture_group)?;
        let prog = compile::compile(&parsed)?;
        Ok(Regex::made(
            pattern,
            options,
            prog,
            parsed.groups.len() - 1,
            parsed.names,
        ))
    }

    /// A pattern compiled ahead, from [`Regex::encoded`]'s bytes and its
    /// file's sets (with the default options), if they read back.
    pub fn stored(pattern: &str, bytes: &[u8], sets: &[charset::CharSet]) -> Option<Regex> {
        let s = store::decode(bytes, sets)?;
        Some(Regex::made(
            pattern,
            Options::default(),
            s.prog,
            s.groups,
            s.names,
        ))
    }

    /// The pattern compiled, as bytes for [`Regex::stored`] (`place`
    /// giving each set's place in its file's table).
    pub fn encoded(&self, place: impl FnMut(&charset::CharSet) -> usize) -> Vec<u8> {
        store::encode(&self.prog, self.groups, &self.names, place)
    }

    /// The pattern's sets.
    pub fn sets(&self) -> &[charset::CharSet] {
        &self.prog.sets
    }

    /// All of what the pattern compiled to, written out: to tell whether
    /// two compilations (a stored one and a fresh one) are the same.
    pub fn described(&self) -> String {
        format!("{:?} {} {:?}", self.prog, self.groups, self.names)
    }

    fn made(
        pattern: &str,
        options: Options,
        prog: Prog,
        groups: usize,
        names: Vec<(String, Vec<usize>)>,
    ) -> Regex {
        // Tried at one place only, a pattern has nothing to filter.
        let tried_once = !matches!(prog.anchor, Anchor::None | Anchor::LineStart);
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Regex {
            prog,
            groups,
            names,
            source: pattern.into(),
            options,
            nfa: OnceLock::new(),
            mode: AtomicU8::new(if tried_once { OFF } else { WATCHING }),
            tries: AtomicU32::new(0),
            steps: AtomicU64::new(0),
            cost: AtomicU32::new(0),
            id: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// How many capture groups (not counting the whole match).
    pub fn groups(&self) -> usize {
        self.groups
    }

    /// The groups named `name`.
    #[allow(dead_code)]
    pub fn named(&self, name: &str) -> &[usize] {
        self.names
            .iter()
            .find(|(n, _)| n == name)
            .map_or(&[], |(_, g)| g.as_slice())
    }

    /// The first match in `text` starting at or after `start` (where `\G`
    /// matches). `Err` when the search backtracks past the limit.
    pub fn search(
        &self,
        text: &str,
        start: usize,
        cache: &mut Cache,
    ) -> Result<Option<Captures>, vm::Limit> {
        self.search_with_limit(text, start, cache, DEFAULT_LIMIT)
    }

    /// [`search`](Regex::search) giving up past `limit` steps of
    /// backtracking (Oniguruma's retry limit is [`DEFAULT_LIMIT`]).
    pub fn search_with_limit(
        &self,
        text: &str,
        start: usize,
        cache: &mut Cache,
        limit: u64,
    ) -> Result<Option<Captures>, vm::Limit> {
        self.search_in(text, start, cache, limit, None, usize::MAX)
    }

    /// As [`Regex::search`], for a match that starts before `before`,
    /// given where each byte last occurs in `text` (one past it; 0 if
    /// nowhere), as [`last_bytes`] finds.
    pub fn search_at_most(
        &self,
        text: &str,
        start: usize,
        cache: &mut Cache,
        last_bytes: &[u32; 256],
        before: usize,
    ) -> Result<Option<Captures>, vm::Limit> {
        self.search_in(text, start, cache, DEFAULT_LIMIT, Some(last_bytes), before)
    }

    fn search_in(
        &self,
        text: &str,
        start: usize,
        cache: &mut Cache,
        limit: u64,
        last_bytes: Option<&[u32; 256]>,
        before: usize,
    ) -> Result<Option<Captures>, vm::Limit> {
        let bytes = text.as_bytes();
        if before <= start {
            return Ok(None);
        }
        // A match holds each required byte at or after its start: it
        // starts no later than the last of each.
        let mut last = bytes.len().min(before - 1);
        for r in self.prog.required.iter() {
            let found = match last_bytes {
                Some(table) => r
                    .iter()
                    .map(|&b| table[b as usize] as usize)
                    .max()
                    .and_then(|p| p.checked_sub(1))
                    .filter(|&p| p >= start)
                    .map(|p| p - start),
                None => {
                    let rest = bytes.get(start..).unwrap_or(&[]);
                    match **r {
                        [b] => rest.iter().rposition(|&x| x == b),
                        _ => rest.iter().rposition(|x| r.binary_search(x).is_ok()),
                    }
                }
            };
            match found {
                Some(i) => last = last.min(start + i),
                None => return Ok(None),
            }
        }
        #[cfg(test)]
        let off = NO_DFA.get();
        #[cfg(not(test))]
        let off = false;
        match self.mode.load(Ordering::Relaxed) {
            _ if off => self.scan(bytes, start, cache, limit, last, How::Alone),
            WATCHING => self.scan(bytes, start, cache, limit, last, How::Watched),
            ASKING => DFAS.with(|all| {
                let mut all = all.borrow_mut();
                if all.len() >= MAX_DFAS && !all.contains_key(&self.id) {
                    all.clear();
                }
                let Some(nfa) = self.nfa() else {
                    return self.scan(bytes, start, cache, limit, last, How::Alone);
                };
                let asking = all
                    .entry(self.id)
                    .or_insert_with(|| Asking::new(nfa.clone()));
                self.scan(bytes, start, cache, limit, last, How::Asked(asking))
            }),
            _ => self.scan(bytes, start, cache, limit, last, How::Alone),
        }
    }

    /// A watched try of the VM took `steps`: once enough are watched,
    /// whether to ask the DFA from now on.
    fn watched(&self, steps: u64) {
        let tries = self.tries.fetch_add(1, Ordering::Relaxed) + 1;
        let all = self.steps.fetch_add(steps, Ordering::Relaxed) + steps;
        if tries == WATCH {
            let cost = all / u64::from(tries);
            self.cost
                .store(cost.min(u64::from(u32::MAX)) as u32, Ordering::Relaxed);
            let asking = cost >= COSTLY && self.nfa().is_some();
            self.mode
                .store(if asking { ASKING } else { OFF }, Ordering::Relaxed);
        }
    }

    /// Judges a thread's DFA once it has answered enough: asked no more if
    /// its answers didn't pay.
    fn judge(&self, asking: &mut Asking) {
        #[cfg(test)]
        if KEEP_ASKING.get() {
            return;
        }
        if asking.asked < JUDGE {
            return;
        }
        // The tries it let through cost about what it saved, if anything
        // more than watching found.
        let mut cost = u64::from(self.cost.load(Ordering::Relaxed));
        if asking.tries > 0 {
            cost = cost.max(asking.steps / u64::from(asking.tries));
        }
        if !asking.paid(cost) {
            self.mode.store(OFF, Ordering::Relaxed);
        }
        asking.asked = 0;
        asking.no = 0;
        asking.read = 0;
        asking.tries = 0;
        asking.steps = 0;
    }

    /// One try of the VM at `pos` (the search having started at `start`):
    /// a match that starts there, if any. A try that gives up finds
    /// nothing.
    pub fn try_at(
        &self,
        text: &str,
        pos: usize,
        start: usize,
        cache: &mut Cache,
    ) -> Option<Captures> {
        let bytes = text.as_bytes();
        if let Some(first) = &self.prog.first
            && !bytes.get(pos).is_some_and(|&b| first[b as usize])
        {
            return None;
        }
        if let Some(ascii) = self.prog.boundary
            && !vm::boundary_at(bytes, pos, ascii)
        {
            return None;
        }
        // What must come before, and where a branch can start.
        if let Some(b) = &self.prog.before
            && !match pos {
                0 => b.at_start,
                _ => b.bytes[bytes[pos - 1] as usize],
            }
        {
            return None;
        }
        if let Some(s) = &self.prog.starts
            && !((s.line && (pos == 0 || bytes[pos - 1] == b'\n'))
                || (s.search && pos == start)
                || (s.text && pos == 0)
                || bytes.get(pos).is_some_and(|&b| s.bytes[b as usize]))
        {
            return None;
        }
        match self.prog.anchor {
            Anchor::SearchStart if pos != start => return None,
            Anchor::TextStart if pos != 0 => return None,
            Anchor::LineStart if pos > 0 && bytes[pos - 1] != b'\n' => return None,
            _ => {}
        }
        let mut run = vm::Run {
            prog: &self.prog,
            text: bytes,
            search_start: start,
            budget: DEFAULT_LIMIT,
            steps: 0,
        };
        match run.run(self.prog.start, pos, cache) {
            Ok(true) => Some(Captures::new(&cache.slots)),
            _ => None,
        }
    }

    /// Where a match can start, as [`Regex::try_at`]'s checks before
    /// running say, at a place that isn't the text's, a line's or the
    /// search's start nor the end: the bytes just before it can be, those
    /// at it, as bits, and whether a word boundary must be there.
    pub fn starts_between(&self) -> ([u64; 4], [u64; 4], bool) {
        let prog = &self.prog;
        let all = [u64::MAX; 4];
        let before = prog.before.as_ref().map_or(all, |x| bits(&x.bytes));
        let mut at = prog.first.as_deref().map_or(all, bits);
        if let Some(s) = &prog.starts {
            let s = bits(&s.bytes);
            for k in 0..4 {
                at[k] &= s[k];
            }
        }
        if prog.anchor != Anchor::None {
            at = [0; 4];
        }
        (before, at, prog.boundary.is_some())
    }

    /// What can come just before a match, if its checks say (see
    /// [`Regex::try_at`]): the bytes, as bits, and whether nothing (the
    /// text's start).
    pub fn before_bits(&self) -> Option<([u64; 4], bool)> {
        let b = self.prog.before.as_ref()?;
        Some((bits(&b.bytes), b.at_start))
    }

    /// This pattern's NFA, made the first time it's wanted (from its
    /// source, parsed again).
    pub fn nfa(&self) -> Option<&Arc<dfa::Nfa>> {
        self.nfa
            .get_or_init(|| {
                let flags = Flags {
                    ignore_case: self.options.ignore_case,
                    ..Flags::default()
                };
                let parsed = parse::parse(&self.source, flags, self.options.capture_group).ok()?;
                dfa::Nfa::new(&parsed.node).map(Arc::new)
            })
            .as_ref()
    }

    /// The search from `start`, trying places up to `last`, `dfa` first if
    /// there's one.
    fn scan(
        &self,
        bytes: &[u8],
        start: usize,
        cache: &mut Cache,
        limit: u64,
        last: usize,
        mut how: How<'_>,
    ) -> Result<Option<Captures>, vm::Limit> {
        let mut run = vm::Run {
            prog: &self.prog,
            text: bytes,
            search_start: start,
            budget: limit,
            steps: 0,
        };
        let mut pos = start;
        loop {
            let try_here = match self.prog.anchor {
                Anchor::SearchStart => pos == start,
                Anchor::TextStart => pos == 0,
                Anchor::LineStart => {
                    if pos > 0 && bytes[pos - 1] != b'\n' {
                        // On to just after the next newline.
                        match bytes[pos..].iter().position(|&b| b == b'\n') {
                            Some(i) => pos += i + 1,
                            None => return Ok(None),
                        }
                    }
                    if pos > last || (pos > 0 && pos >= bytes.len()) {
                        return Ok(None);
                    }
                    true
                }
                Anchor::None => {
                    let byte = match &self.prog.first {
                        Some(first) => pos < bytes.len() && first[bytes[pos] as usize],
                        None => true,
                    };
                    byte && self.prog.starts.as_ref().is_none_or(|s| {
                        (s.line && (pos == 0 || bytes[pos - 1] == b'\n'))
                            || (s.search && pos == start)
                            || (s.text && pos == 0)
                            || bytes.get(pos).is_some_and(|&b| s.bytes[b as usize])
                    })
                }
            };
            let try_here = try_here
                && self
                    .prog
                    .boundary
                    .is_none_or(|ascii| vm::boundary_at(bytes, pos, ascii))
                && self.prog.before.as_ref().is_none_or(|b| match pos {
                    0 => b.at_start,
                    _ => b.bytes[bytes[pos - 1] as usize],
                });
            if try_here {
                let maybe = match &mut how {
                    How::Asked(a) => {
                        let (maybe, read) = a.dfa.can_start(bytes, pos, start);
                        a.asked += 1;
                        a.no += u32::from(!maybe);
                        a.read += read as u64;
                        self.judge(a);
                        maybe
                    }
                    _ => true,
                };
                if maybe {
                    let steps = run.steps;
                    let found = run.run(self.prog.start, pos, cache)?;
                    match &mut how {
                        How::Watched => self.watched(run.steps - steps),
                        How::Asked(a) => {
                            a.tries += 1;
                            a.steps += run.steps - steps;
                        }
                        How::Alone => {}
                    }
                    if found {
                        return Ok(Some(Captures::new(&cache.slots)));
                    }
                }
            }
            if matches!(self.prog.anchor, Anchor::SearchStart | Anchor::TextStart) || pos >= last {
                return Ok(None);
            }
            pos += 1;
            while pos < bytes.len() && bytes[pos] & 0xC0 == 0x80 {
                pos += 1;
            }
        }
    }
}

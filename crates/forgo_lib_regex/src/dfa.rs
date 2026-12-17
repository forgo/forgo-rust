//! A prefilter: an automaton over bytes that says whether a match of a
//! pattern can start at a place, built as it's needed. Where it says no,
//! the VM needn't be run; where it says maybe, the VM decides (and
//! captures), so every answer is still the VM's.
//!
//! The automaton matches more than the pattern wherever the pattern does
//! what an automaton can't, never less: look-behinds, negative
//! look-aheads and word boundaries hold anywhere (`^`, `$`, `\A`, `\z`,
//! `\Z` and `\G` are kept: a state knows what came before its place,
//! and an end waits for the byte after); a positive look-ahead's body
//! is matched and what follows it is not looked at; back references and
//! calls match anything; atomic groups, lazy and possessive repeats are
//! plain ones; counted repeats loosen; a class takes any character of
//! several bytes if it takes one. It accepts as soon as a match could have
//! been found: what comes after doesn't matter.

use super::ast::{Assert, Cond, INFINITE, Node};
use super::charset::CharSet;
use super::unicode;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

/// An NFA state.
#[derive(Clone, Copy, Debug)]
enum State {
    /// A byte in `lo..=hi`, then `next`.
    Range { lo: u8, hi: u8, next: u32 },
    /// Either.
    Split(u32, u32),
    /// Where this holds, `next`.
    Look(Look, u32),
    /// A match of the pattern with this tag could start here.
    Match(u32),
}

/// The assertions an NFA keeps.
#[derive(Clone, Copy, Debug)]
enum Look {
    /// `^`: at the start, or after a newline.
    LineStart,
    /// `\A`.
    TextStart,
    /// `\G`: where the search started.
    SearchStart,
    /// `$`: at the end, or before a newline.
    LineEnd,
    /// `\z`.
    TextEnd,
    /// `\Z`: at the end, or before a newline at the end.
    TextEndNewline,
}

/// The `Match` state of an NFA of one pattern (its first).
const MATCH: u32 = 0;

/// NFAs past this many states aren't made: the VM alone does.
const MAX_STATES: usize = 50_000;
/// A pattern past this many states isn't in an NFA of several.
const MAX_PATTERN_STATES: usize = 8_000;

/// Hashes a DFA state's set of NFA states (made here, so no one picks
/// them to collide): eight bytes at a time.
#[derive(Default)]
struct SetHasher(u64);

impl SetHasher {
    fn mix(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl std::hash::Hasher for SetHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for w in words {
            self.mix(u64::from_le_bytes(*w));
        }
        for &b in rest {
            self.mix(u64::from(b));
        }
    }
    fn write_usize(&mut self, n: usize) {
        self.mix(n as u64);
    }
}

/// What an NFA too big to make gives.
struct TooBig;

/// A pattern as an NFA over bytes, matching at least what it matches; or
/// several, each with its tag (its place among them).
pub struct Nfa {
    states: Vec<State>,
    start: u32,
    /// Each byte's class: bytes of a class go to the same states.
    classes: [u8; 256],
    /// How many classes.
    count: usize,
    /// Each state's pattern.
    owner: Vec<u32>,
    /// How many patterns (tags).
    patterns: usize,
    /// Of several: each one's tag, start state and how many states.
    starts: Vec<(u32, u32, u32)>,
    /// Of several, if their look-behinds say: which start after which byte.
    gate: Option<Box<Gate>>,
}

/// Which patterns of an NFA of several can start after which byte, as
/// their look-behinds (and `^`) say: the bytes in classes of those that
/// let the same patterns start.
struct Gate {
    /// Each byte's class, as the one before a place.
    class_of: [u8; 256],
    /// The class of the text's start (nothing before).
    at_start: u8,
    /// For each class, the start states of the patterns it lets start.
    starts: Vec<Vec<u32>>,
}

impl Nfa {
    /// How many states.
    #[cfg(test)]
    pub fn size(&self) -> usize {
        self.states.len()
    }

    /// The NFA of a pattern, if it's small enough.
    pub(crate) fn new(node: &Node) -> Option<Nfa> {
        let mut b = Builder {
            states: vec![State::Match(0)],
            owner: vec![0],
            pattern: 0,
            matched: MATCH,
            limit: MAX_STATES,
        };
        let start = b.node(node, MATCH).ok()?;
        Some(Nfa::made(b, start, 1))
    }

    /// The NFA of several patterns, from each one's own (`None`: not in
    /// it, as one too big for an NFA): their states copied in, tagged with
    /// their places. Which went in, if any did.
    pub fn union(parts: &[Option<&Nfa>]) -> Option<(Nfa, Vec<bool>)> {
        let mut b = Builder {
            states: Vec::new(),
            owner: Vec::new(),
            pattern: 0,
            matched: 0,
            limit: MAX_STATES * 4,
        };
        let mut starts = Vec::new();
        let mut kept = vec![false; parts.len()];
        for (i, part) in parts.iter().enumerate() {
            let Some(part) = part.filter(|p| p.states.len() <= MAX_PATTERN_STATES) else {
                continue;
            };
            if b.states.len() + part.states.len() > b.limit {
                break;
            }
            let at = b.states.len() as u32;
            let tag = i as u32;
            b.states.extend(part.states.iter().map(|s| match *s {
                State::Range { lo, hi, next } => State::Range {
                    lo,
                    hi,
                    next: next + at,
                },
                State::Split(x, y) => State::Split(x + at, y + at),
                State::Look(look, next) => State::Look(look, next + at),
                State::Match(_) => State::Match(tag),
            }));
            b.owner.extend(std::iter::repeat_n(tag, part.states.len()));
            starts.push((tag, part.start + at, part.states.len() as u32));
            kept[i] = true;
        }
        b.pattern = u32::MAX;
        let mut start = starts.last()?.1;
        for &(_, s, _) in starts.iter().rev().skip(1) {
            start = b.push(State::Split(s, start)).ok()?;
        }
        let mut nfa = Nfa::made(b, start, parts.len());
        nfa.starts = starts;
        Some((nfa, kept))
    }

    /// For an NFA of several patterns, what can come before each (by tag;
    /// `None`: anything): the bytes, and whether nothing (the text's
    /// start). Only those few bytes can come before count: the others
    /// could start after almost anything, and so start always. Unless
    /// those are small (they don't make the automaton read on much).
    pub fn gate(&mut self, before: &[Option<([u64; 4], bool)>]) {
        // The patterns that count, and what can come before each.
        let narrow: Vec<(usize, &([u64; 4], bool))> = self
            .starts
            .iter()
            .enumerate()
            .filter_map(|(i, &(tag, _, _))| Some((i, before.get(tag as usize)?.as_ref()?)))
            .filter(|(_, (bytes, _))| bytes.iter().map(|w| w.count_ones()).sum::<u32>() <= 64)
            .collect();
        let states: u32 = narrow.iter().map(|&(i, _)| self.starts[i].2).sum();
        if states < 1000 {
            return;
        }
        // Each byte (and none) by which of those it lets start: a class
        // for each such set.
        let words = narrow.len().div_ceil(64);
        let mut keys: Vec<Vec<u64>> = Vec::new();
        let mut key = vec![0u64; words];
        let mut class = |b: Option<u8>, keys: &mut Vec<Vec<u64>>| {
            key.iter_mut().for_each(|w| *w = 0);
            for (k, (_, (bytes, at_start))) in narrow.iter().enumerate() {
                let admits = match b {
                    Some(b) => bytes[usize::from(b) / 64] >> (b % 64) & 1 != 0,
                    None => *at_start,
                };
                if admits {
                    key[k / 64] |= 1 << (k % 64);
                }
            }
            match keys.iter().position(|k| *k == key) {
                Some(i) => i,
                None => {
                    keys.push(key.clone());
                    keys.len() - 1
                }
            }
        };
        let ids: Vec<usize> = (0..=255u8).map(|b| class(Some(b), &mut keys)).collect();
        let at_start = class(None, &mut keys);
        // Classes numbered by a byte: over 256, no gate.
        let (Ok(at_start), Ok(ids)) = (
            u8::try_from(at_start),
            ids.iter()
                .map(|&i| u8::try_from(i))
                .collect::<Result<Vec<u8>, _>>(),
        ) else {
            return;
        };
        // Each class's patterns: all but the narrow ones it doesn't let.
        let mut out = vec![true; self.starts.len()];
        let starts = keys
            .iter()
            .map(|key| {
                out.iter_mut().for_each(|o| *o = true);
                for (k, &(i, _)) in narrow.iter().enumerate() {
                    out[i] = key[k / 64] >> (k % 64) & 1 != 0;
                }
                self.starts
                    .iter()
                    .zip(&out)
                    .filter(|(_, o)| **o)
                    .map(|(&(_, s, _), _)| s)
                    .collect()
            })
            .collect();
        let mut class_of = [0u8; 256];
        class_of.copy_from_slice(&ids);
        self.gate = Some(Box::new(Gate {
            class_of,
            at_start,
            starts,
        }));
    }

    fn made(b: Builder, start: u32, patterns: usize) -> Nfa {
        let mut cuts = [false; 257];
        cuts[0] = true;
        cuts[256] = true;
        // A newline settles `$`: a class of its own.
        cuts[b'\n' as usize] = true;
        cuts[b'\n' as usize + 1] = true;
        for s in &b.states {
            if let State::Range { lo, hi, .. } = *s {
                cuts[lo as usize] = true;
                cuts[hi as usize + 1] = true;
            }
        }
        let mut classes = [0u8; 256];
        let mut class = 0usize;
        for (i, c) in classes.iter_mut().enumerate() {
            if i > 0 && cuts[i] {
                class += 1;
            }
            *c = class as u8;
        }
        Nfa {
            states: b.states,
            start,
            classes,
            count: class + 1,
            owner: b.owner,
            patterns,
            starts: Vec::new(),
            gate: None,
        }
    }
}

struct Builder {
    states: Vec<State>,
    owner: Vec<u32>,
    /// The pattern being built, and its `Match` state.
    pattern: u32,
    matched: u32,
    /// The states it may reach.
    limit: usize,
}

impl Builder {
    fn push(&mut self, s: State) -> Result<u32, TooBig> {
        if self.states.len() >= self.limit {
            return Err(TooBig);
        }
        self.states.push(s);
        self.owner.push(self.pattern);
        Ok(self.states.len() as u32 - 1)
    }

    fn split(&mut self, a: u32, b: u32) -> Result<u32, TooBig> {
        if a == b {
            return Ok(a);
        }
        self.push(State::Split(a, b))
    }

    /// `node`, then `next`; built from the end, so `next` is known.
    fn node(&mut self, node: &Node, next: u32) -> Result<u32, TooBig> {
        match node {
            Node::Empty | Node::Keep => Ok(next),
            Node::Assert(a) => {
                let look = match a {
                    Assert::LineStart => Look::LineStart,
                    Assert::TextStart => Look::TextStart,
                    Assert::SearchStart => Look::SearchStart,
                    Assert::LineEnd => Look::LineEnd,
                    Assert::TextEnd => Look::TextEnd,
                    Assert::TextEndNewline => Look::TextEndNewline,
                    Assert::WordBoundary { .. } => return Ok(next),
                };
                self.push(State::Look(look, next))
            }
            Node::Look {
                node: body,
                behind: false,
                negative: false,
            } => {
                // The body matches where the look-ahead stands; what
                // follows is not looked at (a match of both is a match of
                // the body, then anything). One that can match empty
                // anywhere always holds: what follows says more.
                if always_empty(body) {
                    Ok(next)
                } else {
                    self.node(body, self.matched)
                }
            }
            Node::Look { .. } => Ok(next),
            Node::Literal(chars) => {
                let mut s = next;
                for &c in chars.iter().rev() {
                    let mut b = [0u8; 4];
                    for &x in c.encode_utf8(&mut b).as_bytes().iter().rev() {
                        s = self.push(State::Range {
                            lo: x,
                            hi: x,
                            next: s,
                        })?;
                    }
                }
                Ok(s)
            }
            Node::LiteralFold(chars) => self.folded(chars, next),
            Node::Set(set) => self.ranges(set.ranges(), next),
            Node::AnyButNewline => self.ranges(&[(0, 9), (11, 0x10FFFF)], next),
            Node::Any => self.ranges(&[(0, 0x10FFFF)], next),
            Node::Concat(v) => {
                let mut s = next;
                for n in v.iter().rev() {
                    s = self.node(n, s)?;
                }
                Ok(s)
            }
            Node::Alt(v) => {
                let mut s: Option<u32> = None;
                for n in v.iter().rev() {
                    let a = self.node(n, next)?;
                    s = Some(match s {
                        Some(rest) => self.split(a, rest)?,
                        None => a,
                    });
                }
                Ok(s.unwrap_or(next))
            }
            Node::Group(_, n) | Node::Atomic(n) => self.node(n, next),
            Node::Repeat { node, min, max, .. } => self.repeat(node, *min, *max, next),
            Node::Backref { .. } | Node::Call(_) => self.anything(next),
            Node::Cond { cond, yes, no } => {
                let mut y = self.node(yes, next)?;
                if let Cond::Expr(c) = cond {
                    y = self.node(c, y)?;
                }
                let n = self.node(no, next)?;
                self.split(y, n)
            }
        }
    }

    /// A repeat, loosened: at most three copies required, and more than
    /// three optional ones as many as like.
    fn repeat(&mut self, node: &Node, min: u32, max: u32, next: u32) -> Result<u32, TooBig> {
        let lo = min.min(3);
        let hi = if max == INFINITE || max - lo > 3 {
            INFINITE
        } else {
            max
        };
        let mut s = next;
        if hi == INFINITE {
            let l = self.push(State::Split(0, 0))?;
            let body = self.node(node, l)?;
            self.states[l as usize] = State::Split(body, s);
            s = l;
        } else {
            for _ in lo..hi {
                let body = self.node(node, s)?;
                s = self.split(body, s)?;
            }
        }
        for _ in 0..lo {
            s = self.node(node, s)?;
        }
        Ok(s)
    }

    /// Any text, then `next`.
    fn anything(&mut self, next: u32) -> Result<u32, TooBig> {
        let l = self.push(State::Split(0, 0))?;
        let any = self.push(State::Range {
            lo: 0,
            hi: 255,
            next: l,
        })?;
        self.states[l as usize] = State::Split(any, next);
        Ok(l)
    }

    /// One character of `ranges`, then `next`: its ASCII ones exactly, and
    /// any character of several bytes if it has one (an automaton of a few
    /// states, where Unicode classes would take hundreds).
    fn ranges(&mut self, ranges: &[(u32, u32)], next: u32) -> Result<u32, TooBig> {
        let mut parts: Vec<(u32, u32)> = ranges
            .iter()
            .filter(|&&(a, _)| a < 0x80)
            .map(|&(a, b)| (a, b.min(0x7F)))
            .collect();
        if ranges.iter().any(|&(_, b)| b >= 0x80) {
            parts.push((0x80, 0x10FFFF));
        }
        let mut s: Option<u32> = None;
        for &(a, b) in parts.iter().rev() {
            // Any character of several bytes, as most sets have: its
            // sequences made once.
            static MULTI: std::sync::OnceLock<Vec<Vec<(u8, u8)>>> = std::sync::OnceLock::new();
            let made;
            let seqs: &[Vec<(u8, u8)>] = if (a, b) == (0x80, 0x10FFFF) {
                MULTI.get_or_init(|| utf8_sequences(0x80, 0x10FFFF))
            } else {
                made = utf8_sequences(a, b);
                &made
            };
            for seq in seqs.iter().rev() {
                let mut t = next;
                for &(lo, hi) in seq.iter().rev() {
                    t = self.push(State::Range { lo, hi, next: t })?;
                }
                s = Some(match s {
                    Some(rest) => self.split(t, rest)?,
                    None => t,
                });
            }
        }
        // An empty set matches nothing: a range no byte is in.
        match s {
            Some(s) => Ok(s),
            None => self.push(State::Range { lo: 1, hi: 0, next }),
        }
    }

    /// Characters whose full case folding is `chars` (folded), then
    /// `next`: at each place, a character that folds to the next one, two
    /// or three.
    fn folded(&mut self, chars: &[char], next: u32) -> Result<u32, TooBig> {
        let n = chars.len();
        let mut at = vec![next; n + 1];
        for i in (0..n).rev() {
            let variants = case_variants(chars[i]);
            let mut s = self.ranges(&variants, at[i + 1])?;
            // Characters that fold to several, as these do.
            for len in 2..=3 {
                if i + len > n {
                    break;
                }
                let mut key = [0u32; 3];
                for (k, c) in key.iter_mut().zip(&chars[i..i + len]) {
                    *k = *c as u32;
                }
                if key[len - 1] == 0 {
                    continue;
                }
                if let Some(several) = folds_to().get(&key) {
                    let t = self.ranges(several.ranges(), at[i + len])?;
                    s = self.split(s, t)?;
                }
            }
            at[i] = s;
        }
        Ok(at[0])
    }
}

/// Whether `node` can match empty text anywhere: past what the NFA keeps
/// (word boundaries, look-arounds), but not where it needs `^`, `$` and
/// the like.
fn always_empty(node: &Node) -> bool {
    match node {
        Node::Empty | Node::Keep | Node::Look { .. } => true,
        Node::Assert(a) => matches!(a, Assert::WordBoundary { .. }),
        Node::Literal(c) | Node::LiteralFold(c) => c.is_empty(),
        Node::Set(_) | Node::AnyButNewline | Node::Any => false,
        Node::Concat(v) => v.iter().all(always_empty),
        Node::Alt(v) => v.iter().any(always_empty),
        Node::Group(_, n) | Node::Atomic(n) => always_empty(n),
        Node::Repeat { node, min, .. } => *min == 0 || always_empty(node),
        Node::Backref { .. } | Node::Call(_) | Node::Cond { .. } => true,
    }
}

/// A character and its case variants, as ranges (made once a character,
/// on each thread).
fn case_variants(c: char) -> std::rc::Rc<[(u32, u32)]> {
    type Known = std::cell::RefCell<HashMap<char, std::rc::Rc<[(u32, u32)]>>>;
    thread_local! {
        static KNOWN: Known = std::cell::RefCell::new(HashMap::new());
    }
    KNOWN.with(|k| {
        k.borrow_mut()
            .entry(c)
            .or_insert_with(|| {
                let mut one = CharSet::from_ranges([(c as u32, c as u32)]);
                one.add_case_variants();
                one.ranges().into()
            })
            .clone()
    })
}

/// The characters whose full case folding is each sequence of two or
/// three (as `ß` to `ss`), by the sequence (a third of 0 for two).
fn folds_to() -> &'static HashMap<[u32; 3], CharSet> {
    static FOLDS: std::sync::OnceLock<HashMap<[u32; 3], CharSet>> = std::sync::OnceLock::new();
    FOLDS.get_or_init(|| {
        let mut out: HashMap<[u32; 3], CharSet> = HashMap::new();
        for &(from, seq) in unicode::FOLD_FULL.iter() {
            if seq[1] != 0 {
                out.entry(seq).or_default().add_char(from);
            }
        }
        for set in out.values_mut() {
            set.settle();
        }
        out
    })
}

/// The UTF-8 encodings of the characters `a..=b` (surrogates left out), as
/// sequences of byte ranges.
fn utf8_sequences(a: u32, b: u32) -> Vec<Vec<(u8, u8)>> {
    let mut out = Vec::new();
    let mut stack = vec![(a, b.min(0x10FFFF))];
    'top: while let Some((mut s, mut e)) = stack.pop() {
        loop {
            if s > e {
                continue 'top;
            }
            // Surrogates have no encoding.
            if s < 0xE000 && e > 0xD7FF {
                if s <= 0xD7FF {
                    stack.push((0xE000, e));
                    e = 0xD7FF;
                    continue;
                }
                s = s.max(0xE000);
                continue;
            }
            // One length of encoding at a time.
            let mut split = false;
            for max in [0x7F, 0x7FF, 0xFFFF] {
                if s <= max && max < e {
                    stack.push((max + 1, e));
                    e = max;
                    split = true;
                    break;
                }
            }
            if split {
                continue;
            }
            if e <= 0x7F {
                out.push(vec![(s as u8, e as u8)]);
                continue 'top;
            }
            // Ranges whose continuation bytes go all the way.
            let mut split = false;
            for i in 1..4 {
                let m = (1u32 << (6 * i)) - 1;
                if s & !m != e & !m {
                    if s & m != 0 {
                        stack.push(((s | m) + 1, e));
                        e = s | m;
                        split = true;
                        break;
                    }
                    if e & m != m {
                        stack.push((e & !m, e));
                        e = (e & !m) - 1;
                        split = true;
                        break;
                    }
                }
            }
            if split {
                continue;
            }
            let (mut x, mut y) = ([0u8; 4], [0u8; 4]);
            let lo = char::from_u32(s).map_or(&[][..], |c| c.encode_utf8(&mut x).as_bytes());
            let hi = char::from_u32(e).map_or(&[][..], |c| c.encode_utf8(&mut y).as_bytes());
            out.push(lo.iter().zip(hi).map(|(&l, &h)| (l, h)).collect());
            continue 'top;
        }
    }
    out
}

/// A DFA state not worked out yet.
const UNKNOWN: u32 = u32::MAX;
/// The state nothing matches from.
const DEAD: u32 = 0;
/// DFAs past this many states stop growing: they say maybe.
const MAX_DFA_STATES: usize = 2_000;

/// What a place has before it, as `^`, `\A` and `\G` see it: a bit each.
const AFTER_LINE: u32 = 1;
const AT_TEXT_START: u32 = 2;
const AT_SEARCH_START: u32 = 4;

/// The DFA of an NFA, its states made as the text needs them. A state is
/// the NFA's states it's in, and what its place has before it; the `$`,
/// `\z` and `\Z` among them wait for the byte after.
pub struct Dfa {
    nfa: Arc<Nfa>,
    /// Each state's NFA states, its context last.
    sets: Vec<Box<[u32]>>,
    known: HashMap<Box<[u32]>, u32, std::hash::BuildHasherDefault<SetHasher>>,
    /// By state and class: the next state.
    next: Vec<u32>,
    /// Whether each state holds a `Match`.
    accepts: Vec<bool>,
    /// Each state's patterns whose match could start (it holds their
    /// `Match`), and those it still has states of: bits by tag, `words`
    /// for each state.
    tags: Vec<u64>,
    live: Vec<u64>,
    words: usize,
    /// The NFA's byte classes and their count, here for [`Dfa::step`].
    classes: [u8; 256],
    count: usize,
    /// Whether each state would match at the text's end, and which
    /// patterns (worked out when first asked).
    at_end: Vec<Option<bool>>,
    tags_at_end: Vec<Option<Box<[u32]>>>,
    /// The start state, by context; and, with a [`Gate`], by the class of
    /// what's before (the first's here) and context.
    starts: [u32; 8],
    gated: Vec<u32>,
    /// The gate's classes, here for [`Dfa::candidates`]: each byte's,
    /// then nothing's.
    gate: Option<Box<[u8; 257]>>,
    /// Too many states: it says maybe from now on.
    full: bool,
    /// Scratch.
    stack: Vec<u32>,
    seen: Vec<bool>,
    visited: Vec<u32>,
    /// A set's states, as bits by state, for putting them in order.
    marks: Vec<u64>,
    /// Where a step's states go, for [`Dfa::make`].
    targets: Vec<u32>,
}

impl Dfa {
    /// A lazy DFA over `nfa`: its states made as texts reach them.
    pub fn new(nfa: Arc<Nfa>) -> Dfa {
        let n = nfa.states.len();
        let classes = nfa.gate.as_ref().map_or(1, |g| g.starts.len());
        let gate = nfa.gate.as_ref().map(|g| {
            let mut c = [0u8; 257];
            c[..256].copy_from_slice(&g.class_of);
            c[256] = g.at_start;
            Box::new(c)
        });
        let mut d = Dfa {
            words: nfa.patterns.max(1).div_ceil(64),
            classes: nfa.classes,
            count: nfa.count,
            nfa,
            sets: Vec::new(),
            known: HashMap::default(),
            next: Vec::new(),
            accepts: Vec::new(),
            tags: Vec::new(),
            live: Vec::new(),
            at_end: Vec::new(),
            tags_at_end: Vec::new(),
            starts: [UNKNOWN; 8],
            gated: vec![UNKNOWN; 8 * (classes - 1)],
            gate,
            full: false,
            stack: Vec::new(),
            seen: vec![false; n],
            visited: Vec::new(),
            marks: vec![0; n.div_ceil(64)],
            targets: Vec::new(),
        };
        d.add(Vec::new(), 0);
        d
    }

    /// The NFA states reachable from `from` without a byte, where the place
    /// has `context` before it, added to `out`. The ends wait in it.
    fn closure(&mut self, from: &[u32], context: u32, out: &mut Vec<u32>) {
        self.stack.extend_from_slice(from);
        while let Some(s) = self.stack.pop() {
            if std::mem::replace(&mut self.seen[s as usize], true) {
                continue;
            }
            self.visited.push(s);
            match self.nfa.states[s as usize] {
                State::Split(a, b) => {
                    self.stack.push(b);
                    self.stack.push(a);
                }
                State::Look(look, next) => {
                    let holds = match look {
                        Look::LineStart => context & AFTER_LINE != 0,
                        Look::TextStart => context & AT_TEXT_START != 0,
                        Look::SearchStart => context & AT_SEARCH_START != 0,
                        Look::LineEnd | Look::TextEnd | Look::TextEndNewline => {
                            out.push(s);
                            false
                        }
                    };
                    if holds {
                        self.stack.push(next);
                    }
                }
                State::Range { .. } | State::Match(_) => out.push(s),
            }
        }
        for s in self.visited.drain(..) {
            self.seen[s as usize] = false;
        }
    }

    /// The ends waiting in `set` that hold before a newline (`end`: at
    /// the text's end), followed: what that adds, with `context`.
    fn ends(&mut self, set: &[u32], end: bool, context: u32, out: &mut Vec<u32>) {
        let mut todo: Vec<u32> = set.to_vec();
        let mut done = 0;
        while done < todo.len() {
            let mut held = Vec::new();
            for &s in &todo[done..] {
                if let State::Look(look, next) = self.nfa.states[s as usize] {
                    // `\Z` before a newline that may not be the last: it
                    // says more than holds, which is allowed.
                    let holds = match look {
                        Look::LineEnd | Look::TextEndNewline => true,
                        Look::TextEnd => end,
                        _ => false,
                    };
                    if holds {
                        held.push(next);
                    }
                }
            }
            done = todo.len();
            if held.is_empty() {
                break;
            }
            let mut more = Vec::new();
            self.closure(&held, context, &mut more);
            more.retain(|s| !todo.contains(s));
            out.extend_from_slice(&more);
            todo.extend(more);
        }
    }

    fn add(&mut self, mut set: Vec<u32>, context: u32) -> u32 {
        // In order, each once: marked, then read back from the words
        // marked (no sorting).
        let (mut lo, mut hi) = (usize::MAX, 0);
        for &s in &set {
            let w = s as usize / 64;
            self.marks[w] |= 1 << (s % 64);
            lo = lo.min(w);
            hi = hi.max(w);
        }
        set.clear();
        for w in lo..=hi.min(self.marks.len().saturating_sub(1)) {
            let mut bits = std::mem::take(&mut self.marks[w]);
            while bits != 0 {
                set.push((w * 64) as u32 + bits.trailing_zeros());
                bits &= bits - 1;
            }
        }
        set.push(context);
        let id = self.sets.len() as u32;
        match self.known.entry(set.into_boxed_slice()) {
            Entry::Occupied(e) => return *e.get(),
            Entry::Vacant(v) => {
                self.sets.push(v.key().clone());
                v.insert(id);
            }
        }
        let set = &self.sets[id as usize];
        let words = self.tags.len();
        self.tags.resize(words + self.words, 0);
        self.live.resize(words + self.words, 0);
        let mut accepts = false;
        for &s in &set[..set.len() - 1] {
            if let State::Match(t) = self.nfa.states[s as usize] {
                self.tags[words + t as usize / 64] |= 1 << (t % 64);
                accepts = true;
            }
            let t = self.nfa.owner[s as usize];
            self.live[words + t as usize / 64] |= 1 << (t % 64);
        }
        self.accepts.push(accepts);
        self.at_end.push(None);
        self.tags_at_end.push(None);
        self.next.extend(std::iter::repeat_n(
            if id == DEAD { DEAD } else { UNKNOWN },
            self.nfa.count,
        ));
        id
    }

    /// The states and context of state `s`.
    fn parts(&self, s: u32) -> (Vec<u32>, u32) {
        let set = &self.sets[s as usize];
        let (context, states) = set.split_last().map_or((0, &[][..]), |(c, s)| (*c, s));
        (states.to_vec(), context)
    }

    /// The start state for a place with `context` before it, and (with a
    /// [`Gate`]) a byte of class `class` or nothing.
    #[inline(always)]
    fn start(&mut self, context: u32, class: usize) -> u32 {
        let s = match class {
            0 => self.starts[context as usize & 7],
            _ => self.gated[(class - 1) * 8 + context as usize],
        };
        if s != UNKNOWN {
            return s;
        }
        self.make_start(context, class)
    }

    /// [`Dfa::start`] not yet known: `i` is where it goes.
    #[cold]
    #[inline(never)]
    fn make_start(&mut self, context: u32, class: usize) -> u32 {
        let nfa = self.nfa.clone();
        let from: &[u32] = match &nfa.gate {
            Some(g) => &g.starts[class],
            None => std::slice::from_ref(&nfa.start),
        };
        let mut set = Vec::new();
        self.closure(from, context, &mut set);
        let s = self.add(set, context);
        match class {
            0 => self.starts[context as usize & 7] = s,
            _ => self.gated[(class - 1) * 8 + context as usize] = s,
        }
        s
    }

    /// The state after `byte` from `from`, made if need be.
    #[inline(always)]
    fn step(&mut self, from: u32, byte: u8) -> u32 {
        let i = from as usize * self.count + self.classes[byte as usize] as usize;
        let known = self.next[i];
        if known != UNKNOWN {
            return known;
        }
        self.make(from, byte, i)
    }

    /// [`Dfa::step`] to a state not yet known: `i` is where it goes.
    #[cold]
    #[inline(never)]
    fn make(&mut self, from: u32, byte: u8, i: usize) -> u32 {
        if self.sets.len() >= MAX_DFA_STATES {
            self.full = true;
            return UNKNOWN;
        }
        // The state's set, out for a moment (put back below).
        let set = std::mem::take(&mut self.sets[from as usize]);
        let (&context, states) = set.split_last().unwrap_or((&0, &[]));
        let mut more = Vec::new();
        if byte == b'\n' {
            self.ends(states, false, context, &mut more);
        }
        // A `$` held here, before the newline: those patterns' matches can
        // start (kept with what the others go on to).
        let mut next = Vec::new();
        let mut targets = std::mem::take(&mut self.targets);
        targets.clear();
        for &s in states.iter().chain(&more) {
            match self.nfa.states[s as usize] {
                State::Match(_) => next.push(s),
                State::Range { lo, hi, next } if lo <= byte && byte <= hi => targets.push(next),
                _ => {}
            }
        }
        self.sets[from as usize] = set;
        let to = if targets.is_empty() && next.is_empty() {
            DEAD
        } else {
            let after = if byte == b'\n' { AFTER_LINE } else { 0 };
            self.closure(&targets, after, &mut next);
            self.add(next, after)
        };
        self.targets = targets;
        self.next[i] = to;
        to
    }

    /// Whether state `s` matches at the text's end.
    fn matches_at_end(&mut self, s: u32) -> bool {
        if let Some(m) = self.at_end[s as usize] {
            return m;
        }
        let m = !self.tags_at_end(s).is_empty();
        self.at_end[s as usize] = Some(m);
        m
    }

    /// The patterns whose match state `s` could start at the text's end.
    fn tags_at_end(&mut self, s: u32) -> &[u32] {
        if self.tags_at_end[s as usize].is_none() {
            let (set, context) = self.parts(s);
            let mut more = Vec::new();
            self.ends(&set, true, context, &mut more);
            let tags: Vec<u32> = more
                .iter()
                .filter_map(|&x| match self.nfa.states[x as usize] {
                    State::Match(t) => Some(t),
                    _ => None,
                })
                .collect();
            self.tags_at_end[s as usize] = Some(tags.into_boxed_slice());
        }
        self.tags_at_end[s as usize].as_deref().unwrap_or(&[])
    }

    /// For an NFA of several patterns: those that could match from `pos`
    /// of `text` (searched from `start`), as bits by tag in `out`: each
    /// whose match could start there, and, if it stops reading (after
    /// `max` bytes), each it hasn't ruled out. How many bytes it read.
    pub fn candidates(
        &mut self,
        text: &[u8],
        pos: usize,
        start: usize,
        max: usize,
        out: &mut [u64],
    ) -> usize {
        out.iter_mut().for_each(|w| *w = 0);
        let all = |out: &mut [u64]| out.iter_mut().for_each(|w| *w = u64::MAX);
        if self.full {
            all(out);
            return 0;
        }
        let mut context = 0;
        if pos == 0 || text[pos - 1] == b'\n' {
            context |= AFTER_LINE;
        }
        if pos == 0 {
            context |= AT_TEXT_START;
        }
        if pos == start {
            context |= AT_SEARCH_START;
        }
        let w = self.words;
        // Adds state `s`'s patterns that could match; whether every
        // pattern it still has states of could.
        let add = |out: &mut [u64], tags: &[u64], live: &[u64], s: u32| {
            let at = s as usize * w;
            let mut open = 0;
            for (k, o) in out.iter_mut().enumerate().take(w) {
                *o |= tags[at + k];
                open |= live[at + k] & !*o;
            }
            open == 0
        };
        // What can start after the byte before (or nothing).
        let class = match &self.gate {
            Some(g) => usize::from(g[pos.checked_sub(1).map_or(256, |p| usize::from(text[p]))]),
            None => 0,
        };
        let mut s = self.start(context, class);
        if add(out, &self.tags, &self.live, s) {
            return 0;
        }
        for (i, &b) in text[pos..].iter().enumerate() {
            if i >= max {
                let at = s as usize * w;
                for (k, o) in out.iter_mut().enumerate().take(w) {
                    *o |= self.live[at + k];
                }
                return i;
            }
            s = self.step(s, b);
            if s == UNKNOWN {
                all(out);
                return i + 1;
            }
            if s == DEAD {
                return i + 1;
            }
            if add(out, &self.tags, &self.live, s) {
                return i + 1;
            }
        }
        for &t in self.tags_at_end(s) {
            out[t as usize / 64] |= 1 << (t % 64);
        }
        text.len() - pos
    }

    /// Whether a match can start at `pos` of `text` (searched from
    /// `start`), and how many bytes it read to say.
    pub fn can_start(&mut self, text: &[u8], pos: usize, start: usize) -> (bool, usize) {
        if self.full {
            return (true, 0);
        }
        let mut context = 0;
        if pos == 0 || text[pos - 1] == b'\n' {
            context |= AFTER_LINE;
        }
        if pos == 0 {
            context |= AT_TEXT_START;
        }
        if pos == start {
            context |= AT_SEARCH_START;
        }
        let mut s = self.start(context, 0);
        if self.accepts[s as usize] {
            return (true, 0);
        }
        for (i, &b) in text[pos..].iter().enumerate() {
            s = self.step(s, b);
            if s == UNKNOWN {
                return (true, i + 1);
            }
            if s == DEAD {
                return (false, i + 1);
            }
            if self.accepts[s as usize] {
                return (true, i + 1);
            }
        }
        (self.matches_at_end(s), text.len() - pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(seqs: &[Vec<(u8, u8)>]) -> Vec<u32> {
        // Every character the sequences hold.
        let mut out = Vec::new();
        for c in 0..=0x10FFFFu32 {
            let Some(ch) = char::from_u32(c) else {
                continue;
            };
            let mut b = [0u8; 4];
            let bytes = ch.encode_utf8(&mut b).as_bytes();
            if seqs.iter().any(|s| {
                s.len() == bytes.len()
                    && s.iter()
                        .zip(bytes)
                        .all(|(&(lo, hi), &x)| lo <= x && x <= hi)
            }) {
                out.push(c);
            }
        }
        out
    }

    /// Whether the automaton of `pattern` lets a match start at `pos`.
    fn can(pattern: &str, text: &str, pos: usize) -> bool {
        let flags = super::super::parse::Flags::default();
        let parsed = super::super::parse::parse(pattern, flags, true).unwrap();
        let nfa = Nfa::new(&parsed.node).unwrap();
        Dfa::new(Arc::new(nfa)).can_start(text.as_bytes(), pos, 0).0
    }

    #[test]
    fn says_where_matches_can_start() {
        assert!(can("ab", "xab", 1) && !can("ab", "xab", 0));
        // A look-ahead's body must match where it stands.
        let arrow = r"\s*(?=\(\w*\)\s*=>)";
        assert!(can(arrow, "  (a) => 1", 0));
        assert!(!can(arrow, "  (a) + 1", 0));
        // One that can match empty anywhere holds anywhere; negative ones
        // too. One that needs `$` needs it.
        assert!(can(r"x(?=\b|y)", "xz", 0));
        assert!(!can("x(?=$|y)", "xz", 0) && can("x(?=$|y)", "x", 0) && can("x(?=$|y)", "xy", 0));
        assert!(can("a(?!b)", "ab", 0));
        // A back reference matches anything.
        assert!(can(r"(a)\1", "ab", 0));
        // Folded case, several characters for one (ß is ss), and the
        // characters of several bytes a class takes.
        assert!(can("(?i)straße", "STRASSE", 0));
        assert!(can("(?i)ss", "ß", 0));
        assert!(can("(?i)ffi", "\u{FB03}", 0));
        assert!(can("(?i)xffix", "x\u{FB03}x", 0));
        assert!(can("(?i)k", "\u{212A}", 0));
        assert!(can("[é]", "é", 0) && !can("[é]", "x", 0));
        // Counted repeats loosen: never fewer.
        assert!(can("a{5}b", "aaaaab", 0));
        // Nothing to read: only what matches empty.
        assert!(!can("a", "", 0) && can("a?", "", 0));
    }

    /// Whether the automaton of `pattern` lets a match start at `pos`, the
    /// search started at `start`.
    fn can_from(pattern: &str, text: &str, pos: usize, start: usize) -> bool {
        let flags = super::super::parse::Flags::default();
        let parsed = super::super::parse::parse(pattern, flags, true).unwrap();
        let nfa = Nfa::new(&parsed.node).unwrap();
        Dfa::new(Arc::new(nfa))
            .can_start(text.as_bytes(), pos, start)
            .0
    }

    /// The automaton of several patterns: which could match from a place.
    #[test]
    fn candidates_of_several() {
        let flags = super::super::parse::Flags::default();
        let nfas: Vec<Nfa> = ["foo", r"f\w+", "bar$", r"\d+"]
            .iter()
            .map(|p| Nfa::new(&super::super::parse::parse(p, flags, true).unwrap().node).unwrap())
            .collect();
        let parts: Vec<Option<&Nfa>> = nfas.iter().map(Some).collect();
        let (nfa, kept) = Nfa::union(&parts).unwrap();
        assert_eq!(kept, [true; 4]);
        let mut dfa = Dfa::new(Arc::new(nfa));
        let mut bits = [0u64];
        let mut at = |text: &str, pos: usize, max: usize| {
            dfa.candidates(text.as_bytes(), pos, 0, max, &mut bits);
            bits[0]
        };
        assert_eq!(at("food", 0, 256), 0b0011);
        assert_eq!(at("fx", 0, 256), 0b0010);
        assert_eq!(at("bar\n", 0, 256), 0b0100);
        assert_eq!(at("barn", 0, 256), 0);
        assert_eq!(at("x12", 1, 256), 0b1000);
        // Stopped early: what it hasn't ruled out.
        assert_eq!(at("bar\n", 0, 1), 0b0100);
        assert_eq!(at("fo", 0, 1), 0b0011);
    }

    #[test]
    fn keeps_anchors() {
        // `^`: after a newline, or at the start.
        assert!(!can("^a", "ba", 1) && can("^a", "b\na", 2) && can("^a", "a", 0));
        // `$`: before a newline, or at the end.
        assert!(!can("a$", "ab", 0) && can("a$", "a\nb", 0) && can("a$", "a", 0));
        assert!(can("a$$", "a\n", 0));
        // `\z` at the end only; `\Z` before a newline too.
        assert!(!can(r"a\z", "a\n", 0) && can(r"a\z", "a", 0) && can(r"a\Z", "a\n", 0));
        // `\A` and `\G`.
        assert!(can(r"\Ax", "x", 0) && !can(r"\Ax", "ax", 1));
        assert!(can_from(r"\Gx", "ax", 1, 1) && !can_from(r"\Gx", "ax", 1, 0));
        // A look-ahead that can match empty only where `^` or `$` holds is
        // kept: elsewhere it needs its other alternatives.
        assert!(!can("(?=^|;)", "ab;", 1) && can("(?=^|;)", "ab;", 2) && can("(?=^|;)", "ab;", 0));
        assert!(!can(r"(?=\s*$)", "a  b", 1) && can(r"(?=\s*$)", "a  \n", 1));
    }

    #[test]
    fn utf8_sequences_cover_exactly() {
        for (a, b) in [
            (0, 0x10FFFF),
            (0x61, 0x7A),
            (0x7F, 0x80),
            (0x3B1, 0x3C9),
            (0x7FF, 0x801),
            (0xD000, 0xE100),
            (0xFFFF, 0x10001),
            (0x2000, 0x206F),
        ] {
            let want: Vec<u32> = (a..=b).filter(|&c| char::from_u32(c).is_some()).collect();
            assert_eq!(decode(&utf8_sequences(a, b)), want, "{a:#x}..={b:#x}");
        }
    }
}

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
    /// A match could start here.
    Match,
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

/// The `Match` state (each NFA's first).
const MATCH: u32 = 0;

/// NFAs past this many states aren't made: the VM alone does.
const MAX_STATES: usize = 50_000;

/// What an NFA too big to make gives.
struct TooBig;

/// A pattern as an NFA over bytes, matching at least what it matches.
pub(crate) struct Nfa {
    states: Vec<State>,
    start: u32,
    /// Each byte's class: bytes of a class go to the same states.
    classes: [u8; 256],
    /// How many classes.
    count: usize,
}

impl Nfa {
    /// How many states.
    #[cfg(test)]
    pub(crate) fn size(&self) -> usize {
        self.states.len()
    }

    /// The NFA of a pattern, if it's small enough.
    pub(crate) fn new(node: &Node) -> Option<Nfa> {
        let mut b = Builder {
            states: vec![State::Match],
        };
        let start = b.node(node, MATCH).ok()?;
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
        Some(Nfa {
            states: b.states,
            start,
            classes,
            count: class + 1,
        })
    }
}

struct Builder {
    states: Vec<State>,
}

impl Builder {
    fn push(&mut self, s: State) -> Result<u32, TooBig> {
        if self.states.len() >= MAX_STATES {
            return Err(TooBig);
        }
        self.states.push(s);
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
                    self.node(body, MATCH)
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
            for seq in utf8_sequences(a, b).into_iter().rev() {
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
            let mut one = CharSet::from_ranges([(chars[i] as u32, chars[i] as u32)]);
            one.add_case_variants();
            let mut s = self.ranges(one.ranges(), at[i + 1])?;
            for len in 2..=3 {
                if i + len > n {
                    break;
                }
                let mut several = CharSet::new();
                for &(from, seq) in unicode::FOLD_FULL.iter() {
                    let k = seq.iter().take_while(|&&x| x != 0).count();
                    if k == len
                        && seq[..k]
                            .iter()
                            .zip(&chars[i..i + len])
                            .all(|(&a, &b)| a == b as u32)
                    {
                        several.add_char(from);
                    }
                }
                several.settle();
                if !several.is_empty() {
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
pub(crate) struct Dfa {
    nfa: Arc<Nfa>,
    /// Each state's NFA states, its context last.
    sets: Vec<Box<[u32]>>,
    known: HashMap<Box<[u32]>, u32>,
    /// By state and class: the next state.
    next: Vec<u32>,
    /// Whether each state holds `Match`.
    accepts: Vec<bool>,
    /// Whether each state would match at the text's end (worked out when
    /// first asked).
    at_end: Vec<Option<bool>>,
    /// The start state, by context.
    starts: [u32; 8],
    /// Too many states: it says maybe from now on.
    full: bool,
    /// Scratch.
    stack: Vec<u32>,
    seen: Vec<bool>,
    visited: Vec<u32>,
}

impl Dfa {
    pub(crate) fn new(nfa: Arc<Nfa>) -> Dfa {
        let n = nfa.states.len();
        let mut d = Dfa {
            nfa,
            sets: Vec::new(),
            known: HashMap::new(),
            next: Vec::new(),
            accepts: Vec::new(),
            at_end: Vec::new(),
            starts: [UNKNOWN; 8],
            full: false,
            stack: Vec::new(),
            seen: vec![false; n],
            visited: Vec::new(),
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
                State::Range { .. } | State::Match => out.push(s),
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
        set.sort_unstable();
        set.dedup();
        let accepts = set
            .iter()
            .any(|&s| matches!(self.nfa.states[s as usize], State::Match));
        set.push(context);
        let set = set.into_boxed_slice();
        if let Some(&s) = self.known.get(&set) {
            return s;
        }
        let id = self.sets.len() as u32;
        self.accepts.push(accepts);
        self.at_end.push(None);
        self.next.extend(std::iter::repeat_n(
            if id == DEAD { DEAD } else { UNKNOWN },
            self.nfa.count,
        ));
        self.known.insert(set.clone(), id);
        self.sets.push(set);
        id
    }

    /// The states and context of state `s`.
    fn parts(&self, s: u32) -> (Vec<u32>, u32) {
        let set = &self.sets[s as usize];
        let (context, states) = set.split_last().map_or((0, &[][..]), |(c, s)| (*c, s));
        (states.to_vec(), context)
    }

    /// The start state for a place with `context` before it.
    fn start(&mut self, context: u32) -> u32 {
        let s = self.starts[context as usize];
        if s != UNKNOWN {
            return s;
        }
        let mut set = Vec::new();
        let start = self.nfa.start;
        self.closure(&[start], context, &mut set);
        let s = self.add(set, context);
        self.starts[context as usize] = s;
        s
    }

    /// The state after `byte` from `from`, made if need be.
    fn step(&mut self, from: u32, byte: u8) -> u32 {
        let i = from as usize * self.nfa.count + self.nfa.classes[byte as usize] as usize;
        let known = self.next[i];
        if known != UNKNOWN {
            return known;
        }
        if self.sets.len() >= MAX_DFA_STATES {
            self.full = true;
            return UNKNOWN;
        }
        let (mut set, context) = self.parts(from);
        if byte == b'\n' {
            let mut more = Vec::new();
            self.ends(&set, false, context, &mut more);
            set.extend(more);
        }
        let to = if set
            .iter()
            .any(|&s| matches!(self.nfa.states[s as usize], State::Match))
        {
            // A `$` held here, before the newline: a match can start.
            self.add(vec![MATCH], 0)
        } else {
            let targets: Vec<u32> = set
                .iter()
                .filter_map(|&s| match self.nfa.states[s as usize] {
                    State::Range { lo, hi, next } if lo <= byte && byte <= hi => Some(next),
                    _ => None,
                })
                .collect();
            if targets.is_empty() {
                DEAD
            } else {
                let after = if byte == b'\n' { AFTER_LINE } else { 0 };
                let mut set = Vec::new();
                self.closure(&targets, after, &mut set);
                self.add(set, after)
            }
        };
        self.next[i] = to;
        to
    }

    /// Whether state `s` matches at the text's end.
    fn matches_at_end(&mut self, s: u32) -> bool {
        if let Some(m) = self.at_end[s as usize] {
            return m;
        }
        let (set, context) = self.parts(s);
        let mut more = Vec::new();
        self.ends(&set, true, context, &mut more);
        let m = more
            .iter()
            .any(|&x| matches!(self.nfa.states[x as usize], State::Match));
        self.at_end[s as usize] = Some(m);
        m
    }

    /// Whether a match can start at `pos` of `text` (searched from
    /// `start`), and how many bytes it read to say.
    pub(crate) fn can_start(&mut self, text: &[u8], pos: usize, start: usize) -> (bool, usize) {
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
        let mut s = self.start(context);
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

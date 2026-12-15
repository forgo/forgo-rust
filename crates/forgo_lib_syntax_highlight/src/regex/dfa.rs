//! A prefilter: an automaton over bytes that says whether a match of a
//! pattern can start at a place, built as it's needed. Where it says no,
//! the VM needn't be run; where it says maybe, the VM decides (and
//! captures), so every answer is still the VM's.
//!
//! The automaton matches more than the pattern wherever the pattern does
//! what an automaton can't, never less: look-behinds, negative
//! look-aheads and assertions hold anywhere; a positive look-ahead's body
//! is matched and what follows it is not looked at; back references and
//! calls match anything; atomic groups, lazy and possessive repeats are
//! plain ones; counted repeats loosen; a class takes any character of
//! several bytes if it takes one. It accepts as soon as a match could have
//! been found: what comes after doesn't matter.

use super::ast::{Cond, INFINITE, Node};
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
    /// A match could start here.
    Match,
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
            Node::Empty | Node::Assert(_) | Node::Keep => Ok(next),
            Node::Look {
                node: body,
                behind: false,
                negative: false,
            } => {
                // The body matches where the look-ahead stands; what
                // follows is not looked at (a match of both is a match of
                // the body, then anything). One that can match empty
                // always holds.
                if can_be_empty(body) {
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

/// Whether `node` can match empty text (assertions and look-arounds
/// count as empty).
fn can_be_empty(node: &Node) -> bool {
    match node {
        Node::Empty | Node::Assert(_) | Node::Keep | Node::Look { .. } => true,
        Node::Literal(c) | Node::LiteralFold(c) => c.is_empty(),
        Node::Set(_) | Node::AnyButNewline | Node::Any => false,
        Node::Concat(v) => v.iter().all(can_be_empty),
        Node::Alt(v) => v.iter().any(can_be_empty),
        Node::Group(_, n) | Node::Atomic(n) => can_be_empty(n),
        Node::Repeat { node, min, .. } => *min == 0 || can_be_empty(node),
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

/// The DFA of an NFA, its states made as the text needs them.
pub(crate) struct Dfa {
    nfa: Arc<Nfa>,
    /// Each state's NFA states.
    sets: Vec<Box<[u32]>>,
    known: HashMap<Box<[u32]>, u32>,
    /// By state and class: the next state.
    next: Vec<u32>,
    /// Whether each state holds `Match`.
    accepts: Vec<bool>,
    start: u32,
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
            start: DEAD,
            full: false,
            stack: Vec::new(),
            seen: vec![false; n],
            visited: Vec::new(),
        };
        d.add(Box::new([]));
        let start = d.nfa.start;
        let set = d.closure(&[start]);
        d.start = d.add(set);
        d
    }

    /// The NFA states reachable from `from` without a byte, sorted.
    fn closure(&mut self, from: &[u32]) -> Box<[u32]> {
        let mut out = Vec::new();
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
                State::Range { .. } | State::Match => out.push(s),
            }
        }
        for s in self.visited.drain(..) {
            self.seen[s as usize] = false;
        }
        out.sort_unstable();
        out.into_boxed_slice()
    }

    fn add(&mut self, set: Box<[u32]>) -> u32 {
        if let Some(&s) = self.known.get(&set) {
            return s;
        }
        let id = self.sets.len() as u32;
        self.accepts.push(
            set.iter()
                .any(|&s| matches!(self.nfa.states[s as usize], State::Match)),
        );
        self.next.extend(std::iter::repeat_n(
            if id == DEAD { DEAD } else { UNKNOWN },
            self.nfa.count,
        ));
        self.known.insert(set.clone(), id);
        self.sets.push(set);
        id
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
        let targets: Vec<u32> = self.sets[from as usize]
            .iter()
            .filter_map(|&s| match self.nfa.states[s as usize] {
                State::Range { lo, hi, next } if lo <= byte && byte <= hi => Some(next),
                _ => None,
            })
            .collect();
        let to = if targets.is_empty() {
            DEAD
        } else {
            let set = self.closure(&targets);
            self.add(set)
        };
        self.next[i] = to;
        to
    }

    /// Whether a match can start at `pos` of `text`, and how many bytes it
    /// read to say.
    pub(crate) fn can_start(&mut self, text: &[u8], pos: usize) -> (bool, usize) {
        if self.full {
            return (true, 0);
        }
        let mut s = self.start;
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
        (false, text.len() - pos)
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
        Dfa::new(Arc::new(nfa)).can_start(text.as_bytes(), pos).0
    }

    #[test]
    fn says_where_matches_can_start() {
        assert!(can("ab", "xab", 1) && !can("ab", "xab", 0));
        // A look-ahead's body must match where it stands.
        let arrow = r"\s*(?=\(\w*\)\s*=>)";
        assert!(can(arrow, "  (a) => 1", 0));
        assert!(!can(arrow, "  (a) + 1", 0));
        // One that can match empty holds anywhere; negative ones too.
        assert!(can("x(?=$|y)", "xz", 0));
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

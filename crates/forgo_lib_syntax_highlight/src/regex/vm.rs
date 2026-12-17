//! The backtracking VM: runs a [`Prog`] at a position, with its own stack
//! (no recursion), and a limit on how much it backtracks.

use super::ast::{Assert, INFINITE};
use super::charset::{CharSet, fold_full};
use super::compile::{Inst, Literal, Literals, Prog, RUN_ANY, RUN_ANY_BUT_NEWLINE};
use super::unicode;
use crate::swar;
use std::sync::OnceLock;

/// No position (an unset capture).
pub(crate) const NONE: usize = usize::MAX;
/// Calls nested deeper than this fail the match.
const MAX_CALL_DEPTH: usize = 20_000;

/// The VM's memory, kept between searches so they don't allocate.
#[derive(Default)]
pub(crate) struct Cache {
    pub(crate) slots: Vec<usize>,
    stack: Vec<Frame>,
    /// Return addresses, with where each call started.
    calls: Vec<(u32, usize)>,
    counters: Vec<u32>,
    /// For each empty check: where the iteration started, and the stack's
    /// height then.
    empties: Vec<(usize, usize)>,
    /// Starts of groups recursion can re-enter: (group, position).
    opens: Vec<(u32, usize)>,
    /// Everything is as a run starts: the last run failed, which undoes all
    /// it did.
    clean: bool,
}

impl Cache {
    /// Lets go of a backtracking stack grown past `keep` frames (a long
    /// line can grow it to megabytes): it isn't needed between searches.
    pub(crate) fn trim(&mut self, keep: usize) {
        if self.stack.capacity() > keep {
            self.stack = Vec::new();
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Frame {
    /// An [`Inst::Rest`] at `pos`, to give back down to `low` (`then`: the
    /// byte what follows starts with, or [`NO_BYTE`]).
    Rest {
        pc: u32,
        then: u16,
        low: usize,
        pos: usize,
    },
    /// Try `pc` at `pos`.
    Choice {
        pc: u32,
        pos: usize,
    },
    /// Undo entries, applied when backtracking past them.
    Slot {
        slot: u32,
        old: usize,
    },
    Counter {
        counter: u32,
        old: u32,
    },
    Empty {
        slot: u32,
        old: (usize, usize),
    },
    Keep {
        old: usize,
    },
    /// A call was made: pop it.
    Called,
    /// A return was made: push the call back.
    Returned {
        ret: u32,
        start: usize,
    },
    /// A recursive group opened: pop it.
    Opened,
    /// A recursive group closed: put its start back.
    Closed {
        index: u32,
        group: u32,
        start: usize,
    },
    /// The start of an atomic group or a look-around: `pos` where it
    /// started, `next` where to go on after it.
    Barrier {
        kind: Kind,
        pos: usize,
        next: u32,
    },
    /// The literal alternatives of `Inst::Literals` at `pc` after the
    /// `next`-th candidate for the byte at `pos`.
    Literals {
        pc: u32,
        pos: usize,
        next: u32,
    },
    /// A run's characters given back one at a time: try `pc` a character
    /// before `pos`, down to `low`.
    Run {
        pc: u32,
        low: usize,
        pos: usize,
    },
    /// Look-behind: try the body from `len` characters before `target`.
    Behind {
        target: usize,
        len: u32,
        max: u32,
        body: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Atomic,
    Look { negative: bool, behind: bool },
}

/// The VM gave up: the limit on backtracking was reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limit;

pub(crate) struct Run<'a> {
    pub(crate) prog: &'a Prog,
    pub(crate) text: &'a [u8],
    /// Where the search started (`\G`).
    pub(crate) search_start: usize,
    /// Backtracks left.
    pub(crate) budget: u64,
    /// Instructions run, in all: what tries cost.
    pub(crate) steps: u64,
}

fn word_set() -> &'static CharSet {
    static WORD: OnceLock<CharSet> = OnceLock::new();
    WORD.get_or_init(|| CharSet::property(unicode::WORD))
}

/// The character at `pos` and its length.
#[inline]
fn decode(text: &[u8], pos: usize) -> Option<(u32, usize)> {
    let b0 = *text.get(pos)?;
    if b0 < 0x80 {
        return Some((b0 as u32, 1));
    }
    let len = if b0 >= 0xF0 {
        4
    } else if b0 >= 0xE0 {
        3
    } else {
        2
    };
    let bytes = text.get(pos..pos + len)?;
    let mut c = (b0 as u32) & (0x7F >> len);
    for &b in &bytes[1..] {
        c = (c << 6) | (b as u32 & 0x3F);
    }
    Some((c, len))
}

/// The start of the character before `pos`.
#[inline]
fn back(text: &[u8], pos: usize) -> Option<usize> {
    if pos == 0 {
        return None;
    }
    let mut p = pos - 1;
    while p > 0 && text[p] & 0xC0 == 0x80 {
        p -= 1;
    }
    Some(p)
}

/// `\b` at `pos`.
/// No byte, as an [`Inst::Rest`]'s `then` in a frame.
const NO_BYTE: u16 = 256;

/// An [`Inst::Rest`] from `pos`: where its least ends and where it ends,
/// if it matches.
#[inline(never)]
fn rest(text: &[u8], pos: usize, newline: bool, min: u32) -> Option<(usize, usize)> {
    let mut p = pos;
    for _ in 0..min {
        match decode(text, p) {
            Some((c, len)) if !newline || c != '\n' as u32 => p += len,
            _ => return None,
        }
    }
    let end = if newline {
        find_byte(text, p, b'\n')
    } else {
        text.len()
    };
    Some((p, end))
}

/// An [`Inst::Rest`] at `at` given back (not below `low`): a character, or
/// to the last place before with byte `then`, if what follows starts with
/// it (else nowhere).
#[inline(never)]
fn give_back(text: &[u8], low: usize, at: usize, then: u16) -> Option<usize> {
    if then == NO_BYTE {
        return Some(back(text, at).unwrap_or(low));
    }
    rfind_byte(&text[low..at], then as u8).map(|i| low + i)
}

/// Where byte `b` first occurs in `text` from `from` on (else its end), a
/// word at a time.
#[inline(never)]
fn find_byte(text: &[u8], from: usize, b: u8) -> usize {
    let mut i = from;
    while let Some(x) = swar::word(text, i) {
        let m = swar::eq(x, b);
        if m != 0 {
            return i + swar::first(m);
        }
        i += 8;
    }
    text[i.min(text.len())..]
        .iter()
        .position(|&x| x == b)
        .map_or(text.len(), |k| i + k)
}

/// Where byte `b` last occurs in `text`, a word at a time from the end.
#[inline(never)]
fn rfind_byte(text: &[u8], b: u8) -> Option<usize> {
    const LO: u64 = 0x0101_0101_0101_0101;
    const LOW7: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    let mut end = text.len();
    while end >= 8 {
        let mut w = [0u8; 8];
        w.copy_from_slice(&text[end - 8..end]);
        let y = u64::from_le_bytes(w) ^ (LO * u64::from(b));
        // Each byte of `y` that's zero, flagged exactly (no borrows).
        let zero = !(((y & LOW7) + LOW7) | y | LOW7);
        if zero != 0 {
            return Some(end - 8 + (63 - zero.leading_zeros() as usize) / 8);
        }
        end -= 8;
    }
    text[..end].iter().rposition(|&x| x == b)
}

pub(super) fn boundary_at(text: &[u8], pos: usize, ascii: bool) -> bool {
    let before = back(text, pos)
        .and_then(|p| decode(text, p))
        .is_some_and(|(c, _)| is_word(c, ascii));
    let after = decode(text, pos).is_some_and(|(c, _)| is_word(c, ascii));
    before != after
}

pub(super) fn is_word(c: u32, ascii: bool) -> bool {
    if ascii || c < 128 {
        return c < 128 && (c as u8).is_ascii_alphanumeric() || c == '_' as u32;
    }
    word_set().contains(c)
}

impl Run<'_> {
    /// Runs the program from `pos`. On a match, the captures are in
    /// `cache.slots` (slot 0 and 1 the match).
    pub(crate) fn run(
        &mut self,
        start_pc: u32,
        pos: usize,
        cache: &mut Cache,
    ) -> Result<bool, Limit> {
        let prog = self.prog;
        let fits = cache.slots.len() == prog.slots
            && cache.counters.len() == prog.counters
            && cache.empties.len() == prog.empties;
        if !(cache.clean && fits) {
            cache.slots.clear();
            cache.slots.resize(prog.slots, NONE);
            cache.stack.clear();
            cache.calls.clear();
            cache.counters.clear();
            cache.counters.resize(prog.counters, 0);
            cache.empties.clear();
            cache.empties.resize(prog.empties, (NONE, 0));
            cache.opens.clear();
        }
        cache.clean = false;
        let mut steps = 0;
        let found = self.exec(start_pc, pos, cache, &mut steps);
        self.steps += steps;
        found
    }

    /// The program's instructions from `pc` and `pos`, counting them.
    #[inline(always)]
    fn exec(
        &mut self,
        start_pc: u32,
        pos: usize,
        cache: &mut Cache,
        steps: &mut u64,
    ) -> Result<bool, Limit> {
        let prog = self.prog;
        let text = self.text;
        let mut keep = pos;
        let mut pc = start_pc as usize;
        let mut pos = pos;
        'run: loop {
            *steps += 1;
            // `true`: go on at (pc, pos); `false`: backtrack.
            let ok: bool = match &prog.insts[pc] {
                Inst::Match => {
                    cache.slots[0] = keep;
                    cache.slots[1] = pos;
                    return Ok(true);
                }
                Inst::Bytes(b) => {
                    // Short literals compared here: `starts_with` calls
                    // `memcmp`.
                    let found = match **b {
                        [x] => text.get(pos) == Some(&x),
                        [x, y] => text.get(pos..pos + 2) == Some(&[x, y][..]),
                        _ => text[pos..].starts_with(b),
                    };
                    if found {
                        pos += b.len();
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Fold(chars) => match fold_match(text, pos, chars) {
                    Some(end) => {
                        pos = end;
                        pc += 1;
                        true
                    }
                    None => false,
                },
                Inst::Set(i) => match decode(text, pos) {
                    Some((c, len)) if prog.sets[*i as usize].contains(c) => {
                        pos += len;
                        pc += 1;
                        true
                    }
                    _ => false,
                },
                Inst::Literals(i) => {
                    match literal_from(&prog.literals[*i as usize], text, pos, 0) {
                        Some((k, to, more)) => {
                            if more {
                                cache.stack.push(Frame::Literals {
                                    pc: pc as u32,
                                    pos,
                                    next: k + 1,
                                });
                            }
                            match to {
                                To::End(end) => {
                                    pos = end;
                                    pc += 1;
                                }
                                To::Code(at) => pc = at as usize,
                            }
                            true
                        }
                        None => false,
                    }
                }
                Inst::Run {
                    set,
                    min,
                    max,
                    possessive,
                } => {
                    let (set, min, max) = (*set, *min, *max);
                    let mut p = pos;
                    let mut count = 0;
                    let mut low = if min == 0 { pos } else { NONE };
                    while count < max {
                        let Some((c, len)) = decode(text, p) else {
                            break;
                        };
                        let taken = match set {
                            RUN_ANY => true,
                            RUN_ANY_BUT_NEWLINE => c != '\n' as u32,
                            i => prog.sets[i as usize].contains(c),
                        };
                        if !taken {
                            break;
                        }
                        p += len;
                        count += 1;
                        if count == min {
                            low = p;
                        }
                    }
                    if count < min {
                        false
                    } else {
                        if !*possessive && p > low {
                            cache.stack.push(Frame::Run {
                                pc: pc as u32 + 1,
                                low,
                                pos: p,
                            });
                        }
                        pos = p;
                        pc += 1;
                        true
                    }
                }
                Inst::Rest { newline, min, then } => match rest(text, pos, *newline, *min) {
                    Some((low, end)) => {
                        if end > low {
                            cache.stack.push(Frame::Rest {
                                pc: pc as u32 + 1,
                                then: then.map_or(NO_BYTE, u16::from),
                                low,
                                pos: end,
                            });
                        }
                        pos = end;
                        pc += 1;
                        true
                    }
                    None => false,
                },
                Inst::AnyButNewline => match decode(text, pos) {
                    Some((c, len)) if c != '\n' as u32 => {
                        pos += len;
                        pc += 1;
                        true
                    }
                    _ => false,
                },
                Inst::Any => match decode(text, pos) {
                    Some((_, len)) => {
                        pos += len;
                        pc += 1;
                        true
                    }
                    None => false,
                },
                Inst::Assert(a) => {
                    if self.assert(*a, pos) {
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Split(a, b) => {
                    cache.stack.push(Frame::Choice { pc: *b, pos });
                    pc = *a as usize;
                    true
                }
                Inst::Jmp(t) => {
                    pc = *t as usize;
                    true
                }
                Inst::Save(s) => {
                    let s = *s;
                    cache.stack.push(Frame::Slot {
                        slot: s,
                        old: cache.slots[s as usize],
                    });
                    cache.slots[s as usize] = pos;
                    pc += 1;
                    true
                }
                Inst::Keep => {
                    cache.stack.push(Frame::Keep { old: keep });
                    keep = pos;
                    pc += 1;
                    true
                }
                Inst::EmptyStart(e) => {
                    let e = *e;
                    cache.stack.push(Frame::Empty {
                        slot: e,
                        old: cache.empties[e as usize],
                    });
                    cache.empties[e as usize] = (pos, cache.stack.len());
                    pc += 1;
                    true
                }
                Inst::EmptyEnd(e, exit) => {
                    let (start, height) = cache.empties[*e as usize];
                    // Empty: no text matched, and no capture changed (as
                    // Oniguruma checks loops with captures).
                    let empty = start == pos
                        && !cache.stack[height.min(cache.stack.len())..].iter().any(|f| {
                            matches!(f, Frame::Slot { slot, old } if cache.slots[*slot as usize] != *old)
                        });
                    if empty {
                        pc = *exit as usize;
                    } else {
                        pc += 1;
                    }
                    true
                }
                Inst::CountInit(c) => {
                    let c = *c;
                    cache.stack.push(Frame::Counter {
                        counter: c,
                        old: cache.counters[c as usize],
                    });
                    cache.counters[c as usize] = 0;
                    pc += 1;
                    true
                }
                Inst::CountLoop {
                    counter,
                    min,
                    max,
                    greedy,
                    body,
                    exit,
                } => {
                    let n = cache.counters[*counter as usize];
                    if n < *min {
                        pc = *body as usize;
                    } else if *max != INFINITE && n >= *max {
                        pc = *exit as usize;
                    } else if *greedy {
                        cache.stack.push(Frame::Choice { pc: *exit, pos });
                        pc = *body as usize;
                    } else {
                        cache.stack.push(Frame::Choice { pc: *body, pos });
                        pc = *exit as usize;
                    }
                    true
                }
                Inst::CountInc(c) => {
                    let c = *c;
                    let old = cache.counters[c as usize];
                    cache.stack.push(Frame::Counter { counter: c, old });
                    cache.counters[c as usize] = old.saturating_add(1);
                    pc += 1;
                    true
                }
                Inst::AtomicStart => {
                    cache.stack.push(Frame::Barrier {
                        kind: Kind::Atomic,
                        pos,
                        next: 0,
                    });
                    pc += 1;
                    true
                }
                Inst::AtomicEnd => {
                    cut(&mut cache.stack);
                    pc += 1;
                    true
                }
                Inst::LookStart {
                    behind,
                    negative,
                    min,
                    max,
                    next,
                } => {
                    cache.stack.push(Frame::Barrier {
                        kind: Kind::Look {
                            negative: *negative,
                            behind: *behind,
                        },
                        pos,
                        next: *next,
                    });
                    if *behind {
                        match back_chars(text, pos, *min) {
                            Some(p) => {
                                if *min < *max {
                                    // `max` is INFINITE when unbounded.
                                    cache.stack.push(Frame::Behind {
                                        target: pos,
                                        len: *min + 1,
                                        max: *max,
                                        body: pc as u32 + 1,
                                    });
                                }
                                pos = p;
                                pc += 1;
                                true
                            }
                            // Not enough text before: the body can't match.
                            None => false,
                        }
                    } else {
                        pc += 1;
                        true
                    }
                }
                Inst::LookEnd => {
                    let (kind, at, next) = barrier(&cache.stack);
                    let Kind::Look { negative, behind } = kind else {
                        unreachable!("look-around end without its start")
                    };
                    if behind && pos != at {
                        false
                    } else if negative {
                        // The body matched: the look-around fails. Undo
                        // what the body did, down to its start.
                        unwind_to_barrier(cache, &mut keep);
                        false
                    } else {
                        cut(&mut cache.stack);
                        pos = at;
                        pc = next as usize;
                        true
                    }
                }
                Inst::Backref { groups, fold: f } => {
                    let mut matched = None;
                    for &g in groups.iter() {
                        let (s, e) = (cache.slots[2 * g as usize], cache.slots[2 * g as usize + 1]);
                        if s == NONE || e == NONE {
                            continue;
                        }
                        if let Some(end) = backref(text, s, e, pos, *f) {
                            matched = Some(end);
                            break;
                        }
                    }
                    match matched {
                        Some(end) => {
                            pos = end;
                            pc += 1;
                            true
                        }
                        None => false,
                    }
                }
                Inst::Call(t) => {
                    if cache.calls.len() >= MAX_CALL_DEPTH {
                        false
                    } else {
                        cache.calls.push((pc as u32 + 1, pos));
                        cache.stack.push(Frame::Called);
                        pc = *t as usize;
                        true
                    }
                }
                Inst::Ret => match cache.calls.pop() {
                    Some((ret, start)) => {
                        cache.stack.push(Frame::Returned { ret, start });
                        pc = ret as usize;
                        true
                    }
                    None => false,
                },
                Inst::OpenRec(g) => {
                    let g = *g;
                    cache.opens.push((g, pos));
                    cache.stack.push(Frame::Opened);
                    let slot = 2 * g;
                    cache.stack.push(Frame::Slot {
                        slot,
                        old: cache.slots[slot as usize],
                    });
                    cache.slots[slot as usize] = pos;
                    pc += 1;
                    true
                }
                Inst::CloseRec(g) => {
                    let g = *g;
                    match cache.opens.iter().rposition(|&(x, _)| x == g) {
                        Some(i) => {
                            let (_, start) = cache.opens.remove(i);
                            cache.stack.push(Frame::Closed {
                                index: i as u32,
                                group: g,
                                start,
                            });
                            for (slot, value) in [(2 * g, start), (2 * g + 1, pos)] {
                                cache.stack.push(Frame::Slot {
                                    slot,
                                    old: cache.slots[slot as usize],
                                });
                                cache.slots[slot as usize] = value;
                            }
                            pc += 1;
                            true
                        }
                        None => false,
                    }
                }
                Inst::IfGroup { groups, no } => {
                    let set = groups.iter().any(|&g| {
                        cache
                            .slots
                            .get(2 * g as usize + 1)
                            .is_some_and(|&e| e != NONE)
                    });
                    pc = if set { pc + 1 } else { *no as usize };
                    true
                }
            };
            if ok {
                continue;
            }
            // Backtrack.
            loop {
                let Some(frame) = cache.stack.pop() else {
                    // Every change undone: the next run needn't reset.
                    debug_assert!(cache.slots.iter().all(|&s| s == NONE));
                    debug_assert!(cache.counters.iter().all(|&c| c == 0));
                    debug_assert!(cache.calls.is_empty() && cache.opens.is_empty());
                    cache.clean = true;
                    return Ok(false);
                };
                match frame {
                    Frame::Choice { pc: p, pos: at } => {
                        if self.budget == 0 {
                            return Err(Limit);
                        }
                        self.budget -= 1;
                        pc = p as usize;
                        pos = at;
                        continue 'run;
                    }
                    Frame::Literals {
                        pc: p,
                        pos: at,
                        next,
                    } => {
                        let Inst::Literals(i) = &prog.insts[p as usize] else {
                            unreachable!("a Literals frame for another instruction");
                        };
                        if let Some((k, to, more)) =
                            literal_from(&prog.literals[*i as usize], text, at, next)
                        {
                            if self.budget == 0 {
                                return Err(Limit);
                            }
                            self.budget -= 1;
                            if more {
                                cache.stack.push(Frame::Literals {
                                    pc: p,
                                    pos: at,
                                    next: k + 1,
                                });
                            }
                            match to {
                                To::End(end) => {
                                    pc = p as usize + 1;
                                    pos = end;
                                }
                                To::Code(code) => {
                                    pc = code as usize;
                                    pos = at;
                                }
                            }
                            continue 'run;
                        }
                    }
                    Frame::Run {
                        pc: p,
                        low,
                        pos: at,
                    } => {
                        if self.budget == 0 {
                            return Err(Limit);
                        }
                        self.budget -= 1;
                        let q = back(text, at).unwrap_or(low);
                        if q > low {
                            cache.stack.push(Frame::Run { pc: p, low, pos: q });
                        }
                        pc = p as usize;
                        pos = q;
                        continue 'run;
                    }
                    Frame::Rest {
                        pc: p,
                        then,
                        low,
                        pos: at,
                    } => {
                        if self.budget == 0 {
                            return Err(Limit);
                        }
                        self.budget -= 1;
                        let Some(q) = give_back(text, low, at, then) else {
                            continue;
                        };
                        if q > low {
                            cache.stack.push(Frame::Rest {
                                pc: p,
                                then,
                                low,
                                pos: q,
                            });
                        }
                        pc = p as usize;
                        pos = q;
                        continue 'run;
                    }
                    Frame::Slot { slot, old } => cache.slots[slot as usize] = old,
                    Frame::Counter { counter, old } => cache.counters[counter as usize] = old,
                    Frame::Empty { slot, old } => cache.empties[slot as usize] = old,
                    Frame::Keep { old } => keep = old,
                    Frame::Called => {
                        cache.calls.pop();
                    }
                    Frame::Returned { ret, start } => cache.calls.push((ret, start)),
                    Frame::Opened => {
                        cache.opens.pop();
                    }
                    Frame::Closed {
                        index,
                        group,
                        start,
                    } => cache.opens.insert(index as usize, (group, start)),
                    Frame::Barrier {
                        kind,
                        pos: at,
                        next,
                    } => {
                        if let Kind::Look { negative: true, .. } = kind {
                            // The body failed: the negative look-around
                            // succeeds.
                            pos = at;
                            pc = next as usize;
                            continue 'run;
                        }
                    }
                    Frame::Behind {
                        target,
                        len,
                        max,
                        body,
                    } => {
                        if let Some(p) = back_chars(text, target, len) {
                            if self.budget == 0 {
                                return Err(Limit);
                            }
                            self.budget -= 1;
                            if max == INFINITE || len < max {
                                cache.stack.push(Frame::Behind {
                                    target,
                                    len: len + 1,
                                    max,
                                    body,
                                });
                            }
                            pos = p;
                            pc = body as usize;
                            continue 'run;
                        }
                    }
                }
            }
        }
    }

    fn assert(&self, a: Assert, pos: usize) -> bool {
        let text = self.text;
        match a {
            // Not at the end, even after a newline (as Oniguruma).
            Assert::LineStart => pos == 0 || (pos < text.len() && text[pos - 1] == b'\n'),
            Assert::LineEnd => pos == text.len() || text[pos] == b'\n',
            Assert::TextStart => pos == 0,
            Assert::TextEnd => pos == text.len(),
            Assert::TextEndNewline => {
                pos == text.len() || (pos + 1 == text.len() && text[pos] == b'\n')
            }
            Assert::SearchStart => pos == self.search_start,
            Assert::WordBoundary { negated, ascii } => {
                let before = back(text, pos)
                    .and_then(|p| decode(text, p))
                    .is_some_and(|(c, _)| is_word(c, ascii));
                let after = decode(text, pos).is_some_and(|(c, _)| is_word(c, ascii));
                (before != after) != negated
            }
        }
    }
}

/// Where an alternative of an `Inst::Literals` goes on.
enum To {
    /// A literal matched: on after the instruction, from here.
    End(usize),
    /// Another alternative: its code, from where the instruction stood.
    Code(u32),
}

/// The first of the alternatives that can start with the byte at `pos`,
/// from the `from`-th, that matches there (a literal) or is to be tried
/// (code): its place among them, where it goes on, and whether later ones
/// are left to try.
fn literal_from(lits: &Literals, text: &[u8], pos: usize, from: u32) -> Option<(u32, To, bool)> {
    let candidates = lits.by_byte.get(*text.get(pos)? as usize)?;
    for (k, &i) in candidates.iter().enumerate().skip(from as usize) {
        let to = match &lits.alts[i as usize] {
            // The first byte is known to match.
            Literal::Bytes(b) => (text.len() >= pos + b.len()
                && text[pos + 1..pos + b.len()] == b[1..])
                .then(|| To::End(pos + b.len())),
            Literal::Fold(chars) => fold_match(text, pos, chars).map(To::End),
            Literal::Code(at) => Some(To::Code(*at)),
        };
        if let Some(to) = to {
            return Some((k as u32, to, k + 1 < candidates.len()));
        }
    }
    None
}

/// `n` characters back from `pos`.
fn back_chars(text: &[u8], pos: usize, n: u32) -> Option<usize> {
    let mut p = pos;
    for _ in 0..n {
        p = back(text, p)?;
    }
    Some(p)
}

/// The nearest barrier: (kind, its position, where to go on).
fn barrier(stack: &[Frame]) -> (Kind, usize, u32) {
    for f in stack.iter().rev() {
        if let Frame::Barrier { kind, pos, next } = f {
            return (*kind, *pos, *next);
        }
    }
    unreachable!("no barrier on the stack")
}

/// Removes the choices above the nearest barrier, and the barrier: what
/// happened inside can't be backtracked into. Undo entries stay.
fn cut(stack: &mut Vec<Frame>) {
    let Some(b) = stack
        .iter()
        .rposition(|f| matches!(f, Frame::Barrier { .. }))
    else {
        return;
    };
    let mut w = b;
    for r in b + 1..stack.len() {
        let f = stack[r];
        if !matches!(
            f,
            Frame::Choice { .. }
                | Frame::Literals { .. }
                | Frame::Run { .. }
                | Frame::Rest { .. }
                | Frame::Behind { .. }
        ) {
            stack[w] = f;
            w += 1;
        }
    }
    stack.truncate(w);
}

/// Pops down to the nearest barrier (removing it), undoing as it goes.
fn unwind_to_barrier(cache: &mut Cache, keep: &mut usize) {
    while let Some(f) = cache.stack.pop() {
        match f {
            Frame::Barrier { .. } => return,
            Frame::Slot { slot, old } => cache.slots[slot as usize] = old,
            Frame::Counter { counter, old } => cache.counters[counter as usize] = old,
            Frame::Empty { slot, old } => cache.empties[slot as usize] = old,
            Frame::Keep { old } => *keep = old,
            Frame::Called => {
                cache.calls.pop();
            }
            Frame::Returned { ret, start } => cache.calls.push((ret, start)),
            Frame::Opened => {
                cache.opens.pop();
            }
            Frame::Closed {
                index,
                group,
                start,
            } => cache.opens.insert(index as usize, (group, start)),
            Frame::Choice { .. }
            | Frame::Literals { .. }
            | Frame::Run { .. }
            | Frame::Rest { .. }
            | Frame::Behind { .. } => {}
        }
    }
}

/// Whether the text at `pos` repeats `text[s..e]`: where it ends if so.
fn backref(text: &[u8], s: usize, e: usize, pos: usize, ignore_case: bool) -> Option<usize> {
    let want = &text[s..e];
    if !ignore_case {
        return text[pos..].starts_with(want).then_some(pos + want.len());
    }
    // Both sides fully case folded, compared character by character.
    let mut folded: Vec<u32> = Vec::new();
    let mut i = s;
    while i < e {
        let (c, len) = decode(text, i)?;
        let (seq, n) = fold_full(c);
        folded.extend_from_slice(&seq[..n]);
        i += len;
    }
    let chars: Vec<char> = folded.iter().filter_map(|&c| char::from_u32(c)).collect();
    fold_match(text, pos, &chars)
}

/// Whether the text at `pos`, fully case folded, is `chars` (folded):
/// where it ends if so. A character's folding can't be split.
fn fold_match(text: &[u8], pos: usize, chars: &[char]) -> Option<usize> {
    let mut p = pos;
    let mut i = 0;
    while i < chars.len() {
        let (c, len) = decode(text, p)?;
        let (seq, n) = fold_full(c);
        if i + n > chars.len()
            || seq[..n]
                .iter()
                .zip(&chars[i..])
                .any(|(&a, &b)| a != b as u32)
        {
            return None;
        }
        i += n;
        p += len;
    }
    Some(p)
}

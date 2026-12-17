//! Compiled patterns as bytes, so built-in grammars needn't compile them
//! (G1d): [`Regex::encoded`](crate::Regex::encoded) writes a pattern's program, [`decode`] reads it back.
//! The character sets are kept apart, in a table a file's programs share
//! ([`encode_sets`], [`decode_sets`]): Unicode classes take hundreds of
//! ranges and turn up in pattern after pattern. Numbers are LEB128;
//! anything that doesn't read back is `None` (the pattern is then
//! compiled).

use super::ast::Assert;
use super::charset::CharSet;
use super::compile::{Anchor, Before, Inst, Literal, Literals, Prog, Starts};

/// A pattern's source as a key: two independent 64-bit hashes (FNV-1a and
/// a multiply-rotate), so no two patterns share one in practice.
pub fn key(source: &str) -> (u64, u64) {
    let mut a: u64 = 0xcbf2_9ce4_8422_2325;
    let mut b: u64 = 0x9e37_79b9_7f4a_7c15 ^ source.len() as u64;
    for &x in source.as_bytes() {
        a = (a ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01b3);
        b = (b ^ u64::from(x))
            .wrapping_mul(0xff51_afd7_ed55_8ccd)
            .rotate_left(29);
    }
    (a, b)
}

struct Writer(Vec<u8>);

impl Writer {
    fn n(&mut self, mut v: u64) {
        loop {
            let byte = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                self.0.push(byte);
                return;
            }
            self.0.push(byte | 0x80);
        }
    }

    fn u(&mut self, v: usize) {
        self.n(v as u64);
    }

    fn bytes(&mut self, b: &[u8]) {
        self.u(b.len());
        self.0.extend_from_slice(b);
    }

    fn bools(&mut self, set: &[bool; 256]) {
        for chunk in set.chunks(8) {
            let mut byte = 0u8;
            for (i, &on) in chunk.iter().enumerate() {
                byte |= u8::from(on) << i;
            }
            self.0.push(byte);
        }
    }
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let x = *self.b.get(self.at)?;
        self.at += 1;
        Some(x)
    }

    fn n(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            v |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }

    fn u(&mut self) -> Option<usize> {
        usize::try_from(self.n()?).ok()
    }

    fn u32(&mut self) -> Option<u32> {
        u32::try_from(self.n()?).ok()
    }

    fn bytes(&mut self) -> Option<&[u8]> {
        let len = self.u()?;
        let s = self.b.get(self.at..self.at.checked_add(len)?)?;
        self.at += len;
        Some(s)
    }

    fn bools(&mut self) -> Option<Box<[bool; 256]>> {
        let mut set = Box::new([false; 256]);
        for chunk in set.chunks_mut(8) {
            let byte = self.byte()?;
            for (i, on) in chunk.iter_mut().enumerate() {
                *on = byte >> i & 1 != 0;
            }
        }
        Some(set)
    }

    fn bool(&mut self) -> Option<bool> {
        match self.byte()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    /// A count, no more than the bytes left could hold (so a bad one can't
    /// ask for a huge allocation).
    fn count(&mut self) -> Option<usize> {
        let n = self.u()?;
        (n <= self.b.len() - self.at).then_some(n)
    }
}

/// What a compiled pattern is: its program, its groups and its names.
pub struct Stored {
    pub(crate) prog: Prog,
    pub(crate) groups: usize,
    pub(crate) names: Vec<(String, Vec<usize>)>,
}

fn assert_code(a: Assert) -> u8 {
    match a {
        Assert::LineStart => 0,
        Assert::LineEnd => 1,
        Assert::TextStart => 2,
        Assert::TextEnd => 3,
        Assert::TextEndNewline => 4,
        Assert::SearchStart => 5,
        Assert::WordBoundary { negated, ascii } => 6 + u8::from(negated) * 2 + u8::from(ascii),
    }
}

fn assert_of(code: u8) -> Option<Assert> {
    Some(match code {
        0 => Assert::LineStart,
        1 => Assert::LineEnd,
        2 => Assert::TextStart,
        3 => Assert::TextEnd,
        4 => Assert::TextEndNewline,
        5 => Assert::SearchStart,
        6..=9 => Assert::WordBoundary {
            negated: (code - 6) & 2 != 0,
            ascii: (code - 6) & 1 != 0,
        },
        _ => return None,
    })
}

/// Sets a file's programs share, as bytes.
pub fn encode_sets(sets: &[&CharSet]) -> Vec<u8> {
    let mut w = Writer(Vec::new());
    w.u(sets.len());
    for set in sets {
        let ranges = set.ranges();
        w.u(ranges.len());
        for &(a, b) in ranges {
            w.n(a.into());
            w.n((b - a).into());
        }
    }
    w.0
}

/// The sets of [`encode_sets`]'s bytes, if they read back.
pub fn decode_sets(bytes: &[u8]) -> Option<Vec<CharSet>> {
    let mut r = Reader { b: bytes, at: 0 };
    let mut sets = Vec::new();
    for _ in 0..r.count()? {
        let mut ranges = Vec::new();
        for _ in 0..r.count()? {
            let a = r.u32()?;
            let b = a.checked_add(r.u32()?)?;
            ranges.push((a, b));
        }
        sets.push(CharSet::from_ranges(ranges));
    }
    (r.at == bytes.len()).then_some(sets)
}

/// A compiled pattern as bytes, its sets by their places in a file's
/// table (`place` gives a set's): see [`Regex::encoded`](crate::Regex::encoded).
pub(crate) fn encode(
    prog: &Prog,
    groups: usize,
    names: &[(String, Vec<usize>)],
    mut place: impl FnMut(&CharSet) -> usize,
) -> Vec<u8> {
    let mut w = Writer(Vec::new());
    w.u(groups);
    w.u(names.len());
    for (name, gs) in names {
        w.bytes(name.as_bytes());
        w.u(gs.len());
        for &g in gs {
            w.u(g);
        }
    }
    w.u(prog.slots);
    w.u(prog.counters);
    w.u(prog.empties);
    w.n(prog.start.into());
    w.0.push(match prog.anchor {
        Anchor::None => 0,
        Anchor::SearchStart => 1,
        Anchor::TextStart => 2,
        Anchor::LineStart => 3,
    });
    w.0.push(match prog.boundary {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    });
    match &prog.first {
        Some(f) => {
            w.0.push(1);
            w.bools(f);
        }
        None => w.0.push(0),
    }
    match &prog.starts {
        Some(s) => {
            w.0.push(1 | u8::from(s.line) << 1 | u8::from(s.search) << 2 | u8::from(s.text) << 3);
            w.bools(&s.bytes);
        }
        None => w.0.push(0),
    }
    match &prog.before {
        Some(b) => {
            w.0.push(1 | u8::from(b.at_start) << 1);
            w.bools(&b.bytes);
        }
        None => w.0.push(0),
    }
    w.u(prog.required.len());
    for r in prog.required.iter() {
        w.bytes(r);
    }
    w.u(prog.sets.len());
    for set in &prog.sets {
        w.u(place(set));
    }
    w.u(prog.literals.len());
    for lits in &prog.literals {
        w.u(lits.alts.len());
        for alt in &lits.alts {
            match alt {
                Literal::Bytes(b) => {
                    w.0.push(0);
                    w.bytes(b);
                }
                Literal::Fold(chars) => {
                    w.0.push(1);
                    w.u(chars.len());
                    for &c in chars.iter() {
                        w.n((c as u32).into());
                    }
                }
                Literal::Code(at) => {
                    w.0.push(2);
                    w.n((*at).into());
                }
            }
        }
        // Only the bytes with candidates.
        w.u(lits.by_byte.len());
        w.u(lits.by_byte.iter().filter(|l| !l.is_empty()).count());
        for (byte, list) in lits.by_byte.iter().enumerate() {
            if list.is_empty() {
                continue;
            }
            w.u(byte);
            w.u(list.len());
            for &i in list {
                w.n(i.into());
            }
        }
    }
    w.u(prog.insts.len());
    for inst in &prog.insts {
        let n = |w: &mut Writer, v: u32| w.n(v.into());
        match inst {
            Inst::Match => w.0.push(0),
            Inst::Bytes(b) => {
                w.0.push(1);
                w.bytes(b);
            }
            Inst::Fold(chars) => {
                w.0.push(2);
                w.u(chars.len());
                for &c in chars.iter() {
                    n(&mut w, c as u32);
                }
            }
            Inst::Literals(i) => {
                w.0.push(3);
                n(&mut w, *i);
            }
            Inst::Run {
                set,
                min,
                max,
                possessive,
            } => {
                w.0.push(4 + u8::from(*possessive));
                n(&mut w, *set);
                n(&mut w, *min);
                n(&mut w, *max);
            }
            Inst::Set(i) => {
                w.0.push(6);
                n(&mut w, *i);
            }
            Inst::Rest { newline, min, then } => {
                w.0.push(34);
                w.0.push(u8::from(*newline) | u8::from(then.is_some()) << 1);
                w.0.push(then.unwrap_or(0));
                n(&mut w, *min);
            }
            Inst::AnyButNewline => w.0.push(7),
            Inst::Any => w.0.push(8),
            Inst::Assert(a) => {
                w.0.push(9);
                w.0.push(assert_code(*a));
            }
            Inst::Split(a, b) => {
                w.0.push(10);
                n(&mut w, *a);
                n(&mut w, *b);
            }
            Inst::Jmp(a) => {
                w.0.push(11);
                n(&mut w, *a);
            }
            Inst::Save(i) => {
                w.0.push(12);
                n(&mut w, *i);
            }
            Inst::Keep => w.0.push(13),
            Inst::EmptyStart(i) => {
                w.0.push(14);
                n(&mut w, *i);
            }
            Inst::EmptyEnd(i, j) => {
                w.0.push(15);
                n(&mut w, *i);
                n(&mut w, *j);
            }
            Inst::CountInit(i) => {
                w.0.push(16);
                n(&mut w, *i);
            }
            Inst::CountLoop {
                counter,
                min,
                max,
                greedy,
                body,
                exit,
            } => {
                w.0.push(17 + u8::from(*greedy));
                n(&mut w, *counter);
                n(&mut w, *min);
                n(&mut w, *max);
                n(&mut w, *body);
                n(&mut w, *exit);
            }
            Inst::CountInc(i) => {
                w.0.push(19);
                n(&mut w, *i);
            }
            Inst::AtomicStart => w.0.push(20),
            Inst::AtomicEnd => w.0.push(21),
            Inst::LookStart {
                behind,
                negative,
                min,
                max,
                next,
            } => {
                w.0.push(22 + u8::from(*behind) * 2 + u8::from(*negative));
                n(&mut w, *min);
                n(&mut w, *max);
                n(&mut w, *next);
            }
            Inst::LookEnd => w.0.push(26),
            Inst::Backref { groups, fold } => {
                w.0.push(27 + u8::from(*fold));
                w.u(groups.len());
                for &g in groups.iter() {
                    n(&mut w, g);
                }
            }
            Inst::Call(i) => {
                w.0.push(29);
                n(&mut w, *i);
            }
            Inst::Ret => w.0.push(30),
            Inst::IfGroup { groups, no } => {
                w.0.push(31);
                w.u(groups.len());
                for &g in groups.iter() {
                    n(&mut w, g);
                }
                n(&mut w, *no);
            }
            Inst::OpenRec(i) => {
                w.0.push(32);
                n(&mut w, *i);
            }
            Inst::CloseRec(i) => {
                w.0.push(33);
                n(&mut w, *i);
            }
        }
    }
    w.0
}

/// A compiled pattern from [`Regex::encoded`](crate::Regex::encoded)'s bytes, its file's `sets` at hand,
/// if they read back.
pub fn decode(bytes: &[u8], table: &[CharSet]) -> Option<Stored> {
    let mut r = Reader { b: bytes, at: 0 };
    let groups = r.u()?;
    let mut names = Vec::new();
    for _ in 0..r.count()? {
        let name = String::from_utf8(r.bytes()?.to_vec()).ok()?;
        let mut gs = Vec::new();
        for _ in 0..r.count()? {
            gs.push(r.u()?);
        }
        names.push((name, gs));
    }
    let slots = r.u()?;
    let counters = r.u()?;
    let empties = r.u()?;
    let start = r.u32()?;
    let anchor = match r.byte()? {
        0 => Anchor::None,
        1 => Anchor::SearchStart,
        2 => Anchor::TextStart,
        3 => Anchor::LineStart,
        _ => return None,
    };
    let boundary = match r.byte()? {
        0 => None,
        1 => Some(false),
        2 => Some(true),
        _ => return None,
    };
    let first = match r.bool()? {
        true => Some(r.bools()?),
        false => None,
    };
    let starts = match r.byte()? {
        0 => None,
        flags => Some(Box::new(Starts {
            line: flags & 2 != 0,
            search: flags & 4 != 0,
            text: flags & 8 != 0,
            bytes: *r.bools()?,
        })),
    };
    let before = match r.byte()? {
        0 => None,
        flags => Some(Box::new(Before {
            at_start: flags & 2 != 0,
            bytes: *r.bools()?,
        })),
    };
    let mut required = Vec::new();
    for _ in 0..r.count()? {
        required.push(r.bytes()?.to_vec().into_boxed_slice());
    }
    let mut sets = Vec::new();
    for _ in 0..r.count()? {
        sets.push(table.get(r.u()?)?.clone());
    }
    let mut literals = Vec::new();
    for _ in 0..r.count()? {
        let mut alts = Vec::new();
        for _ in 0..r.count()? {
            alts.push(match r.byte()? {
                0 => Literal::Bytes(r.bytes()?.to_vec().into_boxed_slice()),
                1 => {
                    let mut chars = Vec::new();
                    for _ in 0..r.count()? {
                        chars.push(char::from_u32(r.u32()?)?);
                    }
                    Literal::Fold(chars.into_boxed_slice())
                }
                2 => Literal::Code(r.u32()?),
                _ => return None,
            });
        }
        let len = r.u()?;
        if len > 256 {
            return None;
        }
        let mut by_byte = vec![Vec::new(); len];
        for _ in 0..r.count()? {
            let byte = r.u()?;
            let mut list = Vec::new();
            for _ in 0..r.count()? {
                list.push(r.u32()?);
            }
            *by_byte.get_mut(byte)? = list;
        }
        literals.push(Literals { alts, by_byte });
    }
    let mut insts = Vec::new();
    for _ in 0..r.count()? {
        let code = r.byte()?;
        insts.push(match code {
            0 => Inst::Match,
            1 => Inst::Bytes(r.bytes()?.to_vec().into_boxed_slice()),
            2 => {
                let mut chars = Vec::new();
                for _ in 0..r.count()? {
                    chars.push(char::from_u32(r.u32()?)?);
                }
                Inst::Fold(chars.into_boxed_slice())
            }
            3 => Inst::Literals(r.u32()?),
            4 | 5 => Inst::Run {
                set: r.u32()?,
                min: r.u32()?,
                max: r.u32()?,
                possessive: code == 5,
            },
            6 => Inst::Set(r.u32()?),
            34 => {
                let flags = r.byte()?;
                let then = r.byte()?;
                Inst::Rest {
                    newline: flags & 1 != 0,
                    then: (flags & 2 != 0).then_some(then),
                    min: r.u32()?,
                }
            }
            7 => Inst::AnyButNewline,
            8 => Inst::Any,
            9 => Inst::Assert(assert_of(r.byte()?)?),
            10 => Inst::Split(r.u32()?, r.u32()?),
            11 => Inst::Jmp(r.u32()?),
            12 => Inst::Save(r.u32()?),
            13 => Inst::Keep,
            14 => Inst::EmptyStart(r.u32()?),
            15 => Inst::EmptyEnd(r.u32()?, r.u32()?),
            16 => Inst::CountInit(r.u32()?),
            17 | 18 => Inst::CountLoop {
                counter: r.u32()?,
                min: r.u32()?,
                max: r.u32()?,
                greedy: code == 18,
                body: r.u32()?,
                exit: r.u32()?,
            },
            19 => Inst::CountInc(r.u32()?),
            20 => Inst::AtomicStart,
            21 => Inst::AtomicEnd,
            22..=25 => Inst::LookStart {
                behind: (code - 22) & 2 != 0,
                negative: (code - 22) & 1 != 0,
                min: r.u32()?,
                max: r.u32()?,
                next: r.u32()?,
            },
            26 => Inst::LookEnd,
            27 | 28 => {
                let mut gs = Vec::new();
                for _ in 0..r.count()? {
                    gs.push(r.u32()?);
                }
                Inst::Backref {
                    groups: gs.into_boxed_slice(),
                    fold: code == 28,
                }
            }
            29 => Inst::Call(r.u32()?),
            30 => Inst::Ret,
            31 => {
                let mut gs = Vec::new();
                for _ in 0..r.count()? {
                    gs.push(r.u32()?);
                }
                Inst::IfGroup {
                    groups: gs.into_boxed_slice(),
                    no: r.u32()?,
                }
            }
            32 => Inst::OpenRec(r.u32()?),
            33 => Inst::CloseRec(r.u32()?),
            _ => return None,
        });
    }
    if r.at != bytes.len() {
        return None;
    }
    Some(Stored {
        prog: Prog {
            insts,
            sets,
            literals,
            slots,
            counters,
            empties,
            start,
            first,
            required: required.into_boxed_slice(),
            anchor,
            starts,
            before,
            boundary,
        },
        groups,
        names,
    })
}

/// LZ77 compression for the stored files: runs of literal bytes and copies
/// of what came before. Each step: the literals' count and bytes, then a
/// copy's length and how far back it starts (a length of 0 ends it).
pub fn compress(input: &[u8]) -> Vec<u8> {
    const MIN: usize = 4;
    const CHAIN: usize = 64;
    let mut w = Writer(Vec::new());
    let mut heads: std::collections::HashMap<[u8; 4], usize> = std::collections::HashMap::new();
    let mut prev = vec![usize::MAX; input.len()];
    let mut literals = 0;
    let mut i = 0;
    let insert = |at: usize,
                  heads: &mut std::collections::HashMap<[u8; 4], usize>,
                  prev: &mut Vec<usize>| {
        if at + 4 <= input.len() {
            let k: [u8; 4] = input[at..at + 4].try_into().unwrap_or_default();
            prev[at] = heads.insert(k, at).unwrap_or(usize::MAX);
        }
    };
    while i < input.len() {
        let mut best = (0, 0);
        if i + MIN <= input.len() {
            let k: [u8; 4] = input[i..i + 4].try_into().unwrap_or_default();
            let mut at = heads.get(&k).copied().unwrap_or(usize::MAX);
            for _ in 0..CHAIN {
                if at == usize::MAX {
                    break;
                }
                let len = input[at..]
                    .iter()
                    .zip(&input[i..])
                    .take_while(|(a, b)| a == b)
                    .count();
                if len > best.0 {
                    best = (len, i - at);
                }
                at = prev[at];
            }
        }
        if best.0 >= MIN {
            w.u(i - literals);
            w.0.extend_from_slice(&input[literals..i]);
            w.u(best.0);
            w.u(best.1);
            for at in i..i + best.0 {
                insert(at, &mut heads, &mut prev);
            }
            i += best.0;
            literals = i;
        } else {
            insert(i, &mut heads, &mut prev);
            i += 1;
        }
    }
    w.u(input.len() - literals);
    w.0.extend_from_slice(&input[literals..]);
    w.u(0);
    w.0
}

/// What [`compress`] compressed, if it reads back.
pub fn decompress(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut r = Reader { b: bytes, at: 0 };
    let mut out = Vec::with_capacity(bytes.len() * 4);
    loop {
        let n = r.u()?;
        out.extend_from_slice(r.b.get(r.at..r.at.checked_add(n)?)?);
        r.at += n;
        let len = r.u()?;
        if len == 0 {
            break;
        }
        let back = r.u()?;
        let from = out.len().checked_sub(back)?;
        if back == 0 {
            return None;
        }
        for k in 0..len {
            let byte = out[from + k];
            out.push(byte);
        }
    }
    (r.at == bytes.len()).then_some(out)
}

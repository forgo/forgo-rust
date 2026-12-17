//! [`Node`]s into a [`Prog`] for the backtracking VM.

use super::ast::{Assert, Cond, INFINITE, Node};
use super::charset::CharSet;
use super::parse::Parsed;
use super::{Error, ErrorKind};

#[derive(Clone, Debug)]
pub(crate) enum Inst {
    Match,
    /// These bytes, exactly.
    Bytes(Box<[u8]>),
    /// These characters, each compared folded.
    Fold(Box<[char]>),
    /// An alternation of literals (`Prog::literals[.0]`): the first that
    /// matches, in order, the later ones tried on backtracking.
    Literals(u32),
    /// A greedy repeat of one character (of set `set`, or [`RUN_ANY`] or
    /// [`RUN_ANY_BUT_NEWLINE`]): the longest run taken at once, then given
    /// back a character at a time, unless `possessive` (what follows can't
    /// start with a character of the run, so giving back can't help).
    Run {
        set: u32,
        min: u32,
        max: u32,
        possessive: bool,
    },
    /// `.*` or `[\s\S]*` with no bound (`newline`: `.`, which stops at a
    /// newline): past its least, to the line's end (or the text's) at once;
    /// given back a character at a time, or, if what follows must start
    /// with byte `then`, to each place before with it (on a long line it
    /// runs and gives back far).
    Rest {
        newline: bool,
        min: u32,
        then: Option<u8>,
    },
    /// One character in a set.
    Set(u32),
    AnyButNewline,
    Any,
    Assert(Assert),
    /// Try `.0`; on failure, `.1`.
    Split(u32, u32),
    Jmp(u32),
    /// The position, into a capture slot.
    Save(u32),
    Keep,
    /// Start of an iteration that may match empty: remember the position.
    EmptyStart(u32),
    /// End of it: if nothing was matched, leave the loop (`.1`).
    EmptyEnd(u32, u32),
    /// A counted loop: counter `.0` to zero.
    CountInit(u32),
    /// Decide whether to run the body (at `body`) again or leave (`exit`).
    CountLoop {
        counter: u32,
        min: u32,
        max: u32,
        greedy: bool,
        body: u32,
        exit: u32,
    },
    CountInc(u32),
    AtomicStart,
    AtomicEnd,
    /// Look-ahead or look-behind; the body follows, ends with `LookEnd`,
    /// and execution goes on at `next`.
    LookStart {
        behind: bool,
        negative: bool,
        min: u32,
        max: u32,
        next: u32,
    },
    LookEnd,
    Backref {
        groups: Box<[u32]>,
        fold: bool,
    },
    Call(u32),
    Ret,
    /// Go on if a group has matched, else jump.
    IfGroup {
        groups: Box<[u32]>,
        no: u32,
    },
    /// The start of a group that recursion can re-enter: its starts are
    /// stacked, so each end pairs with its own start (Oniguruma's
    /// `MEM_START_PUSH` and `MEM_END_REC`).
    OpenRec(u32),
    CloseRec(u32),
}

#[derive(Debug)]
pub(crate) struct Prog {
    pub(crate) insts: Vec<Inst>,
    pub(crate) sets: Vec<CharSet>,
    pub(crate) literals: Vec<Literals>,
    /// Capture slots: two per group, group 0 included.
    pub(crate) slots: usize,
    pub(crate) counters: usize,
    pub(crate) empties: usize,
    /// Where matching starts.
    pub(crate) start: u32,
    /// The bytes a match can start with, if limited (no empty match).
    pub(crate) first: Option<Box<[bool; 256]>>,
    /// What every match holds, from its start on: for each requirement,
    /// one of its bytes. Where one is missing from the rest of the text,
    /// nothing matches.
    pub(crate) required: Box<[Box<[u8]>]>,
    /// Matches can only start where the search starts (`\G`), or at the
    /// text's start (`\A`).
    pub(crate) anchor: Anchor,
    /// Where matches can start, when `anchor` doesn't say and each way to
    /// start does, an anchor among them: at a line's start, the search's,
    /// the text's, or a byte (`(^|\G)...` and the like). It holds as well
    /// as `first`.
    pub(crate) starts: Option<Box<Starts>>,
    /// What must come just before where a match starts, when every way to
    /// start begins with a look-behind (or `^`): it holds as well as the
    /// others.
    pub(crate) before: Option<Box<Before>>,
    /// Matches can only start at a word boundary (`\b` before anything
    /// is matched): whether it's the ASCII one.
    pub(crate) boundary: Option<bool>,
}

/// The alternatives of an [`Inst::Literals`], and for each byte the ones
/// that can start with it, in order.
///
/// After the instruction: a jump past the alternation, where a literal's
/// match goes on, then each [`Literal::Code`] alternative's code, ending
/// with a jump past the alternation too.
#[derive(Debug)]
pub(crate) struct Literals {
    pub(crate) alts: Vec<Literal>,
    pub(crate) by_byte: Vec<Vec<u32>>,
}

#[derive(Debug)]
pub(crate) enum Literal {
    Bytes(Box<[u8]>),
    Fold(Box<[char]>),
    /// An alternative that isn't a literal: its code's address.
    Code(u32),
}

/// What can come just before a match: see [`Prog::before`].
#[derive(Debug)]
pub(crate) struct Before {
    /// Nothing: the text's start.
    pub(crate) at_start: bool,
    /// The byte just before.
    pub(crate) bytes: [bool; 256],
}

impl Before {
    fn new() -> Before {
        Before {
            at_start: false,
            bytes: [false; 256],
        }
    }

    /// The start of the text or of a line (`^`).
    fn line() -> Before {
        let mut b = Before::new();
        b.at_start = true;
        b.bytes[b'\n' as usize] = true;
        b
    }

    fn add(mut self, other: Before) -> Before {
        self.at_start |= other.at_start;
        for (b, o) in self.bytes.iter_mut().zip(other.bytes) {
            *b |= o;
        }
        self
    }

    /// Both must hold.
    fn meet(mut self, other: Before) -> Before {
        self.at_start &= other.at_start;
        for (b, o) in self.bytes.iter_mut().zip(other.bytes) {
            *b &= o;
        }
        self
    }
}

/// The places a match can start: see [`Prog::starts`].
#[derive(Debug)]
pub(crate) struct Starts {
    pub(crate) line: bool,
    pub(crate) search: bool,
    pub(crate) text: bool,
    pub(crate) bytes: [bool; 256],
}

impl Default for Starts {
    fn default() -> Starts {
        Starts {
            line: false,
            search: false,
            text: false,
            bytes: [false; 256],
        }
    }
}

impl Starts {
    fn add(mut self, other: Starts) -> Starts {
        self.line |= other.line;
        self.search |= other.search;
        self.text |= other.text;
        for (b, o) in self.bytes.iter_mut().zip(other.bytes) {
            *b |= o;
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Anchor {
    None,
    SearchStart,
    TextStart,
    /// `^`: at the start or after a newline (not at the end).
    LineStart,
}

/// [`Inst::Run`] of any character.
pub(crate) const RUN_ANY: u32 = u32::MAX;
/// [`Inst::Run`] of any character but a newline.
pub(crate) const RUN_ANY_BUT_NEWLINE: u32 = u32::MAX - 1;

/// The bytes what follows a node must start with (it consumes a
/// character), or `None` when that isn't known.
type Follow = Option<Box<[bool; 256]>>;

/// Programs no bigger than this.
const MAX_INSTS: usize = 1 << 22;
/// Counted repeats are written out when the copies stay this small.
const EXPAND_LIMIT: usize = 512;

pub(crate) fn compile(parsed: &Parsed) -> Result<Prog, Error> {
    let mut c = Compiler {
        insts: Vec::new(),
        sets: Vec::new(),
        literals: Vec::new(),
        counters: 0,
        empties: 0,
        groups: &parsed.groups,
        called: vec![false; parsed.groups.len()],
        subs: vec![None; parsed.groups.len()],
        patches: Vec::new(),
        follow: None,
    };
    mark_called(&parsed.node, &mut c.called);
    for g in parsed.groups.iter().flatten() {
        mark_called(g, &mut c.called);
    }
    // Recursion that can go round without matching anything never ends.
    for (g, called) in c.called.iter().enumerate() {
        if *called
            && let Some(Some(node)) = parsed.groups.get(g)
            && calls_before_consuming(node, g, parsed, &mut vec![false; parsed.groups.len()])
        {
            return Err(Error {
                kind: ErrorKind::NeverEndingRecursion,
                offset: 0,
            });
        }
    }
    let start = c.insts.len() as u32;
    if c.called[0] {
        // The whole pattern can be called: it's a subroutine too.
        c.emit(Inst::Call(0));
        let call = c.insts.len() - 1;
        c.patches.push((call, 0));
        c.emit(Inst::Match);
    } else {
        c.node(&parsed.node)?;
        c.emit(Inst::Match);
    }
    // Subroutines for called groups (each compiled once; calls inside
    // them add more).
    let mut done = vec![false; parsed.groups.len()];
    loop {
        let todo: Vec<usize> = (0..parsed.groups.len())
            .filter(|&g| c.called[g] && !done[g])
            .collect();
        if todo.is_empty() {
            break;
        }
        for g in todo {
            done[g] = true;
            let at = c.insts.len() as u32;
            c.subs[g] = Some(at);
            let Some(Some(node)) = parsed.groups.get(g) else {
                return Err(Error {
                    kind: ErrorKind::UndefinedGroup,
                    offset: 0,
                });
            };
            if g == 0 {
                c.node(node)?;
            } else {
                c.emit(Inst::OpenRec(g as u32));
                c.node(node)?;
                c.emit(Inst::CloseRec(g as u32));
            }
            c.emit(Inst::Ret);
        }
    }
    for &(at, g) in &c.patches {
        let target = c.subs[g].ok_or(Error {
            kind: ErrorKind::UndefinedGroup,
            offset: 0,
        })?;
        c.insts[at] = Inst::Call(target);
    }
    if c.insts.len() > MAX_INSTS {
        return Err(Error {
            kind: ErrorKind::TooBig,
            offset: 0,
        });
    }
    let anchor = anchor_of(&parsed.node);
    let boundary = leading_boundary(&parsed.node);
    let first = first_bytes(&parsed.node);
    // (Only when an anchor is among them: bytes alone are what `first`
    // says.)
    let before = if anchor == Anchor::None {
        before_of(&parsed.node).map(Box::new)
    } else {
        None
    };
    let starts = if anchor == Anchor::None {
        starts_of(&parsed.node)
            .filter(|s| s.line || s.search || s.text)
            .map(Box::new)
    } else {
        None
    };
    // The most selective few: each costs a look through the text.
    let mut required = requirements(&parsed.node);
    required.sort();
    required.dedup();
    required.retain(|r| r.len() <= 64);
    required.sort_by_key(|r| r.len());
    required.truncate(3);
    Ok(Prog {
        insts: c.insts,
        sets: c.sets,
        literals: c.literals,
        slots: 2 * parsed.groups.len(),
        counters: c.counters,
        empties: c.empties,
        start,
        first,
        required: required.into_iter().map(Vec::into_boxed_slice).collect(),
        anchor,
        starts,
        before,
        boundary,
    })
}

/// What every match of `node` holds, at or after where it starts: for
/// each requirement, one of its bytes (sorted, without repeats).
fn requirements(node: &Node) -> Vec<Vec<u8>> {
    let bytes_of =
        |set: &[bool; 256]| -> Vec<u8> { (0..=255u8).filter(|&b| set[b as usize]).collect() };
    match node {
        Node::Literal(chars) => {
            let mut v: Vec<Vec<u8>> = Vec::new();
            for c in chars {
                let mut b = [0u8; 4];
                for &x in c.encode_utf8(&mut b).as_bytes() {
                    v.push(vec![x]);
                }
            }
            v
        }
        // Only the first character: a folding can span several (`ß`
        // matches `ss`).
        Node::LiteralFold(chars) => match chars.first() {
            Some(&c) => {
                let mut set = [false; 256];
                super::charset::fold_starters(c as u32).first_bytes(&mut set);
                vec![bytes_of(&set)]
            }
            None => Vec::new(),
        },
        Node::Set(set) => {
            let mut bytes = [false; 256];
            set.first_bytes(&mut bytes);
            vec![bytes_of(&bytes)]
        }
        Node::Concat(v) => v.iter().flat_map(requirements).collect(),
        Node::Alt(v) => one_of(v.iter().map(requirements).collect()),
        Node::Cond { yes, no, .. } => one_of(vec![requirements(yes), requirements(no)]),
        Node::Group(_, n) | Node::Atomic(n) => requirements(n),
        Node::Repeat { node, min, .. } if *min >= 1 => requirements(node),
        // A look-ahead's text comes after where it stands.
        Node::Look {
            node,
            behind: false,
            negative: false,
        } => requirements(node),
        _ => Vec::new(),
    }
}

/// What a match of one of the branches holds: the bytes all of them
/// require, and one of each branch's most selective requirement.
fn one_of(branches: Vec<Vec<Vec<u8>>>) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let Some(first) = branches.first() else {
        return out;
    };
    for r in first {
        if r.len() == 1 && branches[1..].iter().all(|b| b.contains(r)) && !out.contains(r) {
            out.push(r.clone());
        }
    }
    let mut union = Vec::new();
    for b in &branches {
        let Some(best) = b.iter().min_by_key(|r| r.len()) else {
            return out;
        };
        union.extend_from_slice(best);
    }
    union.sort_unstable();
    union.dedup();
    out.push(union);
    out
}

struct Compiler<'a> {
    insts: Vec<Inst>,
    sets: Vec<CharSet>,
    literals: Vec<Literals>,
    counters: usize,
    empties: usize,
    groups: &'a [Option<Node>],
    /// Groups called with `\g`: compiled as subroutines, and called where
    /// they stand too.
    called: Vec<bool>,
    subs: Vec<Option<u32>>,
    /// Calls to patch with their subroutine's address: (instruction,
    /// group).
    patches: Vec<(usize, usize)>,
    /// What follows the node being compiled (subroutines return to many
    /// places: unknown there).
    follow: Follow,
}

impl Compiler<'_> {
    fn emit(&mut self, inst: Inst) -> u32 {
        self.insts.push(inst);
        self.insts.len() as u32 - 1
    }

    fn pc(&self) -> u32 {
        self.insts.len() as u32
    }

    /// Compiles `node` with `follow` after it.
    fn node_followed(&mut self, node: &Node, follow: Follow) -> Result<(), Error> {
        let outer = std::mem::replace(&mut self.follow, follow);
        let r = self.node(node);
        self.follow = outer;
        r
    }

    /// What follows each node of a sequence: the first bytes of the nodes
    /// after it, and of what follows the sequence where those can all
    /// match empty. Only for the nodes that can use it (see
    /// [`uses_follow`]); `None` for the rest.
    fn concat_follows(&self, v: &[Node]) -> Vec<Follow> {
        #[cfg(test)]
        if tests::EVERY_FOLLOW.get() {
            return self.every_follow(v);
        }
        let mut out = vec![None; v.len()];
        // Each node's first bytes, and whether it can match empty: found
        // when a node before it needs them, once.
        let mut firsts: Vec<Option<([bool; 256], bool)>> = vec![None; v.len()];
        for i in 0..v.len() {
            if !uses_follow(&v[i]) {
                continue;
            }
            let mut set = Box::new([false; 256]);
            let mut ends = true;
            for j in i + 1..v.len() {
                let (starts, empty) = firsts[j].get_or_insert_with(|| {
                    let mut starts = [false; 256];
                    let empty = first(&v[j], &mut starts);
                    (starts, empty)
                });
                for (s, a) in set.iter_mut().zip(starts.iter()) {
                    *s |= *a;
                }
                if !*empty {
                    ends = false;
                    break;
                }
            }
            // Where everything after can match empty, what follows the
            // sequence follows too (if that's known).
            out[i] = if ends {
                self.follow.as_ref().map(|a| {
                    for (s, a) in set.iter_mut().zip(a.iter()) {
                        *s |= *a;
                    }
                    set
                })
            } else {
                Some(set)
            };
        }
        out
    }

    /// [`concat_follows`](Self::concat_follows) for every node, as it was
    /// before it skipped those that can't use it: the programs must be the
    /// same.
    #[cfg(test)]
    fn every_follow(&self, v: &[Node]) -> Vec<Follow> {
        let mut out = vec![None; v.len()];
        let mut after = self.follow.clone();
        for i in (0..v.len()).rev() {
            out[i] = after.clone();
            let mut set = Box::new([false; 256]);
            let empty = first(&v[i], &mut set);
            after = if !empty {
                Some(set)
            } else {
                after.map(|a| {
                    for (s, a) in set.iter_mut().zip(a.iter()) {
                        *s |= *a;
                    }
                    set
                })
            };
        }
        out
    }

    /// A greedy repeat of one character, as an [`Inst::Run`].
    fn run(&mut self, node: &Node, min: u32, max: u32) -> bool {
        let (set, starts) = match node {
            Node::Set(set) if set.is_full() => (RUN_ANY, None),
            Node::Set(set) => {
                let mut starts = [false; 256];
                set.first_bytes(&mut starts);
                self.sets.push((**set).clone());
                (self.sets.len() as u32 - 1, Some(starts))
            }
            Node::Literal(chars) if chars.len() == 1 => {
                let c = chars[0] as u32;
                let set = CharSet::from_ranges([(c, c)]);
                let mut starts = [false; 256];
                set.first_bytes(&mut starts);
                self.sets.push(set);
                (self.sets.len() as u32 - 1, Some(starts))
            }
            Node::AnyButNewline => (RUN_ANY_BUT_NEWLINE, None),
            Node::Any => (RUN_ANY, None),
            _ => return false,
        };
        if starts.is_none() && max == INFINITE {
            // What follows, if it must start with one byte.
            let mut then = None;
            if let Some(follow) = &self.follow {
                let mut bytes = (0..=255u8).filter(|&b| follow[usize::from(b)]);
                if let (Some(b), None) = (bytes.next(), bytes.next()) {
                    then = Some(b);
                }
            }
            self.emit(Inst::Rest {
                newline: set == RUN_ANY_BUT_NEWLINE,
                min,
                then,
            });
            return true;
        }
        let possessive = match (starts, &self.follow) {
            (Some(starts), Some(follow)) => {
                !starts.iter().zip(follow.iter()).any(|(a, b)| *a && *b)
            }
            _ => false,
        };
        self.emit(Inst::Run {
            set,
            min,
            max,
            possessive,
        });
        true
    }

    fn check_size(&self) -> Result<(), Error> {
        if self.insts.len() > MAX_INSTS {
            return Err(Error {
                kind: ErrorKind::TooBig,
                offset: 0,
            });
        }
        Ok(())
    }

    fn node(&mut self, node: &Node) -> Result<(), Error> {
        self.check_size()?;
        match node {
            Node::Empty => {}
            Node::Literal(chars) => {
                let s: String = chars.iter().collect();
                self.emit(Inst::Bytes(s.into_bytes().into_boxed_slice()));
            }
            Node::LiteralFold(chars) => {
                self.emit(Inst::Fold(chars.clone().into_boxed_slice()));
            }
            Node::Set(set) => {
                if set.is_full() {
                    self.emit(Inst::Any);
                } else {
                    let i = self.sets.len() as u32;
                    self.sets.push((**set).clone());
                    self.emit(Inst::Set(i));
                }
            }
            Node::AnyButNewline => {
                self.emit(Inst::AnyButNewline);
            }
            Node::Any => {
                self.emit(Inst::Any);
            }
            Node::Assert(a) => {
                self.emit(Inst::Assert(*a));
            }
            Node::Keep => {
                self.emit(Inst::Keep);
            }
            Node::Concat(v) => {
                let follows = self.concat_follows(v);
                for (n, f) in v.iter().zip(follows) {
                    self.node_followed(n, f)?;
                }
            }
            Node::Alt(v) => {
                if v.len() >= 3
                    && let Some(by_byte) = dispatch(v)
                {
                    // The alternatives tried by the byte at hand: literals
                    // compared in place, the others' code jumped to.
                    let i = self.literals.len();
                    self.literals.push(Literals {
                        alts: Vec::new(),
                        by_byte,
                    });
                    self.emit(Inst::Literals(i as u32));
                    // Literals alone go straight on after the instruction.
                    let mut jumps = if v.iter().all(is_literal) {
                        Vec::new()
                    } else {
                        vec![self.emit(Inst::Jmp(0))]
                    };
                    let mut alts = Vec::with_capacity(v.len());
                    for n in v {
                        alts.push(match n {
                            Node::Literal(chars) if !chars.is_empty() => {
                                Literal::Bytes(chars.iter().collect::<String>().into_bytes().into())
                            }
                            Node::LiteralFold(chars) if !chars.is_empty() => {
                                Literal::Fold(chars.clone().into())
                            }
                            _ => {
                                let at = self.pc();
                                self.node(n)?;
                                jumps.push(self.emit(Inst::Jmp(0)));
                                Literal::Code(at)
                            }
                        });
                    }
                    self.literals[i].alts = alts;
                    let end = self.pc();
                    for j in jumps {
                        self.insts[j as usize] = Inst::Jmp(end);
                    }
                } else {
                    // Split(a, next) a Jmp(end) Split(b, next) b Jmp(end) ... z
                    let mut jumps = Vec::new();
                    for (i, n) in v.iter().enumerate() {
                        if i + 1 < v.len() {
                            let split = self.emit(Inst::Split(0, 0));
                            self.node(n)?;
                            jumps.push(self.emit(Inst::Jmp(0)));
                            let next = self.pc();
                            self.insts[split as usize] = Inst::Split(split + 1, next);
                        } else {
                            self.node(n)?;
                        }
                    }
                    let end = self.pc();
                    for j in jumps {
                        self.insts[j as usize] = Inst::Jmp(end);
                    }
                }
            }
            Node::Group(g, n) => {
                if self.called[*g] {
                    let at = self.emit(Inst::Call(0)) as usize;
                    self.patches.push((at, *g));
                } else if has_call(n) {
                    self.emit(Inst::OpenRec(*g as u32));
                    self.node(n)?;
                    self.emit(Inst::CloseRec(*g as u32));
                } else {
                    self.emit(Inst::Save(2 * *g as u32));
                    self.node(n)?;
                    self.emit(Inst::Save(2 * *g as u32 + 1));
                }
            }
            Node::Repeat {
                node,
                min,
                max,
                greedy,
            } => self.repeat(node, *min, *max, *greedy)?,
            Node::Atomic(n) => {
                self.emit(Inst::AtomicStart);
                self.node(n)?;
                self.emit(Inst::AtomicEnd);
            }
            Node::Look {
                node: body,
                behind,
                negative,
            } => {
                let outer = self.follow.take();
                let r = self.look(body, *behind, *negative);
                self.follow = outer;
                r?
            }
            Node::Backref { groups, fold } => {
                self.emit(Inst::Backref {
                    groups: groups.iter().map(|&g| g as u32).collect(),
                    fold: *fold,
                });
            }
            Node::Call(g) => {
                let at = self.emit(Inst::Call(0)) as usize;
                self.patches.push((at, *g));
            }
            Node::Cond {
                cond: Cond::Groups(groups),
                yes,
                no,
            } => {
                let test = self.emit(Inst::IfGroup {
                    groups: Box::new([]),
                    no: 0,
                });
                self.node(yes)?;
                let jump = self.emit(Inst::Jmp(0));
                let no_at = self.pc();
                self.node(no)?;
                let end = self.pc();
                self.insts[test as usize] = Inst::IfGroup {
                    groups: groups.iter().map(|&g| g as u32).collect(),
                    no: no_at,
                };
                self.insts[jump as usize] = Inst::Jmp(end);
            }
            Node::Cond {
                cond: Cond::Expr(cond),
                yes,
                no,
            } => {
                // As Oniguruma: the condition is atomic, and once it has
                // matched, `no` isn't tried.
                self.emit(Inst::AtomicStart);
                let split = self.emit(Inst::Split(0, 0));
                self.node_followed(cond, None)?;
                self.emit(Inst::AtomicEnd);
                self.node(yes)?;
                let jump = self.emit(Inst::Jmp(0));
                let no_at = self.emit(Inst::AtomicEnd);
                self.node(no)?;
                let end = self.pc();
                self.insts[split as usize] = Inst::Split(split + 1, no_at);
                self.insts[jump as usize] = Inst::Jmp(end);
            }
        }
        Ok(())
    }

    fn look(&mut self, body: &Node, behind: bool, negative: bool) -> Result<(), Error> {
        let (min, max) = if behind {
            // Alternatives of different lengths are tried apart, each only
            // at the starts it can have, not at every start any of them
            // could:
            // - as look-behinds of their own, tried in order: when their
            //   lengths are fixed (Oniguruma's own
            //   `divide_look_behind_alternatives`), and otherwise where
            //   that's the same: a negative look-behind, or one without
            //   groups (which alternative sets them could differ);
            // - else by length ([`Compiler::behind_by_length`]), which
            //   keeps the order they're tried in, and what they capture.
            // Beyond fixed lengths, only while the lengths are known and
            // few (by length, an alternative is copied for each).
            if let Node::Alt(alts) = body {
                let lens: Vec<(u32, Option<u32>)> =
                    alts.iter().map(|a| a.char_lengths(self.groups)).collect();
                let fixed = lens.iter().all(|&(lo, hi)| hi == Some(lo));
                let bounded = lens.iter().all(|&(_, hi)| hi.is_some())
                    && lens
                        .iter()
                        .map(|&(lo, hi)| hi.unwrap_or(lo) - lo + 1)
                        .sum::<u32>()
                        <= 64;
                let divisible = fixed || (bounded && (negative || !has_group(body)));
                let differ = lens.iter().any(|l| *l != lens[0]);
                if bounded && differ && !divisible {
                    return self.behind_by_length(alts, &lens);
                }
                if divisible && differ {
                    let looks = alts
                        .iter()
                        .map(|a| Node::Look {
                            node: Box::new(a.clone()),
                            behind: true,
                            negative,
                        })
                        .collect();
                    return self.node(&if negative {
                        Node::Concat(looks)
                    } else {
                        Node::Alt(looks)
                    });
                }
            }
            let (lo, hi) = body.char_lengths(self.groups);
            (lo, hi.unwrap_or(INFINITE))
        } else {
            (0, 0)
        };
        let start = self.emit(Inst::LookStart {
            behind,
            negative,
            min,
            max,
            next: 0,
        });
        self.node(body)?;
        self.emit(Inst::LookEnd);
        let next = self.pc();
        self.insts[start as usize] = Inst::LookStart {
            behind,
            negative,
            min,
            max,
            next,
        };
        Ok(())
    }

    /// A look-behind whose alternatives have different lengths, and
    /// groups: as an atomic alternation of look-behinds of one length each,
    /// nearest first, each of the alternatives that can be that long, in
    /// order. That's the order one look-behind tries them in (each start
    /// nearest first, then its alternatives), so the first to match, and
    /// what it captures, are the same; atomic, as a look-behind is never
    /// tried again. Each start skips the alternatives that can't reach
    /// where the look-behind stands.
    fn behind_by_length(
        &mut self,
        alts: &[Node],
        lens: &[(u32, Option<u32>)],
    ) -> Result<(), Error> {
        let min = lens.iter().map(|l| l.0).min().unwrap_or(0);
        let max = lens.iter().filter_map(|l| l.1).max().unwrap_or(0);
        let looks: Vec<(u32, Node)> = (min..=max)
            .filter_map(|l| {
                let mut these: Vec<Node> = alts
                    .iter()
                    .zip(lens)
                    .filter(|&(_, &(lo, hi))| lo <= l && hi.is_some_and(|h| l <= h))
                    .map(|(a, _)| a.clone())
                    .collect();
                match these.len() {
                    0 => None,
                    1 => these.pop().map(|a| (l, a)),
                    _ => Some((l, Node::Alt(these))),
                }
            })
            .collect();
        self.emit(Inst::AtomicStart);
        let mut jumps = Vec::new();
        for (k, (l, body)) in looks.iter().enumerate() {
            let split = (k + 1 < looks.len()).then(|| self.emit(Inst::Split(0, 0)));
            let start = self.emit(Inst::LookStart {
                behind: true,
                negative: false,
                min: *l,
                max: *l,
                next: 0,
            });
            self.node(body)?;
            self.emit(Inst::LookEnd);
            let next = self.pc();
            self.insts[start as usize] = Inst::LookStart {
                behind: true,
                negative: false,
                min: *l,
                max: *l,
                next,
            };
            if let Some(split) = split {
                jumps.push(self.emit(Inst::Jmp(0)));
                self.insts[split as usize] = Inst::Split(split + 1, self.pc());
            }
        }
        let end = self.pc();
        for j in jumps {
            self.insts[j as usize] = Inst::Jmp(end);
        }
        self.emit(Inst::AtomicEnd);
        Ok(())
    }

    fn repeat(&mut self, node: &Node, min: u32, max: u32, greedy: bool) -> Result<(), Error> {
        if max == 0 {
            return Ok(());
        }
        if greedy && self.run(node, min, max) {
            return Ok(());
        }
        // The body is followed by itself or by what follows the repeat.
        let outer = self.follow.take();
        let r = self.repeat_body(node, min, max, greedy);
        self.follow = outer;
        r
    }

    fn repeat_body(&mut self, node: &Node, min: u32, max: u32, greedy: bool) -> Result<(), Error> {
        let can_be_empty = node.char_lengths(self.groups).0 == 0;
        // Small enough: write the copies out.
        let size = self.size_of(node);
        let copies = if max == INFINITE {
            min as usize + 1
        } else {
            max as usize
        };
        if size.saturating_mul(copies) <= EXPAND_LIMIT
            || (min <= 1 && (max == INFINITE || max <= 1))
        {
            for _ in 0..min {
                self.node(node)?;
            }
            if max == INFINITE {
                self.star(node, greedy, can_be_empty)?;
            } else {
                // Nested optionals: (x(x(x)?)?)?
                let mut exits = Vec::new();
                for _ in min..max {
                    let split = self.emit(Inst::Split(0, 0));
                    exits.push(split);
                    self.node(node)?;
                }
                let end = self.pc();
                for s in exits {
                    self.insts[s as usize] = if greedy {
                        Inst::Split(s + 1, end)
                    } else {
                        Inst::Split(end, s + 1)
                    };
                }
            }
            return Ok(());
        }
        // A counter.
        let counter = self.counters as u32;
        self.counters += 1;
        self.emit(Inst::CountInit(counter));
        let looped = self.emit(Inst::CountLoop {
            counter,
            min,
            max,
            greedy,
            body: 0,
            exit: 0,
        });
        let body = self.pc();
        let empty = if can_be_empty {
            let e = self.empties as u32;
            self.empties += 1;
            self.emit(Inst::EmptyStart(e));
            Some(e)
        } else {
            None
        };
        self.node(node)?;
        let empty_end = empty.map(|e| self.emit(Inst::EmptyEnd(e, 0)));
        self.emit(Inst::CountInc(counter));
        self.emit(Inst::Jmp(looped));
        let exit = self.pc();
        self.insts[looped as usize] = Inst::CountLoop {
            counter,
            min,
            max,
            greedy,
            body,
            exit,
        };
        if let (Some(e), Some(at)) = (empty, empty_end) {
            // An empty iteration counts, then the loop ends if the
            // minimum is met: go to the increment and on.
            self.insts[at as usize] = Inst::EmptyEnd(e, exit);
        }
        Ok(())
    }

    /// `x*` (or `x*?`).
    fn star(&mut self, node: &Node, greedy: bool, can_be_empty: bool) -> Result<(), Error> {
        let split = self.emit(Inst::Split(0, 0));
        let body = self.pc();
        let empty = if can_be_empty {
            let e = self.empties as u32;
            self.empties += 1;
            self.emit(Inst::EmptyStart(e));
            Some(e)
        } else {
            None
        };
        self.node(node)?;
        let empty_end = empty.map(|e| self.emit(Inst::EmptyEnd(e, 0)));
        self.emit(Inst::Jmp(split));
        let exit = self.pc();
        self.insts[split as usize] = if greedy {
            Inst::Split(body, exit)
        } else {
            Inst::Split(exit, body)
        };
        if let (Some(e), Some(at)) = (empty, empty_end) {
            self.insts[at as usize] = Inst::EmptyEnd(e, exit);
        }
        Ok(())
    }

    /// Roughly how many instructions a node compiles to.
    fn size_of(&self, node: &Node) -> usize {
        match node {
            Node::Concat(v) | Node::Alt(v) => v.iter().map(|n| self.size_of(n) + 2).sum(),
            Node::Group(_, n) | Node::Atomic(n) => self.size_of(n) + 2,
            Node::Look { node, .. } => self.size_of(node) + 2,
            Node::Repeat { node, min, max, .. } => {
                let copies = if *max == INFINITE {
                    *min as usize + 1
                } else {
                    *max as usize
                };
                self.size_of(node).saturating_mul(copies.max(1)) + 3
            }
            Node::Cond { cond, yes, no } => {
                let c = match cond {
                    Cond::Expr(n) => self.size_of(n),
                    Cond::Groups(_) => 1,
                };
                c + self.size_of(yes) + self.size_of(no) + 4
            }
            _ => 1,
        }
    }
}

/// A literal that matches at least one character.
/// For an alternation worth dispatching on its first byte, the
/// alternatives that can start with each byte, in order: when none can
/// match empty (there'd be no byte to go by), and they're all literals or
/// the byte narrows them down, to half on average or fewer.
fn dispatch(v: &[Node]) -> Option<Vec<Vec<u32>>> {
    let mut by_byte = vec![Vec::new(); 256];
    for (i, n) in v.iter().enumerate() {
        let mut starts = [false; 256];
        if first(n, &mut starts) {
            return None;
        }
        for (b, s) in starts.iter().enumerate() {
            if *s {
                by_byte[b].push(i as u32);
            }
        }
    }
    if v.iter().all(is_literal) {
        return Some(by_byte);
    }
    let (bytes, candidates) = by_byte
        .iter()
        .filter(|c| !c.is_empty())
        .fold((0, 0), |(b, c), l| (b + 1, c + l.len()));
    (candidates * 2 <= bytes * v.len()).then_some(by_byte)
}

fn is_literal(node: &Node) -> bool {
    matches!(node, Node::Literal(c) | Node::LiteralFold(c) if !c.is_empty())
}

/// Whether `node` has a capturing group.
fn has_group(node: &Node) -> bool {
    match node {
        Node::Group(..) => true,
        Node::Concat(v) | Node::Alt(v) => v.iter().any(has_group),
        Node::Atomic(n) => has_group(n),
        Node::Repeat { node, .. } | Node::Look { node, .. } => has_group(node),
        Node::Cond { cond, yes, no } => {
            matches!(cond, Cond::Expr(c) if has_group(c)) || has_group(yes) || has_group(no)
        }
        _ => false,
    }
}

fn has_call(node: &Node) -> bool {
    match node {
        Node::Call(_) => true,
        Node::Concat(v) | Node::Alt(v) => v.iter().any(has_call),
        Node::Group(_, n) | Node::Atomic(n) => has_call(n),
        Node::Repeat { node, .. } | Node::Look { node, .. } => has_call(node),
        Node::Cond { cond, yes, no } => {
            matches!(cond, Cond::Expr(c) if has_call(c)) || has_call(yes) || has_call(no)
        }
        _ => false,
    }
}

fn mark_called(node: &Node, called: &mut [bool]) {
    match node {
        Node::Call(g) => {
            if let Some(c) = called.get_mut(*g) {
                *c = true;
            }
        }
        Node::Concat(v) | Node::Alt(v) => v.iter().for_each(|n| mark_called(n, called)),
        Node::Group(_, n) | Node::Atomic(n) => mark_called(n, called),
        Node::Repeat { node, .. } | Node::Look { node, .. } => mark_called(node, called),
        Node::Cond { cond, yes, no } => {
            if let Cond::Expr(c) = cond {
                mark_called(c, called);
            }
            mark_called(yes, called);
            mark_called(no, called);
        }
        _ => {}
    }
}

/// Whether `node` can reach a call of group `target` before matching any
/// character (so the recursion never ends).
fn calls_before_consuming(
    node: &Node,
    target: usize,
    parsed: &Parsed,
    seen: &mut Vec<bool>,
) -> bool {
    walk_first(node, target, parsed, seen).0
}

/// (reaches a call of `target` first, can match empty).
fn walk_first(node: &Node, target: usize, parsed: &Parsed, seen: &mut Vec<bool>) -> (bool, bool) {
    match node {
        Node::Call(g) => {
            if *g == target {
                return (true, false);
            }
            if seen.get(*g).copied().unwrap_or(true) {
                return (false, false);
            }
            seen[*g] = true;
            let r = match parsed.groups.get(*g) {
                Some(Some(n)) => walk_first(n, target, parsed, seen),
                _ => (false, false),
            };
            seen[*g] = false;
            r
        }
        Node::Concat(v) => {
            for n in v {
                let (hit, empty) = walk_first(n, target, parsed, seen);
                if hit {
                    return (true, false);
                }
                if !empty {
                    return (false, false);
                }
            }
            (false, true)
        }
        Node::Alt(v) => {
            let mut any_empty = false;
            for n in v {
                let (hit, empty) = walk_first(n, target, parsed, seen);
                if hit {
                    return (true, false);
                }
                any_empty |= empty;
            }
            (false, any_empty)
        }
        Node::Group(_, n) | Node::Atomic(n) => walk_first(n, target, parsed, seen),
        Node::Repeat { max: 0, .. } => (false, true),
        Node::Repeat { node, min, .. } => {
            let (hit, empty) = walk_first(node, target, parsed, seen);
            (hit, empty || *min == 0)
        }
        Node::Cond { cond, yes, no } => {
            if let Cond::Expr(c) = cond {
                let (hit, empty) = walk_first(c, target, parsed, seen);
                if hit {
                    return (true, false);
                }
                if !empty {
                    let (h2, e2) = walk_first(no, target, parsed, seen);
                    return (h2, e2);
                }
            }
            let (h1, e1) = walk_first(yes, target, parsed, seen);
            let (h2, e2) = walk_first(no, target, parsed, seen);
            (h1 || h2, e1 || e2)
        }
        Node::Empty | Node::Assert(_) | Node::Keep | Node::Look { .. } => (false, true),
        Node::Backref { .. } => (false, true),
        _ => (false, false),
    }
}

/// Whether every match starts at a `\b`, checked before anything is
/// matched (among the zero-width items a match starts with): whether
/// it's the ASCII one.
fn leading_boundary(node: &Node) -> Option<bool> {
    match node {
        Node::Assert(Assert::WordBoundary {
            negated: false,
            ascii,
        }) => Some(*ascii),
        Node::Concat(v) => {
            for n in v {
                if let Some(b) = leading_boundary(n) {
                    return Some(b);
                }
                if !matches!(n, Node::Assert(_) | Node::Look { .. } | Node::Empty) {
                    return None;
                }
            }
            None
        }
        Node::Group(_, n) | Node::Atomic(n) => leading_boundary(n),
        Node::Alt(v) => {
            let first = leading_boundary(v.first()?)?;
            v.iter()
                .all(|n| leading_boundary(n) == Some(first))
                .then_some(first)
        }
        _ => None,
    }
}

/// Whether every match must start where the search starts, or at the
/// text's start.
fn anchor_of(node: &Node) -> Anchor {
    match node {
        Node::Assert(Assert::SearchStart) => Anchor::SearchStart,
        Node::Assert(Assert::TextStart) => Anchor::TextStart,
        Node::Assert(Assert::LineStart) => Anchor::LineStart,
        Node::Concat(v) => match v.first() {
            Some(n) => anchor_of(n),
            None => Anchor::None,
        },
        Node::Group(_, n) | Node::Atomic(n) => anchor_of(n),
        Node::Alt(v) => {
            let first = v.first().map_or(Anchor::None, anchor_of);
            if v.iter().all(|n| anchor_of(n) == first) {
                first
            } else {
                Anchor::None
            }
        }
        _ => Anchor::None,
    }
}

/// What must come just before a match of `node`, if each way to start
/// says: the look-behinds it begins with, or `^`.
fn before_of(node: &Node) -> Option<Before> {
    match node {
        Node::Assert(Assert::LineStart) => Some(Before::line()),
        Node::Look {
            node: body,
            behind: true,
            negative: false,
        } => ends_of(body),
        Node::Look {
            node: body,
            behind: true,
            negative: true,
        } => not_after(body),
        Node::Alt(v) => v
            .iter()
            .try_fold(Before::new(), |all, n| Some(all.add(before_of(n)?))),
        Node::Group(_, n) | Node::Atomic(n) => before_of(n),
        // What each node it begins with that matches nothing says, and the
        // first other: all hold at the same place.
        Node::Concat(v) => {
            let mut out: Option<Before> = None;
            for n in v {
                if let Some(b) = before_of(n) {
                    out = Some(match out {
                        Some(o) => o.meet(b),
                        None => b,
                    });
                }
                if !zero_width(n) {
                    break;
                }
            }
            out
        }
        _ => None,
    }
}

/// Whether `node` always matches nothing (an assertion).
fn zero_width(node: &Node) -> bool {
    match node {
        Node::Look { .. } | Node::Assert(_) => true,
        Node::Group(_, n) | Node::Atomic(n) => zero_width(n),
        Node::Alt(v) | Node::Concat(v) => v.iter().all(zero_width),
        _ => false,
    }
}

/// What a negative look-behind of `body` lets come just before, if
/// `body` is one character: any byte but the ASCII characters it
/// matches (the last byte of another character can't be one), and
/// nothing.
fn not_after(body: &Node) -> Option<Before> {
    let mut b = Before::new();
    b.at_start = true;
    for (c, allowed) in b.bytes.iter_mut().enumerate() {
        *allowed = c >= 0x80 || !matches_ascii(body, c as u8)?;
    }
    Some(b)
}

/// Whether `node`, if one character, matches ASCII character `c`.
fn matches_ascii(node: &Node, c: u8) -> Option<bool> {
    match node {
        Node::Literal(s) if s.len() == 1 => Some(s[0] == c as char),
        // Stored folded, as ASCII letters fold to their lower case.
        Node::LiteralFold(s) if s.len() == 1 => Some(s[0] == (c as char).to_ascii_lowercase()),
        Node::Set(set) => Some(set.contains(u32::from(c))),
        Node::AnyButNewline => Some(c != b'\n'),
        Node::Any => Some(true),
        Node::Group(_, n) | Node::Atomic(n) => matches_ascii(n, c),
        Node::Alt(v) => v
            .iter()
            .try_fold(false, |any, n| Some(matches_ascii(n, c)? || any)),
        _ => None,
    }
}

/// What a match of a look-behind's `body` can end with, if each of its
/// alternatives says: its last byte, or, matching nothing, `^` or `\A`.
fn ends_of(body: &Node) -> Option<Before> {
    match body {
        Node::Alt(v) => v
            .iter()
            .try_fold(Before::new(), |all, n| Some(all.add(ends_of(n)?))),
        Node::Group(_, n) | Node::Atomic(n) => ends_of(n),
        Node::Assert(Assert::LineStart) => Some(Before::line()),
        Node::Assert(Assert::TextStart) => {
            let mut b = Before::new();
            b.at_start = true;
            Some(b)
        }
        _ => {
            let mut b = Before::new();
            (!last(body, &mut b.bytes)).then_some(b)
        }
    }
}

/// Adds the bytes `node` can end with (the last byte of its last
/// character); returns whether it can match empty. Conservative: when
/// unsure, every byte.
fn last(node: &Node, out: &mut [bool; 256]) -> bool {
    let all = |out: &mut [bool; 256]| out.iter_mut().for_each(|b| *b = true);
    match node {
        Node::Empty | Node::Keep | Node::Assert(_) | Node::Look { .. } => true,
        Node::Literal(s) => match s.last() {
            Some(c) => {
                let mut b = [0u8; 4];
                let bytes = c.encode_utf8(&mut b).as_bytes();
                out[bytes[bytes.len() - 1] as usize] = true;
                false
            }
            None => true,
        },
        // Folded, a character can be matched by others, or by several
        // (`ß` by `ss`): only ASCII ones without case are certain.
        Node::LiteralFold(s) => match s.last() {
            Some(c) if c.is_ascii() && !c.is_ascii_alphabetic() => {
                out[*c as usize] = true;
                false
            }
            Some(_) => {
                all(out);
                false
            }
            None => true,
        },
        Node::Set(set) => {
            for &(a, b) in set.ranges() {
                for c in a..=b.min(0x7F) {
                    out[c as usize] = true;
                }
                // Any character of several bytes ends with a continuation
                // byte.
                if b >= 0x80 {
                    out[0x80..=0xBF].iter_mut().for_each(|x| *x = true);
                }
            }
            false
        }
        Node::AnyButNewline | Node::Any => {
            all(out);
            false
        }
        Node::Concat(v) => {
            for n in v.iter().rev() {
                if !last(n, out) {
                    return false;
                }
            }
            true
        }
        Node::Alt(v) => {
            let mut empty = false;
            for n in v {
                empty |= last(n, out);
            }
            empty
        }
        Node::Group(_, n) | Node::Atomic(n) => last(n, out),
        Node::Repeat { node, min, .. } => {
            let empty = last(node, out);
            empty || *min == 0
        }
        Node::Cond { .. } | Node::Backref { .. } | Node::Call(_) => {
            all(out);
            true
        }
    }
}

/// Where a match of `node` can start, if each way to start says: an
/// anchor (`^`, `\G`, `\A`) or what it matches first.
fn starts_of(node: &Node) -> Option<Starts> {
    let anchored = |set: fn(&mut Starts)| {
        let mut s = Starts::default();
        set(&mut s);
        Some(s)
    };
    match anchor_of(node) {
        Anchor::LineStart => return anchored(|s| s.line = true),
        Anchor::SearchStart => return anchored(|s| s.search = true),
        Anchor::TextStart => return anchored(|s| s.text = true),
        Anchor::None => {}
    }
    match node {
        Node::Alt(v) => v
            .iter()
            .try_fold(Starts::default(), |all, n| Some(all.add(starts_of(n)?))),
        Node::Group(_, n) | Node::Atomic(n) => starts_of(n),
        // A sequence starts as its first part, if that says.
        Node::Concat(v) => v.first().and_then(starts_of).or_else(|| first_of(node)),
        _ => first_of(node),
    }
}

/// Where a match of `node` can start by what it matches first, if it
/// can't match empty.
fn first_of(node: &Node) -> Option<Starts> {
    let mut s = Starts::default();
    (!first(node, &mut s.bytes)).then_some(s)
}

/// The bytes a match can start with, where they're limited: by what it
/// matches first (when it can't match empty), and by the look-aheads it
/// starts with (`(?=[a-z])...`, which hold even for an empty match).
fn first_bytes(node: &Node) -> Option<Box<[bool; 256]>> {
    let mut set = Box::new([false; 256]);
    let consumed = !first(node, &mut set);
    match (consumed, ahead_bytes(node)) {
        (true, Some(ahead)) => {
            for (s, a) in set.iter_mut().zip(ahead.iter()) {
                *s &= *a;
            }
            Some(set)
        }
        (true, None) => Some(set),
        (false, Some(ahead)) => Some(ahead),
        (false, None) => None,
    }
}

/// What `node` matches first, if it can't match empty.
fn consuming_first(node: &Node) -> Option<Box<[bool; 256]>> {
    let mut set = Box::new([false; 256]);
    (!first(node, &mut set)).then_some(set)
}

/// The bytes the positive look-aheads a match starts with need where it
/// starts (only zero-width items before them), if there are any.
fn ahead_bytes(node: &Node) -> Option<Box<[bool; 256]>> {
    let both = |a: Option<Box<[bool; 256]>>, b: Option<Box<[bool; 256]>>| match (a, b) {
        (Some(mut a), Some(b)) => {
            for (x, y) in a.iter_mut().zip(b.iter()) {
                *x &= *y;
            }
            Some(a)
        }
        (a, b) => a.or(b),
    };
    match node {
        Node::Look {
            node,
            behind: false,
            negative: false,
        } => consuming_first(node),
        Node::Group(_, n) | Node::Atomic(n) => ahead_bytes(n),
        Node::Concat(v) => {
            let mut acc = None;
            for n in v {
                match n {
                    Node::Look {
                        behind: false,
                        negative: false,
                        ..
                    } => acc = both(acc, ahead_bytes(n)),
                    Node::Look { .. } | Node::Assert(_) | Node::Keep | Node::Empty => {}
                    // Starting where the match starts, then perhaps
                    // consuming: what it needs, and no further.
                    Node::Group(..) | Node::Atomic(_) => {
                        acc = both(acc, ahead_bytes(n));
                        break;
                    }
                    _ => break,
                }
            }
            acc
        }
        // Each branch must need something; the match needs one of them.
        Node::Alt(v) => {
            let mut out = Box::new([false; 256]);
            for n in v {
                let b = ahead_bytes(n)?;
                for (o, x) in out.iter_mut().zip(b.iter()) {
                    *o |= *x;
                }
            }
            Some(out)
        }
        _ => None,
    }
}

/// Whether compiling `node` can use what follows it: a greedy repeat of
/// one character (an [`Inst::Run`]) decides from it whether to give back,
/// and sequences, alternatives, groups and conditions pass it on.
/// Repeats of anything else, and look-arounds, compile their bodies
/// without it; called groups are compiled on their own. (Saying yes where
/// it isn't used only costs time.)
fn uses_follow(node: &Node) -> bool {
    match node {
        Node::Repeat { node, .. } => matches!(
            **node,
            Node::Set(_) | Node::Literal(_) | Node::AnyButNewline | Node::Any
        ),
        Node::Concat(v) | Node::Alt(v) => v.iter().any(uses_follow),
        Node::Group(_, n) | Node::Atomic(n) => uses_follow(n),
        Node::Cond { yes, no, .. } => uses_follow(yes) || uses_follow(no),
        _ => false,
    }
}

/// Adds the bytes `node` can start with; returns whether it can match
/// empty (so what follows can start the match too). Conservative: when
/// unsure, every byte.
fn first(node: &Node, out: &mut [bool; 256]) -> bool {
    match node {
        Node::Empty | Node::Keep => true,
        Node::Assert(_) | Node::Look { .. } => true,
        Node::Literal(s) => match s.first() {
            Some(c) => {
                let mut b = [0u8; 4];
                out[c.encode_utf8(&mut b).as_bytes()[0] as usize] = true;
                false
            }
            None => true,
        },
        Node::LiteralFold(s) => match s.first() {
            Some(&c) => {
                super::charset::fold_starters(c as u32).first_bytes(out);
                false
            }
            None => true,
        },
        Node::Set(set) => {
            set.first_bytes(out);
            false
        }
        Node::AnyButNewline | Node::Any => {
            out.iter_mut().for_each(|b| *b = true);
            false
        }
        Node::Concat(v) => {
            for n in v {
                if !first(n, out) {
                    return false;
                }
            }
            true
        }
        Node::Alt(v) => {
            let mut empty = false;
            for n in v {
                empty |= first(n, out);
            }
            empty
        }
        Node::Group(_, n) | Node::Atomic(n) => first(n, out),
        Node::Repeat { node, min, .. } => {
            let empty = first(node, out);
            empty || *min == 0
        }
        Node::Cond { cond, yes, no } => {
            let c = match cond {
                Cond::Expr(c) => first(c, out),
                Cond::Groups(_) => true,
            };
            let a = c && first(yes, out);
            let b = first(no, out);
            a || b
        }
        // Unknown: anything.
        Node::Backref { .. } | Node::Call(_) => {
            out.iter_mut().for_each(|b| *b = true);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse::{Flags, parse};
    use super::compile;
    use std::cell::Cell;

    thread_local! {
        /// Compile with what follows every node of a sequence worked out.
        pub(super) static EVERY_FOLLOW: Cell<bool> = const { Cell::new(false) };
    }

    /// Working out what follows only the nodes that can use it changes no
    /// program: every pattern of the built-in grammars, either case.
    #[test]
    fn follows_only_where_used() {
        let mut sources = std::collections::BTreeSet::new();
        for g in crate::textmate::builtin_grammars() {
            let raw = crate::textmate::RawGrammar::from_json(g.json).unwrap();
            for r in &raw.rules {
                for s in [&r.match_, &r.begin, &r.end, &r.while_]
                    .into_iter()
                    .flatten()
                {
                    sources.insert(s.clone());
                }
            }
        }
        let program = |source: &str, ignore_case: bool, every: bool| {
            EVERY_FOLLOW.set(every);
            let flags = Flags {
                ignore_case,
                ..Flags::default()
            };
            let p = parse(source, flags, true).map(|p| format!("{:?}", compile(&p)));
            EVERY_FOLLOW.set(false);
            p
        };
        for source in &sources {
            for ignore_case in [false, true] {
                assert_eq!(
                    program(source, ignore_case, false),
                    program(source, ignore_case, true),
                    "{source}"
                );
            }
        }
    }
}

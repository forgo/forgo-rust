//! What a pattern means: the parser's output, the compiler's input.

use super::charset::CharSet;

/// Repeats without an upper bound.
pub(crate) const INFINITE: u32 = u32::MAX;

#[derive(Clone, Debug)]
pub(crate) enum Node {
    Empty,
    /// Characters, matched exactly.
    Literal(Vec<char>),
    /// Characters matched ignoring case: each stored folded.
    LiteralFold(Vec<char>),
    /// One character in the set.
    Set(Box<CharSet>),
    /// One character but `\n` (`.`, `\N`).
    AnyButNewline,
    /// Any one character (`.` with `(?m)`, `\O`).
    Any,
    Assert(Assert),
    /// `\K`: the match starts here.
    Keep,
    Concat(Vec<Node>),
    Alt(Vec<Node>),
    /// A capture group, numbered from 1.
    Group(usize, Box<Node>),
    Repeat {
        node: Box<Node>,
        min: u32,
        /// `INFINITE` for no bound.
        max: u32,
        greedy: bool,
    },
    /// `(?>...)`, and possessive repeats: no backtracking into it.
    Atomic(Box<Node>),
    Look {
        node: Box<Node>,
        behind: bool,
        negative: bool,
    },
    /// `\1`, `\k<name>`: the text a group matched (any of several groups
    /// for a name defined more than once, the last first).
    Backref {
        groups: Vec<usize>,
        fold: bool,
    },
    /// `\g<name>`: the group's pattern, matched here (0: the whole
    /// pattern).
    Call(usize),
    /// `(?(cond)yes|no)`: `yes` if the condition holds, else `no`.
    Cond {
        cond: Cond,
        yes: Box<Node>,
        no: Box<Node>,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum Cond {
    /// A group of these has matched.
    Groups(Vec<usize>),
    /// This matches here (and is consumed, atomically).
    Expr(Box<Node>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Assert {
    /// `^`: the start of the text or after `\n`.
    LineStart,
    /// `$`: the end of the text or before `\n`.
    LineEnd,
    /// `\A`.
    TextStart,
    /// `\z`.
    TextEnd,
    /// `\Z`: the end, or before a `\n` at the end.
    TextEndNewline,
    /// `\G`: where the search started.
    SearchStart,
    /// `\b` (`negated`: `\B`); `ascii`: ASCII word characters only.
    WordBoundary { negated: bool, ascii: bool },
}

impl Node {
    /// The shortest and longest lengths in characters it can match (the
    /// longest `None` without a bound); for look-behind.
    pub(crate) fn char_lengths(&self, groups: &[Option<Node>]) -> (u32, Option<u32>) {
        self.lengths(groups, 0)
    }

    fn lengths(&self, groups: &[Option<Node>], depth: u32) -> (u32, Option<u32>) {
        if depth > 64 {
            return (0, None);
        }
        let add = |a: Option<u32>, b: Option<u32>| match (a, b) {
            (Some(a), Some(b)) => a.checked_add(b),
            _ => None,
        };
        match self {
            Node::Empty | Node::Assert(_) | Node::Keep | Node::Look { .. } => (0, Some(0)),
            Node::Literal(s) => (s.len() as u32, Some(s.len() as u32)),
            // A text character can fold to up to three.
            Node::LiteralFold(s) => (s.len().div_ceil(3) as u32, Some(s.len() as u32)),
            Node::Set(_) | Node::AnyButNewline | Node::Any => (1, Some(1)),
            Node::Concat(v) => v.iter().fold((0, Some(0)), |(lo, hi), n| {
                let (a, b) = n.lengths(groups, depth + 1);
                (lo.saturating_add(a), add(hi, b))
            }),
            Node::Alt(v) => {
                let mut lo = u32::MAX;
                let mut hi = Some(0);
                for n in v {
                    let (a, b) = n.lengths(groups, depth + 1);
                    lo = lo.min(a);
                    hi = match (hi, b) {
                        (Some(x), Some(y)) => Some(x.max(y)),
                        _ => None,
                    };
                }
                (if v.is_empty() { 0 } else { lo }, hi)
            }
            Node::Group(_, n) | Node::Atomic(n) => n.lengths(groups, depth + 1),
            Node::Repeat { node, min, max, .. } => {
                let (a, b) = node.lengths(groups, depth + 1);
                let lo = a.saturating_mul(*min);
                let hi = match b {
                    Some(0) => Some(0),
                    Some(b) if *max != INFINITE => b.checked_mul(*max),
                    _ => None,
                };
                (lo, hi)
            }
            Node::Backref { .. } => (0, None),
            Node::Call(g) => match groups.get(*g).and_then(|n| n.as_ref()) {
                Some(n) => n.lengths(groups, depth + 1),
                None => (0, None),
            },
            Node::Cond { cond, yes, no } => {
                let (ca, cb) = match cond {
                    Cond::Groups(_) => (0, Some(0)),
                    Cond::Expr(n) => n.lengths(groups, depth + 1),
                };
                let (a, b) = yes.lengths(groups, depth + 1);
                let (a, b) = (a.saturating_add(ca), add(b, cb));
                let (c, d) = no.lengths(groups, depth + 1);
                (
                    a.min(c),
                    match (b, d) {
                        (Some(b), Some(d)) => Some(b.max(d)),
                        _ => None,
                    },
                )
            }
        }
    }
}

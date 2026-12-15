//! Patterns in Oniguruma's syntax (`ONIG_SYNTAX_ONIGURUMA`), parsed as
//! its `regparse.c` parses them, into [`Node`]s.

use super::ast::{Assert, Cond, INFINITE, Node};
use super::charset::{CharSet, fold_full};
use super::unicode;
use super::{Error, ErrorKind};

/// Oniguruma's limit on repeat counts.
const MAX_REPEAT: u32 = 100_000;
/// Oniguruma's limit on group numbers in back references.
const MAX_BACKREF: u32 = 1000;
/// Nesting deeper than this is refused (Oniguruma's default parse depth).
const MAX_DEPTH: u32 = 4096;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Flags {
    pub(crate) ignore_case: bool,
    pub(crate) extend: bool,
    /// `(?m)`: `.` matches `\n`.
    pub(crate) dotall: bool,
    pub(crate) ascii_word: bool,
    pub(crate) ascii_digit: bool,
    pub(crate) ascii_space: bool,
    pub(crate) ascii_posix: bool,
    /// `(?I)`: ignoring case folds ASCII letters only.
    pub(crate) ascii_case: bool,
}

/// A parsed pattern.
pub(crate) struct Parsed {
    pub(crate) node: Node,
    /// Capture groups, by number (index 0: the whole pattern).
    pub(crate) groups: Vec<Option<Node>>,
    pub(crate) names: Vec<(String, Vec<usize>)>,
}

pub(crate) fn parse(pattern: &str, flags: Flags, capture_group: bool) -> Result<Parsed, Error> {
    let mut p = Parser::new(pattern, flags, true);
    let node = p.parse_top()?;
    // Oniguruma's syntax: with named groups, unnamed ones don't capture,
    // unless ONIG_OPTION_CAPTURE_GROUP (as TextMate grammars run).
    if !capture_group && !p.names.is_empty() {
        let mut q = Parser::new(pattern, flags, false);
        let node = q.parse_top()?;
        return q.finish(node);
    }
    p.finish(node)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    flags: Flags,
    /// Whether unnamed groups capture.
    unnamed_capture: bool,
    /// Groups opened so far.
    groups: usize,
    /// Each group's node, filled in when it closes.
    group_nodes: Vec<Option<Node>>,
    names: Vec<(String, Vec<usize>)>,
    /// Calls by name, resolved at the end: (name, where in `pending`).
    calls: Vec<(String, usize)>,
    /// Placeholders for calls by name: filled with group numbers.
    pending: Vec<usize>,
    depth: u32,
    /// Numbered references were used (not allowed with only named
    /// groups capturing).
    numbered_refs: bool,
    /// Something has been parsed (other than non-capturing groups
    /// opening): options for the whole pattern can't come now.
    started: bool,
}

/// Where a sequence of alternatives ends.
#[derive(Clone, Copy, PartialEq)]
enum Term {
    End,
    Paren,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, flags: Flags, unnamed_capture: bool) -> Parser<'a> {
        Parser {
            src,
            pos: 0,
            flags,
            unnamed_capture,
            groups: 0,
            group_nodes: vec![None],
            names: Vec::new(),
            calls: Vec::new(),
            pending: Vec::new(),
            depth: 0,
            numbered_refs: false,
            started: false,
        }
    }

    fn err(&self, kind: ErrorKind) -> Error {
        Error {
            kind,
            offset: self.pos,
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek2(&self) -> Option<char> {
        let mut it = self.src[self.pos..].chars();
        it.next();
        it.next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += c.len_utf8();
            true
        } else {
            false
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn parse_top(&mut self) -> Result<Node, Error> {
        let node = self.parse_alts(Term::End)?;
        if self.pos < self.src.len() {
            // A `)` with no `(`.
            return Err(self.err(ErrorKind::UnmatchedParen));
        }
        Ok(node)
    }

    fn finish(mut self, node: Node) -> Result<Parsed, Error> {
        if !self.unnamed_capture && self.numbered_refs {
            return Err(self.err(ErrorKind::NumberedRefWithNames));
        }
        // Calls by name.
        let mut node = node;
        let mut resolved = Vec::with_capacity(self.calls.len());
        for (name, _) in &self.calls {
            let Some((_, groups)) = self.names.iter().find(|(n, _)| n == name) else {
                return Err(self.err(ErrorKind::UndefinedName));
            };
            if groups.len() > 1 {
                return Err(self.err(ErrorKind::MultiplexCall));
            }
            resolved.push(groups[0]);
        }
        resolve_calls(&mut node, &resolved);
        for g in self.group_nodes.iter_mut().flatten() {
            resolve_calls(g, &resolved);
        }
        let groups = self.groups;
        let mut group_nodes = self.group_nodes;
        // Groups' patterns are needed by calls (and their lengths): kept
        // only when there are calls.
        if has_call(&node) {
            collect_groups(&node, &mut group_nodes);
            group_nodes[0] = Some(node.clone());
        }
        // Calls to groups that don't exist.
        let mut bad = false;
        check_calls(&node, groups, &mut bad);
        if bad {
            return Err(Error {
                kind: ErrorKind::UndefinedGroup,
                offset: 0,
            });
        }
        Ok(Parsed {
            node,
            groups: group_nodes,
            names: self.names,
        })
    }

    /// Alternatives, until `term`.
    fn parse_alts(&mut self, term: Term) -> Result<Node, Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.err(ErrorKind::TooDeep));
        }
        let mut alts = vec![self.parse_branch(term)?];
        while self.eat('|') {
            alts.push(self.parse_branch(term)?);
        }
        match term {
            Term::Paren => {
                if !self.eat(')') {
                    return Err(self.err(ErrorKind::MissingParen));
                }
            }
            Term::End => {}
        }
        self.depth -= 1;
        Ok(if alts.len() == 1 {
            alts.pop().unwrap_or(Node::Empty)
        } else {
            Node::Alt(alts)
        })
    }

    /// One alternative: quantified atoms until `|`, `)` or the end.
    fn parse_branch(&mut self, term: Term) -> Result<Node, Error> {
        let mut seq: Vec<Node> = Vec::new();
        loop {
            self.skip_extended();
            match self.peek() {
                None => break,
                Some('|') => break,
                Some(')') => {
                    if term == Term::End {
                        return Err(self.err(ErrorKind::UnmatchedParen));
                    }
                    break;
                }
                _ => {}
            }
            if self.at_quantifier() {
                return Err(self.err(ErrorKind::NothingToRepeat));
            }
            let atom = self.parse_atom()?;
            match atom {
                Atom::Node(node) => {
                    let node = self.parse_quantifiers(node)?;
                    seq.push(node);
                }
                Atom::Anchor(node) => {
                    self.skip_extended();
                    if self.at_quantifier() {
                        return Err(self.err(ErrorKind::InvalidRepeatTarget));
                    }
                    seq.push(node);
                }
                Atom::Options(node) => {
                    // `(?i)` took the rest of the group, alternatives and
                    // all.
                    seq.push(node);
                    break;
                }
                Atom::Nothing => {}
            }
        }
        Ok(match seq.len() {
            0 => Node::Empty,
            1 => seq.pop().unwrap_or(Node::Empty),
            _ => concat(seq),
        })
    }

    /// Skips white space and comments in extended mode.
    fn skip_extended(&mut self) {
        if !self.flags.extend {
            return;
        }
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\n' | '\r' | '\x0c') => {
                    self.pos += 1;
                }
                Some('#') => {
                    while let Some(c) = self.next() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
    }

    fn at_quantifier(&self) -> bool {
        match self.peek() {
            Some('*' | '+' | '?') => true,
            Some('{') => interval(self.rest()).is_some(),
            _ => false,
        }
    }

    /// Quantifiers after an atom, as many as follow (`a**` is allowed).
    fn parse_quantifiers(&mut self, mut node: Node) -> Result<Node, Error> {
        loop {
            self.skip_extended();
            let (min, max, fixed) = match self.peek() {
                Some('*') => {
                    self.pos += 1;
                    (0, INFINITE, false)
                }
                Some('+') => {
                    self.pos += 1;
                    (1, INFINITE, false)
                }
                Some('?') => {
                    self.pos += 1;
                    (0, 1, false)
                }
                Some('{') => match interval(self.rest()) {
                    Some(Ok((min, max, len, possessive_swap))) => {
                        self.pos += len;
                        if possessive_swap {
                            // `{n,m}` with n > m: possessive {m,n}.
                            node = repeat(node, max, min, true)?;
                            node = Node::Atomic(Box::new(node));
                            continue;
                        }
                        let has_comma = self.src[..self.pos]
                            .rsplit('{')
                            .next()
                            .is_some_and(|q| q.contains(','));
                        (min, max, !has_comma)
                    }
                    Some(Err(kind)) => return Err(self.err(kind)),
                    None => break,
                },
                _ => break,
            };
            let mut greedy = true;
            let mut possessive = false;
            if fixed {
                // `{n}` is greedy only: a `?` after it is another quantifier.
                // `{n}+` is one or more of it, too.
            } else if self.peek() == Some('?') {
                self.pos += 1;
                greedy = false;
            } else if self.peek() == Some('+') && !self.src[..self.pos].ends_with('}') {
                self.pos += 1;
                possessive = true;
            }
            node = repeat(node, min, max, greedy)?;
            if possessive {
                node = Node::Atomic(Box::new(node));
            }
        }
        Ok(node)
    }

    fn parse_atom(&mut self) -> Result<Atom, Error> {
        let Some(c) = self.next() else {
            return Ok(Atom::Nothing);
        };
        if c != '(' {
            self.started = true;
        }
        let f = self.flags;
        Ok(match c {
            '\\' => return self.parse_escape(),
            '.' => Atom::Node(if f.dotall {
                Node::Any
            } else {
                Node::AnyButNewline
            }),
            '^' => Atom::Anchor(Node::Assert(Assert::LineStart)),
            '$' => Atom::Anchor(Node::Assert(Assert::LineEnd)),
            '[' => {
                let set = self.parse_class()?;
                Atom::Node(settled_set(set))
            }
            '(' => return self.parse_group(),
            c => Atom::Node(self.char_node(c)),
        })
    }

    /// One character, as the flags say to match it: ignoring case, as
    /// its full case folding (`ß` as `ss`).
    fn char_node(&self, c: char) -> Node {
        if self.flags.ignore_case && self.flags.ascii_case {
            if c.is_ascii_alphabetic() {
                return settled_set(CharSet::from_ranges([
                    (c.to_ascii_lowercase() as u32, c.to_ascii_lowercase() as u32),
                    (c.to_ascii_uppercase() as u32, c.to_ascii_uppercase() as u32),
                ]));
            }
            return Node::Literal(vec![c]);
        }
        if self.flags.ignore_case {
            let (seq, n) = fold_full(c as u32);
            let chars: Vec<char> = seq[..n].iter().filter_map(|&x| char::from_u32(x)).collect();
            return Node::LiteralFold(chars);
        }
        Node::Literal(vec![c])
    }

    /// A set, as the flags say (case variants added, then negated).
    fn set_node(&self, mut set: CharSet, negated: bool) -> Node {
        self.case_close(&mut set);
        if negated {
            set.negate();
        }
        settled_set(set)
    }

    fn parse_escape(&mut self) -> Result<Atom, Error> {
        let Some(c) = self.next() else {
            return Err(self.err(ErrorKind::EndAtEscape));
        };
        let f = self.flags;
        let anchor = |a| Ok(Atom::Anchor(Node::Assert(a)));
        match c {
            'w' | 'W' | 'd' | 'D' | 's' | 'S' | 'h' | 'H' => {
                // Closed under case already; an ASCII-only one must stay
                // ASCII.
                let mut set = self.char_type(c.to_ascii_lowercase());
                if c.is_ascii_uppercase() {
                    set.negate();
                }
                Ok(Atom::Node(settled_set(set)))
            }
            'p' | 'P' if self.peek() == Some('{') => {
                let (mut set, negated, ascii) = self.parse_property(c == 'P')?;
                if ascii {
                    if negated {
                        set.negate();
                    }
                    return Ok(Atom::Node(settled_set(set)));
                }
                Ok(Atom::Node(self.set_node(set, negated)))
            }
            'b' => anchor(Assert::WordBoundary {
                negated: false,
                ascii: self.ascii_word_boundary(),
            }),
            'B' => anchor(Assert::WordBoundary {
                negated: true,
                ascii: self.ascii_word_boundary(),
            }),
            // (\` and \' are GNU's buffer anchors, not in this syntax:
            // they're the characters.)
            'A' => anchor(Assert::TextStart),
            'z' => anchor(Assert::TextEnd),
            'Z' => anchor(Assert::TextEndNewline),
            'G' => anchor(Assert::SearchStart),
            'K' => Ok(Atom::Anchor(Node::Keep)),
            'R' => {
                // (?>\r\n|[\n\v\f\r\x85  ])
                let set = CharSet::from_ranges([(0x0A, 0x0D), (0x85, 0x85), (0x2028, 0x2029)]);
                Ok(Atom::Node(Node::Atomic(Box::new(Node::Alt(vec![
                    Node::Literal(vec!['\r', '\n']),
                    settled_set(set),
                ])))))
            }
            'N' => Ok(Atom::Node(Node::AnyButNewline)),
            'O' => Ok(Atom::Node(Node::Any)),
            'X' | 'y' | 'Y' => Err(self.err(ErrorKind::Unsupported)),
            'k' if matches!(self.peek(), Some('<' | '\'')) => self.parse_backref_name(),
            'g' if matches!(self.peek(), Some('<' | '\'')) => self.parse_call(),
            '1'..='9' => {
                let start = self.pos - 1;
                let digits = self.src[start..]
                    .bytes()
                    .take_while(u8::is_ascii_digit)
                    .count();
                let n: u32 = self.src[start..start + digits].parse().unwrap_or(u32::MAX);
                if n <= MAX_BACKREF && (n as usize <= self.groups || n <= 9) {
                    self.pos = start + digits;
                    self.numbered_refs = true;
                    return Ok(Atom::Node(Node::Backref {
                        groups: vec![n as usize],
                        fold: f.ignore_case,
                    }));
                }
                if c == '8' || c == '9' {
                    return Ok(Atom::Node(self.char_node(c)));
                }
                self.pos = start;
                let b = self.octal(3)?;
                self.crude_byte(b)
            }
            '0' => {
                let b = self.octal(2)?;
                self.crude_byte(b)
            }
            'x' if self.peek() == Some('{') => {
                let c = self.brace_code_point(16)?;
                Ok(Atom::Node(c))
            }
            'x' => {
                let b = self.hex_digits(0, 2)? as u8;
                self.crude_byte(b)
            }
            'o' if self.peek() == Some('{') => {
                let c = self.brace_code_point(8)?;
                Ok(Atom::Node(c))
            }
            'u' => {
                let v = self.hex_digits(4, 4)?;
                let c = code_point(v).ok_or_else(|| self.err(ErrorKind::InvalidCodePoint))?;
                Ok(Atom::Node(self.char_node(c)))
            }
            _ => {
                self.pos -= c.len_utf8();
                let c = self.escaped_value()?;
                Ok(Atom::Node(self.char_node(c)))
            }
        }
    }

    /// A character escape's value: control characters, `\cX`, `\C-X`, or
    /// the character itself. `self.pos` is after the backslash.
    fn escaped_value(&mut self) -> Result<char, Error> {
        let Some(c) = self.next() else {
            return Err(self.err(ErrorKind::EndAtEscape));
        };
        Ok(match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'f' => '\x0c',
            'a' => '\x07',
            'e' => '\x1b',
            'v' => '\x0b',
            'c' => self.control()?,
            'C' if self.peek() == Some('-') => {
                self.pos += 1;
                self.control()?
            }
            'M' if self.peek() == Some('-') => return Err(self.err(ErrorKind::Unsupported)),
            c => c,
        })
    }

    /// The character after `\c` or `\C-`, as a control character.
    fn control(&mut self) -> Result<char, Error> {
        let Some(c) = self.next() else {
            return Err(self.err(ErrorKind::EndAtControl));
        };
        let c = if c == '\\' { self.escaped_value()? } else { c };
        if c == '?' {
            return Ok('\x7f');
        }
        if !c.is_ascii() {
            return Err(self.err(ErrorKind::InvalidCodePoint));
        }
        Ok(char::from(c as u8 & 0x9f))
    }

    fn octal(&mut self, max: usize) -> Result<u8, Error> {
        let mut v: u32 = 0;
        let mut n = 0;
        while n < max {
            match self.peek() {
                Some(c @ '0'..='7') => {
                    v = v * 8 + (c as u32 - '0' as u32);
                    self.pos += 1;
                    n += 1;
                }
                _ => break,
            }
        }
        if v >= 256 {
            return Err(self.err(ErrorKind::TooBigNumber));
        }
        Ok(v as u8)
    }

    fn hex_digits(&mut self, min: usize, max: usize) -> Result<u32, Error> {
        let mut v: u32 = 0;
        let mut n = 0;
        while n < max {
            match self.peek().and_then(|c| c.to_digit(16)) {
                Some(d) => {
                    v = v * 16 + d;
                    self.pos += 1;
                    n += 1;
                }
                None => break,
            }
        }
        if n < min {
            return Err(self.err(ErrorKind::InvalidCodePoint));
        }
        Ok(v)
    }

    /// `\x{...}` or `\o{...}`: one code point, or several separated by
    /// spaces (a sequence of characters). `self.pos` is at `{`.
    fn brace_code_point(&mut self, base: u32) -> Result<Node, Error> {
        let chars = self.brace_code_points(base)?;
        let nodes: Vec<Node> = chars
            .into_iter()
            .filter_map(char::from_u32)
            .map(|c| self.char_node(c))
            .collect();
        Ok(if nodes.len() == 1 {
            nodes.into_iter().next().unwrap_or(Node::Empty)
        } else {
            concat(nodes)
        })
    }

    /// The code points of `\x{...}` or `\o{...}`, at `{`.
    fn brace_code_points(&mut self, base: u32) -> Result<Vec<u32>, Error> {
        self.pos += 1;
        let mut chars = Vec::new();
        let space = |c: Option<char>| matches!(c, Some(' ' | '\n' | '\t' | '\r'));
        loop {
            while space(self.peek()) && !chars.is_empty() {
                self.pos += 1;
            }
            let start = self.pos;
            let mut v: u64 = 0;
            while let Some(d) = self.peek().and_then(|c| c.to_digit(base)) {
                v = v * base as u64 + d as u64;
                self.pos += 1;
                if self.pos - start > if base == 16 { 8 } else { 11 } {
                    return Err(self.err(ErrorKind::TooLongWideChar));
                }
            }
            if self.pos == start {
                return Err(self.err(ErrorKind::InvalidCodePoint));
            }
            let c = u32::try_from(v)
                .ok()
                .and_then(code_point)
                .ok_or_else(|| self.err(ErrorKind::InvalidCodePoint))?;
            chars.push(c as u32);
            while space(self.peek()) {
                self.pos += 1;
            }
            if self.eat('}') {
                break;
            }
            if self.peek().and_then(|c| c.to_digit(base)).is_none() {
                return Err(self.err(ErrorKind::InvalidCodePoint));
            }
        }
        Ok(chars)
    }

    /// A byte written as `\xHH` or in octal: ASCII is a character; a byte
    /// over 0x7F starts a UTF-8 sequence, continued by the escapes after
    /// it.
    fn crude_byte(&mut self, b: u8) -> Result<Atom, Error> {
        if b < 0x80 {
            return Ok(Atom::Node(self.char_node(char::from(b))));
        }
        let len = match b {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => return Err(self.err(ErrorKind::InvalidWideChar)),
        };
        let mut bytes = vec![b];
        while bytes.len() < len {
            let save = self.pos;
            let next = if self.rest().starts_with("\\x") && !self.rest().starts_with("\\x{") {
                self.pos += 2;
                Some(self.hex_digits(0, 2)? as u8)
            } else if self.rest().starts_with('\\')
                && self.rest()[1..].starts_with(|c: char| c.is_digit(8))
            {
                self.pos += 1;
                Some(self.octal(3)?)
            } else {
                None
            };
            match next {
                Some(x) => bytes.push(x),
                None => {
                    self.pos = save;
                    return Err(self.err(ErrorKind::TooShortMultiByte));
                }
            }
        }
        let s = std::str::from_utf8(&bytes).map_err(|_| self.err(ErrorKind::InvalidWideChar))?;
        let c = s
            .chars()
            .next()
            .ok_or_else(|| self.err(ErrorKind::InvalidWideChar))?;
        Ok(Atom::Node(self.char_node(c)))
    }

    /// `\w`, `\d`, `\s`, `\h` (lowercase letter given), as the flags say.
    fn char_type(&self, c: char) -> CharSet {
        let index = match c {
            'w' => unicode::WORD,
            'd' => unicode::DIGIT,
            's' => unicode::SPACE,
            _ => unicode::XDIGIT,
        };
        self.posix(index)
    }

    /// A POSIX class (or `\w`, `\d`, `\s`), restricted to ASCII when the
    /// options say (Oniguruma's `OPTON_IS_ASCII_MODE_CTYPE`): `(?P)` for
    /// all, `(?W)` for word, `(?D)` for digit, `(?S)` for space.
    fn posix(&self, index: usize) -> CharSet {
        let mut set = CharSet::property(index);
        if self.ascii_mode(index) {
            set.intersect(&CharSet::from_ranges([(0, 0x7F)]));
        }
        set
    }

    /// Whether the ASCII options restrict this POSIX class.
    fn ascii_mode(&self, index: usize) -> bool {
        let f = self.flags;
        f.ascii_posix
            || (index == unicode::WORD && f.ascii_word)
            || (index == unicode::DIGIT && f.ascii_digit)
            || (index == unicode::SPACE && f.ascii_space)
    }

    /// Adds the case variants of a set, under `(?i)` (ASCII ones only under
    /// `(?I)`).
    fn case_close(&self, set: &mut CharSet) {
        set.settle();
        if !self.flags.ignore_case {
            return;
        }
        if self.flags.ascii_case {
            let ascii: Vec<(u32, u32)> =
                set.ranges().iter().filter(|r| r.0 < 128).copied().collect();
            for (a, b) in ascii {
                for c in a..=b.min(127) {
                    let ch = char::from(c as u8);
                    set.add_char(ch.to_ascii_lowercase() as u32);
                    set.add_char(ch.to_ascii_uppercase() as u32);
                }
            }
            return;
        }
        set.add_case_variants();
    }

    /// Whether `\b` uses ASCII word characters.
    fn ascii_word_boundary(&self) -> bool {
        self.flags.ascii_word || self.flags.ascii_posix
    }

    /// `\p{...}` after the `p`: the set, whether it's negated, and
    /// whether it was made ASCII-only by an option.
    fn parse_property(&mut self, mut negated: bool) -> Result<(CharSet, bool, bool), Error> {
        self.pos += 1; // '{'
        if self.eat('^') {
            negated = !negated;
        }
        let start = self.pos;
        let Some(len) = self.rest().find('}') else {
            return Err(self.err(ErrorKind::InvalidProperty));
        };
        let name = &self.src[start..start + len];
        self.pos = start + len + 1;
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '='))
        {
            return Err(self.err(ErrorKind::InvalidProperty));
        }
        let index =
            CharSet::named_index(name).ok_or_else(|| self.err(ErrorKind::InvalidProperty))?;
        let posix = POSIX_PROPERTIES.contains(&index);
        let set = if posix {
            self.posix(index)
        } else {
            CharSet::property(index)
        };
        Ok((set, negated, posix && self.ascii_mode(index)))
    }

    /// `\k<name>`, `\k<n>`, `\k<-n>`.
    fn parse_backref_name(&mut self) -> Result<Atom, Error> {
        let (name, _) = self.parse_name()?;
        let fold = self.flags.ignore_case;
        if let Some(n) = self.number_ref(&name)? {
            if n == 0 {
                return Err(self.err(ErrorKind::InvalidBackref));
            }
            self.numbered_refs = true;
            return Ok(Atom::Node(Node::Backref {
                groups: vec![n],
                fold,
            }));
        }
        if name.contains(['+', '-'])
            && valid_ref_name(
                name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '+' || c == '-'),
            )
        {
            // A recursion level (`\k<name+1>`).
            return Err(self.err(ErrorKind::Unsupported));
        }
        if !valid_ref_name(&name) {
            return Err(self.err(ErrorKind::InvalidGroupName));
        }
        let Some((_, groups)) = self.names.iter().find(|(n, _)| *n == name) else {
            return Err(self.err(ErrorKind::UndefinedName));
        };
        Ok(Atom::Node(Node::Backref {
            groups: groups.clone(),
            fold,
        }))
    }

    /// `\g<name>`, `\g<n>`, `\g<-n>`, `\g<+n>`.
    fn parse_call(&mut self) -> Result<Atom, Error> {
        let (name, _) = self.parse_name()?;
        if let Some(n) = self.number_ref(&name)? {
            if n != 0 {
                self.numbered_refs = true;
            }
            return Ok(Atom::Node(Node::Call(n)));
        }
        let slot = self.pending.len();
        self.pending.push(0);
        self.calls.push((name, slot));
        Ok(Atom::Node(Node::Call(CALL_BY_NAME + slot)))
    }

    /// A group number written in a reference: absolute or relative.
    fn number_ref(&self, name: &str) -> Result<Option<usize>, Error> {
        let (sign, digits) = match name.as_bytes().first() {
            Some(b'-') => (-1, &name[1..]),
            Some(b'+') => (1, &name[1..]),
            _ => (0, name),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            if sign != 0 {
                return Err(self.err(ErrorKind::InvalidGroupName));
            }
            return Ok(None);
        }
        let n: i64 = digits
            .parse()
            .map_err(|_| self.err(ErrorKind::TooBigNumber))?;
        let n = match sign {
            0 => n,
            1 => self.groups as i64 + n,
            _ => self.groups as i64 + 1 - n,
        };
        if n < 0 || (sign != 0 && n == 0) {
            return Err(self.err(ErrorKind::UndefinedGroup));
        }
        Ok(Some(n as usize))
    }

    /// `<name>` or `'name'`, at the opening bracket.
    fn parse_name(&mut self) -> Result<(String, char), Error> {
        let open = self.next().unwrap_or('<');
        let close = if open == '<' { '>' } else { '\'' };
        let start = self.pos;
        let Some(len) = self.rest().find(close) else {
            return Err(self.err(ErrorKind::InvalidGroupName));
        };
        let name = &self.src[start..start + len];
        self.pos = start + len + close.len_utf8();
        if name.is_empty() {
            return Err(self.err(ErrorKind::EmptyGroupName));
        }
        Ok((name.to_string(), open))
    }

    fn parse_group(&mut self) -> Result<Atom, Error> {
        if !self.eat('?') {
            self.started = true;
            return self.capture_group(None);
        }
        let Some(c) = self.next() else {
            return Err(self.err(ErrorKind::EndInGroup));
        };
        if !matches!(
            c,
            ':' | '-' | 'i' | 'm' | 's' | 'x' | 'W' | 'D' | 'S' | 'P' | 'a' | 'y' | 'I' | 'L' | 'C'
        ) {
            self.started = true;
        }
        match c {
            ':' => {
                let node = self.parse_alts(Term::Paren)?;
                self.started = true;
                Ok(Atom::Node(node))
            }
            '=' | '!' => {
                let node = self.parse_alts(Term::Paren)?;
                Ok(Atom::Anchor(Node::Look {
                    node: Box::new(node),
                    behind: false,
                    negative: c == '!',
                }))
            }
            '>' => {
                let node = self.parse_alts(Term::Paren)?;
                Ok(Atom::Node(Node::Atomic(Box::new(node))))
            }
            '~' => {
                if self.peek() == Some('|') {
                    return Err(self.err(ErrorKind::Unsupported));
                }
                // (?~X) is (?:(?!X)\O)*, as Oniguruma's absent repeater
                // behaves.
                let node = self.parse_alts(Term::Paren)?;
                Ok(Atom::Node(Node::Repeat {
                    node: Box::new(Node::Concat(vec![
                        Node::Look {
                            node: Box::new(node),
                            behind: false,
                            negative: true,
                        },
                        Node::Any,
                    ])),
                    min: 0,
                    max: INFINITE,
                    greedy: true,
                }))
            }
            '#' => {
                // A comment: up to the next unescaped `)`.
                loop {
                    match self.next() {
                        None => return Err(self.err(ErrorKind::EndInGroup)),
                        Some('\\') => {
                            self.next();
                        }
                        Some(')') => break,
                        _ => {}
                    }
                }
                Ok(Atom::Nothing)
            }
            '<' if matches!(self.peek(), Some('=' | '!')) => {
                let negative = self.next() == Some('!');
                let node = self.parse_alts(Term::Paren)?;
                Ok(Atom::Anchor(Node::Look {
                    node: Box::new(node),
                    behind: true,
                    negative,
                }))
            }
            '<' | '\'' => {
                self.pos -= 1;
                let (name, _) = self.parse_name()?;
                if !valid_group_name(&name) {
                    return Err(self.err(ErrorKind::InvalidGroupName));
                }
                self.capture_group(Some(name))
            }
            '(' => self.parse_conditional(),
            '{' => Err(self.err(ErrorKind::Unsupported)),
            '-' | 'i' | 'm' | 's' | 'x' | 'W' | 'D' | 'S' | 'P' | 'a' | 'y' | 'I' | 'L' | 'C' => {
                self.pos -= 1;
                self.parse_options()
            }
            _ => Err(self.err(ErrorKind::UndefinedGroupOption)),
        }
    }

    fn capture_group(&mut self, name: Option<String>) -> Result<Atom, Error> {
        let captures = name.is_some() || self.unnamed_capture;
        if !captures {
            let node = self.parse_alts(Term::Paren)?;
            return Ok(Atom::Node(node));
        }
        self.groups += 1;
        let n = self.groups;
        self.group_nodes.push(None);
        if let Some(name) = name {
            match self.names.iter_mut().find(|(k, _)| *k == name) {
                Some((_, v)) => v.push(n),
                None => self.names.push((name, vec![n])),
            }
        }
        let node = self.parse_alts(Term::Paren)?;
        Ok(Atom::Node(Node::Group(n, Box::new(node))))
    }

    /// `(?(cond)yes|no)`, after `(?(`. A condition starting with a digit,
    /// a sign, `<` or `'` is a group (did it match?); anything else is a
    /// pattern (does it match here?).
    fn parse_conditional(&mut self) -> Result<Atom, Error> {
        let cond = match self.peek() {
            None => return Err(self.err(ErrorKind::EndInGroup)),
            Some(c) if c.is_ascii_digit() || matches!(c, '-' | '+' | '<' | '\'') => {
                let start = self.pos;
                let Some(len) = self.rest().find(')') else {
                    return Err(self.err(ErrorKind::InvalidConditionPattern));
                };
                let mut text = &self.src[start..start + len];
                self.pos = start + len + 1;
                if (text.starts_with('<') && text.ends_with('>') && text.len() >= 2)
                    || (text.starts_with('\'') && text.ends_with('\'') && text.len() >= 2)
                {
                    text = &text[1..text.len() - 1];
                }
                // A recursion level of 0 is the group itself.
                if let Some(t) = text.strip_suffix("+0").or_else(|| text.strip_suffix("-0"))
                    && !t.is_empty()
                {
                    text = t;
                }
                let groups = match self.number_ref(text)? {
                    Some(0) => return Err(self.err(ErrorKind::InvalidBackref)),
                    Some(n) => vec![n],
                    None if !valid_ref_name(text) => {
                        return Err(self.err(ErrorKind::InvalidGroupName));
                    }
                    None => match self.names.iter().find(|(n, _)| n == text) {
                        Some((_, g)) => g.clone(),
                        None => return Err(self.err(ErrorKind::UndefinedName)),
                    },
                };
                Cond::Groups(groups)
            }
            Some('?' | '*') => return Err(self.err(ErrorKind::Unsupported)),
            Some(_) => Cond::Expr(Box::new(self.parse_alts(Term::Paren)?)),
        };
        // The alternatives as written (a group inside is one).
        let mut alts = vec![self.parse_branch(Term::Paren)?];
        while self.eat('|') {
            alts.push(self.parse_branch(Term::Paren)?);
        }
        if !self.eat(')') {
            return Err(self.err(ErrorKind::MissingParen));
        }
        let yes = alts.remove(0);
        let no = match alts.len() {
            0 => Node::Empty,
            1 => alts.pop().unwrap_or(Node::Empty),
            _ => Node::Alt(alts),
        };
        Ok(Atom::Node(Node::Cond {
            cond,
            yes: Box::new(yes),
            no: Box::new(no),
        }))
    }

    /// `(?imx-imx)` or `(?imx-imx:...)`, at the first letter.
    fn parse_options(&mut self) -> Result<Atom, Error> {
        let mut flags = self.flags;
        let mut neg = false;
        // `I`, `L` and `C` are options for the whole pattern: only before
        // anything else (non-capturing groups aside), not negated, and with
        // `:` only around the rest of the pattern.
        let at_start = !self.started;
        self.started = true;
        let mut whole = false;
        loop {
            let Some(c) = self.next() else {
                return Err(self.err(ErrorKind::EndInGroup));
            };
            let on = !neg;
            match c {
                '-' => neg = true,
                'i' => flags.ignore_case = on,
                'x' => flags.extend = on,
                'm' => flags.dotall = on,
                'W' => flags.ascii_word = on,
                'D' => flags.ascii_digit = on,
                'S' => flags.ascii_space = on,
                'P' => flags.ascii_posix = on,
                'I' | 'L' | 'C' => {
                    if !at_start || neg {
                        return Err(self.err(ErrorKind::UndefinedGroupOption));
                    }
                    if c != 'I' {
                        // Find-longest matching, no captures.
                        return Err(self.err(ErrorKind::Unsupported));
                    }
                    whole = true;
                    flags.ascii_case = true;
                }
                ':' => {
                    let saved = self.flags;
                    self.flags = flags;
                    let node = self.parse_alts(Term::Paren);
                    self.flags = saved;
                    if whole && !self.rest().chars().all(|c| c == ')') {
                        return Err(self.err(ErrorKind::UndefinedGroupOption));
                    }
                    return Ok(Atom::Node(node?));
                }
                ')' => {
                    // The rest of the enclosing group, with these options.
                    let saved = self.flags;
                    self.flags = flags;
                    let node = self.parse_rest();
                    self.flags = saved;
                    return Ok(Atom::Options(node?));
                }
                _ => return Err(self.err(ErrorKind::UndefinedGroupOption)),
            }
        }
    }

    /// The rest of the current group (all its remaining alternatives),
    /// leaving the closing `)` for the group.
    fn parse_rest(&mut self) -> Result<Node, Error> {
        let mut alts = vec![self.parse_branch(Term::Paren)?];
        while self.eat('|') {
            alts.push(self.parse_branch(Term::Paren)?);
        }
        Ok(if alts.len() == 1 {
            alts.pop().unwrap_or(Node::Empty)
        } else {
            Node::Alt(alts)
        })
    }

    /// A bracket expression, after its `[`.
    fn parse_class(&mut self) -> Result<CharSet, Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.err(ErrorKind::TooDeep));
        }
        let negated = self.eat('^');
        let mut set = CharSet::new();
        // `[]` with a `]` later: the first `]` is a character.
        let mut exempt = CharSet::new();
        if self.peek() == Some(']') {
            if !self.rest()[1..].contains(']') {
                return Err(self.err(ErrorKind::EmptyClass));
            }
            self.pos += 1;
            set.add_char(']' as u32);
            self.class_items(&mut set, &mut exempt, Some(']' as u32))?;
        } else {
            self.class_items(&mut set, &mut exempt, None)?;
        }
        self.case_close(&mut set);
        // Classes closed under case, or ASCII-only, as they are.
        set.union(&exempt);
        if negated {
            set.negate();
        }
        self.depth -= 1;
        Ok(set)
    }

    /// The items of a bracket expression up to its `]`, intersections
    /// (`&&`) included, following Oniguruma's states: a value read (that a
    /// `-` may make a range's start), a range waiting for its end, a class
    /// read, or nothing yet. `pending` is a character read already.
    fn class_items(
        &mut self,
        out: &mut CharSet,
        exempt: &mut CharSet,
        pending: Option<u32>,
    ) -> Result<(), Error> {
        let mut left: Option<CharSet> = None;
        let mut cur = CharSet::new();
        // Classes kept out of case folding (joined to `cur` when
        // intersected).
        let mut ascii = CharSet::new();
        let mut state = match pending {
            Some(c) => State::Value(c),
            None => State::Start,
        };
        loop {
            let Some(c) = self.next() else {
                return Err(self.err(ErrorKind::PrematureEndOfClass));
            };
            match c {
                ']' => {
                    state.flush(&mut cur);
                    break;
                }
                '&' if self.peek() == Some('&') => {
                    self.pos += 1;
                    state.flush(&mut cur);
                    cur.union(&std::mem::take(&mut ascii));
                    match &mut left {
                        Some(l) => l.intersect(&cur),
                        None => left = Some(std::mem::take(&mut cur)),
                    }
                    cur = CharSet::new();
                    state = State::Start;
                    continue;
                }
                '-' => {
                    let ends = self.peek() == Some(']') || self.rest().starts_with("&&");
                    state = match state {
                        // `[a-]`, `[a-&&b]`: the `-` is a character.
                        State::Value(v) if ends => {
                            cur.add_char(v);
                            State::Value('-' as u32)
                        }
                        State::Value(v) => State::Range(v),
                        State::Class if ends => State::Value('-' as u32),
                        // `[\w-a]`.
                        State::Class => return Err(self.err(ErrorKind::UnmatchedRangeSpecifier)),
                        // `[-a]`, and `[a-b-c]` (the second `-` a character).
                        State::Start | State::Complete => State::Value('-' as u32),
                        // `[a--]`: the range's end.
                        State::Range(from) => {
                            cur.add(from, '-' as u32);
                            if from > '-' as u32 {
                                return Err(self.err(ErrorKind::EmptyRangeInClass));
                            }
                            State::Complete
                        }
                    };
                    continue;
                }
                _ => {}
            }
            state = match self.class_item(c, matches!(state, State::Range(_)))? {
                // `\x{61 62 63}`: each a character; the last may start a
                // range.
                ClassItem::Chars(chars) => {
                    if let State::Range(_) = state {
                        return Err(self.err(ErrorKind::UnmatchedRangeSpecifier));
                    }
                    state.flush(&mut cur);
                    let (last, rest) = chars.split_last().unwrap_or((&0, &[]));
                    for &c in rest {
                        cur.add_char(c);
                    }
                    State::Value(*last)
                }
                ClassItem::Char(ch) => match state {
                    State::Range(from) => {
                        if from > ch {
                            return Err(self.err(ErrorKind::EmptyRangeInClass));
                        }
                        cur.add(from, ch);
                        State::Complete
                    }
                    State::Value(v) => {
                        cur.add_char(v);
                        State::Value(ch)
                    }
                    State::Start | State::Complete | State::Class => State::Value(ch),
                },
                ClassItem::Set(set, nested, as_is) => {
                    if let State::Range(_) = state {
                        return Err(self.err(ErrorKind::UnmatchedRangeSpecifier));
                    }
                    state.flush(&mut cur);
                    let _ = as_is;
                    cur.union(&set);
                    if nested {
                        State::Complete
                    } else {
                        State::Class
                    }
                }
            };
        }
        match left {
            Some(mut l) => {
                cur.union(&ascii);
                l.intersect(&cur);
                out.union(&l);
            }
            None => {
                out.union(&cur);
                exempt.union(&ascii);
            }
        }
        Ok(())
    }

    /// One item of a bracket expression, its first character read.
    /// `range_end`: it ends a range (where a code point past Unicode's
    /// last is taken as the last, as Oniguruma allows).
    fn class_item(&mut self, c: char, range_end: bool) -> Result<ClassItem, Error> {
        if range_end && c == '\\' && self.rest().starts_with("x{") {
            let save = self.pos;
            self.pos += 2;
            let start = self.pos;
            let mut v: u64 = 0;
            while let Some(d) = self.peek().and_then(|c| c.to_digit(16)) {
                v = v * 16 + d as u64;
                self.pos += 1;
            }
            if self.pos > start && self.pos - start <= 8 && self.eat('}') && v > 0x10FFFF {
                return Ok(ClassItem::Char(0x10FFFF));
            }
            self.pos = save;
        }
        match c {
            '\\' => {
                let Some(e) = self.next() else {
                    return Err(self.err(ErrorKind::EndAtEscape));
                };
                match e {
                    'w' | 'W' | 'd' | 'D' | 's' | 'S' | 'h' | 'H' => {
                        let mut set = self.char_type(e.to_ascii_lowercase());
                        if e.is_ascii_uppercase() {
                            set.negate();
                        }
                        // Closed under case already.
                        Ok(ClassItem::Set(set, false, true))
                    }
                    'p' | 'P' if self.peek() == Some('{') => {
                        let (mut set, negated, ascii) = self.parse_property(e == 'P')?;
                        if negated {
                            set.negate();
                        }
                        Ok(ClassItem::Set(set, false, ascii))
                    }
                    'x' | 'o' if self.peek() == Some('{') => {
                        let chars = self.brace_code_points(if e == 'x' { 16 } else { 8 })?;
                        Ok(match chars.as_slice() {
                            [c] => ClassItem::Char(*c),
                            _ => ClassItem::Chars(chars),
                        })
                    }
                    'x' => {
                        let b = self.hex_digits(0, 2)? as u8;
                        self.class_byte(b)
                    }
                    '0'..='7' => {
                        self.pos -= 1;
                        let b = self.octal(3)?;
                        self.class_byte(b)
                    }
                    'u' => {
                        let v = self.hex_digits(4, 4)?;
                        let c =
                            code_point(v).ok_or_else(|| self.err(ErrorKind::InvalidCodePoint))?;
                        Ok(ClassItem::Char(c as u32))
                    }
                    'b' => Ok(ClassItem::Char(0x08)),
                    _ => {
                        self.pos -= e.len_utf8();
                        let c = self.escaped_value()?;
                        Ok(ClassItem::Char(c as u32))
                    }
                }
            }
            '[' => {
                if self.peek() == Some(':')
                    && let Some((set, ascii)) = self.posix_bracket()?
                {
                    return Ok(ClassItem::Set(set, false, ascii));
                }
                // A nested class.
                let negated = self.eat('^');
                let mut set = CharSet::new();
                let mut exempt = CharSet::new();
                if self.peek() == Some(']') {
                    if !self.rest()[1..].contains(']') {
                        return Err(self.err(ErrorKind::EmptyClass));
                    }
                    self.pos += 1;
                    set.add_char(']' as u32);
                    self.class_items(&mut set, &mut exempt, Some(']' as u32))?;
                } else {
                    self.class_items(&mut set, &mut exempt, None)?;
                }
                // Negated, it's folded here, so its complement is right.
                if negated {
                    self.case_close(&mut set);
                    set.union(&exempt);
                    set.negate();
                    return Ok(ClassItem::Set(set, true, true));
                }
                set.union(&exempt);
                Ok(ClassItem::Set(set, true, false))
            }
            c => Ok(ClassItem::Char(c as u32)),
        }
    }

    /// A crude byte in a class: ASCII, or the start of a UTF-8 sequence.
    fn class_byte(&mut self, b: u8) -> Result<ClassItem, Error> {
        match self.crude_byte(b)? {
            Atom::Node(Node::Literal(v) | Node::LiteralFold(v)) if v.len() == 1 => {
                Ok(ClassItem::Char(v[0] as u32))
            }
            _ => Err(self.err(ErrorKind::InvalidWideChar)),
        }
    }

    /// `[:alpha:]`, after its `[`, at `:`. `None` when it isn't one (the
    /// `[` starts a nested class).
    fn posix_bracket(&mut self) -> Result<Option<(CharSet, bool)>, Error> {
        let rest = &self.rest()[1..];
        let (negated, rest) = match rest.strip_prefix('^') {
            Some(r) => (true, r),
            None => (false, rest),
        };
        let Some(end) = rest.find(":]") else {
            return Ok(None);
        };
        let name = &rest[..end];
        if !name.bytes().all(|b| b.is_ascii_lowercase()) || name.is_empty() || name.len() > 20 {
            return Ok(None);
        }
        let index = match name {
            "alnum" => unicode::ALNUM,
            "alpha" => unicode::ALPHA,
            "blank" => unicode::BLANK,
            "cntrl" => unicode::CNTRL,
            "digit" => unicode::DIGIT,
            "graph" => unicode::GRAPH,
            "lower" => unicode::LOWER,
            "print" => unicode::PRINT,
            "punct" => unicode::PUNCT,
            "space" => unicode::SPACE,
            "upper" => unicode::UPPER,
            "xdigit" => unicode::XDIGIT,
            "ascii" => unicode::ASCII,
            "word" => unicode::WORD,
            _ => return Err(self.err(ErrorKind::InvalidPosixBracket)),
        };
        self.pos += 1 + negated as usize + end + 2;
        let mut set = self.posix(index);
        if negated {
            set.negate();
        }
        Ok(Some((set, self.ascii_mode(index))))
    }
}

/// Calls by name are numbered from here until resolved.
const CALL_BY_NAME: usize = 1 << 30;

fn resolve_calls(node: &mut Node, resolved: &[usize]) {
    match node {
        Node::Call(n) if *n >= CALL_BY_NAME => *n = resolved[*n - CALL_BY_NAME],
        Node::Concat(v) | Node::Alt(v) => v.iter_mut().for_each(|n| resolve_calls(n, resolved)),
        Node::Group(_, n) | Node::Atomic(n) => resolve_calls(n, resolved),
        Node::Repeat { node, .. } | Node::Look { node, .. } => resolve_calls(node, resolved),
        Node::Cond { cond, yes, no } => {
            if let Cond::Expr(c) = cond {
                resolve_calls(c, resolved);
            }
            resolve_calls(yes, resolved);
            resolve_calls(no, resolved);
        }
        _ => {}
    }
}

fn check_calls(node: &Node, groups: usize, bad: &mut bool) {
    match node {
        Node::Call(n) if *n > groups => *bad = true,
        Node::Backref { groups: g, .. } if g.iter().any(|&n| n > groups) => *bad = true,
        Node::Cond { cond, yes, no } => {
            match cond {
                Cond::Groups(g) => {
                    if g.iter().any(|&n| n > groups) {
                        *bad = true;
                    }
                }
                Cond::Expr(c) => check_calls(c, groups, bad),
            }
            check_calls(yes, groups, bad);
            check_calls(no, groups, bad);
        }
        Node::Concat(v) | Node::Alt(v) => v.iter().for_each(|n| check_calls(n, groups, bad)),
        Node::Group(_, n) | Node::Atomic(n) => check_calls(n, groups, bad),
        Node::Repeat { node, .. } | Node::Look { node, .. } => check_calls(node, groups, bad),
        _ => {}
    }
}

enum Atom {
    Node(Node),
    /// Can't be repeated: anchors, look-around, `\K`.
    Anchor(Node),
    /// `(?i)`: options for the rest of the group, which it holds.
    Options(Node),
    /// A comment.
    Nothing,
}

enum ClassItem {
    Char(u32),
    /// A code point sequence (`\x{61 62}`).
    Chars(Vec<u32>),
    /// A class (`\w`, `\p{..}`, `[:alpha:]`), or a nested bracket
    /// expression (the first `true`); the second `true` when it mustn't be
    /// case folded (ASCII-only by an option, or closed under case).
    Set(CharSet, bool, bool),
}

/// Where a bracket expression's parse stands.
#[derive(Clone, Copy)]
enum State {
    Start,
    /// A character, maybe a range's start.
    Value(u32),
    /// A range's start and `-`.
    Range(u32),
    /// A class: a `-` after it can't make a range.
    Class,
    /// A range or a nested class.
    Complete,
}

impl State {
    fn flush(self, set: &mut CharSet) {
        match self {
            State::Value(v) => set.add_char(v),
            State::Range(from) => {
                set.add_char(from);
                set.add_char('-' as u32);
            }
            _ => {}
        }
    }
}

fn repeat(node: Node, min: u32, max: u32, greedy: bool) -> Result<Node, Error> {
    // Repeating a repeat multiplies the counts: refused past the limit
    // when both are exact, as Oniguruma does.
    if let Node::Repeat {
        min: m2, max: x2, ..
    } = &node
        && min == max
        && m2 == x2
        && *x2 != INFINITE
        && max != INFINITE
        && min as u64 * *m2 as u64 > MAX_REPEAT as u64
    {
        return Err(Error {
            kind: ErrorKind::TooBigRepeat,
            offset: 0,
        });
    }
    Ok(Node::Repeat {
        node: Box::new(node),
        min,
        max,
        greedy,
    })
}

/// `{n}`, `{n,}`, `{n,m}`, `{,m}` at the start of `s`: (min, max, length,
/// whether n > m made it possessive), `None` if it isn't an interval (the
/// `{` is a character), or an error.
fn interval(s: &str) -> Option<Result<(u32, u32, usize, bool), ErrorKind>> {
    let b = s.as_bytes();
    if b.first() != Some(&b'{') {
        return None;
    }
    let mut i = 1;
    let num = |i: &mut usize| -> Option<Result<u32, ErrorKind>> {
        let start = *i;
        let mut v: u64 = 0;
        while *i < b.len() && b[*i].is_ascii_digit() {
            v = v * 10 + (b[*i] - b'0') as u64;
            if v > MAX_REPEAT as u64 {
                return Some(Err(ErrorKind::TooBigRepeat));
            }
            *i += 1;
        }
        if *i == start {
            None
        } else {
            Some(Ok(v as u32))
        }
    };
    let low = match num(&mut i) {
        Some(Ok(n)) => Some(n),
        Some(Err(e)) => return Some(Err(e)),
        None => None,
    };
    let (min, max);
    if b.get(i) == Some(&b',') {
        i += 1;
        let up = match num(&mut i) {
            Some(Ok(n)) => Some(n),
            Some(Err(e)) => return Some(Err(e)),
            None => None,
        };
        match (low, up) {
            (None, None) => return None,
            (None, Some(u)) => {
                min = 0;
                max = u;
            }
            (Some(l), None) => {
                min = l;
                max = INFINITE;
            }
            (Some(l), Some(u)) => {
                min = l;
                max = u;
            }
        }
    } else {
        let l = low?;
        min = l;
        max = l;
    }
    if b.get(i) != Some(&b'}') {
        return None;
    }
    i += 1;
    if max != INFINITE && min > max {
        return Some(Ok((min, max, i, true)));
    }
    Some(Ok((min, max, i, false)))
}

/// A group's name, where it's defined (or called): Oniguruma 6.9.8 wants a
/// word character first (not a digit), and takes anything after it.
fn valid_group_name(name: &str) -> bool {
    match name.chars().next() {
        Some(c) => !c.is_ascii_digit() && is_word_char(c),
        None => false,
    }
}

/// A name in a back reference or a condition: word characters only.
fn valid_ref_name(name: &str) -> bool {
    valid_group_name(name) && name.chars().all(is_word_char)
}

fn is_word_char(c: char) -> bool {
    CharSet::property(unicode::WORD).contains(c as u32)
}

fn code_point(v: u32) -> Option<char> {
    char::from_u32(v)
}

/// The properties that are POSIX classes (the ASCII options apply).
const POSIX_PROPERTIES: [usize; 13] = [
    unicode::ALNUM,
    unicode::ALPHA,
    unicode::BLANK,
    unicode::CNTRL,
    unicode::DIGIT,
    unicode::GRAPH,
    unicode::LOWER,
    unicode::PRINT,
    unicode::PUNCT,
    unicode::SPACE,
    unicode::UPPER,
    unicode::XDIGIT,
    unicode::WORD,
];

/// A sequence, its adjacent characters merged: one node if that leaves
/// one.
fn concat(seq: Vec<Node>) -> Node {
    let mut v = merge_literals(seq);
    match v.len() {
        0 => Node::Empty,
        1 => v.pop().unwrap_or(Node::Empty),
        _ => Node::Concat(v),
    }
}

/// Adjacent single characters into strings, so they match as one.
fn merge_literals(seq: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(seq.len());
    for node in seq {
        match (out.last_mut(), node) {
            (Some(Node::Literal(a)), Node::Literal(b)) => a.extend(b),
            (Some(Node::LiteralFold(a)), Node::LiteralFold(b)) => a.extend(b),
            (_, Node::Empty) => {}
            (_, node) => out.push(node),
        }
    }
    out
}

/// A set node, the set settled.
fn settled_set(mut set: CharSet) -> Node {
    set.settle();
    Node::Set(Box::new(set))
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

fn collect_groups(node: &Node, out: &mut [Option<Node>]) {
    match node {
        Node::Group(g, n) => {
            if let Some(slot) = out.get_mut(*g) {
                *slot = Some((**n).clone());
            }
            collect_groups(n, out);
        }
        Node::Concat(v) | Node::Alt(v) => v.iter().for_each(|n| collect_groups(n, out)),
        Node::Atomic(n) => collect_groups(n, out),
        Node::Repeat { node, .. } | Node::Look { node, .. } => collect_groups(node, out),
        Node::Cond { cond, yes, no } => {
            if let Cond::Expr(c) = cond {
                collect_groups(c, out);
            }
            collect_groups(yes, out);
            collect_groups(no, out);
        }
        _ => {}
    }
}

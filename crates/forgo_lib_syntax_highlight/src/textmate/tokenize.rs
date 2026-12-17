//! Tokenizing a line: vscode-textmate's `_tokenizeString`, with its state
//! stack (`StateStackImpl`) and scope lists (`AttributedScopeStack`, the
//! theme left out: styles are worked out when rendering).

use super::grammar::Grammar;
use super::rule::{END_RULE, Kind, Rule, RuleId, ScanMemo, Scanner, WHILE_RULE};
use crate::regex::{Cache, Captures};
use crate::scope::Scope;
use std::collections::HashMap;
use std::sync::Arc;

/// A list of scopes, the innermost last: a persistent linked list.
pub(crate) type Scopes = Option<Arc<ScopeNode>>;

#[derive(Debug)]
pub(crate) struct ScopeNode {
    pub(crate) parent: Scopes,
    pub(crate) scope: Scope,
    pub(crate) depth: u32,
}

// A list or stack may be as deep as the text nests (a hundred thousand
// `[` in a row): dropping one must not recurse down it.
impl Drop for ScopeNode {
    fn drop(&mut self) {
        let mut next = self.parent.take();
        while let Some(node) = next.and_then(Arc::into_inner) {
            let mut node = node;
            next = node.parent.take();
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        let mut next = self.parent.take();
        while let Some(frame) = next.and_then(Arc::into_inner) {
            let mut frame = frame;
            next = frame.parent.take();
        }
    }
}

/// The same list (the same node, or both empty).
fn same_list(a: &Scopes, b: &Scopes) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// `pushAttributed`: the scopes of `path` (space separated) pushed on.
pub(crate) fn push_scopes(list: &Scopes, path: Option<&str>) -> Scopes {
    let Some(path) = path else {
        return list.clone();
    };
    let mut out = list.clone();
    for name in path.split(' ') {
        out = Some(push_scope(out, Scope::new(name)));
    }
    out
}

/// `list` with `rule`'s name pushed, its captures filled from `captures`
/// (its scopes made once if it has none to fill).
fn push_name(list: &Scopes, rule: &Rule, line: &str, captures: Option<&Captures>) -> Scopes {
    if !rule.name_has_captures {
        let scopes = rule.scopes().unwrap_or(&[]);
        return scopes
            .iter()
            .fold(list.clone(), |l, &s| Some(push_scope(l, s)));
    }
    push_scopes(list, rule.name(line, captures).as_deref())
}

/// `list` with `rule`'s content name pushed, as [`push_name`].
fn push_content_name(list: &Scopes, rule: &Rule, line: &str, captures: &Captures) -> Scopes {
    if !rule.content_has_captures {
        let scopes = rule.content_scopes().unwrap_or(&[]);
        return scopes
            .iter()
            .fold(list.clone(), |l, &s| Some(push_scope(l, s)));
    }
    push_scopes(list, rule.content_name(line, captures).as_deref())
}

/// `scope` on `parent`: the same node each time while it's remembered, as
/// the same scopes come token after token. A remembered node holds its
/// parent, so no other node takes the parent's place in the key.
fn push_scope(parent: Scopes, scope: Scope) -> Arc<ScopeNode> {
    use std::cell::RefCell;
    type Nodes = HashMap<(usize, Scope), Arc<ScopeNode>, std::hash::BuildHasherDefault<MixHasher>>;
    thread_local! {
        static NODES: RefCell<Nodes> = RefCell::new(Nodes::default());
    }
    let key = (
        parent.as_ref().map_or(0, |p| Arc::as_ptr(p) as usize),
        scope,
    );
    NODES.with(|nodes| {
        let mut nodes = nodes.borrow_mut();
        if let Some(node) = nodes.get(&key) {
            return node.clone();
        }
        if nodes.len() >= 8192 {
            nodes.clear();
        }
        let depth = parent.as_ref().map_or(1, |p| p.depth + 1);
        let node = Arc::new(ScopeNode {
            parent,
            scope,
            depth,
        });
        nodes.insert(key, node.clone());
        node
    })
}

/// A quick hash for keys of pointers and interned names.
#[derive(Default)]
struct MixHasher(u64);

impl std::hash::Hasher for MixHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

/// The scopes from the outermost.
pub(crate) fn scope_names(list: &Scopes) -> Vec<Scope> {
    let mut v = Vec::new();
    scope_names_into(list, &mut v);
    v
}

/// [`scope_names`] into `out` (emptied first).
pub(crate) fn scope_names_into(list: &Scopes, out: &mut Vec<Scope>) {
    out.clear();
    let mut n = list.as_ref();
    while let Some(node) = n {
        out.push(node.scope);
        n = node.parent.as_ref();
    }
    out.reverse();
}

/// Same scopes, by name.
pub(crate) fn scopes_equal(a: &Scopes, b: &Scopes) -> bool {
    let (mut a, mut b) = (a.as_ref(), b.as_ref());
    loop {
        match (a, b) {
            (None, None) => return true,
            (Some(x), Some(y)) => {
                if Arc::ptr_eq(x, y) {
                    return true;
                }
                if x.scope != y.scope || x.depth != y.depth {
                    return false;
                }
                a = x.parent.as_ref();
                b = y.parent.as_ref();
            }
            _ => return false,
        }
    }
}

/// A frame of the state stack.
#[derive(Debug)]
pub(crate) struct Frame {
    pub(crate) parent: Option<Stack>,
    pub(crate) rule: RuleId,
    /// Where the frame was entered and its anchor: on the line it was
    /// pushed on (`line`), and -1 on later ones. vscode-textmate resets
    /// them at each line (`reset()`); here they lapse, which costs nothing.
    enter_pos: i64,
    anchor_pos: i64,
    line: u64,
    pub(crate) begin_captured_eol: bool,
    pub(crate) end_rule: Option<Arc<str>>,
    pub(crate) name_scopes: Scopes,
    pub(crate) content_scopes: Scopes,
    pub(crate) depth: u32,
}

impl Frame {
    /// Where the frame was entered, on line `line` (-1: not on it).
    fn enter(&self, line: u64) -> i64 {
        if self.line == line {
            self.enter_pos
        } else {
            -1
        }
    }

    /// The frame's anchor, on line `line` (-1: not on it).
    fn anchor(&self, line: u64) -> i64 {
        if self.line == line {
            self.anchor_pos
        } else {
            -1
        }
    }
}

/// A new number for each line tokenized, by any tokenizer: what makes a
/// frame's positions lapse.
fn next_line() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(crate) type Stack = Arc<Frame>;

/// A frame, in one kept from the pool if there is one (its allocation
/// used again).
fn make_frame(pool: &mut Vec<Stack>, frame: Frame) -> Stack {
    if let Some(mut s) = pool.pop()
        && let Some(f) = Arc::get_mut(&mut s)
    {
        *f = frame;
        return s;
    }
    Arc::new(frame)
}

#[allow(clippy::too_many_arguments)]
fn push(
    pool: &mut Vec<Stack>,
    parent: &Stack,
    rule: RuleId,
    line: u64,
    enter_pos: i64,
    anchor_pos: i64,
    begin_captured_eol: bool,
    end_rule: Option<Arc<str>>,
    name_scopes: Scopes,
    content_scopes: Scopes,
) -> Stack {
    make_frame(
        pool,
        Frame {
            parent: Some(parent.clone()),
            rule,
            enter_pos,
            anchor_pos,
            line,
            begin_captured_eol,
            end_rule,
            name_scopes,
            content_scopes,
            depth: parent.depth + 1,
        },
    )
}

fn with_content(pool: &mut Vec<Stack>, s: &Stack, content: Scopes) -> Stack {
    // No content name: the same scopes, the same frame.
    let same = match (&s.content_scopes, &content) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if same {
        return s.clone();
    }
    make_frame(
        pool,
        Frame {
            parent: s.parent.clone(),
            rule: s.rule,
            enter_pos: s.enter_pos,
            anchor_pos: s.anchor_pos,
            line: s.line,
            begin_captured_eol: s.begin_captured_eol,
            end_rule: s.end_rule.clone(),
            name_scopes: s.name_scopes.clone(),
            content_scopes: content,
            depth: s.depth,
        },
    )
}

fn with_end_rule(pool: &mut Vec<Stack>, s: &Stack, end: &str) -> Stack {
    if s.end_rule.as_deref() == Some(end) {
        return s.clone();
    }
    make_frame(
        pool,
        Frame {
            parent: s.parent.clone(),
            rule: s.rule,
            enter_pos: s.enter_pos,
            anchor_pos: s.anchor_pos,
            line: s.line,
            begin_captured_eol: s.begin_captured_eol,
            end_rule: Some(end.into()),
            name_scopes: s.name_scopes.clone(),
            content_scopes: s.content_scopes.clone(),
            depth: s.depth,
        },
    )
}

fn pop(s: &Stack) -> Stack {
    s.parent.clone().unwrap_or_else(|| s.clone())
}

/// `hasSameRuleAs`.
fn same_rule(a: &Stack, b: &Stack, line: u64) -> bool {
    let mut el = Some(a);
    while let Some(e) = el {
        if e.enter(line) != b.enter(line) {
            return false;
        }
        if e.rule == b.rule {
            return true;
        }
        el = e.parent.as_ref();
    }
    false
}

/// Whether two stacks are equal as vscode-textmate's `equals` has it.
pub(crate) fn stacks_equal(a: &Stack, b: &Stack) -> bool {
    if Arc::ptr_eq(a, b) {
        return true;
    }
    let (mut x, mut y) = (Some(a), Some(b));
    loop {
        match (x, y) {
            (None, None) => break,
            (Some(p), Some(q)) => {
                if Arc::ptr_eq(p, q) {
                    break;
                }
                if p.depth != q.depth || p.rule != q.rule || p.end_rule != q.end_rule {
                    return false;
                }
                x = p.parent.as_ref();
                y = q.parent.as_ref();
            }
            _ => return false,
        }
    }
    scopes_equal(&a.content_scopes, &b.content_scopes)
}

/// Hashes what [`stacks_equal`] compares.
pub(crate) fn hash_stack<H: std::hash::Hasher>(s: &Stack, h: &mut H) {
    use std::hash::Hash;
    let mut el = Some(s);
    while let Some(e) = el {
        (e.depth, e.rule, e.end_rule.as_deref()).hash(h);
        el = e.parent.as_ref();
    }
    for scope in scope_names(&s.content_scopes) {
        scope.hash(h);
    }
}

/// A token: a range of the line (the newline added at its end included)
/// and its scopes.
#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) scopes: Scopes,
}

#[derive(Default)]
struct Tokens {
    tokens: Vec<Token>,
    last_end: usize,
}

impl Tokens {
    /// `produceFromScopes`.
    fn produce(&mut self, scopes: &Scopes, end: usize) {
        if self.last_end >= end {
            return;
        }
        self.tokens.push(Token {
            start: self.last_end,
            end,
            scopes: scopes.clone(),
        });
        self.last_end = end;
    }
}

/// Frames kept for pushing again.
const FRAMES: usize = 64;

/// The VM's backtracking stack is let go of past this many frames (32
/// bytes each) after a line, and past the second when idle.
const LINE_FRAMES: usize = 1 << 16;
const IDLE_FRAMES: usize = 1 << 12;
/// When idle, what's remembered for scanners is let go of if more than
/// this many have some (a whole text has had many; a keystroke's line a
/// few), and the line buffer past this many bytes.
const IDLE_SCANNERS: usize = 32;
const IDLE_TEXT: usize = 1 << 12;

/// Retokenized captures nested deeper than this are left as they are.
const MAX_NESTING: u32 = 64;
/// Scanners for patterns with back references filled in, kept up to this
/// many.
const MAX_DYNAMIC: usize = 1024;

/// A scanner with back references filled in: (rule, the pattern filled in,
/// `while` or not, `\A` allowed, `\G` allowed).
type DynamicKey = (RuleId, Arc<str>, bool, bool, bool);

/// Tokenizes lines with a grammar, keeping its buffers between lines.
pub(crate) struct Tokenizer<'g> {
    g: &'g Grammar,
    cache: Cache,
    dynamic: HashMap<DynamicKey, Arc<Scanner>>,
    memo: ScanMemo,
    /// The text being searched (a line, or a capture's part of it), as the
    /// memo knows it.
    epoch: u64,
    next_epoch: u64,
    /// The line being tokenized (see [`next_line`]).
    line: u64,
    /// The scopes of the stack last scanned with injections, and which
    /// injections' selectors match them.
    injected: Option<(Scopes, Vec<bool>)>,
    /// Lists for [`Tokenizer::handle_captures`], kept for the next.
    spare: Vec<Vec<(Scopes, usize)>>,
    /// Frames popped that nothing else held, kept for the next pushed.
    frames: Vec<Stack>,
    /// The line with its newline, kept for the next.
    text: String,
    /// Scope names, kept for matching injections' selectors.
    names: Vec<&'static str>,
    /// The `while` rules of a stack, kept from line to line.
    whiles: Vec<Stack>,
}

impl<'g> Tokenizer<'g> {
    pub(crate) fn new(g: &'g Grammar) -> Tokenizer<'g> {
        Tokenizer {
            g,
            cache: Cache::default(),
            dynamic: HashMap::new(),
            memo: ScanMemo::default(),
            epoch: 0,
            next_epoch: 1,
            line: 0,
            injected: None,
            spare: Vec::new(),
            frames: Vec::new(),
            text: String::new(),
            names: Vec::new(),
            whiles: Vec::new(),
        }
    }

    /// The stack before the first line.
    pub(crate) fn initial(&self) -> Stack {
        let root = self.g.root;
        let name = self.g.rule(root).name("", None);
        let scopes = push_scopes(&None, Some(name.as_deref().unwrap_or("unknown")));
        Arc::new(Frame {
            parent: None,
            rule: root,
            enter_pos: -1,
            anchor_pos: -1,
            line: 0,
            begin_captured_eol: false,
            end_rule: None,
            name_scopes: scopes.clone(),
            content_scopes: scopes,
            depth: 1,
        })
    }

    /// [`Tokenizer::tokenize_line_into`], into a new list.
    #[cfg(test)]
    pub(crate) fn tokenize_line(
        &mut self,
        line: &str,
        prev: Option<&Stack>,
    ) -> (Vec<Token>, Stack) {
        let mut tokens = Vec::new();
        let stack = self.tokenize_line_into(line, prev, &mut tokens);
        (tokens, stack)
    }

    /// Done with a frame: kept for the next push, if nothing else holds it
    /// (what it holds let go).
    fn done_with(&mut self, mut s: Stack) {
        if self.frames.len() < FRAMES
            && let Some(f) = Arc::get_mut(&mut s)
        {
            f.parent = None;
            f.end_rule = None;
            f.name_scopes = None;
            f.content_scopes = None;
            self.frames.push(s);
        }
    }

    /// `stack` popped, the frame done with.
    fn pop_into(&mut self, stack: &mut Stack) {
        let parent = pop(stack);
        let old = std::mem::replace(stack, parent);
        self.done_with(old);
    }

    /// `stack` replaced by `next`, the frame done with.
    fn replace(&mut self, stack: &mut Stack, next: Stack) {
        let old = std::mem::replace(stack, next);
        self.done_with(old);
    }

    /// Tokenizes `line` (without its line break) after `prev` (`None` for
    /// the first line), into `tokens` (emptied first: a list kept from line
    /// to line doesn't allocate). The tokens cover the line and the `\n`
    /// added to it, as vscode-textmate tokenizes; the stack is the state
    /// for the next line.
    pub(crate) fn tokenize_line_into(
        &mut self,
        line: &str,
        prev: Option<&Stack>,
        tokens: &mut Vec<Token>,
    ) -> Stack {
        let (first, stack) = match prev {
            None => (true, self.initial()),
            Some(s) => (false, s.clone()),
        };
        self.line = next_line();
        let mut text = std::mem::take(&mut self.text);
        text.clear();
        text.push_str(line);
        text.push('\n');
        tokens.clear();
        let mut out = Tokens {
            tokens: std::mem::take(tokens),
            last_end: 0,
        };
        self.epoch = self.fresh_epoch();
        let stack = self.tokenize_string(&text, first, 0, stack, &mut out, true, 0);
        self.text = text;
        *tokens = out.tokens;
        // A long line can grow the VM's stack to megabytes.
        self.cache.trim(LINE_FRAMES);
        stack
    }

    /// Lets go of the buffers kept between lines, past a small size: for a
    /// highlighter kept while idle (a document all highlighted).
    pub(crate) fn trim(&mut self) {
        self.memo.trim(IDLE_SCANNERS);
        self.cache.trim(IDLE_FRAMES);
        if self.text.capacity() > IDLE_TEXT {
            self.text = String::new();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tokenize_string(
        &mut self,
        line: &str,
        mut is_first_line: bool,
        mut line_pos: usize,
        mut stack: Stack,
        out: &mut Tokens,
        check_while: bool,
        nesting: u32,
    ) -> Stack {
        let line_length = line.len();
        let mut anchor: i64 = -1;
        if check_while {
            let r = self.check_while(line, is_first_line, line_pos, stack, out, nesting);
            stack = r.0;
            line_pos = r.1;
            is_first_line = r.2;
            anchor = r.3;
        }
        let g = self.g;
        loop {
            let Some((matched, caps)) =
                self.match_rule_or_injections(line, is_first_line, line_pos, &stack, anchor)
            else {
                out.produce(&stack.content_scopes, line_length);
                return stack;
            };
            let (start0, end0) = caps.get(0).unwrap_or((line_pos, line_pos));
            let advanced = end0 > line_pos;
            if matched == END_RULE {
                let popped_rule = stack.rule;
                out.produce(&stack.content_scopes, start0);
                let next = with_content(&mut self.frames, &stack, stack.name_scopes.clone());
                self.replace(&mut stack, next);
                if let Kind::BeginEnd { end_captures, .. } = &g.rule(popped_rule).kind {
                    self.handle_captures(
                        line,
                        is_first_line,
                        &stack,
                        out,
                        end_captures,
                        &caps,
                        nesting,
                    );
                }
                out.produce(&stack.content_scopes, end0);
                let parent = pop(&stack);
                let popped = std::mem::replace(&mut stack, parent);
                anchor = popped.anchor(self.line);
                if !advanced && popped.enter(self.line) == line_pos as i64 {
                    // Pushed and popped without advancing: stop.
                    stack = popped;
                    out.produce(&stack.content_scopes, line_length);
                    return stack;
                }
                self.done_with(popped);
            } else {
                let rule = g.rule(matched);
                out.produce(&stack.content_scopes, start0);
                let before = stack.clone();
                let names = push_name(&stack.content_scopes, rule, line, Some(&caps));
                stack = push(
                    &mut self.frames,
                    &stack,
                    matched,
                    self.line,
                    line_pos as i64,
                    anchor,
                    end0 == line_length,
                    None,
                    names.clone(),
                    names.clone(),
                );
                match &rule.kind {
                    Kind::BeginEnd {
                        begin_captures,
                        end,
                        ..
                    } => {
                        self.handle_captures(
                            line,
                            is_first_line,
                            &stack,
                            out,
                            begin_captures,
                            &caps,
                            nesting,
                        );
                        out.produce(&stack.content_scopes, end0);
                        anchor = end0 as i64;
                        let content = push_content_name(&names, rule, line, &caps);
                        let next = with_content(&mut self.frames, &stack, content);
                        self.replace(&mut stack, next);
                        if end.has_back_references {
                            let resolved = end.resolve_back_references(line, &caps);
                            let next = with_end_rule(&mut self.frames, &stack, &resolved);
                            self.replace(&mut stack, next);
                        }
                        if !advanced && same_rule(&before, &stack, self.line) {
                            self.pop_into(&mut stack);
                            out.produce(&stack.content_scopes, line_length);
                            return stack;
                        }
                    }
                    Kind::BeginWhile {
                        begin_captures,
                        while_,
                        ..
                    } => {
                        self.handle_captures(
                            line,
                            is_first_line,
                            &stack,
                            out,
                            begin_captures,
                            &caps,
                            nesting,
                        );
                        out.produce(&stack.content_scopes, end0);
                        anchor = end0 as i64;
                        let content = push_content_name(&names, rule, line, &caps);
                        let next = with_content(&mut self.frames, &stack, content);
                        self.replace(&mut stack, next);
                        if while_.has_back_references {
                            let resolved = while_.resolve_back_references(line, &caps);
                            let next = with_end_rule(&mut self.frames, &stack, &resolved);
                            self.replace(&mut stack, next);
                        }
                        if !advanced && same_rule(&before, &stack, self.line) {
                            self.pop_into(&mut stack);
                            out.produce(&stack.content_scopes, line_length);
                            return stack;
                        }
                    }
                    Kind::Match { captures, .. } => {
                        self.handle_captures(
                            line,
                            is_first_line,
                            &stack,
                            out,
                            captures,
                            &caps,
                            nesting,
                        );
                        out.produce(&stack.content_scopes, end0);
                        self.pop_into(&mut stack);
                        if !advanced {
                            self.pop_into(&mut stack);
                            out.produce(&stack.content_scopes, line_length);
                            return stack;
                        }
                    }
                    Kind::IncludeOnly { .. } | Kind::Capture { .. } => {
                        // A scanner holds no such rule.
                        self.pop_into(&mut stack);
                    }
                }
            }
            if end0 > line_pos {
                line_pos = end0;
                is_first_line = false;
            }
        }
    }

    /// `_checkWhileConditions`: each begin/while rule on the stack, from the
    /// bottom, must match its `while` here; the stack is cut at the first
    /// that doesn't. Returns (stack, position, first line, anchor).
    fn check_while(
        &mut self,
        line: &str,
        mut is_first_line: bool,
        mut line_pos: usize,
        stack: Stack,
        out: &mut Tokens,
        nesting: u32,
    ) -> (Stack, usize, bool, i64) {
        let g = self.g;
        let mut anchor: i64 = if stack.begin_captured_eol { 0 } else { -1 };
        let mut whiles = std::mem::take(&mut self.whiles);
        let mut node = Some(stack.clone());
        while let Some(n) = node {
            if matches!(g.rule(n.rule).kind, Kind::BeginWhile { .. }) {
                whiles.push(n.clone());
            }
            node = n.parent.clone();
        }
        let mut stack = stack;
        while let Some(w) = whiles.pop() {
            let allow_g = line_pos as i64 == anchor;
            let found = self.search(
                w.rule,
                w.end_rule.as_ref(),
                true,
                line,
                line_pos,
                is_first_line,
                allow_g,
            );
            match found {
                Some((id, caps)) => {
                    if id != WHILE_RULE {
                        stack = pop(&w);
                        break;
                    }
                    if let Some((s, e)) = caps.get(0) {
                        out.produce(&w.content_scopes, s);
                        if let Kind::BeginWhile { while_captures, .. } = &g.rule(w.rule).kind {
                            self.handle_captures(
                                line,
                                is_first_line,
                                &w,
                                out,
                                while_captures,
                                &caps,
                                nesting,
                            );
                        }
                        out.produce(&w.content_scopes, e);
                        anchor = e as i64;
                        if e > line_pos {
                            line_pos = e;
                            is_first_line = false;
                        }
                    }
                }
                None => {
                    stack = pop(&w);
                    break;
                }
            }
        }
        whiles.clear();
        self.whiles = whiles;
        (stack, line_pos, is_first_line, anchor)
    }

    fn match_rule_or_injections(
        &mut self,
        line: &str,
        is_first_line: bool,
        line_pos: usize,
        stack: &Stack,
        anchor: i64,
    ) -> Option<(RuleId, Captures)> {
        let allow_g = line_pos as i64 == anchor;
        let found = self.search(
            stack.rule,
            stack.end_rule.as_ref(),
            false,
            line,
            line_pos,
            is_first_line,
            allow_g,
        );
        if self.g.injections.is_empty() {
            return found;
        }
        let injected = self.match_injections(line, is_first_line, line_pos, stack, allow_g);
        let Some((priority, inj)) = injected else {
            return found;
        };
        let Some(found) = found else {
            return Some(inj);
        };
        let at = |c: &Captures| c.get(0).map_or(usize::MAX, |r| r.0);
        let (rule_at, inj_at) = (at(&found.1), at(&inj.1));
        if inj_at < rule_at || (priority && inj_at == rule_at) {
            Some(inj)
        } else {
            Some(found)
        }
    }

    /// The best injection match: (whether it has priority, the match).
    fn match_injections(
        &mut self,
        line: &str,
        is_first_line: bool,
        line_pos: usize,
        stack: &Stack,
        allow_g: bool,
    ) -> Option<(bool, (RuleId, Captures))> {
        let g = self.g;
        if g.injections.is_empty() {
            return None;
        }
        // Which selectors match: the same for every scan of a stack.
        let known = matches!(&self.injected, Some((s, _)) if same_list(s, &stack.content_scopes));
        if !known {
            // The lists kept from the last time.
            let mut names = std::mem::take(&mut self.names);
            names.clear();
            let mut n = stack.content_scopes.as_ref();
            while let Some(node) = n {
                names.push(node.scope.as_str());
                n = node.parent.as_ref();
            }
            names.reverse();
            let mut flags = self.injected.take().map(|(_, f)| f).unwrap_or_default();
            flags.clear();
            flags.extend(g.injections.iter().map(|i| i.matcher.matches(&names)));
            self.injected = Some((stack.content_scopes.clone(), flags));
            self.names = names;
        }
        let mut best: Option<(usize, i8, (RuleId, Captures))> = None;
        for (i, inj) in g.injections.iter().enumerate() {
            if !self.injected.as_ref().is_some_and(|(_, f)| f[i]) {
                continue;
            }
            let Some(m) = self.search(
                inj.rule,
                None,
                false,
                line,
                line_pos,
                is_first_line,
                allow_g,
            ) else {
                continue;
            };
            let at = m.1.get(0).map_or(usize::MAX, |r| r.0);
            if best.as_ref().is_some_and(|(b, _, _)| at >= *b) {
                continue;
            }
            best = Some((at, inj.priority, m));
            if at == line_pos {
                break;
            }
        }
        best.map(|(_, p, m)| (p == -1, m))
    }

    fn fresh_epoch(&mut self) -> u64 {
        self.next_epoch += 1;
        self.next_epoch
    }

    /// Searches with a rule's scanner (or its `while` scanner) from
    /// `line_pos`.
    #[allow(clippy::too_many_arguments)]
    fn search(
        &mut self,
        rule: RuleId,
        end_rule: Option<&Arc<str>>,
        while_: bool,
        line: &str,
        line_pos: usize,
        allow_a: bool,
        allow_g: bool,
    ) -> Option<(RuleId, Captures)> {
        let g = self.g;
        let dynamic = match &g.rule(rule).kind {
            Kind::BeginEnd { end, .. } if !while_ => end.has_back_references,
            Kind::BeginWhile { while_: w, .. } if while_ => w.has_back_references,
            _ => false,
        };
        if !dynamic {
            let scanner = if while_ {
                g.while_scanner(rule, allow_a, allow_g)
            } else {
                g.scanner(rule, allow_a, allow_g)
            };
            return scanner.find(line, line_pos, &mut self.cache, &mut self.memo, self.epoch);
        }
        let end: Arc<str> = end_rule.cloned().unwrap_or_else(|| "".into());
        let key = (rule, end.clone(), while_, allow_a, allow_g);
        let scanner = match self.dynamic.get(&key) {
            Some(s) => s.clone(),
            None => {
                if self.dynamic.len() >= MAX_DYNAMIC {
                    self.dynamic.clear();
                    self.memo.clear();
                }
                let sources = if while_ {
                    g.while_source(rule, Some(&end), allow_a, allow_g)
                } else {
                    g.scanner_sources(rule, Some(&end), allow_a, allow_g)
                };
                let s = Arc::new(Scanner::new(&sources, &g.regexes, true));
                self.dynamic.insert(key, s.clone());
                s
            }
        };
        scanner.find(line, line_pos, &mut self.cache, &mut self.memo, self.epoch)
    }

    /// `handleCaptures`: the scopes of a match's captures, nested as the
    /// captures nest; captures with patterns tokenized again.
    #[allow(clippy::too_many_arguments)]
    fn handle_captures(
        &mut self,
        line: &str,
        is_first_line: bool,
        stack: &Stack,
        out: &mut Tokens,
        captures: &[Option<RuleId>],
        caps: &Captures,
        nesting: u32,
    ) {
        if captures.is_empty() {
            return;
        }
        let g = self.g;
        let len = captures.len().min(caps.len());
        let mut local = self.spare.pop().unwrap_or_default();
        let max_end = caps.get(0).map_or(0, |r| r.1);
        for (i, capture) in captures.iter().enumerate().take(len) {
            let Some(capture) = *capture else { continue };
            // A group that didn't match, or matched nothing.
            let Some((start, end)) = caps.get(i) else {
                continue;
            };
            if start == end {
                continue;
            }
            if start > max_end {
                break;
            }
            while let Some((scopes, e)) = local.last() {
                if *e > start {
                    break;
                }
                out.produce(scopes, *e);
                local.pop();
            }
            match local.last() {
                Some((scopes, _)) => out.produce(scopes, start),
                None => out.produce(&stack.content_scopes, start),
            }
            let rule = g.rule(capture);
            if let Kind::Capture {
                retokenize: Some(retokenize),
            } = rule.kind
            {
                if nesting >= MAX_NESTING {
                    continue;
                }
                let names = push_name(&stack.content_scopes, rule, line, Some(caps));
                let content = push_content_name(&names, rule, line, caps);
                let clone = push(
                    &mut self.frames,
                    stack,
                    retokenize,
                    self.line,
                    start as i64,
                    -1,
                    false,
                    None,
                    names,
                    content,
                );
                // Another text: the memo mustn't mix them up.
                let outer = self.epoch;
                self.epoch = self.fresh_epoch();
                self.tokenize_string(
                    &line[..end],
                    is_first_line && start == 0,
                    start,
                    clone,
                    out,
                    false,
                    nesting + 1,
                );
                self.epoch = outer;
                continue;
            }
            if rule.name.is_some() {
                let base = match local.last() {
                    Some((scopes, _)) => scopes.clone(),
                    None => stack.content_scopes.clone(),
                };
                local.push((push_name(&base, rule, line, Some(caps)), end));
            }
        }
        while let Some((scopes, e)) = local.pop() {
            out.produce(&scopes, e);
        }
        self.spare.push(local);
    }
}

/// The tokens as vscode-textmate's `getResult` returns them: without the
/// one for the added newline alone, and at least one.
#[cfg(test)]
pub(crate) fn vscode_tokens(
    mut tokens: Vec<Token>,
    stack: &Stack,
    line_length: usize,
) -> Vec<Token> {
    if tokens.last().is_some_and(|t| t.start + 1 == line_length) {
        tokens.pop();
    }
    if tokens.is_empty() {
        tokens.push(Token {
            start: 0,
            end: line_length,
            scopes: stack.content_scopes.clone(),
        });
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::super::{RawGrammar, Registry};
    use super::*;

    /// Each line's tokens as (text, innermost scope).
    fn tokens(registry: &Registry, scope: &str, text: &str) -> Vec<Vec<(String, String)>> {
        let g = registry.grammar(scope).unwrap();
        let mut t = Tokenizer::new(&g);
        let mut state: Option<Stack> = None;
        let mut out = Vec::new();
        for line in text.split('\n') {
            let (toks, stack) = t.tokenize_line(line, state.as_ref());
            let toks = vscode_tokens(toks, &stack, line.len() + 1);
            // Tokens with the same scopes joined, as VS Code's tests record
            // them.
            let mut merged: Vec<(String, String, Vec<Scope>)> = Vec::new();
            for k in &toks {
                let e = k.end.min(line.len());
                let text = &line[k.start.min(e)..e];
                let names = scope_names(&k.scopes);
                match merged.last_mut() {
                    Some(last) if last.2 == names => last.0.push_str(text),
                    _ => merged.push((
                        text.to_string(),
                        names.last().map_or("", |s| s.as_str()).to_string(),
                        names,
                    )),
                }
            }
            merged.retain(|m| !m.0.is_empty());
            out.push(merged.into_iter().map(|(a, b, _)| (a, b)).collect());
            state = Some(stack);
        }
        out
    }

    fn registry(grammars: &[&str]) -> Registry {
        let mut r = Registry::default();
        for g in grammars {
            r.add(RawGrammar::from_json(g).unwrap());
        }
        r
    }

    #[test]
    fn begin_end_captures_and_back_references() {
        let r = registry(&[r##"{"scopeName": "source.t", "patterns": [
            {"match": "\\b(let)\\s+(\\w+)", "captures": {"1": {"name": "keyword.t"}, "2": {"name": "variable.t"}}},
            {"begin": "<<(\\w+)", "end": "^\\1$", "name": "string.heredoc.t", "contentName": "body.t"},
            {"begin": "/\\*", "end": "\\*/", "name": "comment.block.t"}
        ]}"##]);
        let t = tokens(&r, "source.t", "let x /* a\nb */ <<EOT\nlet y\nEOT");
        assert_eq!(
            t[0],
            [
                ("let".into(), "keyword.t".into()),
                (" ".into(), "source.t".into()),
                ("x".into(), "variable.t".into()),
                (" ".into(), "source.t".into()),
                ("/* a".into(), "comment.block.t".into()),
            ]
        );
        assert_eq!(t[1][0], ("b */".into(), "comment.block.t".into()));
        assert_eq!(t[1][2], ("<<EOT".into(), "string.heredoc.t".into()));
        // Inside the here-document, rules don't apply; its end refers back.
        assert_eq!(t[2], [("let y".into(), "body.t".into())]);
        assert_eq!(t[3], [("EOT".into(), "string.heredoc.t".into())]);
    }

    #[test]
    fn while_rules_and_includes() {
        let r = registry(&[
            r##"{"scopeName": "text.q", "patterns": [
                {"begin": "^>", "while": "^>", "name": "markup.quote.q", "patterns": [{"include": "source.w#word"}]}
            ]}"##,
            r##"{"scopeName": "source.w", "patterns": [], "repository": {"word": {"match": "\\w+", "name": "word.w"}}}"##,
        ]);
        let t = tokens(&r, "text.q", "> hi\n> there\nout");
        assert_eq!(
            t[0],
            [
                ("> ".into(), "markup.quote.q".into()),
                ("hi".into(), "word.w".into())
            ]
        );
        assert_eq!(t[1][1], ("there".into(), "word.w".into()));
        assert_eq!(t[2], [("out".into(), "text.q".into())]);
    }

    #[test]
    fn injections() {
        let mut r = registry(&[
            r##"{"scopeName": "source.c", "patterns": [{"begin": "//", "end": "$", "name": "comment.line.c"}]}"##,
            r##"{"scopeName": "todo.injection", "injectionSelector": "L:comment", "patterns": [{"match": "TODO", "name": "keyword.todo"}]}"##,
        ]);
        r.inject("source.c", "todo.injection");
        let t = tokens(&r, "source.c", "x // TODO later");
        assert!(
            t[0].contains(&("TODO".into(), "keyword.todo".into())),
            "{t:?}"
        );
    }

    #[test]
    fn endless_loops_stop() {
        // A rule that matches empty and pushes nothing can't loop forever.
        let r = registry(&[
            r##"{"scopeName": "source.e", "patterns": [{"match": "(?=x)", "name": "e"}, {"begin": "(?=y)", "end": "(?=y)", "name": "b"}]}"##,
        ]);
        let t = tokens(&r, "source.e", "axyb");
        assert!(!t[0].is_empty());
    }
}

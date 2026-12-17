//! Compiled rules and their patterns, after vscode-textmate's `rule.ts`:
//! a pattern's source with `\z` rewritten, its `\A` and `\G` disabled where
//! they can't match, and back references to `begin` filled into `end`.

use crate::regex::dfa::{Dfa, Nfa};
use crate::regex::{Cache, Captures, Regex};
use crate::scope::Scope;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// A rule's index in its grammar (from 1).
pub(crate) type RuleId = u32;
/// The `end` pattern's rule id in a scanner.
pub(crate) const END_RULE: RuleId = u32::MAX;
/// The `while` pattern's rule id in a scanner.
pub(crate) const WHILE_RULE: RuleId = u32::MAX - 1;

#[derive(Debug)]
pub(crate) struct Rule {
    pub(crate) name: Option<String>,
    pub(crate) name_has_captures: bool,
    pub(crate) content_name: Option<String>,
    pub(crate) content_has_captures: bool,
    pub(crate) kind: Kind,
    /// The scopes of the name and the content name, made the first time
    /// they're wanted (not for names with captures).
    scopes: OnceLock<Box<[Scope]>>,
    content_scopes: OnceLock<Box<[Scope]>>,
}

#[derive(Debug)]
pub(crate) enum Kind {
    /// A capture's name, and the rule its text is tokenized with again.
    Capture { retokenize: Option<RuleId> },
    Match {
        regex: Source,
        captures: Vec<Option<RuleId>>,
    },
    IncludeOnly {
        patterns: Vec<RuleId>,
        has_missing: bool,
    },
    BeginEnd {
        begin: Source,
        begin_captures: Vec<Option<RuleId>>,
        end: Source,
        end_captures: Vec<Option<RuleId>>,
        apply_end_last: bool,
        patterns: Vec<RuleId>,
        has_missing: bool,
    },
    BeginWhile {
        begin: Source,
        begin_captures: Vec<Option<RuleId>>,
        while_: Source,
        while_captures: Vec<Option<RuleId>>,
        patterns: Vec<RuleId>,
        has_missing: bool,
    },
}

impl Rule {
    pub(crate) fn new(name: Option<String>, content_name: Option<String>, kind: Kind) -> Rule {
        // `name || null`: an empty name is none.
        let name = name.filter(|n| !n.is_empty());
        let content_name = content_name.filter(|n| !n.is_empty());
        Rule {
            name_has_captures: name.as_deref().is_some_and(has_captures),
            content_has_captures: content_name.as_deref().is_some_and(has_captures),
            name,
            content_name,
            kind,
            scopes: OnceLock::new(),
            content_scopes: OnceLock::new(),
        }
    }

    /// The scopes of its name, unless it has captures to fill in (or none).
    pub(crate) fn scopes(&self) -> Option<&[Scope]> {
        let name = self.name.as_deref().filter(|_| !self.name_has_captures)?;
        Some(
            self.scopes
                .get_or_init(|| name.split(' ').map(Scope::new).collect()),
        )
    }

    /// The scopes of its content name, unless it has captures to fill in
    /// (or none).
    pub(crate) fn content_scopes(&self) -> Option<&[Scope]> {
        let name = self
            .content_name
            .as_deref()
            .filter(|_| !self.content_has_captures)?;
        Some(
            self.content_scopes
                .get_or_init(|| name.split(' ').map(Scope::new).collect()),
        )
    }

    /// The rule's name, with `$1` and `${1:/downcase}` filled from the
    /// match.
    pub(crate) fn name(&self, line: &str, captures: Option<&Captures>) -> Option<Cow<'_, str>> {
        let name = self.name.as_deref()?;
        match captures {
            Some(c) if self.name_has_captures => Some(Cow::Owned(replace_captures(name, line, c))),
            _ => Some(Cow::Borrowed(name)),
        }
    }

    pub(crate) fn content_name(&self, line: &str, captures: &Captures) -> Option<Cow<'_, str>> {
        let name = self.content_name.as_deref()?;
        if self.content_has_captures {
            Some(Cow::Owned(replace_captures(name, line, captures)))
        } else {
            Some(Cow::Borrowed(name))
        }
    }

    /// `hasMissingPatterns && patterns.length === 0`: an include of it is
    /// skipped.
    pub(crate) fn is_empty_with_missing(&self) -> bool {
        match &self.kind {
            Kind::IncludeOnly {
                patterns,
                has_missing,
            }
            | Kind::BeginEnd {
                patterns,
                has_missing,
                ..
            }
            | Kind::BeginWhile {
                patterns,
                has_missing,
                ..
            } => *has_missing && patterns.is_empty(),
            _ => false,
        }
    }
}

/// `\$(\d+)|\${(\d+):\/(downcase|upcase)}`.
fn has_captures(s: &str) -> bool {
    s.bytes()
        .enumerate()
        .any(|(i, b)| b == b'$' && capture_ref(s, i).is_some())
}

/// A capture reference at byte `i`: (its length, group, command).
fn capture_ref(s: &str, i: usize) -> Option<(usize, usize, Option<&'static str>)> {
    let rest = s.get(i..)?;
    let after = rest.strip_prefix('$')?;
    let digits = after.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        let n = after[..digits].parse().ok()?;
        return Some((1 + digits, n, None));
    }
    let inner = after.strip_prefix('{')?;
    let digits = inner.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let n = inner[..digits].parse().ok()?;
    let tail = inner[digits..].strip_prefix(":/")?;
    for cmd in ["downcase", "upcase"] {
        if let Some(t) = tail.strip_prefix(cmd)
            && t.starts_with('}')
        {
            return Some((1 + 1 + digits + 2 + cmd.len() + 1, n, Some(cmd)));
        }
    }
    None
}

/// vscode-textmate's `RegexSource.replaceCaptures`.
fn replace_captures(name: &str, line: &str, captures: &Captures) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < name.len() {
        if let Some((len, n, cmd)) = capture_ref(name, i) {
            // A group that didn't match gives "" (JavaScript's substring of
            // -1 to -1); one past the last leaves the reference.
            match (n < captures.len()).then(|| captures.get(n).unwrap_or((0, 0))) {
                Some((s, e)) => {
                    let mut text = &line[s..e];
                    // Leading dots would make the selector invalid.
                    text = text.trim_start_matches('.');
                    match cmd {
                        Some("downcase") => out.push_str(&text.to_lowercase()),
                        Some(_) => out.push_str(&text.to_uppercase()),
                        None => out.push_str(text),
                    }
                }
                None => out.push_str(&name[i..i + len]),
            }
            i += len;
            continue;
        }
        let c = name[i..].chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// A pattern's source, as vscode-textmate's `RegExpSource` keeps it.
#[derive(Debug, Clone)]
pub(crate) struct Source {
    pub(crate) source: String,
    pub(crate) has_anchor: bool,
    pub(crate) has_back_references: bool,
}

impl Source {
    pub(crate) fn new(pattern: &str) -> Source {
        // Most patterns have no `\z` and are kept as they are: found by
        // a pass over the bytes (what follows a `\` is skipped; a byte of
        // a character after it is never `\`, `z`, `A` or `G`).
        let b = pattern.as_bytes();
        let (mut has_anchor, mut has_z) = (false, false);
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'\\' && i + 1 < b.len() {
                match b[i + 1] {
                    b'z' => has_z = true,
                    b'A' | b'G' => has_anchor = true,
                    _ => {}
                }
                i += 2;
            } else {
                i += 1;
            }
        }
        if !has_z {
            return Source {
                has_back_references: has_back_references(pattern),
                source: pattern.to_string(),
                has_anchor,
            };
        }
        let mut source = String::with_capacity(pattern.len());
        let mut has_anchor = false;
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('z') => {
                        // \z as $(?!\n)(?<!\n): the end, not before the
                        // newline the tokenizer adds.
                        source.push_str("$(?!\\n)(?<!\\n)");
                        continue;
                    }
                    Some(n) => {
                        if n == 'A' || n == 'G' {
                            has_anchor = true;
                        }
                        source.push('\\');
                        source.push(n);
                        continue;
                    }
                    None => {}
                }
            }
            source.push(c);
        }
        Source {
            has_back_references: has_back_references(&source),
            source,
            has_anchor,
        }
    }

    /// This pattern with its back references filled in (`setSource`: the
    /// anchors are the original's).
    pub(crate) fn with_source(&self, resolved: &str) -> Source {
        Source {
            source: resolved.to_string(),
            has_anchor: self.has_anchor,
            has_back_references: false,
        }
    }

    /// The source with `\A` and `\G` disabled (replaced by U+FFFF) where
    /// not allowed.
    pub(crate) fn anchored(&self, allow_a: bool, allow_g: bool) -> String {
        if !self.has_anchor {
            return self.source.clone();
        }
        resolve_anchors(&self.source, allow_a, allow_g)
    }

    /// The source with back references (`\1`) replaced by the text the
    /// `begin` captures matched, escaped.
    pub(crate) fn resolve_back_references(&self, line: &str, captures: &Captures) -> String {
        let s = &self.source;
        let b = s.as_bytes();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'\\' && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
                let digits = s[i + 1..].bytes().take_while(u8::is_ascii_digit).count();
                let n: usize = s[i + 1..i + 1 + digits].parse().unwrap_or(usize::MAX);
                let text = captures.get(n).map_or("", |(a, e)| &line[a..e]);
                escape_regex(text, &mut out);
                i += 1 + digits;
                continue;
            }
            let c = s[i..].chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
        }
        out
    }
}

/// `/\\(\d+)/`.
fn has_back_references(s: &str) -> bool {
    let b = s.as_bytes();
    b.windows(2).any(|w| w[0] == b'\\' && w[1].is_ascii_digit())
}

/// vscode-textmate's `escapeRegExpCharacters`: `\|([{}]).?*+^$` escaped.
fn escape_regex(s: &str, out: &mut String) {
    for c in s.chars() {
        if matches!(
            c,
            '\\' | '|' | '(' | '[' | '{' | '}' | ']' | ')' | '.' | '?' | '*' | '+' | '^' | '$'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
}

/// vscode-textmate's `_buildAnchorCache`, for one variant.
fn resolve_anchors(source: &str, allow_a: bool, allow_g: bool) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '\\'
            && let Some(n) = chars.next()
        {
            let n = match n {
                'A' if !allow_a => '\u{FFFF}',
                'G' if !allow_g => '\u{FFFF}',
                n => n,
            };
            out.push(n);
        }
    }
    out
}

/// A grammar's patterns, each compiled once and shared by the scanners
/// that hold it. A grammar includes the same patterns in many places
/// (`$self` and repository rules), so its scanners hold far more patterns
/// than it has: TypeScript's 312 fill 5,613 places on a long file.
pub(crate) struct Regexes {
    compiled: Mutex<HashMap<String, Option<Arc<Regex>>>>,
    /// The stored files of the grammar's grammars (see `stored`).
    files: Box<[usize]>,
    /// The grammar's scanners' automata, by the patterns in them: scanners
    /// with the same patterns (as an `end` in rules of the same patterns)
    /// share one.
    unions: Unions,
}

/// Automata by the patterns in them (their addresses, in order).
type Unions = Arc<Mutex<HashMap<Vec<usize>, Option<Arc<Union>>>>>;

impl Regexes {
    /// For a grammar made of the grammars with these scopes.
    pub(crate) fn new<'a>(scopes: impl Iterator<Item = &'a str>) -> Regexes {
        Regexes {
            compiled: Mutex::default(),
            files: super::stored::files(scopes).into_boxed_slice(),
            unions: Unions::default(),
        }
    }

    /// The pattern compiled (`None` if it doesn't compile).
    fn get(&self, source: &str) -> Option<Arc<Regex>> {
        // Compiled outside the lock: two threads may both compile a
        // pattern, and the first to finish is kept.
        if let Some(r) = self
            .compiled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(source)
        {
            return r.clone();
        }
        // A built-in grammar's pattern is read as compiled ahead.
        let r = super::stored::regex(&self.files, source)
            .or_else(|| Regex::new(source).ok())
            .map(Arc::new);
        self.compiled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(source.to_string())
            .or_insert(r)
            .clone()
    }
}

/// Several patterns searched together: the earliest match wins, the first
/// pattern on a tie (vscode-oniguruma's `OnigScanner`).
pub(crate) struct Scanner {
    /// Each pattern (`None` if it doesn't compile: it never matches) and
    /// its rule.
    pub(crate) patterns: Vec<(Option<Arc<Regex>>, RuleId)>,
    /// Whether each pattern has `\G` (its result depends on where the
    /// search starts, so it isn't remembered).
    anchored: Vec<bool>,
    /// Identifies the scanner in a [`ScanMemo`].
    id: u64,
    /// How often it's been asked, until its automaton is made.
    calls: std::sync::atomic::AtomicU32,
    /// Its patterns in the automaton (if an NFA can be made of them): all
    /// but an `end` or `while` with a match's text filled in (compiled for
    /// this scanner alone); and where the grammar keeps automata.
    members: Vec<usize>,
    unions: Unions,
    /// Its automaton, made once it's been asked [`HOT`] times, and the
    /// patterns searched each on its own: such an `end` or `while`, and
    /// those too big for an NFA.
    union: OnceLock<Option<Made>>,
}

/// A scanner's automaton, and the patterns it searches each on its own, in
/// order: an `end` or `while` with a match's text filled in (searched
/// first, up to where it matches), and those too big for an NFA (searched
/// last, up to the best found).
struct Made {
    union: Arc<Union>,
    ends: Vec<usize>,
    big: Vec<usize>,
}

/// Patterns in one automaton (those an NFA can be made of), shared by the
/// scanners that have them: each one's place, its tag.
struct Union {
    nfa: Arc<Nfa>,
    kept: Vec<bool>,
    /// Identifies it for its DFAs in [`UNIONS`].
    id: u64,
    /// The places it's asked at, if not all.
    places: Option<Places>,
}

/// Where the patterns of an automaton can start, as their checks before
/// running say, at a place that isn't the text's, a line's or the
/// search's start nor the end (where it's always asked): for each byte
/// just before, its row of the bytes at the place, as bits.
struct Places {
    row_of: [u8; 256],
    rows: Vec<[u64; 4]>,
}

impl Places {
    /// For `patterns`, unless they can start almost anywhere.
    fn new(patterns: &[&Regex]) -> Option<Places> {
        let word =
            |b: usize| b < 128 && ((b as u8).is_ascii_alphanumeric() || b == usize::from(b'_'));
        let mask = |f: &dyn Fn(usize) -> bool| {
            let mut out = [0u64; 4];
            for b in (0..256).filter(|&b| f(b)) {
                out[b / 64] |= 1 << (b % 64);
            }
            out
        };
        // Not knowing what a byte of several is a part of, a boundary can
        // be there; a place is never inside a character.
        let words = mask(&|b| word(b) || b >= 0xC0);
        let others = mask(&|b| !word(b) && !(0x80..0xC0).contains(&b));
        let lead = mask(&|b| !(0x80..0xC0).contains(&b));
        // A word's byte, another, or one of several bytes.
        let class = |b: usize| match b {
            0x80.. => 2,
            _ if word(b) => 1,
            _ => 0,
        };
        let masks = [words, others, lead];
        let add = |row: &mut [u64; 4], at: &[u64; 4], boundary: bool, class: usize| {
            let m = if boundary { &masks[class] } else { &lead };
            for k in 0..4 {
                row[k] |= at[k] & m[k];
            }
        };
        // The patterns any byte can come before make a row for each class;
        // those with a look-behind are added by byte.
        let mut base = [[0u64; 4]; 3];
        let mut behind = Vec::new();
        for r in patterns {
            let (before, at, boundary) = r.starts_between();
            if before == [u64::MAX; 4] {
                for (c, row) in base.iter_mut().enumerate() {
                    add(row, &at, boundary, c);
                }
            } else {
                behind.push((before, at, boundary));
            }
        }
        let count = |row: &[u64; 4]| row.iter().map(|w| w.count_ones()).sum::<u32>();
        // Little to skip: not worth asking (192 bytes can start a
        // character).
        let enough = 192 * 3 / 4;
        if base.iter().all(|row| count(row) >= enough) {
            return None;
        }
        // The keys met (a few), and their rows.
        let mut known: Vec<Vec<u64>> = Vec::new();
        let mut rows: Vec<[u64; 4]> = Vec::new();
        let mut row_of = [0u8; 256];
        let mut allowed = 0;
        let mut key = Vec::new();
        for b in 0..256 {
            let c = class(b);
            key.clear();
            key.push(c as u64);
            key.resize(1 + behind.len().div_ceil(64), 0);
            for (i, (before, _, _)) in behind.iter().enumerate() {
                if before[b / 64] >> (b % 64) & 1 != 0 {
                    key[1 + i / 64] |= 1 << (i % 64);
                }
            }
            let i = match known.iter().position(|k| *k == key) {
                Some(i) => i as u8,
                None => {
                    let mut row = base[c];
                    for (before, at, boundary) in &behind {
                        if before[b / 64] >> (b % 64) & 1 != 0 {
                            add(&mut row, at, *boundary, c);
                        }
                    }
                    let i = u8::try_from(rows.len()).ok()?;
                    rows.push(row);
                    known.push(key.clone());
                    i
                }
            };
            row_of[b] = i;
            allowed += count(&rows[usize::from(i)]);
        }
        (allowed < 256 * enough).then_some(Places { row_of, rows })
    }

    #[inline]
    fn allows(&self, before: u8, at: u8) -> bool {
        let row = &self.rows[usize::from(self.row_of[usize::from(before)])];
        row[usize::from(at) / 64] >> (at % 64) & 1 != 0
    }
}

/// Calls before a scanner's automaton is made (in the tests, made at once,
/// and every call checked against the patterns searched one by one).
const HOT: u32 = 256;

/// Bytes an automaton reads from a place before taking every pattern it
/// hasn't ruled out as one that could match there.
const READ: usize = 256;

thread_local! {
    /// Each scanner's DFA, on this thread.
    static UNIONS: std::cell::RefCell<HashMap<u64, Dfa, IdHash>> =
        std::cell::RefCell::new(HashMap::default());
}

/// What each pattern of each scanner last found on the current text: a
/// search from a later position finds the same, unless it started before
/// (vscode-oniguruma's cache).
pub(crate) struct ScanMemo {
    entries: std::collections::HashMap<u64, Vec<Option<Remembered>>, IdHash>,
    /// Where each byte last occurs in the texts last searched (a line, and
    /// the captures in it, each its own text): (epoch, from, the table). A
    /// table covers its text from where its first search started on (a
    /// capture's text is the line up to the capture, and its searches start
    /// at the capture). The one in use, and when each was last turned to:
    /// the line's own is kept while its captures come and go.
    tables: [(u64, usize, Box<[u32; 256]>); TABLES],
    current: usize,
    used: [u64; TABLES],
    tick: u64,
}

/// The texts whose tables a [`ScanMemo`] keeps.
const TABLES: usize = 4;

impl ScanMemo {
    /// Lets go of what's remembered for each scanner if more than `keep`
    /// scanners have some: it's only good for the text it was found in
    /// (a line), and is kept between lines so they don't allocate.
    pub(crate) fn trim(&mut self, keep: usize) {
        if self.entries.len() > keep {
            self.entries = Default::default();
        }
    }
}

impl Default for ScanMemo {
    fn default() -> Self {
        ScanMemo {
            entries: Default::default(),
            tables: std::array::from_fn(|_| (u64::MAX, 0, Box::new([0; 256]))),
            current: 0,
            used: [0; TABLES],
            tick: 0,
        }
    }
}

/// Hashes scanner ids, which are distinct counters: as they are.
type IdHash = std::hash::BuildHasherDefault<IdHasher>;

#[derive(Default)]
struct IdHasher(u64);

impl std::hash::Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(b);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
}

/// (text epoch, searched from, what was found).
/// (text epoch, searched from, searched up to (for nothing found), what
/// was found).
type Remembered = (u64, usize, usize, Option<Captures>);

impl ScanMemo {
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    /// Ready for a search of `line` (text epoch `epoch`) from `start`.
    #[inline]
    fn see(&mut self, line: &str, start: usize, epoch: u64) {
        // Mostly the text of the last search.
        let (e, from, _) = &self.tables[self.current];
        if *e == epoch && *from <= start {
            return;
        }
        self.see_another(line, start, epoch);
    }

    #[cold]
    fn see_another(&mut self, line: &str, start: usize, epoch: u64) {
        self.tick += 1;
        if let Some(i) = self
            .tables
            .iter()
            .position(|(e, from, _)| *e == epoch && *from <= start)
        {
            self.current = i;
            self.used[i] = self.tick;
            return;
        }
        // The one longest unused.
        let i = (0..TABLES).min_by_key(|&i| self.used[i]).unwrap_or(0);
        self.used[i] = self.tick;
        let t = &mut self.tables[i];
        crate::regex::last_bytes(line, start, &mut t.2);
        t.0 = epoch;
        t.1 = start;
        self.current = i;
    }
}

fn next_scanner_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Whether a pattern has `\G` outside a character class... or anywhere:
/// as vscode-oniguruma's `hasGAnchor`, any `\G` counts.
fn has_g_anchor(source: &str) -> bool {
    let b = source.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] == b'\\' {
            if b[i + 1] == b'G' {
                return true;
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    false
}

impl Scanner {
    /// A scanner of `sources`, their patterns from `regexes`. With
    /// `resolved`, the `end` or `while` pattern has a match's text filled
    /// in for its back references: it's compiled for this scanner alone,
    /// as a grammar would otherwise keep one for every text it met.
    pub(crate) fn new(sources: &[(String, RuleId)], regexes: &Regexes, resolved: bool) -> Scanner {
        Scanner {
            patterns: sources
                .iter()
                .map(|(s, id)| {
                    let regex = if resolved && (*id == END_RULE || *id == WHILE_RULE) {
                        Regex::new(s).ok().map(Arc::new)
                    } else {
                        regexes.get(s)
                    };
                    (regex, *id)
                })
                .collect(),
            anchored: sources.iter().map(|(s, _)| has_g_anchor(s)).collect(),
            id: next_scanner_id(),
            calls: std::sync::atomic::AtomicU32::new(0),
            members: sources
                .iter()
                .enumerate()
                .filter(|(_, (_, id))| !(resolved && (*id == END_RULE || *id == WHILE_RULE)))
                .map(|(i, _)| i)
                .collect(),
            unions: regexes.unions.clone(),
            union: OnceLock::new(),
        }
    }

    /// Its automaton, and the patterns searched each on its own, made the
    /// first time they're wanted.
    fn union(&self) -> Option<&Made> {
        self.union
            .get_or_init(|| {
                let regexes: Vec<Option<&Arc<Regex>>> = self
                    .members
                    .iter()
                    .map(|&i| self.patterns[i].0.as_ref())
                    .collect();
                let key: Vec<usize> = regexes
                    .iter()
                    .map(|r| r.map_or(0, |r| Arc::as_ptr(r) as usize))
                    .collect();
                // Made outside the lock (a scanner of another thread may
                // make the same; the first kept).
                let known = self
                    .unions
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(&key)
                    .cloned();
                let union = match known {
                    Some(u) => u,
                    None => {
                        // Each pattern's own NFA (made once, whatever
                        // scanners it's in), copied in.
                        let parts: Vec<Option<&Nfa>> = regexes
                            .iter()
                            .map(|r| r.and_then(|r| r.nfa()).map(|n| &**n))
                            .collect();
                        // What can come before each: its automaton starts only
                        // where that can.
                        let before: Vec<Option<([u64; 4], bool)>> = regexes
                            .iter()
                            .map(|r| r.and_then(|r| r.before_bits()))
                            .collect();
                        let made = Nfa::union(&parts).map(|(mut nfa, kept)| {
                            nfa.gate(&before);
                            let patterns: Vec<&Regex> = regexes
                                .iter()
                                .zip(&kept)
                                .filter_map(|(r, &k)| r.filter(|_| k).map(|r| &**r))
                                .collect();
                            Arc::new(Union {
                                nfa: Arc::new(nfa),
                                kept,
                                id: next_scanner_id(),
                                places: Places::new(&patterns),
                            })
                        });
                        self.unions
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .entry(key)
                            .or_insert(made)
                            .clone()
                    }
                }?;
                let ends = (0..self.patterns.len())
                    .filter(|i| !self.members.contains(i) && self.patterns[*i].0.is_some())
                    .collect();
                let big = self
                    .members
                    .iter()
                    .enumerate()
                    .filter(|&(t, &i)| !union.kept[t] && self.patterns[i].0.is_some())
                    .map(|(_, &i)| i)
                    .collect();
                Some(Made { union, ends, big })
            })
            .as_ref()
    }

    /// [`Scanner::find`] with its automaton: an `end` or `while` it doesn't
    /// hold first (remembered as by [`Scanner::find_one_by_one`]: an `end`
    /// often matches far on); then from `start`, place by place up to the
    /// best of those, the automaton's patterns that could match there tried
    /// in order; then the patterns too big for it, up to the best found.
    fn find_union(
        &self,
        made: &Made,
        line: &str,
        start: usize,
        cache: &mut Cache,
        memo: &mut ScanMemo,
        epoch: u64,
    ) -> Option<(RuleId, Captures)> {
        let bytes = line.as_bytes();
        let n = self.patterns.len();
        let last_bytes = &memo.tables[memo.current].2;
        let entries = &mut memo.entries;
        // What's remembered, for those searched on their own (if any).
        let remembered: &mut [Option<Remembered>] = if made.ends.is_empty() && made.big.is_empty() {
            &mut []
        } else {
            entries.entry(self.id).or_insert_with(|| vec![None; n])
        };
        let u = &made.union;
        // The best so far (where, which), and the captures if the
        // automaton's: each pattern searched on its own wins by matching
        // before it, or with it if it comes first.
        let mut best: Option<(usize, usize)> = None;
        let mut won: Option<Captures> = None;
        let mut alone = |j: usize,
                         best: &mut Option<(usize, usize)>,
                         won: &mut Option<Captures>,
                         cache: &mut Cache| {
            let before = best.map_or(usize::MAX, |(b, bi)| if j < bi { b + 1 } else { b });
            if let Some(at) =
                self.first_from(j, line, start, before, cache, remembered, epoch, last_bytes)
                && best.is_none_or(|(b, bi)| (at, j) < (b, bi))
            {
                *best = Some((at, j));
                *won = None;
            }
        };
        for &j in &made.ends {
            alone(j, &mut best, &mut won, cache);
        }
        UNIONS.with(|all| {
            let mut all = all.borrow_mut();
            if all.len() >= 1024 && !all.contains_key(&u.id) {
                all.clear();
            }
            let dfa = all.entry(u.id).or_insert_with(|| Dfa::new(u.nfa.clone()));
            // Bits by pattern, on the stack for up to 512.
            let words = self.members.len().div_ceil(64);
            let mut inline = [0u64; 8];
            let mut heap = Vec::new();
            let bits: &mut [u64] = if words <= inline.len() {
                &mut inline[..words]
            } else {
                heap.resize(words, 0);
                &mut heap
            };
            let last = best.map_or(bytes.len(), |(b, _)| b);
            let mut pos = start;
            'places: while pos <= last {
                // Past the start, the places no pattern can start at.
                if let Some(places) = &u.places
                    && pos > start
                {
                    while pos < last
                        && bytes[pos - 1] != b'\n'
                        && !places.allows(bytes[pos - 1], bytes[pos])
                    {
                        pos += 1;
                    }
                }
                dfa.candidates(bytes, pos, start, READ, bits);
                for (w, &word) in bits.iter().enumerate() {
                    let mut word = word;
                    while word != 0 {
                        let t = w * 64 + word.trailing_zeros() as usize;
                        word &= word - 1;
                        let Some(&i) = self.members.get(t) else {
                            continue;
                        };
                        // Where the best stands, only an earlier pattern wins.
                        if best.is_some_and(|(b, bi)| pos == b && i > bi) {
                            break 'places;
                        }
                        if let Some(Some(re)) = self.patterns.get(i).map(|p| &p.0)
                            && let Some(c) = re.try_at(line, pos, start, cache)
                        {
                            best = Some((pos, i));
                            won = Some(c);
                            break 'places;
                        }
                    }
                }
                pos += 1;
                while pos < bytes.len() && bytes[pos] & 0xC0 == 0x80 {
                    pos += 1;
                }
            }
        });
        for &j in &made.big {
            alone(j, &mut best, &mut won, cache);
        }
        let (_, i) = best?;
        if let Some(c) = won {
            return Some((self.patterns[i].1, c));
        }
        let (_, _, _, found) = remembered[i].as_ref()?;
        Some((self.patterns[i].1, found.clone()?))
    }

    /// The first match from `start` on `line` (text epoch `epoch`): its
    /// rule and captures.
    pub(crate) fn find(
        &self,
        line: &str,
        start: usize,
        cache: &mut Cache,
        memo: &mut ScanMemo,
        epoch: u64,
    ) -> Option<(RuleId, Captures)> {
        if memo.entries.len() > 4096 {
            memo.clear();
        }
        memo.see(line, start, epoch);
        // A scanner asked often enough asks its automaton.
        if self.patterns.len() > 1
            && (cfg!(test) || self.calls.load(std::sync::atomic::Ordering::Relaxed) >= HOT)
            && let Some(u) = self.union()
        {
            let found = self.find_union(u, line, start, cache, memo, epoch);
            #[cfg(test)]
            {
                let one_by_one = self.find_one_by_one(line, start, cache, memo, epoch);
                assert_eq!(
                    found.as_ref().map(|(r, c)| (*r, c.get(0))),
                    one_by_one.map(|(r, c)| (r, c.get(0))),
                    "the automaton and the patterns one by one differ from {start} on {line:?}"
                );
            }
            return found;
        }
        self.calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.find_one_by_one(line, start, cache, memo, epoch)
    }

    /// Pattern `i`'s first match from `start` that starts before `before`,
    /// as `remembered` (from an earlier search of the text of `epoch`) or
    /// searched for (and remembered): where it starts.
    #[allow(clippy::too_many_arguments)]
    fn first_from(
        &self,
        i: usize,
        line: &str,
        start: usize,
        before: usize,
        cache: &mut Cache,
        remembered: &mut [Option<Remembered>],
        epoch: u64,
        last_bytes: &[u32; 256],
    ) -> Option<usize> {
        let regex = self.patterns[i].0.as_ref()?;
        // From where to search, if at all: what's remembered may say
        // there's nothing to find before `before`, or what's first.
        let mut from = start;
        let known = match &remembered[i] {
            Some((g, f, upto, found)) if *g == epoch && *f <= start && !self.anchored[i] => {
                match found.as_ref().map(|c| c.get(0).map_or(usize::MAX, |r| r.0)) {
                    Some(at) if at >= start => Some(Some(at)),
                    Some(_) => None,
                    None if *upto >= before => Some(None),
                    None => {
                        from = (*upto).max(start);
                        None
                    }
                }
            }
            _ => None,
        };
        if let Some(at) = known {
            return at;
        }
        // A search that gives up finds nothing, as in VS Code.
        let f = regex
            .search_at_most(line, from, cache, last_bytes, before)
            .ok()
            .flatten();
        // Nothing in [start, from) either: what's found is the first from
        // `start`.
        let at = f.as_ref().map(|c| c.get(0).map_or(usize::MAX, |r| r.0));
        let upto = if f.is_some() { usize::MAX } else { before };
        remembered[i] = Some((epoch, start, upto, f));
        at
    }

    /// [`Scanner::find`] with the patterns searched one by one.
    fn find_one_by_one(
        &self,
        line: &str,
        start: usize,
        cache: &mut Cache,
        memo: &mut ScanMemo,
        epoch: u64,
    ) -> Option<(RuleId, Captures)> {
        memo.see(line, start, epoch);
        let n = self.patterns.len();
        let last_bytes = &memo.tables[memo.current].2;
        let entries = &mut memo.entries;
        let remembered = entries.entry(self.id).or_insert_with(|| vec![None; n]);
        let mut best: Option<(usize, usize)> = None;
        for i in 0..n {
            // A later pattern wins only by matching before the best so far:
            // it's searched no further.
            let before = best.map_or(usize::MAX, |(b, _)| b);
            let at = self.first_from(i, line, start, before, cache, remembered, epoch, last_bytes);
            let Some(at) = at else { continue };
            if best.is_none_or(|(b, _)| at < b) {
                best = Some((at, i));
                if at == start {
                    break;
                }
            }
        }
        let (_, i) = best?;
        let (_, _, _, found) = remembered[i].as_ref()?;
        Some((self.patterns[i].1, found.clone()?))
    }
}

impl std::fmt::Debug for Scanner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Scanner({} patterns)", self.patterns.len())
    }
}

/// A rule's scanners, compiled on first use: one per `\A`/`\G` variant.
#[derive(Debug, Default)]
pub(crate) struct Scanners {
    variants: [OnceLock<Scanner>; 4],
}

impl Scanners {
    pub(crate) fn get(
        &self,
        allow_a: bool,
        allow_g: bool,
        build: impl FnOnce() -> Scanner,
    ) -> &Scanner {
        let i = (allow_a as usize) << 1 | allow_g as usize;
        self.variants[i].get_or_init(build)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources() {
        let s = Source::new(r"a\z");
        assert_eq!(s.source, r"a$(?!\n)(?<!\n)");
        let s = Source::new(r"\G\Ax\\G");
        assert!(s.has_anchor);
        assert_eq!(s.anchored(false, true), "\\G\\\u{FFFF}x\\\\G");
        assert_eq!(s.anchored(true, false), "\\\u{FFFF}\\Ax\\\\G");
        assert!(Source::new(r"(\1)").has_back_references);
        // Escapes of characters of several bytes, and a `\` at the end.
        let s = Source::new("\\é\\G");
        assert!(s.has_anchor && s.source == "\\é\\G");
        assert_eq!(Source::new("x\\").source, "x\\");
        assert!(!Source::new("\\é").has_anchor);
        assert_eq!(Source::new("\\é\\z").source, "\\é$(?!\\n)(?<!\\n)");
    }

    #[test]
    fn captures_in_names() {
        assert!(has_captures("meta.$1.x"));
        assert!(has_captures("a.${2:/downcase}"));
        assert!(!has_captures("a.$b"));
    }
}

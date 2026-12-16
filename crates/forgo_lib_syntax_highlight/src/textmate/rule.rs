//! Compiled rules and their patterns, after vscode-textmate's `rule.ts`:
//! a pattern's source with `\z` rewritten, its `\A` and `\G` disabled where
//! they can't match, and back references to `begin` filled into `end`.

use crate::regex::{Cache, Captures, Regex};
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
        }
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
}

impl Regexes {
    /// For a grammar made of the grammars with these scopes.
    pub(crate) fn new<'a>(scopes: impl Iterator<Item = &'a str>) -> Regexes {
        Regexes {
            compiled: Mutex::default(),
            files: super::stored::files(scopes).into_boxed_slice(),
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
}

/// What each pattern of each scanner last found on the current text: a
/// search from a later position finds the same, unless it started before
/// (vscode-oniguruma's cache).
pub(crate) struct ScanMemo {
    entries: std::collections::HashMap<u64, Vec<Option<Remembered>>, IdHash>,
    /// Where each byte last occurs in the text of `last_epoch`.
    last_bytes: Box<[u32; 256]>,
    last_epoch: u64,
}

impl Default for ScanMemo {
    fn default() -> Self {
        ScanMemo {
            entries: Default::default(),
            last_bytes: Box::new([0; 256]),
            last_epoch: u64::MAX,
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
        }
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
        if memo.last_epoch != epoch {
            crate::regex::last_bytes(line, &mut memo.last_bytes);
            memo.last_epoch = epoch;
        }
        let last_bytes = &*memo.last_bytes;
        let n = self.patterns.len();
        let remembered = memo.entries.entry(self.id).or_insert_with(|| vec![None; n]);
        let mut best: Option<(usize, usize)> = None;
        for (i, (regex, _)) in self.patterns.iter().enumerate() {
            let Some(regex) = regex else { continue };
            // A later pattern wins only by matching before the best so far:
            // it's searched no further.
            let before = best.map_or(usize::MAX, |(b, _)| b);
            // From where to search, if at all: what's remembered may say
            // there's nothing to find before `before`, or what's first.
            let mut from = start;
            // Where its match starts: remembered, or searched for.
            let remembered_at = match &remembered[i] {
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
            let at = match remembered_at {
                Some(at) => at,
                None => {
                    // A search that gives up finds nothing, as in VS Code.
                    let f = regex
                        .search_at_most(line, from, cache, last_bytes, before)
                        .ok()
                        .flatten();
                    // Nothing in [start, from) either: what's found is the
                    // first from `start`.
                    let at = f.as_ref().map(|c| c.get(0).map_or(usize::MAX, |r| r.0));
                    let upto = if f.is_some() { usize::MAX } else { before };
                    remembered[i] = Some((epoch, start, upto, f));
                    at
                }
            };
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

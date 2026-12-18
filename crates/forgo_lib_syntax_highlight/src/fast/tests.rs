//! Each fast lexer against the TextMate backend running VS Code's grammar
//! for its language: the same scopes for every character (the line breaks
//! included), on VS Code's colorize fixtures, on other files where they
//! have been fetched, and on random text.

use crate::{Grammars, Highlighter, Language, Render, Scope, State};
use std::collections::HashMap;
use std::path::Path;

/// Scope stacks, each a node: its parent and innermost scope. Stacks
/// compare by node, so texts nested a hundred thousand deep compare in
/// linear time.
#[derive(Default)]
struct Trie {
    nodes: Vec<(u32, Scope)>,
    children: HashMap<(u32, Scope), u32>,
}

impl Trie {
    fn child(&mut self, parent: u32, scope: Scope) -> u32 {
        let next = self.nodes.len() as u32 + 1;
        *self.children.entry((parent, scope)).or_insert_with(|| {
            self.nodes.push((parent, scope));
            next
        })
    }

    fn names(&self, mut node: u32) -> String {
        let mut v = Vec::new();
        while node != 0 {
            let (parent, scope) = self.nodes[node as usize - 1];
            v.push(scope.as_str());
            node = parent;
        }
        v.reverse();
        v.join(" ")
    }
}

/// The rendered text, cut where the scopes open around it change.
struct Runs<'t> {
    trie: &'t mut Trie,
    open: Vec<u32>,
    runs: Vec<(String, u32)>,
}

impl Render for Runs<'_> {
    fn push(&mut self, scope: Scope) {
        let top = self.open.last().copied().unwrap_or(0);
        let node = self.trie.child(top, scope);
        self.open.push(node);
    }
    fn pop(&mut self) {
        self.open.pop();
    }
    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let top = self.open.last().copied().unwrap_or(0);
        match self.runs.last_mut() {
            Some((t, s)) if *s == top => t.push_str(text),
            _ => self.runs.push((text.to_string(), top)),
        }
    }
}

type Highlighted = Vec<(String, u32)>;

fn runs(trie: &mut Trie, language: &Language, text: &str) -> Highlighted {
    let mut r = Runs {
        trie,
        open: Vec::new(),
        runs: Vec::new(),
    };
    Highlighter::new(language).render(text, &mut r);
    r.runs
}

/// Line by line, each line's scopes opened again from the state.
fn runs_by_line(trie: &mut Trie, language: &Language, text: &str) -> (Highlighted, State) {
    let mut r = Runs {
        trie,
        open: Vec::new(),
        runs: Vec::new(),
    };
    let mut h = Highlighter::new(language);
    let mut state = language.start();
    for line in text.split_inclusive('\n') {
        h.render_line(&mut state, line, &mut r);
    }
    (r.runs, state)
}

/// Where two highlightings first differ, if they do.
fn first_difference(trie: &Trie, text: &str, a: &Highlighted, b: &Highlighted) -> Option<String> {
    let per_byte = |runs: &Highlighted| {
        let mut v = Vec::new();
        for (t, s) in runs {
            v.extend(std::iter::repeat_n(*s, t.len()));
        }
        v
    };
    let (pa, pb) = (per_byte(a), per_byte(b));
    let at = (0..pa.len().max(pb.len())).find(|&i| pa.get(i) != pb.get(i))?;
    let line = text[..at.min(text.len())].matches('\n').count() + 1;
    let start = text[..at.min(text.len())].rfind('\n').map_or(0, |i| i + 1);
    let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    let shown = &text[start..end.min(start + 200)];
    Some(format!(
        "line {line}, byte {} of {shown:?}:\n  fast     {:?}\n  textmate {:?}",
        at - start,
        pa.get(at).map(|&n| trie.names(n)),
        pb.get(at).map(|&n| trie.names(n)),
    ))
}

/// The languages with fast lexers in this build: each with its TextMate
/// version.
fn pairs() -> Vec<(&'static Language, Language)> {
    let grammars = Grammars::builtin();
    Language::all()
        .filter(|l| l.fast().is_some())
        .map(|l| {
            let tm = grammars.language(l.scope().as_str()).unwrap();
            assert!(tm.textmate().is_some(), "{}", l.name());
            (l, tm)
        })
        .collect()
}

fn check(fast: &Language, textmate: &Language, name: &str, text: &str, failures: &mut Vec<String>) {
    let mut trie = Trie::default();
    let a = runs(&mut trie, fast, text);
    let b = runs(&mut trie, textmate, text);
    if let Some(d) = first_difference(&trie, text, &a, &b) {
        failures.push(format!("{} {name}: {d}", fast.name()));
        return;
    }
    let (lines, _) = runs_by_line(&mut trie, fast, text);
    if let Some(d) = first_difference(&trie, text, &lines, &a) {
        failures.push(format!("{} {name}, line by line: {d}", fast.name()));
    }
}

#[test]
fn every_fast_language_has_a_grammar() {
    let pairs = pairs();
    for (feature, name) in [
        (cfg!(feature = "lang-json"), "json"),
        (cfg!(feature = "lang-jsonc"), "jsonc"),
        (cfg!(feature = "lang-jsonl"), "jsonl"),
        (cfg!(feature = "lang-rust"), "rust"),
    ] {
        assert_eq!(
            pairs.iter().any(|(l, _)| l.name() == name),
            feature,
            "{name}"
        );
    }
    for (fast, textmate) in &pairs {
        assert_eq!(fast.scope(), textmate.scope());
    }
}

/// VS Code's colorize fixtures, each through every fast lexer (not only
/// its own language's: other languages' code is good random text), and
/// JSONTestSuite's files where `forgo_lib_json` has fetched them.
#[test]
fn same_as_textmate_on_files() {
    let pairs = pairs();
    if pairs.is_empty() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    let fixtures = root.join(
        "../forgo_lib_languages/vscode-data/extensions/vscode-colorize-tests/test/colorize-fixtures",
    );
    if fixtures.exists() {
        files.push(fixtures);
    } else {
        assert!(
            std::env::var_os("VSCODE_DATA_REQUIRED").is_none(),
            "vscode-data/ is missing: run crates/forgo_lib_languages/scripts/fetch-vscode.sh"
        );
    }
    let suite = root.join("../forgo_lib_json/tests/json-test-suite-data/test_parsing");
    if suite.exists() {
        files.push(suite);
    }
    // Real Rust: this crate's own code (not its generated tables).
    files.push(root.join("src"));
    files.push(root.join("src/fast"));
    files.push(root.join("src/textmate"));
    let mut failures = Vec::new();
    let mut checked = 0;
    for dir in files {
        let mut names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        names.sort();
        for name in names {
            let Ok(text) = std::fs::read_to_string(dir.join(&name)) else {
                continue;
            };
            if text.len() > 200_000 {
                continue;
            }
            for (fast, textmate) in &pairs {
                // Other languages' fixtures only through a lexer of
                // their own kind of syntax: brackets and strings.
                check(fast, textmate, &name, &text, &mut failures);
                checked += 1;
            }
        }
    }
    let shown: Vec<_> = failures.iter().take(10).collect();
    assert!(
        failures.is_empty(),
        "{} of {checked} differ: {shown:#?}",
        failures.len()
    );
}

/// A small, fixed generator: the tests are the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Pieces of text for random documents: characters whose class (word,
/// digit, space) only Unicode knows, and some of everything.
const COMMON: &[&str] = &[
    " ", " ", "\n", "\n", "\t", "\r\n", "\r", "é", "\u{663}", "\u{a0}", "\u{2028}", "\u{b}",
    "\u{85}", "\u{3000}", "x", "_", "0", "1", "#", "'", "`", "$", "(", ")", "<", ">", "=", ";",
    "{", "}", "[", "]", "\"", ":", ",", "/", "*", "\\", ".", "-", "+",
];

/// Each language's syntax and its edges.
fn pieces(language: &str) -> &'static [&'static str] {
    match language {
        "rust" => RUST,
        _ => JSON,
    }
}

const RUST: &[&str] = &[
    "fn ",
    "fn",
    "foo",
    "Foo",
    "FOO",
    "MAX_X",
    "r#",
    "r#crate",
    "r#foo",
    "'a",
    "&'a",
    "'a'",
    "b'",
    "b\"",
    "br#\"",
    "r#\"",
    "\"#",
    "\"##",
    "cr\"",
    "cr#\"",
    "c\"",
    "#[",
    "#![",
    "::",
    "==",
    "=>",
    "->",
    "<-",
    "!",
    "!=",
    "&&",
    "||",
    "|",
    "&",
    "&=",
    "+=",
    "<<=",
    ">>=",
    "<<",
    ">>",
    "^",
    "%",
    "..",
    "..=",
    "...",
    "@",
    "?",
    "$",
    "$crate",
    "$x:expr",
    "$T: ty",
    "$x : pat_param",
    "macro_rules! m {",
    "macro_rules! M {",
    "mod ",
    "xmod a",
    "use ",
    "use",
    "extern crate ",
    "pub",
    "pub(",
    "self",
    "Self",
    "super",
    "myself::",
    "const ",
    "const X",
    "true",
    "false",
    "1.5",
    "1e5",
    "1.5E-3f64",
    "0x1F",
    "0o7",
    "0b1",
    "1u8",
    "2.0f32",
    "1f32",
    "1.5a",
    "1.",
    "1_000",
    "\\u{1F600}",
    "\\u{1_F}",
    "\\x7f",
    "\\x8f",
    "\\n",
    "{}",
    "{x}",
    "Some",
    "None",
    "Ok",
    "Err",
    "bool",
    "char",
    "str",
    "u8",
    "i64",
    "f32",
    "usize",
    "struct ",
    "enum ",
    "trait ",
    "type ",
    "impl",
    "let ",
    "mut ",
    "x.y",
    "..x",
    " < ",
    ") > (",
    "] < [",
    "*x",
    "*",
    "/*",
    "*/",
    "/**",
    "/**/",
    "///",
    "//",
    "as",
    "dyn",
    "foo::<T>(",
    "Vec<",
    "Option<",
    "<[",
    "_A",
    "_a",
    "a!",
    "A!",
    "x(",
    "if ",
    "while",
    "match",
    "return",
    "await",
    "unsafe",
    "where",
];

const JSON: &[&str] = &[
    "{",
    "}",
    "[",
    "]",
    "\"",
    ":",
    ",",
    " ",
    "\n",
    "\n",
    "\t",
    "\r\n",
    "/",
    "*",
    "\\",
    "u",
    "0",
    "1",
    "9",
    "-",
    "+",
    ".",
    "e",
    "E",
    "true",
    "false",
    "null",
    "t",
    "x",
    "_",
    "é",
    "\u{663}",
    "\u{a0}",
    "\u{2028}",
    "\u{b}",
    "\u{85}",
    "\u{3000}",
    "\"a\"",
    "\"key\": ",
    "//",
    "/*",
    "*/",
    "/**",
    "/**/",
    "\\u12",
    "\\u00aF",
    "\\n",
    "\\q",
    "\\é",
    "12.5e-3",
    "-0",
    "0.",
    "1e",
    "1E+",
    "#",
    "'",
    "`",
    "$",
    "(",
    ")",
    "<",
    ">",
    "=",
    ";",
    "\r",
];

#[test]
fn same_as_textmate_on_random_text() {
    let pairs = pairs();
    let mut failures = Vec::new();
    for (fast, textmate) in &pairs {
        let own = pieces(fast.name());
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for case in 0..3000 {
            let len = rng.below(80);
            let text: String = (0..len)
                .map(|_| match rng.below(3) {
                    0 => COMMON[rng.below(COMMON.len())],
                    _ => own[rng.below(own.len())],
                })
                .collect();
            check(
                fast,
                textmate,
                &format!("case {case} {text:?}"),
                &text,
                &mut failures,
            );
        }
    }
    let shown: Vec<_> = failures.iter().take(10).collect();
    assert!(failures.is_empty(), "{} differ: {shown:#?}", failures.len());
}

/// An editor's way: a line's state decides whether the lines after it
/// need highlighting again.
#[test]
fn states_compare_by_what_is_open() {
    let Some(json) = Language::all().find(|l| l.fast().is_some()) else {
        return;
    };
    let after = |text: &str| runs_by_line(&mut Trie::default(), json, text).1;
    assert_eq!(after("{\"a\": [1,\n"), after("{\"b\": [true, 2,\n"));
    assert_ne!(after("{\"a\": [1,\n"), after("{\"a\": {\n"));
    assert_ne!(after("[\"a\n"), after("[\"a\"\n"));
    assert_eq!(after("/* a\n"), after("/* b\n"));
    assert_ne!(after("/* a\n"), after("/** a\n"));
    assert_eq!(after("[1]\n"), json.start());
}

/// Text nested a hundred thousand deep, on one line and over many: both
/// backends highlight it alike, without recursing down their stacks (which
/// overflowed the call stack once) or comparing whole stacks per token.
#[test]
fn deep_nesting() {
    let pairs = pairs();
    let texts = [
        "[".repeat(100_000),
        "{\"a\":".repeat(30_000) + &"}".repeat(30_000),
        // Each line starts inside all the scopes before it: lines cost
        // their depth (in VS Code too), so fewer of them.
        "[\n".repeat(2_000),
    ];
    let mut failures = Vec::new();
    for (fast, textmate) in &pairs {
        for (i, text) in texts.iter().enumerate() {
            check(fast, textmate, &format!("text {i}"), text, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

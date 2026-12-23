//! Oniguruma's own tests (`test/test_utf8.c` at v6.9.10, fetched by
//! `scripts/fetch-oniguruma-tests.sh`), and tests of our own.
//!
//! Each `x2`, `x3`, `n` and `e` line is read from the C source: a pattern
//! and a subject as C string literals, and the match expected. Patterns
//! and subjects that aren't UTF-8 (a few test invalid bytes) are skipped.
//! `tests/oniguruma_known_failures.txt` lists the cases that fail, by line,
//! with why; the test fails if one of them passes, or any other fails.

use super::{Cache, Options, Regex};
use std::collections::BTreeMap;
use std::path::Path;

/// One test case.
#[derive(Debug)]
struct Case {
    line: usize,
    pattern: Vec<u8>,
    subject: Vec<u8>,
    expect: Expect,
}

#[derive(Debug)]
enum Expect {
    /// Group `mem`'s range.
    Match {
        from: usize,
        to: usize,
        mem: usize,
    },
    NoMatch,
    Error,
}

/// The C string literal at the start of `s` (after spaces): its bytes,
/// and the rest of `s`.
fn c_string(s: &str) -> Option<(Vec<u8>, &str)> {
    let s = s.trim_start();
    let b = s.as_bytes();
    if b.first() != Some(&b'"') {
        return None;
    }
    let mut out = Vec::new();
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            b'"' => return Some((out, &s[i + 1..])),
            b'\\' => {
                i += 1;
                let c = *b.get(i)?;
                match c {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'f' => out.push(0x0c),
                    b'v' => out.push(0x0b),
                    b'a' => out.push(0x07),
                    b'b' => out.push(0x08),
                    b'x' => {
                        let mut v: u32 = 0;
                        let mut n = 0;
                        while let Some(d) = b.get(i + 1).and_then(|&c| (c as char).to_digit(16)) {
                            v = v * 16 + d;
                            i += 1;
                            n += 1;
                        }
                        if n == 0 {
                            return None;
                        }
                        out.push(v as u8);
                    }
                    b'0'..=b'7' => {
                        let mut v: u32 = (c - b'0') as u32;
                        let mut n = 1;
                        while n < 3 {
                            match b.get(i + 1) {
                                Some(&d @ b'0'..=b'7') => {
                                    v = v * 8 + (d - b'0') as u32;
                                    i += 1;
                                    n += 1;
                                }
                                _ => break,
                            }
                        }
                        out.push(v as u8);
                    }
                    b'u' | b'U' => {
                        let n = if c == b'u' { 4 } else { 8 };
                        let hex = std::str::from_utf8(b.get(i + 1..i + 1 + n)?).ok()?;
                        let ch = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
                        let mut buf = [0; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        i += n;
                    }
                    c => out.push(c),
                }
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    None
}

fn number(s: &str) -> Option<(i64, &str)> {
    let s = s.trim_start().strip_prefix(',')?.trim_start();
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '-'))
        .unwrap_or(s.len());
    Some((s[..end].parse().ok()?, &s[end..]))
}

fn cases(source: &str) -> Vec<Case> {
    let mut out = Vec::new();
    let mut in_comment = false;
    for (i, raw) in source.lines().enumerate() {
        let line = raw.trim_start();
        if in_comment {
            if line.contains("*/") {
                in_comment = false;
            }
            continue;
        }
        if line.starts_with("/*") && !line.contains("*/") {
            in_comment = true;
            continue;
        }
        let (kind, rest) = match line.split_once('(') {
            Some((k @ ("x2" | "x3" | "n" | "e"), rest)) => (k, rest),
            _ => continue,
        };
        let Some((pattern, rest)) = c_string(rest) else {
            continue;
        };
        let Some((subject, rest)) = rest.trim_start().strip_prefix(',').and_then(c_string) else {
            continue;
        };
        let expect = match kind {
            "x2" | "x3" => {
                let Some((from, rest)) = number(rest) else {
                    continue;
                };
                let Some((to, rest)) = number(rest) else {
                    continue;
                };
                let mem = if kind == "x3" {
                    match number(rest) {
                        Some((m, _)) => m as usize,
                        None => continue,
                    }
                } else {
                    0
                };
                Expect::Match {
                    from: from as usize,
                    to: to as usize,
                    mem,
                }
            }
            "n" => Expect::NoMatch,
            _ => Expect::Error,
        };
        out.push(Case {
            line: i + 1,
            pattern,
            subject,
            expect,
        });
    }
    out
}

/// Runs a case: `Ok` if it passes, else what happened.
fn run(case: &Case) -> Result<(), String> {
    let (Ok(pattern), Ok(subject)) = (
        std::str::from_utf8(&case.pattern),
        std::str::from_utf8(&case.subject),
    ) else {
        return Ok(()); // not UTF-8: skipped
    };
    let options = Options {
        capture_group: false,
        ignore_case: false,
    };
    let re = match Regex::with_options(pattern, options) {
        Ok(re) => re,
        Err(e) => {
            return match case.expect {
                Expect::Error => Ok(()),
                _ => Err(format!("error {e}")),
            };
        }
    };
    let mut cache = Cache::default();
    let found = re.search(subject, 0, &mut cache);
    match (&case.expect, found) {
        (Expect::Error, Err(_)) => Ok(()),
        (Expect::Error, _) => Err("no error".into()),
        (_, Err(_)) => Err("limit".into()),
        (Expect::NoMatch, Ok(None)) => Ok(()),
        (Expect::NoMatch, Ok(Some(c))) => Err(format!("matched {:?}", c.get(0))),
        (Expect::Match { .. }, Ok(None)) => Err("no match".into()),
        (Expect::Match { from, to, mem }, Ok(Some(c))) => {
            let got = c.get(*mem);
            if got == Some((*from, *to)) {
                Ok(())
            } else {
                Err(format!("got {got:?}"))
            }
        }
    }
}

fn utf8_case(case: &Case) -> bool {
    std::str::from_utf8(&case.pattern).is_ok() && std::str::from_utf8(&case.subject).is_ok()
}

#[test]
fn oniguruma() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/oniguruma-data");
    let Ok(source) = std::fs::read_to_string(dir.join("test_utf8.c")) else {
        assert!(
            std::env::var_os("ONIGURUMA_TESTS_REQUIRED").is_none(),
            "tests/oniguruma-data is missing: run scripts/fetch-oniguruma-tests.sh"
        );
        eprintln!("skipped: run scripts/fetch-oniguruma-tests.sh for Oniguruma's tests");
        return;
    };
    let cases = cases(&source);
    assert!(cases.len() > 1400, "{} cases", cases.len());
    let known_text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/oniguruma_known_failures.txt"),
    )
    .unwrap_or_default();
    let known: BTreeMap<usize, &str> = known_text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let (n, why) = l.split_once(' ').unwrap_or((l, ""));
            Some((n.trim().parse().ok()?, why.trim()))
        })
        .collect();
    let mut unexpected = Vec::new();
    let mut fixed = Vec::new();
    let mut passed = 0;
    let mut skipped = 0;
    for case in &cases {
        if !utf8_case(case) {
            skipped += 1;
            continue;
        }
        let result =
            std::panic::catch_unwind(|| run(case)).unwrap_or_else(|_| Err("panic".to_string()));
        match (result, known.contains_key(&case.line)) {
            (Ok(()), false) => passed += 1,
            (Ok(()), true) => fixed.push(case.line),
            (Err(_), true) => {}
            (Err(why), false) => unexpected.push(format!(
                "{}: /{}/ {:?}: {why}",
                case.line,
                String::from_utf8_lossy(&case.pattern),
                String::from_utf8_lossy(&case.subject)
            )),
        }
    }
    eprintln!(
        "Oniguruma: {} cases, {passed} pass, {} known failures, {skipped} not UTF-8",
        cases.len(),
        known.len()
    );
    assert!(
        unexpected.is_empty() && fixed.is_empty(),
        "{} failing:\n{}\n\npassing but listed as known failures: {fixed:?}",
        unexpected.len(),
        unexpected.join("\n")
    );
}

fn find(pattern: &str, text: &str) -> Option<(usize, usize)> {
    let re = Regex::new(pattern).unwrap_or_else(|e| panic!("{pattern}: {e}"));
    re.search(text, 0, &mut Cache::default())
        .unwrap()
        .and_then(|c| c.get(0))
}

#[test]
fn basics() {
    assert_eq!(find("a+b", "xaaab"), Some((1, 5)));
    assert_eq!(find("(?<=a)b", "ab"), Some((1, 2)));
    assert_eq!(find("(?<!a)b", "ab"), None);
    assert_eq!(find("\\bfn\\b", "a fn b"), Some((2, 4)));
    assert_eq!(find("(?i)ÄB", "äb"), Some((0, 3)));
    assert_eq!(find("[[:alpha:]]+", "1é2"), Some((1, 3)));
    assert_eq!(find("(?x) a b # comment\n c", "abc"), Some((0, 3)));
}

/// Alternations tried by the byte at hand, literals and other
/// alternatives mixed (`Inst::Literals` with code): still the first
/// alternative that leads to a match, in order.
#[test]
fn alternations_by_first_byte() {
    let dispatched = |p: &str| {
        let re = Regex::new(p).unwrap();
        re.prog.literals.iter().any(|l| {
            l.alts
                .iter()
                .any(|a| matches!(a, super::compile::Literal::Code(_)))
        })
    };
    let cases = [
        // A later alternative, once an earlier one's match leads nowhere.
        ("(?:foo|f[a-z]+|fo|x|y\\d)bar", "fobar", Some((0, 5))),
        ("(?:a[a-z]|a|zz|q\\d)b", "ab", Some((0, 2))),
        // The first that matches wins, not the longest.
        ("(?:a[bc]|ab|abc|q)", "abc", Some((0, 2))),
        ("(?:abc|a[bc]|ab|q)", "abc", Some((0, 3))),
        // Folded case, characters of several bytes, look-behinds.
        ("(?i)(?:abc|x[yz]|q)", "..XZ", Some((2, 4))),
        ("(?:é|[à-ä]x|z)", "ãx", Some((0, 3))),
        ("(?:(?<=x)a|b|[cd])", "ya xa", Some((4, 5))),
        // Inside an atomic group, the choice is cut.
        ("(?>(?:a[a-z]|a|zz|q\\d))b", "ab", None),
    ];
    for (pattern, text, found) in cases {
        assert!(dispatched(pattern), "{pattern}");
        assert_eq!(find(pattern, text), found, "{pattern}");
    }
    // Groups inside alternatives.
    assert!(dispatched("(?:a(b)|c(d)|e(f))"));
    let re = Regex::new("(?:a(b)|c(d)|e(f))").unwrap();
    let c = re.search("xcd", 0, &mut Cache::default()).unwrap().unwrap();
    assert_eq!(
        (c.get(0), c.get(1), c.get(2)),
        (Some((1, 3)), None, Some((2, 3)))
    );
    // One that can match empty: tried in order, without the byte.
    assert!(!dispatched("(?:a|b*|c)d"));
    assert_eq!(find("(?:a|b*|c)d", "cd"), Some((0, 2)));
}

/// Captures of a match: the whole, then each group.
fn groups(pattern: &str, text: &str) -> Option<Vec<Option<(usize, usize)>>> {
    let re = Regex::new(pattern).unwrap_or_else(|e| panic!("{pattern}: {e}"));
    let c = re.search(text, 0, &mut Cache::default()).unwrap()?;
    Some((0..=re.groups()).map(|g| c.get(g)).collect())
}

/// Runs give back to where what follows matches (the answers are
/// Oniguruma 6.9.8's).
#[test]
fn runs_give_back() {
    let cases = [
        ("a.*b", "axxbxxbyy", vec![Some((0, 7))]),
        ("[^{]*;", "abc;def;ghi", vec![Some((0, 8))]),
        ("(?=[^{]*;)\\w+", "abc def;", vec![Some((0, 3))]),
        (".*é", "aéxéy", vec![Some((0, 6))]),
        ("\\s*(;)", "  ;", vec![Some((0, 3)), Some((2, 3))]),
        // What follows starts with `x`, after an assertion.
        ("x*\\bx", "xxx", vec![Some((0, 1))]),
        ("[a-z]*(?<=c)d", "abcd", vec![Some((0, 4))]),
    ];
    for (pattern, text, found) in cases {
        assert_eq!(groups(pattern, text), Some(found), "{pattern}");
    }
}

/// A look-behind whose alternatives differ in length, with groups, tries
/// at each start only the alternatives that can reach it (the answers are
/// Oniguruma 6.9.8's).
#[test]
fn look_behinds_by_length() {
    // By length: an atomic group of look-behinds, one of them with no
    // room to vary.
    let by_length = |p: &str| {
        let re = Regex::new(p).unwrap();
        let insts = &re.prog.insts;
        insts.iter().any(|i| matches!(i, super::compile::Inst::AtomicStart))
            && insts.iter().any(|i| {
                matches!(i, super::compile::Inst::LookStart { behind: true, min, max, .. } if min == max)
            })
    };
    // (pattern, text, found, by length: else divided, as fixed lengths
    // are by Oniguruma).
    let cases = [
        (
            "(?<=(^|[^:])\\s|;|\\\\.)x",
            ": x a x",
            Some(vec![Some((6, 7)), Some((4, 5))]),
            true,
        ),
        (
            "(?<=(^|[^:])\\s|;)x",
            " x",
            Some(vec![Some((1, 2)), Some((0, 0))]),
            true,
        ),
        (
            "(?<=(a)|bc)d",
            "bcd ad",
            Some(vec![Some((2, 3)), None]),
            false,
        ),
        (
            "(?<=(é)|bc)d",
            "éd",
            Some(vec![Some((2, 3)), Some((0, 2))]),
            false,
        ),
        ("(?<=(^|[^:])\\s|;)x", "a:x", None, true),
    ];
    for (pattern, text, found, length) in cases {
        assert_eq!(by_length(pattern), length, "{pattern}");
        assert_eq!(groups(pattern, text), found, "{pattern}");
    }
    // Without groups, each alternative is a look-behind of its own.
    assert!(!by_length("(?<!ab|cde)x"));
    assert_eq!(find("(?<!ab|cde)x", "abx cdex zx"), Some((10, 11)));
}

/// Matches start only where one of a pattern's ways to start allows: a
/// line's start, the search's, the text's, or a byte (the answers are
/// Oniguruma 6.9.8's; `\x{FFFF}` is what `\G` becomes where a grammar's
/// rule can't use it).
#[test]
fn starts_from_each_branch() {
    let cases = [
        (
            "(^|\\x{FFFF})ab|^c",
            "xab\nab",
            0,
            vec![Some((4, 6)), Some((4, 4))],
        ),
        (
            "(^|\\x{FFFF})ab|^c",
            "x\u{FFFF}ab",
            0,
            vec![Some((1, 6)), Some((1, 4))],
        ),
        ("(^|\\x{FFFF})ab|^c", "xab\nc", 0, vec![Some((4, 5)), None]),
        (
            "(^|\\G)x|^y",
            "abxy\ny",
            2,
            vec![Some((2, 3)), Some((2, 2))],
        ),
        ("(^|\\G)x|^y", "abxy\ny", 1, vec![Some((5, 6)), None]),
        ("(?:\\A|z)q|^r", "zq", 0, vec![Some((0, 2))]),
        (
            "((^|\\x{FFFF})([ ]{2,4}|\\t))|(^[ \\t]*$)",
            "a  b\n   c",
            0,
            vec![Some((5, 8)), Some((5, 8)), Some((5, 5)), Some((5, 8)), None],
        ),
    ];
    for (pattern, text, start, found) in cases {
        let re = Regex::new(pattern).unwrap();
        assert!(re.prog.starts.is_some(), "{pattern}");
        let c = re.search(text, start, &mut Cache::default()).unwrap();
        let got = c.map(|c| (0..=re.groups()).map(|g| c.get(g)).collect::<Vec<_>>());
        assert_eq!(got, Some(found), "{pattern} on {text:?}");
    }
}

/// Where every way to start begins with a look-behind (or `^`), only
/// places after a byte it can end with are tried (the answers are
/// Oniguruma 6.9.8's).
#[test]
fn tried_after_what_look_behinds_end_with() {
    // (pattern, text, search start, found, filtered)
    let cases = [
        (
            "(?<=\\brange\\b|;|<=)\\s*x",
            "arange x; x <=x",
            0,
            (9, 11),
            true,
        ),
        (
            "(?<=\\brange\\b|;|<=)\\s*x",
            "arange x;  x <=x",
            9,
            (9, 12),
            true,
        ),
        ("(?<=\\]|\\))\\s*(?=\\()", "f(a) (b] (", 0, (4, 5), true),
        ("(?<=^|,)x", "x,x", 1, (2, 3), true),
        ("(?<=^|,)x", "ax\nx", 0, (3, 4), true),
        ("(?<=\\A|y)x", "xyx", 0, (0, 1), true),
        ("(?<=\\A|y)x", "zxyx", 0, (3, 4), true),
        // Characters of several bytes, and folded case (the Kelvin sign).
        ("(?<=é)x", "xéx", 0, (3, 4), true),
        ("(?<=[à-ä])x", "xàx", 0, (3, 4), true),
        ("(?i)(?<=k)x", "\u{212A}x", 0, (3, 4), true),
        // A way to start without one: no filter.
        ("(?<=a)x|y", "y ax", 0, (0, 1), false),
        // Negative look-behinds of one character: any byte but the ASCII
        // characters they match, and the text's start.
        ("(?<![_$[:alnum:]])foo", "afoo $foo foo", 0, (10, 13), true),
        ("(?<!a)x", "x", 0, (0, 1), true),
        ("(?<!a|b|c)x", "ax bx cx dx", 0, (10, 11), true),
        ("(?<!.)x", "ax\nx", 0, (3, 4), true),
        ("(?i)(?<!k)x", "Kx kx \u{212A}x ax", 0, (12, 13), true),
        ("(?<!é)x", "éx x", 0, (4, 5), true),
        // Each that begins a pattern holds, a positive one's too.
        ("\\b(?<!\\.)x", ".x ax x", 0, (6, 7), true),
        ("(?<=,)(?<!a)x", "ax,x", 0, (3, 4), true),
        // Of more than one character: no filter.
        ("(?<!ab)x", "abx bx", 0, (5, 6), false),
    ];
    // Both hold: only `,` before, not the start.
    let re = Regex::new("(?<=,)(?<!a)x").unwrap();
    let before = re.prog.before.as_ref().unwrap();
    assert!(
        before.bytes[usize::from(b',')] && !before.bytes[usize::from(b'b')] && !before.at_start
    );
    for (pattern, text, start, found, filtered) in cases {
        let re = Regex::new(pattern).unwrap();
        assert_eq!(re.prog.before.is_some(), filtered, "{pattern}");
        let c = re.search(text, start, &mut Cache::default()).unwrap();
        assert_eq!(
            c.and_then(|c| c.get(0)),
            Some(found),
            "{pattern} on {text:?}"
        );
    }
}

/// `.*` and `[\s\S]*` with no bound run to the line's end (or the
/// text's) at once and give back to where what follows can start: the same
/// matches as a character at a time.
#[test]
fn runs_to_the_end_and_back() {
    let cases = [
        // Given back to the last `=` before `b` (what follows starts with
        // `=`).
        ("a.*=b", "a1=b2=b3", Some((0, 7))),
        ("a.*?=b", "a1=b2=b3", Some((0, 4))),
        // A character of several bytes after it.
        ("x.*é", "xéaéb", Some((0, 6))),
        ("x.*é", "xab", None),
        // `.+` takes no newline, `[\s\S]*` does.
        ("a.+$", "a\nb", None),
        ("a.+b", "ab\nab", None),
        ("a[\\s\\S]*z", "ab\ncz", Some((0, 5))),
        ("a.*", "abc\ndef", Some((0, 3))),
        // What follows can start several ways: a character at a time.
        ("a.*[=:]b", "a=b:b=c", Some((0, 5))),
        // As JavaScript's grammar asks whether an arrow ends the line.
        ("=(?!\\s*.*=>\\s*$)", "a = b => ", Some((6, 7))),
        ("=(?!\\s*.*=>\\s*$)", "a = b", Some((2, 3))),
        ("(?=.*=>\\s*$)x", "x => ", Some((0, 1))),
        ("(?=.*=>\\s*$)x", "x =>y", None),
    ];
    for (pattern, text, found) in cases {
        let re = Regex::new(pattern).unwrap();
        let c = re.search(text, 0, &mut Cache::default()).unwrap();
        assert_eq!(c.and_then(|c| c.get(0)), found, "{pattern} on {text:?}");
    }
}

#[test]
fn captures_with_unnamed_groups() {
    // TextMate's option: named and unnamed groups both capture.
    let re = Regex::new("(a)(?<n>b)(c)").unwrap();
    let c = re.search("abc", 0, &mut Cache::default()).unwrap().unwrap();
    assert_eq!(c.get(1), Some((0, 1)));
    assert_eq!(c.get(2), Some((1, 2)));
    assert_eq!(c.get(3), Some((2, 3)));
    assert_eq!(re.groups(), 3);
}

#[test]
fn search_start_anchor() {
    let re = Regex::new("\\Gb").unwrap();
    let mut cache = Cache::default();
    assert_eq!(
        re.search("ab", 1, &mut cache)
            .unwrap()
            .and_then(|c| c.get(0)),
        Some((1, 2))
    );
    assert_eq!(re.search("ab", 0, &mut cache).unwrap(), None);
}

#[test]
fn limit() {
    let re = Regex::new("(a*)*b").unwrap();
    let text = "a".repeat(40);
    let r = re.search_with_limit(&text, 0, &mut Cache::default(), 100_000);
    assert!(r.is_err() || r.unwrap().is_none());
}

/// Every pattern of VS Code's grammars (fetched by
/// forgo_lib_languages' `scripts/fetch-vscode.sh`): `match`, `begin`, `end` and `while`, the
/// back references in `end` and `while` filled in as vscode-textmate fills
/// them. Each compiles, and searches a line of code without hitting the
/// limit.
#[test]
fn vscode_grammars() {
    let dir = languages().join("vscode-data");
    let Ok(list) = std::fs::read_to_string(languages().join("scripts/vscode.sha256")) else {
        panic!("scripts/vscode.sha256 is missing");
    };
    if !dir.join(".pinned-commit").exists() {
        assert!(
            std::env::var_os("VSCODE_DATA_REQUIRED").is_none(),
            "vscode-data/ is missing: run crates/forgo_lib_languages/scripts/fetch-vscode.sh"
        );
        eprintln!(
            "skipped: run crates/forgo_lib_languages/scripts/fetch-vscode.sh to compile VS Code's grammars' patterns"
        );
        return;
    }
    let mut patterns = Vec::new();
    for path in grammar_paths(&list) {
        let text = std::fs::read_to_string(dir.join(path)).unwrap();
        let doc =
            forgo_lib_json::Document::parse_with(&text, &forgo_lib_json::ParseOptions::jsonc())
                .unwrap();
        collect(doc.root(), path, &mut patterns);
    }
    assert!(patterns.len() > 15_000, "{}", patterns.len());
    let mut failures = Vec::new();
    let mut cache = Cache::default();
    let sample = "    let x = foo(bar, \"baz\\n\", 0x1F) + 'q' // comment <tag attr=\"v\"> {a: [1, 2.5e3]} $var @at #hash\n";
    for (path, key, pattern) in &patterns {
        match Regex::new(pattern) {
            Ok(re) => {
                if re
                    .search_with_limit(sample, 0, &mut cache, 1_000_000)
                    .is_err()
                {
                    failures.push(format!("{path} {key}: limit: {pattern}"));
                }
            }
            Err(e) => failures.push(format!(
                "{path} {key}: {e}: {}",
                pattern.chars().take(200).collect::<String>()
            )),
        }
    }
    eprintln!(
        "VS Code grammars: {} patterns, {} fail",
        patterns.len(),
        failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// forgo_lib_languages' crate: VS Code's grammars, fetched (`vscode-data/`,
/// by its `scripts/fetch-vscode.sh`) and built in (`grammars/`), are the
/// corpus these tests search with.
fn languages() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../forgo_lib_languages")
}

/// Every `match`, `begin`, `end` and `while` pattern of the built-in
/// grammars (committed, minified, in forgo_lib_languages' `grammars/`), as
/// written.
pub(crate) fn builtin_patterns() -> std::collections::BTreeSet<String> {
    fn walk(v: forgo_lib_json::Value<'_>, out: &mut std::collections::BTreeSet<String>) {
        use forgo_lib_json::Value;
        match v {
            Value::Object(o) => {
                for (k, v) in o.iter() {
                    match (k, v) {
                        ("match" | "begin" | "end" | "while", Value::String(s)) => {
                            out.insert(s.to_string());
                        }
                        (_, v) => walk(v, out),
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut out = std::collections::BTreeSet::new();
    let dir = languages().join("grammars");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("forgo_lib_languages' grammars/")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json") && !p.ends_with("languages.json"))
        .collect();
    files.sort();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let doc = forgo_lib_json::Document::parse(&text).unwrap();
        walk(doc.root(), &mut out);
    }
    assert!(out.len() > 5_000, "{} patterns", out.len());
    out
}

/// The JSON grammars in `scripts/vscode.sha256` (each line a hash, two
/// spaces and a path).
fn grammar_paths(list: &str) -> impl Iterator<Item = &str> {
    list.lines()
        .filter_map(|l| l.get(66..))
        .filter(|p| p.contains("/syntaxes/") && p.ends_with(".json"))
}

fn collect(v: forgo_lib_json::Value<'_>, path: &str, out: &mut Vec<(String, String, String)>) {
    use forgo_lib_json::Value;
    match v {
        Value::Object(o) => {
            for (k, v) in o.iter() {
                match (k, v) {
                    ("match" | "begin", Value::String(s)) => {
                        out.push((path.into(), k.into(), s.into()))
                    }
                    ("end" | "while", Value::String(s)) => {
                        // vscode-textmate fills in back references to
                        // `begin`'s captures with their (escaped) text.
                        let mut filled = String::new();
                        let mut chars = s.chars().peekable();
                        while let Some(c) = chars.next() {
                            if c == '\\' {
                                if let Some(d) = chars.peek().copied().filter(char::is_ascii_digit)
                                {
                                    chars.next();
                                    while chars.peek().is_some_and(char::is_ascii_digit) {
                                        chars.next();
                                    }
                                    let _ = d;
                                    filled.push('x');
                                    continue;
                                }
                                filled.push(c);
                                if let Some(n) = chars.next() {
                                    filled.push(n);
                                }
                                continue;
                            }
                            filled.push(c);
                        }
                        out.push((path.into(), k.into(), filled));
                    }
                    (_, v) => collect(v, path, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|v| collect(v, path, out)),
        _ => {}
    }
}

/// A search's result: each group's range, `None` for no match.
type Found<E> = Result<Option<Vec<Option<(usize, usize)>>>, E>;

/// The real Oniguruma 6.9.8, built by `scripts/build-oniguruma.sh`.
struct Oracle {
    child: std::process::Child,
    out: std::io::BufReader<std::process::ChildStdout>,
}

impl Oracle {
    fn start() -> Option<Oracle> {
        let path = std::env::var_os("ONIGURUMA_ORACLE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/oniguruma-6.9.8/oracle")
            });
        if !path.exists() {
            return None;
        }
        let mut child = std::process::Command::new(path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let out = std::io::BufReader::new(child.stdout.take()?);
        Some(Oracle { child, out })
    }

    fn ask(&mut self, head: &str, body: &str) -> String {
        use std::io::{BufRead, Write};
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin.write_all(head.as_bytes()).unwrap();
        stdin.write_all(body.as_bytes()).unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        line.trim_end().to_string()
    }

    /// `Ok(groups)` or `Err(code)`.
    fn compile(&mut self, pattern: &str) -> Result<usize, i32> {
        let r = self.ask(&format!("P {}\n", pattern.len()), pattern);
        match r.split_once(' ') {
            Some(("ok", n)) => Ok(n.parse().unwrap()),
            Some(("err", n)) => Err(n.parse().unwrap()),
            _ => panic!("oracle: {r}"),
        }
    }

    /// The captures, `None` for no match, or `Err` for an error.
    fn search(&mut self, text: &str, start: usize) -> Found<i32> {
        let r = self.ask(&format!("S {start} {}\n", text.len()), text);
        if r == "none" {
            return Ok(None);
        }
        if let Some(code) = r.strip_prefix("error ") {
            return Err(code.parse().unwrap());
        }
        let nums: Vec<i64> = r
            .strip_prefix("match")
            .unwrap()
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        Ok(Some(
            nums.chunks(2)
                .map(|p| (p[0] >= 0).then(|| (p[0] as usize, p[1] as usize)))
                .collect(),
        ))
    }
}

impl Drop for Oracle {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// Lines of code in many languages, to search with every pattern.
const LINES: &[&str] = &[
    "fn main() { let x: Vec<u8> = vec![1, 2, 3]; println!(\"{x:?}\"); } // done\n",
    "    if (a && b || !c) { return foo(bar, 'baz', 0x1F, 1.5e-3); } /* note */\n",
    "<div class=\"box\" id='main'>Hello &amp; <b>world</b></div>\n",
    "SELECT name, COUNT(*) FROM users WHERE age >= 18 GROUP BY name;\n",
    "def f(self, *args, **kw) -> int:  # comment\n",
    "key: \"value\"   # yaml comment\n",
    "- item: [1, 2, {a: b}]\n",
    "  \"name\": \"demo\", \"version\": \"0.1.0\", \"n\": null, \"t\": true,\n",
    "#include <stdio.h>\n",
    "export const x = async (a, b) => `t ${a + b} é`;\n",
    "$var = @array[0] . \"\\n\"; echo $HOME | grep -E '^x' > /dev/null 2>&1\n",
    "# Heading *emph* **strong** `code` [link](http://x.y/z?q=1#f)\n",
    "\n",
    "日本語 текст ελληνικά \u{202e} 😀 \t tabs\n",
];

/// Every pattern of VS Code's grammars, compiled by both engines and
/// searched over [`LINES`] from two positions each: the same errors and
/// the same captures.
#[test]
fn same_as_oniguruma() {
    let dir = languages().join("vscode-data");
    let Some(mut oracle) = Oracle::start() else {
        assert!(
            std::env::var_os("ONIGURUMA_ORACLE_REQUIRED").is_none(),
            "the oracle is missing: run scripts/build-oniguruma.sh"
        );
        eprintln!("skipped: run scripts/build-oniguruma.sh to compare with Oniguruma");
        return;
    };
    if !dir.join(".pinned-commit").exists() {
        assert!(
            std::env::var_os("VSCODE_DATA_REQUIRED").is_none(),
            "vscode-data/ is missing: run crates/forgo_lib_languages/scripts/fetch-vscode.sh"
        );
        eprintln!(
            "skipped: run crates/forgo_lib_languages/scripts/fetch-vscode.sh to compare with Oniguruma"
        );
        return;
    }
    let list = std::fs::read_to_string(languages().join("scripts/vscode.sha256")).unwrap();
    let mut patterns = Vec::new();
    for path in grammar_paths(&list) {
        let text = std::fs::read_to_string(dir.join(path)).unwrap();
        let doc =
            forgo_lib_json::Document::parse_with(&text, &forgo_lib_json::ParseOptions::jsonc())
                .unwrap();
        collect(doc.root(), path, &mut patterns);
    }
    patterns.sort_by(|a, b| a.2.cmp(&b.2));
    patterns.dedup_by(|a, b| a.2 == b.2);
    let mut cache = Cache::default();
    let mut differences = Vec::new();
    let (mut compiled, mut searches) = (0, 0);
    for (path, _, pattern) in &patterns {
        let theirs = oracle.compile(pattern);
        let ours = Regex::new(pattern);
        let re = match (theirs, ours) {
            (Ok(n), Ok(re)) => {
                if n != re.groups() {
                    differences.push(format!(
                        "{path}: {} groups, Oniguruma {n}: {pattern}",
                        re.groups()
                    ));
                    continue;
                }
                re
            }
            (Err(_), Err(_)) => continue,
            (Ok(_), Err(e)) => {
                differences.push(format!(
                    "{path}: we refuse ({e}), Oniguruma compiles: {pattern}"
                ));
                continue;
            }
            (Err(code), Ok(_)) => {
                differences.push(format!(
                    "{path}: we compile, Oniguruma refuses ({code}): {pattern}"
                ));
                continue;
            }
        };
        compiled += 1;
        for line in LINES {
            for start in [0, line.len() / 2] {
                let start = (0..=start)
                    .rev()
                    .find(|&i| line.is_char_boundary(i))
                    .unwrap_or(0);
                searches += 1;
                let theirs = oracle.search(line, start);
                let ours = re.search(line, start, &mut cache);
                let ours: Found<()> = ours
                    .map(|c| c.map(|c| (0..c.len()).map(|i| c.get(i)).collect()))
                    .map_err(|_| ());
                let same = match (&theirs, &ours) {
                    (Ok(a), Ok(b)) => a == b,
                    (Err(_), Err(_)) => true,
                    _ => false,
                };
                if !same {
                    differences.push(format!(
                        "{path}: /{pattern}/ on {line:?} from {start}: Oniguruma {theirs:?}, us {ours:?}"
                    ));
                }
            }
        }
    }
    eprintln!(
        "Oniguruma: {} distinct patterns, {compiled} compiled, {searches} searches, {} differences",
        patterns.len(),
        differences.len()
    );
    let shown: Vec<_> = differences
        .iter()
        .take(400)
        .map(|d| d.chars().take(400).collect::<String>())
        .collect();
    assert!(differences.is_empty(), "{}", shown.join("\n"));
}

/// The ASCII options under `(?i)`, in brackets and out: Oniguruma folds a
/// bracket expression as a whole, so `(?iW)[\W]` matches `s` (its issue
/// 349). COMPLIANCE.md says why that is kept.
#[test]
fn ascii_options_ignoring_case() {
    for (pattern, text, matches) in [
        (r"(?iW)[\W]", "s", true),
        (r"(?iW)[\W]", "K", true),
        (r"(?iW)\W", "s", false),
        (r"(?iW)[\w]", "\u{17f}", true),
        (r"(?iW)\w", "\u{17f}", false),
    ] {
        assert_eq!(find(pattern, text).is_some(), matches, "{pattern} {text}");
    }
    let Some(mut oracle) = Oracle::start() else {
        assert!(
            std::env::var_os("ONIGURUMA_ORACLE_REQUIRED").is_none(),
            "the oracle is missing: run scripts/build-oniguruma.sh"
        );
        eprintln!("skipped: run scripts/build-oniguruma.sh to compare with Oniguruma");
        return;
    };
    for options in ["i", "W", "iW", "iD", "iS", "iP"] {
        for body in [
            r"\w",
            r"\W",
            r"[\w]",
            r"[\W]",
            r"[^\w]",
            r"[^\W]",
            r"[a\W]",
            r"[\W\d]",
            r"[[:word:]]",
            r"[[:^word:]]",
            r"[[:alpha:]]",
            r"[[:^alpha:]]",
            r"\p{^Word}",
            r"[\p{^Word}]",
            r"\d",
            r"[\D]",
            r"[\S]",
            r"\b",
            r"\B",
        ] {
            let pattern = format!("(?{options}){body}");
            oracle.compile(&pattern).unwrap();
            for text in [
                "s", "S", "k", "K", "\u{17f}", "\u{212a}", "é", "5", "\u{665}", " ", "\u{a0}", "-",
            ] {
                let theirs = oracle.search(text, 0).unwrap().and_then(|c| c[0]);
                assert_eq!(find(&pattern, text), theirs, "{pattern} on {text:?}");
            }
        }
    }
}

/// The DFAs change no search: every pattern of the built-in grammars (and
/// its form with `\G` disabled, as vscode-textmate writes it), searched
/// from every place of [`LINES`] and a few more, finds the same with them
/// as without.
#[test]
fn dfas_change_no_search() {
    let more = [
        "a { color: #fff; margin: 0 auto !important; } @media (max-width: 10px) {\n",
        "func (s *Server) Serve(l net.Listener) error { for { conn, err := l.Accept() } }\n",
        "```ts\n",
        "    - [ ] task with `code` and <kbd>x</kbd>\n",
        "<?php echo $x->y['z']; ?>\n",
        "  const f = (a: number, b?: string): void => { return; };\n",
        "\u{FFFF}x \\G \\\\ \\u00e9 \"esc\\\"aped\"\n",
    ];
    let lines: Vec<&str> = LINES.iter().copied().chain(more).collect();
    let mut sources = std::collections::BTreeSet::new();
    for s in builtin_patterns() {
        if s.contains("\\G") {
            sources.insert(s.replace("\\G", "\u{FFFF}"));
        }
        sources.insert(s);
    }
    let mut cache = Cache::default();
    let (mut searched, mut differences) = (0usize, Vec::new());
    super::KEEP_ASKING.set(true);
    for pattern in &sources {
        let Ok(re) = Regex::new(pattern) else {
            continue;
        };
        if re.nfa().is_none() {
            continue;
        }
        // Asking its DFA from the first try, whatever the tries cost.
        re.mode
            .store(super::ASKING, std::sync::atomic::Ordering::Relaxed);
        for line in &lines {
            for start in (0..=line.len()).filter(|&i| line.is_char_boundary(i)) {
                let found = |dfa: bool, cache: &mut Cache| {
                    super::NO_DFA.set(!dfa);
                    let f = re
                        .search(line, start, cache)
                        .map(|c| c.map(|c| (0..c.len()).map(|i| c.get(i)).collect::<Vec<_>>()))
                        .map_err(|_| ());
                    super::NO_DFA.set(false);
                    f
                };
                searched += 1;
                let (with, without) = (found(true, &mut cache), found(false, &mut cache));
                if with != without {
                    differences.push(format!(
                        "/{pattern}/ on {line:?} from {start}: {with:?}, without {without:?}"
                    ));
                }
            }
        }
    }
    super::KEEP_ASKING.set(false);
    eprintln!(
        "DFAs: {} patterns, {searched} searches, {} differences",
        sources.len(),
        differences.len()
    );
    let shown: Vec<_> = differences
        .iter()
        .take(50)
        .map(|d| d.chars().take(300).collect::<String>())
        .collect();
    assert!(differences.is_empty(), "{}", shown.join("\n"));
}

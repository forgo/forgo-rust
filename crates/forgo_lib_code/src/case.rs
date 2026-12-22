//! VS Code's case commands (`linesOperations.ts`, `AbstractCaseAction` and
//! its seven): upper, lower, title, snake, camel, Pascal and kebab case, by
//! VS Code's own patterns, run with JavaScript's `replace` and `split`
//! rules on forgo_lib_regex (Unicode 14's letter and number categories).

use forgo_lib_regex::{Cache, Captures, Regex};
use std::sync::OnceLock;

/// A case to change text to (VS Code's `editor.action.transformTo…`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Case {
    /// `HELLO WORLD` (`transformToUppercase`).
    Upper,
    /// `hello world` (`transformToLowercase`).
    Lower,
    /// `Hello World` (`transformToTitlecase`).
    Title,
    /// `hello_world` (`transformToSnakecase`).
    Snake,
    /// `helloWorld` (`transformToCamelcase`).
    Camel,
    /// `HelloWorld` (`transformToPascalcase`).
    Pascal,
    /// `hello-world` (`transformToKebabcase`).
    Kebab,
}

/// A pattern compiled once.
fn pattern(cell: &'static OnceLock<Regex>, source: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(source).expect("VS Code's pattern compiles"))
}

/// Group `i` of a match in `text`, or `""`.
fn group<'t>(m: &Captures, text: &'t str, i: usize) -> &'t str {
    m.get(i).map_or("", |(s, e)| &text[s..e])
}

/// The character at `at` in `text`, as long as it is in bytes (1 at the end,
/// to step past it).
fn step(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(1, char::len_utf8)
}

/// JavaScript's `text.replace(re, f)` with a global pattern: each match in
/// turn, from where the last ended, replaced by `f` of it.
fn replace_all(re: &Regex, text: &str, f: impl Fn(&Captures) -> String) -> String {
    let mut cache = Cache::default();
    let mut out = String::with_capacity(text.len());
    let (mut last, mut at) = (0, 0);
    while at <= text.len() {
        let Ok(Some(m)) = re.search(text, at, &mut cache) else {
            break;
        };
        let (start, end) = m.get(0).expect("a match");
        out.push_str(&text[last..start]);
        out.push_str(&f(&m));
        last = end;
        at = if end == start {
            end + step(text, end)
        } else {
            end
        };
    }
    out.push_str(&text[last.min(text.len())..]);
    out
}

/// JavaScript's `text.split(re)`, for a pattern without groups.
fn split<'t>(re: &Regex, text: &'t str) -> Vec<&'t str> {
    let mut cache = Cache::default();
    let mut out = Vec::new();
    let (mut p, mut q) = (0, 0);
    while q < text.len() {
        let Ok(Some(m)) = re.search(text, q, &mut cache) else {
            break;
        };
        let (start, end) = m.get(0).expect("a match");
        if start >= text.len() {
            break;
        }
        if end == p {
            // An empty match where the last piece ended: on a character.
            q = start + step(text, start);
            continue;
        }
        out.push(&text[p..start]);
        p = end;
        q = p;
    }
    out.push(&text[p..]);
    out
}

/// `word` with its first character in upper case (`charAt(0)` upper-cased
/// and the rest as it is).
fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `text` in `case`, as VS Code's command changes it.
pub(crate) fn transform(case: Case, text: &str) -> String {
    static TITLE: OnceLock<Regex> = OnceLock::new();
    static CASE_BOUNDARY: OnceLock<Regex> = OnceLock::new();
    static SNAKE_LETTERS: OnceLock<Regex> = OnceLock::new();
    static KEBAB_LETTERS: OnceLock<Regex> = OnceLock::new();
    static UNDERSCORE: OnceLock<Regex> = OnceLock::new();
    static ONE_LINE_WORDS: OnceLock<Regex> = OnceLock::new();
    static MANY_LINE_WORDS: OnceLock<Regex> = OnceLock::new();
    static WORD_START: OnceLock<Regex> = OnceLock::new();
    static PASCAL_WORDS: OnceLock<Regex> = OnceLock::new();
    static AFTER_DOT: OnceLock<Regex> = OnceLock::new();
    static ALL_UPPER: OnceLock<Regex> = OnceLock::new();
    let case_boundary = || pattern(&CASE_BOUNDARY, r"(\p{Ll})(\p{Lu})");
    match case {
        Case::Upper => text.to_uppercase(),
        Case::Lower => text.to_lowercase(),
        Case::Title => {
            let re = pattern(&TITLE, r"(^|[^\p{L}\p{N}']|((^|\P{L})'))\p{L}");
            let lower = text.to_lowercase();
            replace_all(re, &lower, |m| group(m, &lower, 0).to_uppercase())
        }
        Case::Snake => {
            let letters = pattern(&SNAKE_LETTERS, r"(\p{Lu}|\p{N})(\p{Lu})(\p{Ll})");
            let s = replace_all(case_boundary(), text, |m| {
                format!("{}_{}", group(m, text, 1), group(m, text, 2))
            });
            let t = replace_all(letters, &s, |m| {
                format!("{}_{}{}", group(m, &s, 1), group(m, &s, 2), group(m, &s, 3))
            });
            t.to_lowercase()
        }
        Case::Kebab => {
            let underscore = pattern(&UNDERSCORE, r"(\S)(_)(\S)");
            let letters = pattern(&KEBAB_LETTERS, r"(\p{Lu}|\p{N})(\p{Lu}\p{Ll})");
            let s = replace_all(underscore, text, |m| {
                format!("{}-{}", group(m, text, 1), group(m, text, 3))
            });
            let t = replace_all(case_boundary(), &s, |m| {
                format!("{}-{}", group(m, &s, 1), group(m, &s, 2))
            });
            let u = replace_all(letters, &t, |m| {
                format!("{}-{}", group(m, &t, 1), group(m, &t, 2))
            });
            u.to_lowercase()
        }
        Case::Camel => {
            let boundary = if text.contains(['\r', '\n']) {
                pattern(&MANY_LINE_WORDS, r"[_-]+")
            } else {
                pattern(&ONE_LINE_WORDS, r"[_\s-]+")
            };
            let start = pattern(&WORD_START, r"^(\p{Lu}[^\p{Lu}])");
            let words = split(boundary, text);
            let first = words[0];
            let mut out = replace_all(start, first, |m| group(m, first, 0).to_lowercase());
            for word in &words[1..] {
                out.push_str(&capitalized(word));
            }
            out
        }
        Case::Pascal => {
            let boundary = pattern(&PASCAL_WORDS, r"[_ \t-]");
            let after_dot = pattern(&AFTER_DOT, r"(?<=\.)");
            let all_upper = pattern(&ALL_UPPER, r"^\p{Lu}+$");
            let mut cache = Cache::default();
            let mut out = String::with_capacity(text.len());
            for piece in split(after_dot, text) {
                for word in split(boundary, piece) {
                    let word = capitalized(word);
                    let upper = word.encode_utf16().nth(1).is_some()
                        && matches!(all_upper.search(&word, 0, &mut cache), Ok(Some(_)));
                    if upper {
                        let mut chars = word.chars();
                        out.extend(chars.next());
                        out.push_str(&chars.as_str().to_lowercase());
                    } else {
                        out.push_str(&word);
                    }
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn javascript_split_and_replace() {
        let dot = Regex::new(r"(?<=\.)").unwrap();
        assert_eq!(split(&dot, "a.b.c."), ["a.", "b.", "c."]);
        assert_eq!(split(&dot, ""), [""]);
        let dash = Regex::new(r"[_-]+").unwrap();
        assert_eq!(split(&dash, "-a__b-"), ["", "a", "b", ""]);
        let letter = Regex::new(r"\p{L}").unwrap();
        assert_eq!(replace_all(&letter, "a1é", |_| "x".into()), "x1x");
    }
}

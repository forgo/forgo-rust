//! How VS Code edits a language: its `language-configuration.json`
//! (comments, brackets, pairs closed as they're typed, indentation and
//! folding rules, what a word is), read from the same pinned extensions as
//! the grammars. The editing it describes is for an editor to do; this
//! reads it.

use forgo_lib_json::{Document, ParseOptions, Value};

/// How VS Code edits a language, from its `language-configuration.json`:
/// see [`Language::configuration`](crate::Language::configuration).
///
/// ```
/// # #[cfg(feature = "lang-rust")] {
/// let rust = forgo_lib_languages::find("rust").unwrap().configuration().unwrap();
/// assert_eq!(rust.line_comment(), Some("//"));
/// assert_eq!(rust.block_comment(), Some(("/*", "*/")));
/// assert!(rust.brackets().contains(&("{".to_string(), "}".to_string())));
/// # }
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Configuration {
    line_comment: Option<String>,
    line_comment_no_indent: bool,
    block_comment: Option<(String, String)>,
    brackets: Vec<(String, String)>,
    colorized_bracket_pairs: Option<Vec<(String, String)>>,
    auto_closing_pairs: Vec<AutoClosingPair>,
    auto_close_before: Option<String>,
    surrounding_pairs: Vec<(String, String)>,
    word_pattern: Option<Pattern>,
    indentation_rules: Option<IndentationRules>,
    on_enter_rules: Vec<OnEnterRule>,
    off_side: bool,
    folding_markers: Option<(Pattern, Pattern)>,
}

/// A regular expression as a language configuration gives one: its source
/// (JavaScript's syntax) and flags (`i`, `u`, `g`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    source: String,
    flags: String,
    compiled: Compiled,
}

/// A JavaScript pattern as Oniguruma reads it the same way. Inside a
/// character class, JavaScript (without the `u` flag) takes a `-` next to a
/// class escape (`[\w-.]`) and a `[` as themselves, where Oniguruma reads a
/// range and a nested class; `[^]` is any character, `[]` none.
fn from_javascript(source: &str) -> String {
    let mut out = String::with_capacity(source.len() + 8);
    let mut chars = source.chars().peekable();
    let mut in_class = false;
    // Whether the last thing in the class was a class escape (`\w`).
    let mut after_escape = false;
    let mut first = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let next = chars.next();
                out.push('\\');
                out.extend(next);
                after_escape = in_class && matches!(next, Some('w' | 'W' | 'd' | 'D' | 's' | 'S'));
                first = false;
                continue;
            }
            '[' if !in_class => {
                let rest: String = chars.clone().take(2).collect();
                if rest == "^]" {
                    chars.next();
                    chars.next();
                    out.push_str("[\\s\\S]");
                    continue;
                }
                if rest.starts_with(']') {
                    chars.next();
                    out.push_str("(?!)");
                    continue;
                }
                in_class = true;
                first = true;
                out.push('[');
                if chars.peek() == Some(&'^') {
                    out.push('^');
                    chars.next();
                }
                after_escape = false;
                continue;
            }
            '[' => out.push_str("\\["),
            ']' if in_class && !first => {
                in_class = false;
                out.push(']');
            }
            '-' if in_class
                && (after_escape
                    || (chars.peek() == Some(&'\\')
                        && chars
                            .clone()
                            .nth(1)
                            .is_some_and(|n| matches!(n, 'w' | 'W' | 'd' | 'D' | 's' | 'S')))) =>
            {
                out.push_str("\\-");
            }
            c => out.push(c),
        }
        after_escape = false;
        first = false;
    }
    out
}

/// A pattern compiled by the crate's engine, once, when first used.
#[derive(Clone, Default)]
struct Compiled(std::sync::Arc<std::sync::OnceLock<Option<forgo_lib_regex::Regex>>>);

impl PartialEq for Compiled {
    fn eq(&self, _: &Compiled) -> bool {
        true
    }
}

impl Eq for Compiled {}

impl std::fmt::Debug for Compiled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Compiled")
    }
}

impl Pattern {
    /// The pattern compiled (JavaScript's syntax, as these patterns use
    /// it, is Oniguruma's), or `None` if it doesn't compile.
    pub fn regex(&self) -> Option<&forgo_lib_regex::Regex> {
        self.compiled
            .0
            .get_or_init(|| {
                let options = forgo_lib_regex::Options {
                    capture_group: true,
                    ignore_case: self.flags.contains('i'),
                };
                forgo_lib_regex::Regex::with_options(&from_javascript(&self.source), options).ok()
            })
            .as_ref()
    }

    /// Whether the pattern matches somewhere in `text` (as JavaScript's
    /// `test` does); not if it doesn't compile.
    pub fn is_match(&self, text: &str) -> bool {
        self.regex().is_some_and(|r| {
            matches!(
                r.search(text, 0, &mut forgo_lib_regex::Cache::default()),
                Ok(Some(_))
            )
        })
    }

    /// The expression.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Its flags, as JavaScript's `RegExp` takes them.
    pub fn flags(&self) -> &str {
        &self.flags
    }
}

/// A pair closed as its opening is typed: `(` gives `()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoClosingPair {
    open: String,
    close: String,
    not_in: Vec<String>,
    before_text: Option<Pattern>,
}

impl AutoClosingPair {
    /// What's typed.
    pub fn open(&self) -> &str {
        &self.open
    }

    /// What's added after it.
    pub fn close(&self) -> &str {
        &self.close
    }

    /// Where it isn't closed: `string`, `comment`.
    pub fn not_in(&self) -> &[String] {
        &self.not_in
    }

    /// What the line up to and with the opening must match for it to be
    /// closed, if anything.
    pub fn before_text(&self) -> Option<&Pattern> {
        self.before_text.as_ref()
    }
}

/// When a line is indented or outdented, as it's typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndentationRules {
    increase: Option<Pattern>,
    decrease: Option<Pattern>,
    indent_next_line: Option<Pattern>,
    unindented_line: Option<Pattern>,
}

impl IndentationRules {
    /// A line after which the next is indented.
    pub fn increase(&self) -> Option<&Pattern> {
        self.increase.as_ref()
    }

    /// A line that's outdented.
    pub fn decrease(&self) -> Option<&Pattern> {
        self.decrease.as_ref()
    }

    /// A line after which only the next one is indented.
    pub fn indent_next_line(&self) -> Option<&Pattern> {
        self.indent_next_line.as_ref()
    }

    /// A line whose indentation is left as it is.
    pub fn unindented_line(&self) -> Option<&Pattern> {
        self.unindented_line.as_ref()
    }
}

/// What pressing Enter does where the text around matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnEnterRule {
    before_text: Pattern,
    after_text: Option<Pattern>,
    previous_line_text: Option<Pattern>,
    indent: Indent,
    append_text: Option<String>,
    remove_text: usize,
}

impl OnEnterRule {
    /// The text before the cursor on its line.
    pub fn before_text(&self) -> &Pattern {
        &self.before_text
    }

    /// The text after the cursor on its line.
    pub fn after_text(&self) -> Option<&Pattern> {
        self.after_text.as_ref()
    }

    /// The line before the cursor's.
    pub fn previous_line_text(&self) -> Option<&Pattern> {
        self.previous_line_text.as_ref()
    }

    /// How the new line is indented.
    pub fn indent(&self) -> Indent {
        self.indent
    }

    /// Text added after the new line's indentation (` * ` in a comment).
    pub fn append_text(&self) -> Option<&str> {
        self.append_text.as_deref()
    }

    /// Characters removed from the new line's indentation.
    pub fn remove_text(&self) -> usize {
        self.remove_text
    }
}

/// How the line after Enter is indented.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Indent {
    /// As the line before.
    #[default]
    None,
    /// One more.
    Indent,
    /// One more, and the text after the cursor on a line of its own, as
    /// the line before.
    IndentOutdent,
    /// One less.
    Outdent,
}

impl Configuration {
    /// Reads a `language-configuration.json` (comments and trailing commas
    /// allowed). What isn't understood is left out, as VS Code does.
    pub fn from_json(json: &str) -> Result<Configuration, crate::Error> {
        let doc = Document::parse_with(json, &ParseOptions::jsonc()).map_err(crate::Error::json)?;
        let root = doc.root();
        let mut c = Configuration::default();
        let Some(o) = root.as_object() else {
            return Ok(c);
        };
        if let Some(comments) = o.get("comments").and_then(|v| v.as_object()) {
            c.line_comment_no_indent = matches!(
                comments.get("lineComment"),
                Some(Value::Object(l)) if l.get("noIndent").and_then(|v| v.as_bool()) == Some(true)
            );
            c.line_comment = match comments.get("lineComment") {
                Some(Value::String(s)) => Some(s.to_string()),
                // Newer: `{ "comment": "//", "noIndent": false }`.
                Some(Value::Object(l)) => l
                    .get("comment")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                _ => None,
            };
            c.block_comment = comments.get("blockComment").as_ref().and_then(pair);
        }
        c.brackets = pairs(o.get("brackets").as_ref());
        if let Some(v) = o.get("colorizedBracketPairs") {
            c.colorized_bracket_pairs = Some(pairs(Some(&v)));
        }
        if let Some(v) = o.get("autoClosingPairs").and_then(|v| v.as_array()) {
            for p in v.iter() {
                if let Some((open, close)) = pair(&p) {
                    let not_in = p
                        .as_object()
                        .and_then(|o| o.get("notIn"))
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|s| s.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    let before_text = p
                        .as_object()
                        .and_then(|o| o.get("beforeText"))
                        .and_then(|v| pattern(&v));
                    c.auto_closing_pairs.push(AutoClosingPair {
                        open,
                        close,
                        not_in,
                        before_text,
                    });
                }
            }
        }
        c.auto_close_before = o
            .get("autoCloseBefore")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        c.surrounding_pairs = pairs(o.get("surroundingPairs").as_ref());
        c.word_pattern = o.get("wordPattern").as_ref().and_then(pattern);
        if let Some(r) = o.get("indentationRules").and_then(|v| v.as_object()) {
            let get = |k: &str| r.get(k).as_ref().and_then(pattern);
            c.indentation_rules = Some(IndentationRules {
                increase: get("increaseIndentPattern"),
                decrease: get("decreaseIndentPattern"),
                indent_next_line: get("indentNextLinePattern"),
                unindented_line: get("unIndentedLinePattern"),
            });
        }
        if let Some(rules) = o.get("onEnterRules").and_then(|v| v.as_array()) {
            for r in rules.iter() {
                let Some(r) = r.as_object() else { continue };
                let Some(before_text) = r.get("beforeText").as_ref().and_then(pattern) else {
                    continue;
                };
                let action = r.get("action");
                let action = action.as_ref().and_then(|v| v.as_object());
                let indent = match action
                    .and_then(|a| a.get("indent"))
                    .and_then(|v| v.as_str().map(str::to_string))
                    .as_deref()
                {
                    Some("indent") => Indent::Indent,
                    Some("indentOutdent") => Indent::IndentOutdent,
                    Some("outdent") => Indent::Outdent,
                    _ => Indent::None,
                };
                c.on_enter_rules.push(OnEnterRule {
                    before_text,
                    after_text: r.get("afterText").as_ref().and_then(pattern),
                    previous_line_text: r.get("previousLineText").as_ref().and_then(pattern),
                    indent,
                    append_text: action
                        .and_then(|a| a.get("appendText"))
                        .and_then(|v| v.as_str().map(str::to_string)),
                    remove_text: action
                        .and_then(|a| a.get("removeText"))
                        .and_then(|v| v.as_u64())
                        .map_or(0, |n| n as usize),
                });
            }
        }
        if let Some(f) = o.get("folding").and_then(|v| v.as_object()) {
            c.off_side = f.get("offSide").and_then(|v| v.as_bool()).unwrap_or(false);
            if let Some(m) = f.get("markers").and_then(|v| v.as_object()) {
                let get = |k: &str| m.get(k).as_ref().and_then(pattern);
                if let (Some(start), Some(end)) = (get("start"), get("end")) {
                    c.folding_markers = Some((start, end));
                }
            }
        }
        Ok(c)
    }

    /// What starts a comment to the line's end: `//`.
    pub fn line_comment(&self) -> Option<&str> {
        self.line_comment.as_deref()
    }

    /// Whether a line comment goes at the line's start, not after its
    /// indentation.
    pub fn line_comment_no_indent(&self) -> bool {
        self.line_comment_no_indent
    }

    /// What opens and closes a block comment: `/*` and `*/`.
    pub fn block_comment(&self) -> Option<(&str, &str)> {
        self.block_comment
            .as_ref()
            .map(|(a, b)| (a.as_str(), b.as_str()))
    }

    /// The brackets, open and close: for matching, and indenting between.
    pub fn brackets(&self) -> &[(String, String)] {
        &self.brackets
    }

    /// The brackets coloured by nesting, if not [`brackets`](Self::brackets).
    pub fn colorized_bracket_pairs(&self) -> Option<&[(String, String)]> {
        self.colorized_bracket_pairs.as_deref()
    }

    /// The pairs closed as their opening is typed.
    pub fn auto_closing_pairs(&self) -> &[AutoClosingPair] {
        &self.auto_closing_pairs
    }

    /// The characters a pair is closed before (VS Code's default, else).
    pub fn auto_close_before(&self) -> Option<&str> {
        self.auto_close_before.as_deref()
    }

    /// The pairs a selection is wrapped in as one is typed.
    pub fn surrounding_pairs(&self) -> &[(String, String)] {
        &self.surrounding_pairs
    }

    /// What a word is: for selecting one, and for completion.
    pub fn word_pattern(&self) -> Option<&Pattern> {
        self.word_pattern.as_ref()
    }

    /// When lines are indented or outdented as they're typed.
    pub fn indentation_rules(&self) -> Option<&IndentationRules> {
        self.indentation_rules.as_ref()
    }

    /// What pressing Enter does, by the text around.
    pub fn on_enter_rules(&self) -> &[OnEnterRule] {
        &self.on_enter_rules
    }

    /// Whether blocks are folded by indentation (Python's way), a blank
    /// line ending one.
    pub fn off_side(&self) -> bool {
        self.off_side
    }

    /// The comments that start and end a folded region (`// #region`).
    pub fn folding_markers(&self) -> Option<(&Pattern, &Pattern)> {
        self.folding_markers.as_ref().map(|(a, b)| (a, b))
    }
}

/// Two strings: `["(", ")"]`, or `{ "open": "(", "close": ")" }`.
fn pair(v: &Value<'_>) -> Option<(String, String)> {
    if let Some(a) = v.as_array() {
        let mut it = a.iter();
        let open = it.next()?.as_str()?.to_string();
        let close = it.next()?.as_str()?.to_string();
        return Some((open, close));
    }
    let o = v.as_object()?;
    let open = o.get("open")?.as_str()?.to_string();
    let close = o.get("close")?.as_str()?.to_string();
    Some((open, close))
}

fn pairs(v: Option<&Value<'_>>) -> Vec<(String, String)> {
    v.and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|p| pair(&p)).collect())
        .unwrap_or_default()
}

/// A regular expression: `"^\\s*//"`, or `{ "pattern": "...", "flags": "i" }`.
fn pattern(v: &Value<'_>) -> Option<Pattern> {
    if let Some(s) = v.as_str() {
        return Some(Pattern {
            source: s.to_string(),
            flags: String::new(),
            compiled: Compiled::default(),
        });
    }
    let o = v.as_object()?;
    Some(Pattern {
        source: o.get("pattern")?.as_str()?.to_string(),
        flags: o
            .get("flags")
            .and_then(|f| f.as_str().map(str::to_string))
            .unwrap_or_default(),
        compiled: Compiled::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_vs_codes_shapes() {
        let c = Configuration::from_json(
            r##"{
                // A comment, and a trailing comma.
                "comments": { "lineComment": { "comment": "#", "noIndent": true }, "blockComment": ["<!--", "-->"] },
                "brackets": [["{", "}"], ["[", "]"],],
                "autoClosingPairs": [["(", ")"], { "open": "\"", "close": "\"", "notIn": ["string", "comment"] }],
                "surroundingPairs": [{ "open": "'", "close": "'" }],
                "wordPattern": { "pattern": "\\w+", "flags": "u" },
                "indentationRules": { "increaseIndentPattern": "\\{\\s*$", "decreaseIndentPattern": { "pattern": "^\\s*\\}", "flags": "" } },
                "onEnterRules": [
                    { "beforeText": "^\\s*/\\*\\*", "afterText": "\\*/$", "action": { "indent": "indentOutdent", "appendText": " * " } },
                    { "beforeText": { "pattern": "^ \\*" }, "action": { "indent": "none", "removeText": 1 } },
                    { "action": { "indent": "indent" } }
                ],
                "folding": { "offSide": true, "markers": { "start": "^#region", "end": "^#endregion" } },
                "unknown": 1
            }"##,
        )
        .unwrap();
        assert_eq!(c.line_comment(), Some("#"));
        assert!(c.line_comment_no_indent());
        assert_eq!(c.block_comment(), Some(("<!--", "-->")));
        assert_eq!(c.brackets().len(), 2);
        assert_eq!(c.auto_closing_pairs().len(), 2);
        assert_eq!(c.auto_closing_pairs()[1].not_in(), ["string", "comment"]);
        assert_eq!(c.surrounding_pairs(), [("'".to_string(), "'".to_string())]);
        assert_eq!(
            c.word_pattern().map(|p| (p.source(), p.flags())),
            Some(("\\w+", "u"))
        );
        let rules = c.indentation_rules().unwrap();
        assert_eq!(rules.increase().map(Pattern::source), Some("\\{\\s*$"));
        assert_eq!(rules.decrease().map(Pattern::source), Some("^\\s*\\}"));
        // A rule without `beforeText` is left out.
        assert_eq!(c.on_enter_rules().len(), 2);
        assert_eq!(c.on_enter_rules()[0].indent(), Indent::IndentOutdent);
        assert_eq!(c.on_enter_rules()[0].append_text(), Some(" * "));
        assert_eq!(c.on_enter_rules()[1].remove_text(), 1);
        assert!(c.off_side());
        assert_eq!(
            c.folding_markers().map(|(a, b)| (a.source(), b.source())),
            Some(("^#region", "^#endregion"))
        );
        assert_eq!(
            Configuration::from_json("[]").unwrap(),
            Configuration::default()
        );
    }

    /// Every built-in language's configuration reads, and the common
    /// languages' say what VS Code's do.
    #[test]
    fn javascript_classes() {
        assert_eq!(from_javascript(r"[\w-?]+"), r"[\w\-?]+");
        assert_eq!(from_javascript(r"[_:\w-.\d]"), r"[_:\w\-.\d]");
        assert_eq!(from_javascript(r"[a-z]"), r"[a-z]");
        assert_eq!(from_javascript(r"[a-\d]"), r"[a\-\d]");
        assert_eq!(from_javascript(r"[[(]"), r"[\[(]");
        assert_eq!(from_javascript(r"[^]x[]"), r"[\s\S]x(?!)");
        assert_eq!(from_javascript(r"[]]"), r"(?!)]");
        assert_eq!(from_javascript(r"\[\]"), r"\[\]");
    }

    #[test]
    fn built_in_patterns_compile() {
        let mut failed = Vec::new();
        for l in crate::all().iter() {
            let Some(c) = l.configuration() else {
                continue;
            };
            let mut patterns: Vec<&Pattern> = Vec::new();
            patterns.extend(c.word_pattern());
            if let Some(r) = c.indentation_rules() {
                patterns.extend(r.increase());
                patterns.extend(r.decrease());
                patterns.extend(r.indent_next_line());
                patterns.extend(r.unindented_line());
            }
            for r in c.on_enter_rules() {
                patterns.push(r.before_text());
                patterns.extend(r.after_text());
                patterns.extend(r.previous_line_text());
            }
            if let Some((start, end)) = c.folding_markers() {
                patterns.push(start);
                patterns.push(end);
            }
            for p in patterns {
                if p.regex().is_none() {
                    failed.push(format!("{}: {}", l.id(), p.source()));
                }
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }

    #[test]
    fn built_in_configurations() {
        let mut n = 0;
        for l in crate::all().iter() {
            if let Some(c) = l.configuration() {
                n += 1;
                assert!(
                    c.line_comment().is_some()
                        || c.block_comment().is_some()
                        || !c.brackets().is_empty(),
                    "{}: nothing read",
                    l.id()
                );
            }
        }
        #[cfg(feature = "languages")]
        {
            assert!(n >= 60, "{n} configurations");
            let get = |name: &str| crate::find(name).and_then(|l| l.configuration()).unwrap();
            assert_eq!(get("typescript").line_comment(), Some("//"));
            assert!(!get("typescript").on_enter_rules().is_empty());
            assert_eq!(get("python").line_comment(), Some("#"));
            assert!(get("python").off_side());
            assert_eq!(get("css").block_comment(), Some(("/*", "*/")));
            assert!(get("go").indentation_rules().is_some());
        }
        let _ = n;
    }
}

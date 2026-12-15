//! TextMate grammars as written (`.tmLanguage.json`, or the property list
//! form): [`RawGrammar`], its rules in one arena, read with JavaScript's
//! sense of what's there, as vscode-textmate reads them.

use forgo_lib_json::{Document, ParseOptions, Value};

/// A rule's index in its grammar's arena.
pub(crate) type RawId = u32;

/// A repository: rule names (in the order written) and their rules.
pub(crate) type Repository = Vec<(String, RawId)>;

/// Captures: keys as written (`"1"`, `"2"`) and their rules.
pub(crate) type Captures = Vec<(String, RawId)>;

#[derive(Debug, Default)]
pub(crate) struct RawGrammar {
    pub(crate) scope_name: String,
    pub(crate) rules: Vec<RawRule>,
    /// The repository (without `$self` and `$base`).
    pub(crate) repository: Repository,
    /// `$self`: the grammar's patterns, named for its scope.
    pub(crate) self_rule: RawId,
    /// The grammar as a rule (for an injection grammar): its patterns and
    /// repository, named for its `name`.
    pub(crate) as_rule: RawId,
    /// `injections`: selector and rule, in the order written.
    pub(crate) injections: Vec<(String, RawId)>,
    pub(crate) injection_selector: Option<String>,
    pub(crate) first_line_match: Option<String>,
    pub(crate) file_types: Vec<String>,
}

/// A rule. Strings are kept when they are strings; whether one counts
/// (JavaScript's truthiness: not empty) is checked where vscode-textmate
/// checks it.
#[derive(Debug, Default, Clone)]
pub(crate) struct RawRule {
    pub(crate) include: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) content_name: Option<String>,
    pub(crate) match_: Option<String>,
    /// Present (even empty) makes a begin rule.
    pub(crate) begin: Option<String>,
    pub(crate) end: Option<String>,
    pub(crate) while_: Option<String>,
    pub(crate) captures: Option<Captures>,
    pub(crate) begin_captures: Option<Captures>,
    pub(crate) end_captures: Option<Captures>,
    pub(crate) while_captures: Option<Captures>,
    pub(crate) patterns: Option<Vec<RawId>>,
    pub(crate) repository: Option<Repository>,
    pub(crate) apply_end_pattern_last: bool,
}

/// Why a grammar didn't load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GrammarError(pub(crate) String);

impl RawGrammar {
    /// A grammar from its JSON (comments and trailing commas allowed).
    pub(crate) fn from_json(text: &str) -> Result<RawGrammar, GrammarError> {
        let doc = Document::parse_with(text, &ParseOptions::jsonc())
            .map_err(|e| GrammarError(e.to_string()))?;
        let root = doc.root();
        let Some(top) = root.as_object() else {
            return Err(GrammarError("a grammar is a JSON object".into()));
        };
        let mut g = RawGrammar::default();
        let mut b = Builder { g: &mut g };
        let field = |k: &str| top.get(k);
        let scope = field("scopeName").and_then(|v| v.as_str()).unwrap_or("");
        b.g.scope_name = scope.to_string();
        b.g.injection_selector = field("injectionSelector")
            .and_then(|v| v.as_str())
            .map(String::from);
        b.g.first_line_match = field("firstLineMatch")
            .and_then(|v| v.as_str())
            .map(String::from);
        if let Some(a) = field("fileTypes").and_then(|v| v.as_array()) {
            b.g.file_types = a
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
        }
        let patterns = field("patterns").map(|v| b.patterns(v));
        let repository = field("repository")
            .and_then(|v| b.repository(v))
            .unwrap_or_default();
        if let Some(Value::Object(inj)) = field("injections") {
            for (k, v) in inj.iter() {
                if let Some(id) = b.rule(v) {
                    b.g.injections.push((k.to_string(), id));
                }
            }
        }
        b.g.repository = repository.clone();
        let self_rule = b.push(RawRule {
            name: Some(scope.to_string()),
            patterns: patterns.clone(),
            ..RawRule::default()
        });
        let as_rule = b.push(RawRule {
            name: field("name").and_then(|v| v.as_str()).map(String::from),
            patterns,
            repository: Some(repository),
            ..RawRule::default()
        });
        g.self_rule = self_rule;
        g.as_rule = as_rule;
        Ok(g)
    }

    /// A grammar from Apple's property list XML (`.tmLanguage`).
    pub(crate) fn from_plist(text: &str) -> Result<RawGrammar, GrammarError> {
        let value = super::plist::parse(text).map_err(GrammarError)?;
        // The same shape as JSON: written out as JSON and read back.
        let mut json = String::new();
        value.write_json(&mut json);
        RawGrammar::from_json(&json)
    }

    pub(crate) fn rule(&self, id: RawId) -> &RawRule {
        &self.rules[id as usize]
    }

    /// The other grammars this one includes, by scope name.
    pub(crate) fn included_scopes(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .rules
            .iter()
            .filter_map(|r| r.include.as_deref())
            .filter(|i| !i.is_empty() && !i.starts_with('#') && !i.starts_with('$'))
            .map(|i| i.split('#').next().unwrap_or(i).to_string())
            .filter(|s| *s != self.scope_name)
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

struct Builder<'a> {
    g: &'a mut RawGrammar,
}

impl Builder<'_> {
    fn push(&mut self, rule: RawRule) -> RawId {
        self.g.rules.push(rule);
        self.g.rules.len() as RawId - 1
    }

    /// A rule object; anything else isn't one.
    fn rule(&mut self, v: Value<'_>) -> Option<RawId> {
        let o = v.as_object()?;
        // The keys a rule reads, found in one pass (the last of a repeated
        // key, as JavaScript's `JSON.parse` keeps).
        let mut f: [Option<Value<'_>>; 14] = [None; 14];
        for (k, v) in o.iter() {
            let i = match k {
                "include" => 0,
                "name" => 1,
                "contentName" => 2,
                "match" => 3,
                "begin" => 4,
                "end" => 5,
                "while" => 6,
                "applyEndPatternLast" => 7,
                "captures" => 8,
                "beginCaptures" => 9,
                "endCaptures" => 10,
                "whileCaptures" => 11,
                "patterns" => 12,
                "repository" => 13,
                _ => continue,
            };
            f[i] = Some(v);
        }
        let s = |i: usize| f[i].and_then(|v| v.as_str()).map(String::from);
        let mut r = RawRule {
            include: s(0),
            name: s(1),
            content_name: s(2),
            match_: s(3),
            begin: s(4),
            end: s(5),
            while_: s(6),
            apply_end_pattern_last: f[7].is_some_and(truthy),
            ..RawRule::default()
        };
        // Reserve the rule's place, so a rule comes before the ones in it.
        let id = self.push(RawRule::default());
        r.captures = f[8].and_then(|v| self.captures(v));
        r.begin_captures = f[9].and_then(|v| self.captures(v));
        r.end_captures = f[10].and_then(|v| self.captures(v));
        r.while_captures = f[11].and_then(|v| self.captures(v));
        r.patterns = f[12].map(|v| self.patterns(v));
        r.repository = f[13].and_then(|v| self.repository(v));
        self.g.rules[id as usize] = r;
        Some(id)
    }

    fn patterns(&mut self, v: Value<'_>) -> Vec<RawId> {
        match v.as_array() {
            Some(a) => a.iter().filter_map(|v| self.rule(v)).collect(),
            None => Vec::new(),
        }
    }

    /// A repository: an object of rules (an array is an object to
    /// JavaScript, with keys "0", "1", ...).
    fn repository(&mut self, v: Value<'_>) -> Option<Repository> {
        match v {
            Value::Object(o) => Some(
                o.iter()
                    .filter_map(|(k, v)| Some((k.to_string(), self.rule(v)?)))
                    .collect(),
            ),
            Value::Array(a) => Some(
                a.iter()
                    .enumerate()
                    .filter_map(|(i, v)| Some((i.to_string(), self.rule(v)?)))
                    .collect(),
            ),
            _ => None,
        }
    }

    fn captures(&mut self, v: Value<'_>) -> Option<Captures> {
        self.repository(v)
    }
}

/// JavaScript's truthiness of a JSON value.
fn truthy(v: Value<'_>) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => b,
        Value::Number(n) => {
            let f = n.as_f64();
            f != 0.0 && !f.is_nan()
        }
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JavaScript's `parseInt(s, 10)` for capture keys: leading white space, a
/// sign, then digits; `None` where JavaScript gives NaN.
pub(crate) fn parse_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (neg, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let end = digits.bytes().take_while(u8::is_ascii_digit).count();
    if end == 0 {
        return None;
    }
    let n: i64 = digits[..end].parse().ok()?;
    Some(if neg { -n } else { n })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rules() {
        let g = RawGrammar::from_json(
            r##"{"scopeName": "source.x", "name": "X", "patterns": [{"include": "#a"}, {"match": "b", "name": "b.x"}],
                "repository": {"a": {"begin": "\\(", "end": "\\)", "captures": {"0": {"name": "p.x"}}, "applyEndPatternLast": 1}},
                "injections": {"L:source.x": {"patterns": []}}}"##,
        )
        .unwrap();
        assert_eq!(g.scope_name, "source.x");
        let self_rule = g.rule(g.self_rule);
        assert_eq!(self_rule.name.as_deref(), Some("source.x"));
        let pats = self_rule.patterns.as_ref().unwrap();
        assert_eq!(g.rule(pats[0]).include.as_deref(), Some("#a"));
        let (name, a) = &g.repository[0];
        assert_eq!(name, "a");
        assert!(g.rule(*a).apply_end_pattern_last);
        assert_eq!(g.rule(*a).captures.as_ref().unwrap()[0].0, "0");
        assert_eq!(g.injections[0].0, "L:source.x");
        assert_eq!(g.rule(g.as_rule).name.as_deref(), Some("X"));
    }

    #[test]
    fn last_of_a_repeated_key() {
        let g = RawGrammar::from_json(
            r#"{"scopeName": "source.x", "patterns": [{"match": "a", "name": "n", "match": "b", "other": 1}]}"#,
        )
        .unwrap();
        let r = g.rule(g.rule(g.self_rule).patterns.as_ref().unwrap()[0]);
        assert_eq!(r.match_.as_deref(), Some("b"));
        assert_eq!(r.name.as_deref(), Some("n"));
    }

    #[test]
    fn parse_ints() {
        assert_eq!(parse_int("12"), Some(12));
        assert_eq!(parse_int(" 3x"), Some(3));
        assert_eq!(parse_int("01"), Some(1));
        assert_eq!(parse_int("comment"), None);
    }
}

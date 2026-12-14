//! Scope selectors for injections (`L:source.js -comment`), as
//! vscode-textmate's `matcher.ts` parses and matches them.

/// A selector, matched against a scope stack (the outermost first).
#[derive(Debug, Clone)]
pub(crate) enum Matcher {
    /// Every identifier matches a scope, in order (each later than the
    /// last).
    Names(Vec<String>),
    Not(Option<Box<Matcher>>),
    And(Vec<Matcher>),
    Or(Vec<Matcher>),
}

/// A selector and its priority: -1 for `L:` (before the grammar's own
/// rules), 1 for `R:`, 0 otherwise.
#[derive(Debug, Clone)]
pub(crate) struct Prioritized {
    pub(crate) matcher: Matcher,
    pub(crate) priority: i8,
}

impl Matcher {
    pub(crate) fn matches(&self, scopes: &[&str]) -> bool {
        match self {
            Matcher::Names(ids) => names_match(ids, scopes),
            Matcher::Not(m) => m.as_ref().is_some_and(|m| !m.matches(scopes)),
            Matcher::And(v) => v.iter().all(|m| m.matches(scopes)),
            Matcher::Or(v) => v.iter().any(|m| m.matches(scopes)),
        }
    }
}

/// vscode-textmate's `nameMatcher`.
fn names_match(ids: &[String], scopes: &[&str]) -> bool {
    if scopes.len() < ids.len() {
        return false;
    }
    let mut last = 0;
    ids.iter().all(|id| {
        for (i, s) in scopes.iter().enumerate().skip(last) {
            if scopes_match(s, id) {
                last = i + 1;
                return true;
            }
        }
        false
    })
}

/// `scope` is `name` or starts with `name.`.
fn scopes_match(scope: &str, name: &str) -> bool {
    if scope.is_empty() {
        return false;
    }
    scope == name
        || (scope.len() > name.len()
            && scope.starts_with(name)
            && scope.as_bytes()[name.len()] == b'.')
}

/// The tokens of a selector: `[LR]:`, identifiers (`[\w.:][\w.:-]*`), and
/// `,|-()`.
fn tokens(input: &str) -> Vec<String> {
    let is_id_start = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == ':';
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if (c == 'L' || c == 'R') && chars.get(i + 1) == Some(&':') {
            out.push(format!("{c}:"));
            i += 2;
        } else if is_id_start(c) {
            let start = i;
            i += 1;
            while i < chars.len() && (is_id_start(chars[i]) || chars[i] == '-') {
                i += 1;
            }
            out.push(chars[start..i].iter().collect());
        } else if matches!(c, ',' | '|' | '-' | '(' | ')') {
            out.push(c.to_string());
            i += 1;
        } else {
            i += 1;
        }
    }
    out
}

fn is_identifier(t: Option<&str>) -> bool {
    t.is_some_and(|t| {
        t.chars()
            .any(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == ':')
    })
}

/// vscode-textmate's `createMatchers`.
pub(crate) fn create(selector: &str) -> Vec<Prioritized> {
    let toks = tokens(selector);
    let mut p = P { toks, i: 0 };
    let mut out = Vec::new();
    while p.peek().is_some() {
        let mut priority = 0;
        if let Some(t) = p.peek()
            && t.len() == 2
            && t.ends_with(':')
        {
            priority = match t.as_bytes()[0] {
                b'R' => 1,
                b'L' => -1,
                _ => 0,
            };
            p.i += 1;
        }
        let matcher = p.conjunction();
        out.push(Prioritized { matcher, priority });
        if p.peek() != Some(",") {
            break;
        }
        p.i += 1;
    }
    out
}

struct P {
    toks: Vec<String>,
    i: usize,
}

impl P {
    fn peek(&self) -> Option<&str> {
        self.toks.get(self.i).map(String::as_str)
    }

    fn operand(&mut self) -> Option<Matcher> {
        match self.peek() {
            Some("-") => {
                self.i += 1;
                let m = self.operand();
                Some(Matcher::Not(m.map(Box::new)))
            }
            Some("(") => {
                self.i += 1;
                let m = self.inner();
                if self.peek() == Some(")") {
                    self.i += 1;
                }
                Some(m)
            }
            t if is_identifier(t) => {
                let mut ids = Vec::new();
                while is_identifier(self.peek()) {
                    ids.push(self.toks[self.i].clone());
                    self.i += 1;
                }
                Some(Matcher::Names(ids))
            }
            _ => None,
        }
    }

    fn conjunction(&mut self) -> Matcher {
        let mut v = Vec::new();
        while let Some(m) = self.operand() {
            v.push(m);
        }
        Matcher::And(v)
    }

    fn inner(&mut self) -> Matcher {
        let mut v = Vec::new();
        loop {
            v.push(self.conjunction());
            if matches!(self.peek(), Some("|" | ",")) {
                while matches!(self.peek(), Some("|" | ",")) {
                    self.i += 1;
                }
            } else {
                break;
            }
        }
        Matcher::Or(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(sel: &str, scopes: &[&str]) -> Vec<(i8, bool)> {
        create(sel)
            .iter()
            .map(|p| (p.priority, p.matcher.matches(scopes)))
            .collect()
    }

    #[test]
    fn selectors() {
        assert_eq!(m("source.js", &["source.js", "string"]), [(0, true)]);
        assert_eq!(
            m("L:source.js -comment", &["source.js", "comment.line"]),
            [(-1, false)]
        );
        assert_eq!(
            m("L:source.js -comment", &["source.js", "string"]),
            [(-1, true)]
        );
        assert_eq!(
            m(
                "R:text.html meta.tag, L:source",
                &["text.html.basic", "meta.tag.x"]
            ),
            [(1, true), (-1, false)]
        );
        assert_eq!(
            m("source (string | comment)", &["source.x", "comment.block"]),
            [(0, true)]
        );
        assert_eq!(m("a b", &["b", "a"]), [(0, false)]);
        assert_eq!(
            m(
                "text.html.markdown - (comment.block.html | meta.embedded)",
                &["text.html.markdown", "markup.raw"]
            ),
            [(0, true)]
        );
    }
}

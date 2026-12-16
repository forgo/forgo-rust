//! [`Grammar`]: a grammar's rules compiled, with the grammars it includes
//! and those injected into it, after vscode-textmate's `Grammar` and
//! `RuleFactory`.

use super::matcher::{self, Matcher};
use super::raw::{Captures, RawGrammar, RawId, parse_int};
use super::rule::{Kind, Regexes, Rule, RuleId, Scanner, Scanners, Source};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// The grammars a grammar can include, by scope name, and the grammars
/// injected into each scope (`injectTo`).
#[derive(Default, Clone)]
pub(crate) struct Registry {
    grammars: HashMap<String, Entry>,
    injections: HashMap<String, Vec<String>>,
}

/// A grammar, or the JSON of a built-in one, read when first wanted: a
/// program that highlights one language doesn't read the others.
#[derive(Clone)]
struct Entry {
    json: &'static str,
    read: OnceLock<Option<Arc<RawGrammar>>>,
}

impl Registry {
    pub(crate) fn add(&mut self, grammar: RawGrammar) {
        self.grammars.insert(
            grammar.scope_name.clone(),
            Entry {
                json: "",
                read: OnceLock::from(Some(Arc::new(grammar))),
            },
        );
    }

    /// A grammar of `scope` written as `json`, read when first wanted.
    pub(crate) fn add_json_lazily(&mut self, scope: &str, json: &'static str) {
        self.grammars.insert(
            scope.to_string(),
            Entry {
                json,
                read: OnceLock::new(),
            },
        );
    }

    /// Whether there's a grammar of `scope` (without reading it).
    pub(crate) fn contains(&self, scope: &str) -> bool {
        self.grammars.contains_key(scope)
    }

    /// `injector` (a grammar's scope) is injected into grammars of `target`.
    pub(crate) fn inject(&mut self, target: &str, injector: &str) {
        self.injections
            .entry(target.to_string())
            .or_default()
            .push(injector.to_string());
    }

    pub(crate) fn raw(&self, scope: &str) -> Option<&Arc<RawGrammar>> {
        let e = self.grammars.get(scope)?;
        e.read
            .get_or_init(|| RawGrammar::from_json(e.json).ok().map(Arc::new))
            .as_ref()
    }

    /// The grammar for `scope`, its rules compiled.
    pub(crate) fn grammar(&self, scope: &str) -> Option<Grammar> {
        let raw = self.raw(scope)?.clone();
        Some(Grammar::new(raw, self))
    }
}

/// A raw rule in one of the grammar's instances.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct RuleRef {
    instance: u32,
    raw: RawId,
}

/// A repository in scope: names to rules (`$self` and `$base` included),
/// a rule's own repository in front of the one it's in.
struct RepoNode {
    names: HashMap<String, RuleRef>,
    outer: Option<Repo>,
}

type Repo = Arc<RepoNode>;

/// The rule `name` stands for in `repo`.
fn lookup(repo: &Repo, name: &str) -> Option<RuleRef> {
    let mut at = Some(repo);
    while let Some(r) = at {
        if let Some(&found) = r.names.get(name) {
            return Some(found);
        }
        at = r.outer.as_ref();
    }
    None
}

/// A grammar ready to tokenize with.
pub(crate) struct Grammar {
    pub(crate) rules: Vec<Rule>,
    pub(crate) root: RuleId,
    pub(crate) injections: Vec<Injection>,
    /// Each rule's scanners (by `RuleId`), compiled on first use.
    pub(crate) scanners: Vec<Scanners>,
    /// For begin/while rules, the `while` pattern's scanners.
    pub(crate) while_scanners: Vec<Scanners>,
    /// The patterns of the scanners, each compiled once.
    pub(crate) regexes: Regexes,
}

pub(crate) struct Injection {
    pub(crate) matcher: Matcher,
    pub(crate) priority: i8,
    pub(crate) rule: RuleId,
}

impl Grammar {
    fn new(raw: Arc<RawGrammar>, registry: &Registry) -> Grammar {
        let mut b = Builder {
            registry,
            instances: Vec::new(),
            external: HashMap::new(),
            repos: Vec::new(),
            memo: Vec::new(),
            rules: vec![None],
        };
        let root_instance = b.instance(raw.clone(), None);
        let repo = b.repo_of(root_instance);
        let self_ref = RuleRef {
            instance: root_instance,
            raw: raw.self_rule,
        };
        let root = b.compile(self_ref, &repo, 0);
        // Injections: the grammar's own, then contributed ones.
        let mut injections = Vec::new();
        for (selector, rule) in &raw.injections {
            let id = b.compile(
                RuleRef {
                    instance: root_instance,
                    raw: *rule,
                },
                &repo,
                0,
            );
            for m in matcher::create(selector) {
                injections.push(Injection {
                    matcher: m.matcher,
                    priority: m.priority,
                    rule: id,
                });
            }
        }
        if let Some(injectors) = registry.injections.get(&raw.scope_name) {
            for scope in injectors {
                let Some(instance) = b.external_instance(scope, None) else {
                    continue;
                };
                let g = b.instances[instance as usize].0.clone();
                let Some(selector) = g.injection_selector.clone() else {
                    continue;
                };
                let repo = b.repo_of(instance);
                let id = b.compile(
                    RuleRef {
                        instance,
                        raw: g.as_rule,
                    },
                    &repo,
                    0,
                );
                for m in matcher::create(&selector) {
                    injections.push(Injection {
                        matcher: m.matcher,
                        priority: m.priority,
                        rule: id,
                    });
                }
            }
        }
        injections.sort_by_key(|i| i.priority);
        let regexes = Regexes::new(b.instances.iter().map(|(raw, _)| raw.scope_name.as_str()));
        let rules: Vec<Rule> = b
            .rules
            .into_iter()
            .map(|r| {
                r.unwrap_or_else(|| {
                    Rule::new(
                        None,
                        None,
                        Kind::IncludeOnly {
                            patterns: Vec::new(),
                            has_missing: false,
                        },
                    )
                })
            })
            .collect();
        let n = rules.len();
        Grammar {
            rules,
            root,
            injections,
            scanners: (0..n).map(|_| Scanners::default()).collect(),
            while_scanners: (0..n).map(|_| Scanners::default()).collect(),
            regexes,
        }
    }

    pub(crate) fn rule(&self, id: RuleId) -> &Rule {
        &self.rules[id as usize]
    }

    /// The patterns a rule's scanner holds: (source, rule), in order; for a
    /// begin/end rule, its `end` too (first, or last with
    /// `applyEndPatternLast`), from `end` (its source resolved).
    pub(crate) fn scanner_sources(
        &self,
        id: RuleId,
        end: Option<&str>,
        allow_a: bool,
        allow_g: bool,
    ) -> Vec<(String, RuleId)> {
        let mut out = Vec::new();
        match &self.rule(id).kind {
            Kind::BeginEnd {
                patterns,
                end: end_source,
                apply_end_last,
                ..
            } => {
                for &p in patterns {
                    self.collect(p, &mut out, allow_a, allow_g, 0);
                }
                let src = match end {
                    Some(e) if end_source.has_back_references => end_source.with_source(e),
                    _ => end_source.clone(),
                };
                let item = (src.anchored(allow_a, allow_g), super::rule::END_RULE);
                if *apply_end_last {
                    out.push(item);
                } else {
                    out.insert(0, item);
                }
            }
            Kind::BeginWhile { patterns, .. } | Kind::IncludeOnly { patterns, .. } => {
                for &p in patterns {
                    self.collect(p, &mut out, allow_a, allow_g, 0);
                }
            }
            Kind::Match { .. } => self.collect(id, &mut out, allow_a, allow_g, 0),
            Kind::Capture { .. } => {}
        }
        out
    }

    /// The `while` pattern's scanner source.
    pub(crate) fn while_source(
        &self,
        id: RuleId,
        resolved: Option<&str>,
        allow_a: bool,
        allow_g: bool,
    ) -> Vec<(String, RuleId)> {
        let Kind::BeginWhile { while_, .. } = &self.rule(id).kind else {
            return Vec::new();
        };
        let src = match resolved {
            Some(w) if while_.has_back_references => while_.with_source(w),
            _ => while_.clone(),
        };
        vec![(src.anchored(allow_a, allow_g), super::rule::WHILE_RULE)]
    }

    /// `collectPatterns`: what a rule adds to the scanner of a rule that
    /// includes it.
    fn collect(
        &self,
        id: RuleId,
        out: &mut Vec<(String, RuleId)>,
        allow_a: bool,
        allow_g: bool,
        depth: u32,
    ) {
        if depth > 256 {
            return;
        }
        match &self.rule(id).kind {
            Kind::Match { regex, .. } => out.push((regex.anchored(allow_a, allow_g), id)),
            Kind::BeginEnd { begin, .. } | Kind::BeginWhile { begin, .. } => {
                out.push((begin.anchored(allow_a, allow_g), id))
            }
            Kind::IncludeOnly { patterns, .. } => {
                for &p in patterns {
                    self.collect(p, out, allow_a, allow_g, depth + 1);
                }
            }
            Kind::Capture { .. } => {}
        }
    }

    /// The scanner of a rule without back references in its end: compiled
    /// once.
    pub(crate) fn scanner(&self, id: RuleId, allow_a: bool, allow_g: bool) -> &Scanner {
        self.scanners[id as usize].get(allow_a, allow_g, || {
            Scanner::new(
                &self.scanner_sources(id, None, allow_a, allow_g),
                &self.regexes,
                false,
            )
        })
    }

    pub(crate) fn while_scanner(&self, id: RuleId, allow_a: bool, allow_g: bool) -> &Scanner {
        self.while_scanners[id as usize].get(allow_a, allow_g, || {
            Scanner::new(
                &self.while_source(id, None, allow_a, allow_g),
                &self.regexes,
                false,
            )
        })
    }
}

struct Builder<'r> {
    registry: &'r Registry,
    /// Grammars in use: each with its `$base`.
    instances: Vec<(Arc<RawGrammar>, Option<RuleRef>)>,
    /// External grammars' instances, by scope.
    external: HashMap<String, u32>,
    /// Each instance's repository, once made.
    repos: Vec<Option<Repo>>,
    /// Each instance's raw rules' ids, once compiled (0: not yet).
    memo: Vec<Vec<RuleId>>,
    rules: Vec<Option<Rule>>,
}

impl Builder<'_> {
    fn instance(&mut self, raw: Arc<RawGrammar>, base: Option<RuleRef>) -> u32 {
        self.memo.push(vec![0; raw.rules.len()]);
        self.repos.push(None);
        self.instances.push((raw, base));
        self.instances.len() as u32 - 1
    }

    /// `getExternalGrammar`: the grammar of `scope`, once per grammar; its
    /// `$base` the `$base` of the repository that first includes it.
    fn external_instance(&mut self, scope: &str, base: Option<RuleRef>) -> Option<u32> {
        if let Some(&i) = self.external.get(scope) {
            return Some(i);
        }
        let raw = self.registry.raw(scope)?.clone();
        let i = self.instance(raw, base);
        self.external.insert(scope.to_string(), i);
        Some(i)
    }

    /// A grammar's repository, with `$self` and `$base` (`initGrammar`).
    fn repo_of(&mut self, instance: u32) -> Repo {
        if let Some(r) = &self.repos[instance as usize] {
            return r.clone();
        }
        let (raw, base) = &self.instances[instance as usize];
        let mut names = HashMap::new();
        for (k, v) in &raw.repository {
            names.insert(k.clone(), RuleRef { instance, raw: *v });
        }
        let self_ref = RuleRef {
            instance,
            raw: raw.self_rule,
        };
        names.insert("$self".to_string(), self_ref);
        names.insert("$base".to_string(), base.unwrap_or(self_ref));
        let repo = Arc::new(RepoNode { names, outer: None });
        self.repos[instance as usize] = Some(repo.clone());
        repo
    }

    /// `getCompiledRuleId`: a rule's id, compiling it the first time.
    fn compile(&mut self, r: RuleRef, repo: &Repo, depth: u32) -> RuleId {
        let known = self.memo[r.instance as usize][r.raw as usize];
        if known != 0 {
            return known;
        }
        let id = self.rules.len() as RuleId;
        self.rules.push(None);
        self.memo[r.instance as usize][r.raw as usize] = id;
        if depth > 512 {
            return id;
        }
        let raw_grammar = self.instances[r.instance as usize].0.clone();
        let raw = raw_grammar.rule(r.raw);
        let truthy = |s: &Option<String>| s.as_deref().is_some_and(|s| !s.is_empty());
        let caps = |b: &mut Self, c: Option<&Captures>| b.captures(c, r.instance, repo, depth);
        let rule = if truthy(&raw.match_) {
            let captures = caps(self, raw.captures.as_ref());
            Rule::new(
                raw.name.clone(),
                None,
                Kind::Match {
                    regex: Source::new(raw.match_.as_deref().unwrap_or("")),
                    captures,
                },
            )
        } else if raw.begin.is_none() {
            let repo = match &raw.repository {
                Some(own) => {
                    let names = own
                        .iter()
                        .map(|(k, v)| {
                            let to = RuleRef {
                                instance: r.instance,
                                raw: *v,
                            };
                            (k.clone(), to)
                        })
                        .collect();
                    Arc::new(RepoNode {
                        names,
                        outer: Some(repo.clone()),
                    })
                }
                None => repo.clone(),
            };
            let items: Vec<Item> = match (&raw.patterns, &raw.include) {
                (Some(p), _) => p.iter().map(|&x| Item::Rule(x)).collect(),
                (None, Some(inc)) if !inc.is_empty() => vec![Item::Include(inc.clone())],
                _ => Vec::new(),
            };
            let (patterns, has_missing) = self.patterns(&items, r.instance, &repo, depth);
            Rule::new(
                raw.name.clone(),
                raw.content_name.clone(),
                Kind::IncludeOnly {
                    patterns,
                    has_missing,
                },
            )
        } else if truthy(&raw.while_) {
            let begin_c = raw.begin_captures.as_ref().or(raw.captures.as_ref());
            let while_c = raw.while_captures.as_ref().or(raw.captures.as_ref());
            let begin_captures = caps(self, begin_c);
            let while_captures = caps(self, while_c);
            let items: Vec<Item> = raw
                .patterns
                .iter()
                .flatten()
                .map(|&x| Item::Rule(x))
                .collect();
            let (patterns, has_missing) = self.patterns(&items, r.instance, repo, depth);
            Rule::new(
                raw.name.clone(),
                raw.content_name.clone(),
                Kind::BeginWhile {
                    begin: Source::new(raw.begin.as_deref().unwrap_or("")),
                    begin_captures,
                    while_: Source::new(raw.while_.as_deref().unwrap_or("")),
                    while_captures,
                    patterns,
                    has_missing,
                },
            )
        } else {
            let begin_c = raw.begin_captures.as_ref().or(raw.captures.as_ref());
            let end_c = raw.end_captures.as_ref().or(raw.captures.as_ref());
            let begin_captures = caps(self, begin_c);
            let end_captures = caps(self, end_c);
            let items: Vec<Item> = raw
                .patterns
                .iter()
                .flatten()
                .map(|&x| Item::Rule(x))
                .collect();
            let (patterns, has_missing) = self.patterns(&items, r.instance, repo, depth);
            Rule::new(
                raw.name.clone(),
                raw.content_name.clone(),
                Kind::BeginEnd {
                    begin: Source::new(raw.begin.as_deref().unwrap_or("")),
                    begin_captures,
                    end: Source::new(raw.end.as_deref().unwrap_or("")),
                    end_captures,
                    apply_end_last: raw.apply_end_pattern_last,
                    patterns,
                    has_missing,
                },
            )
        };
        self.rules[id as usize] = Some(rule);
        id
    }

    /// `_compileCaptures`: by capture number, the highest written giving
    /// the length.
    fn captures(
        &mut self,
        captures: Option<&Captures>,
        instance: u32,
        repo: &Repo,
        depth: u32,
    ) -> Vec<Option<RuleId>> {
        let Some(caps) = captures else {
            return Vec::new();
        };
        let max = caps
            .iter()
            .filter_map(|(k, _)| parse_int(k))
            .filter(|&n| n > 0)
            .max()
            .unwrap_or(0);
        let mut out: Vec<Option<RuleId>> = vec![None; max as usize + 1];
        for (k, raw_id) in caps {
            let Some(n) = parse_int(k).filter(|&n| n >= 0) else {
                continue;
            };
            let r = RuleRef {
                instance,
                raw: *raw_id,
            };
            let raw_grammar = self.instances[instance as usize].0.clone();
            let raw = raw_grammar.rule(*raw_id);
            let retokenize = raw
                .patterns
                .is_some()
                .then(|| self.compile(r, repo, depth + 1));
            // `createCaptureRule`: a rule of its own each time.
            let id = self.rules.len() as RuleId;
            self.rules.push(Some(Rule::new(
                raw.name.clone(),
                raw.content_name.clone(),
                Kind::Capture { retokenize },
            )));
            if (n as usize) < out.len() {
                out[n as usize] = Some(id);
            }
        }
        out
    }

    /// `_compilePatterns`: the rules of a list of patterns and includes,
    /// and whether any was missing.
    fn patterns(
        &mut self,
        items: &[Item],
        instance: u32,
        repo: &Repo,
        depth: u32,
    ) -> (Vec<RuleId>, bool) {
        let mut out = Vec::new();
        for item in items {
            let rule = match item {
                Item::Rule(raw) => {
                    let raw_grammar = self.instances[instance as usize].0.clone();
                    match raw_grammar.rule(*raw).include.as_deref() {
                        Some(inc) if !inc.is_empty() => self.include(inc, repo, depth),
                        _ => Some(self.compile(
                            RuleRef {
                                instance,
                                raw: *raw,
                            },
                            repo,
                            depth + 1,
                        )),
                    }
                }
                Item::Include(inc) => self.include(inc, repo, depth),
            };
            let Some(id) = rule else { continue };
            // Skip a rule whose patterns all went missing (a rule still
            // being compiled counts as present).
            if let Some(Some(r)) = self.rules.get(id as usize)
                && r.is_empty_with_missing()
            {
                continue;
            }
            out.push(id);
        }
        let missing = items.len() != out.len();
        (out, missing)
    }

    /// An include: `$self`, `$base`, `#name`, `scope` or `scope#name`.
    fn include(&mut self, inc: &str, repo: &Repo, depth: u32) -> Option<RuleId> {
        if inc == "$self" || inc == "$base" {
            let r = lookup(repo, inc)?;
            return Some(self.compile(r, repo, depth + 1));
        }
        match inc.find('#') {
            Some(0) => {
                let r = lookup(repo, &inc[1..])?;
                Some(self.compile(r, repo, depth + 1))
            }
            found => {
                let (scope, name) = match found {
                    Some(i) => (&inc[..i], Some(&inc[i + 1..])),
                    None => (inc, None),
                };
                let base = lookup(repo, "$base");
                let instance = self.external_instance(scope, base)?;
                let ext_repo = self.repo_of(instance);
                let r = match name {
                    Some(n) => lookup(&ext_repo, n)?,
                    None => lookup(&ext_repo, "$self")?,
                };
                Some(self.compile(r, &ext_repo, depth + 1))
            }
        }
    }
}

enum Item {
    Rule(RawId),
    Include(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rule's own repository comes first, and the one it's in still
    /// answers for names it doesn't have; as in vscode-textmate, only a
    /// rule without `begin` has one (a begin/end rule's is ignored).
    #[test]
    fn nested_repositories() {
        let mut registry = Registry::default();
        registry.add(
            RawGrammar::from_json(
                r##"{"scopeName": "source.x", "patterns": [{"include": "#a"}, {"include": "#b"}],
                    "repository": {
                        "x": {"match": "outer"},
                        "y": {"match": "why"},
                        "a": {"patterns": [{"include": "#x"}, {"include": "#y"}],
                              "repository": {"x": {"match": "inner"}}},
                        "b": {"begin": "<", "end": ">", "patterns": [{"include": "#x"}],
                              "repository": {"x": {"match": "ignored"}}}}}"##,
            )
            .unwrap(),
        );
        let g = registry.grammar("source.x").unwrap();
        let sources = |id| -> Vec<(String, RuleId)> { g.scanner_sources(id, None, true, true) };
        let top = sources(g.root);
        let names: Vec<&str> = top.iter().map(|(s, _)| s.as_str()).collect();
        assert_eq!(names, ["inner", "why", "<"]);
        let inside: Vec<String> = sources(top[2].1).into_iter().map(|(s, _)| s).collect();
        assert_eq!(inside, [">", "outer"]);
    }
}

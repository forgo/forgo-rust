//! The editor's measures (`EDITOR.md`'s scorecard): each highlighter kept
//! with a document open, as an editor keeps it. A keystroke is an edit, then
//! the lines on screen brought up to date and painted again as HTML with
//! classes; the rest of the document is brought up to date between
//! keystrokes, as an editor does between frames.
//!
//! - forgo_lib_syntax_highlight: its `Document` (each line's end state and
//!   highlighting kept; an edit highlights lines again until one ends as
//!   before).
//! - syntect: the same done by hand, as an editor on syntect would: each
//!   line's start state (`ParseState` and `ScopeStack`) and its scope
//!   operations kept; lines parsed again from an edit until one ends as
//!   before; a line painted from its operations.
//! - tree-sitter: as editors on tree-sitter do (Helix, Zed, Neovim): the
//!   tree edited and parsed again incrementally, then the highlight query
//!   run over the lines on screen only. (tree-sitter-highlight itself has
//!   no incremental API; its locals and injections are left out here.)

use crate::{FORGO, FORGO_TEXTMATE, TREE_SITTER_NAMES};
use std::ops::Range;

/// A document held open by a highlighter.
pub trait Session {
    /// Lines in the document.
    fn line_count(&self) -> usize;
    /// Line `i`, without its line break.
    fn line(&self, i: usize) -> &str;
    /// Types `text` (no line breaks) at line `line`, byte `column`.
    fn type_at(&mut self, line: usize, column: usize, text: &str);
    /// Lines `lines` brought up to date and written as HTML (with their
    /// line breaks).
    fn paint(&mut self, lines: Range<usize>) -> String;
    /// Every line brought up to date.
    fn finish(&mut self);
}

/// `text` in `language` opened by the highlighter named `name`; `None` if
/// it can't (doesn't have the language).
pub fn open(name: &str, language: &str, text: &str) -> Option<Box<dyn Session>> {
    match name {
        FORGO => forgo(forgo_lib_syntax_highlight::Language::find(language)?, text),
        FORGO_TEXTMATE => forgo(crate::forgo_textmate(language)?, text),
        "syntect" => Syntect::open(language, text),
        "tree-sitter-highlight" => TreeSitter::open(language, text),
        _ => None,
    }
}

/// The lines around `line` a screen shows: 60.
pub fn screen(line: usize, lines: usize) -> Range<usize> {
    let top = line.saturating_sub(30).min(lines.saturating_sub(60));
    top..(top + 60).min(lines)
}

/// Where the next keystroke goes: a line and a byte in it (at a character's
/// start), from a deterministic sequence.
pub struct Keys(u64);

impl Keys {
    pub fn new() -> Keys {
        Keys(0x9e37_79b9_7f4a_7c15)
    }

    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n.max(1)
    }

    /// A place in `s`'s document: a byte of it, each as likely (so a long
    /// line gets its share of keystrokes), or a line's end.
    pub fn place(&mut self, s: &dyn Session) -> (usize, usize) {
        let total: usize = (0..s.line_count()).map(|i| s.line(i).len() + 1).sum();
        let mut at = self.next(total);
        for line in 0..s.line_count() {
            let text = s.line(line);
            if at <= text.len() {
                let mut column = at;
                while !text.is_char_boundary(column) {
                    column -= 1;
                }
                return (line, column);
            }
            at -= text.len() + 1;
        }
        (0, 0)
    }
}

impl Default for Keys {
    fn default() -> Keys {
        Keys::new()
    }
}

// ---------------------------------------------------------------------------
// forgo_lib_syntax_highlight
// ---------------------------------------------------------------------------

fn forgo(
    language: &'static forgo_lib_syntax_highlight::Language,
    text: &str,
) -> Option<Box<dyn Session>> {
    Some(Box::new(Forgo {
        doc: forgo_lib_syntax_highlight::Document::new(language, text),
    }))
}

struct Forgo {
    doc: forgo_lib_syntax_highlight::Document<'static>,
}

impl Session for Forgo {
    fn line_count(&self) -> usize {
        self.doc.line_count()
    }

    fn line(&self, i: usize) -> &str {
        self.doc.line(i)
    }

    fn type_at(&mut self, line: usize, column: usize, text: &str) {
        use forgo_lib_syntax_highlight::Position;
        let at = Position::new(line, column);
        self.doc.edit(at, at, text);
    }

    fn paint(&mut self, lines: Range<usize>) -> String {
        use forgo_lib_syntax_highlight::html;
        let options = html::Options::scopes().with_pre(false);
        let mut w = html::Writer::new(&options);
        for i in lines {
            self.doc.render_line(i, &mut w);
        }
        w.finish()
    }

    fn finish(&mut self) {
        self.doc.highlight(usize::MAX);
        self.doc.take_changed();
    }
}

// ---------------------------------------------------------------------------
// syntect
// ---------------------------------------------------------------------------

use syntect::parsing::{ParseState, ScopeStack, ScopeStackOp, SyntaxSet};

struct Syntect {
    syntaxes: &'static SyntaxSet,
    /// Each line with its line break (syntect's newline syntaxes want it).
    lines: Vec<String>,
    /// The state each line starts in, and after the last line.
    starts: Vec<(ParseState, ScopeStack)>,
    /// Each line's scope operations.
    ops: Vec<Vec<(usize, ScopeStackOp)>>,
    /// The first line not up to date, if any.
    next: Option<usize>,
    /// The last line edited since all were up to date: a line before it
    /// that ends as before doesn't mean the rest are.
    edited: usize,
}

impl Syntect {
    fn open(language: &str, text: &str) -> Option<Box<dyn Session>> {
        let token = crate::syntect_token(language)?;
        let syntaxes = &crate::syntect_sets().0;
        let syntax = syntaxes.find_syntax_by_token(token)?;
        let mut lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
        if text.is_empty() || text.ends_with('\n') {
            lines.push(String::new());
        }
        let n = lines.len();
        let mut starts = Vec::with_capacity(n + 1);
        starts.push((ParseState::new(syntax), ScopeStack::new()));
        Some(Box::new(Syntect {
            syntaxes,
            lines,
            starts,
            ops: vec![Vec::new(); n],
            next: Some(0),
            edited: 0,
        }))
    }

    /// Parses lines until every line before `upto` is up to date.
    fn update(&mut self, upto: usize) {
        while let Some(i) = self.next {
            if i >= upto {
                return;
            }
            let (mut parse, mut scopes) = self.starts[i].clone();
            let ops = parse
                .parse_line(&self.lines[i], self.syntaxes)
                .unwrap_or_default();
            for (_, op) in &ops {
                let _ = scopes.apply(op);
            }
            self.ops[i] = ops;
            let end = (parse, scopes);
            let same = self.starts.get(i + 1) == Some(&end);
            if i + 1 < self.starts.len() {
                self.starts[i + 1] = end;
            } else {
                self.starts.push(end);
            }
            self.next = if (same && i >= self.edited) || i + 1 == self.lines.len() {
                None
            } else {
                Some(i + 1)
            };
        }
    }
}

impl Session for Syntect {
    fn line_count(&self) -> usize {
        self.lines.len()
    }

    fn line(&self, i: usize) -> &str {
        self.lines[i].trim_end_matches('\n')
    }

    fn type_at(&mut self, line: usize, column: usize, text: &str) {
        self.lines[line].insert_str(column, text);
        // Lines from `next` on may be out of date too: a line ending as
        // before vouches for the rest only from the last of them.
        self.edited = match self.next {
            Some(n) => self.edited.max(line).max(n),
            None => line,
        };
        self.next = Some(self.next.map_or(line, |n| n.min(line)));
    }

    fn paint(&mut self, lines: Range<usize>) -> String {
        use syntect::html::{ClassStyle, line_tokens_to_classed_spans};
        self.update(lines.end);
        let mut html = String::new();
        for i in lines {
            let mut scopes = self.starts[i].1.clone();
            // Spans for the scopes the line starts inside, as syntect's
            // classed HTML generator writes them.
            for s in scopes.as_slice() {
                html.push_str("<span class=\"");
                html.push_str(&s.build_string().replace('.', " "));
                html.push_str("\">");
            }
            if let Ok((spans, _)) = line_tokens_to_classed_spans(
                &self.lines[i],
                &self.ops[i],
                ClassStyle::Spaced,
                &mut scopes,
            ) {
                html.push_str(&spans);
            }
            for _ in 0..scopes.len() {
                html.push_str("</span>");
            }
        }
        html
    }

    fn finish(&mut self) {
        self.update(usize::MAX);
    }
}

// ---------------------------------------------------------------------------
// tree-sitter
// ---------------------------------------------------------------------------

struct TreeSitter {
    parser: tree_sitter::Parser,
    tree: tree_sitter::Tree,
    text: String,
    /// Each line's first byte, and the text's length after the last.
    starts: Vec<usize>,
    config: &'static tree_sitter_highlight::HighlightConfiguration,
    /// The class of each of the query's captures (`None`: not a highlight).
    classes: Vec<Option<String>>,
    cursor: tree_sitter::QueryCursor,
    /// Whether the tree needs parsing again.
    edited: bool,
}

impl TreeSitter {
    fn open(language: &str, text: &str) -> Option<Box<dyn Session>> {
        let config = crate::tree_sitter_config(language)?;
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&config.language).ok()?;
        let tree = parser.parse(text, None)?;
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        starts.push(text.len());
        // A capture's class: the longest highlight name it starts with, as
        // tree-sitter-highlight's `configure` picks.
        let classes = config
            .query
            .capture_names()
            .iter()
            .map(|c| {
                TREE_SITTER_NAMES
                    .iter()
                    .filter(|n| {
                        c.strip_prefix(**n)
                            .is_some_and(|r| r.is_empty() || r.starts_with('.'))
                    })
                    .max_by_key(|n| n.len())
                    .map(|n| n.replace('.', " "))
            })
            .collect();
        Some(Box::new(TreeSitter {
            parser,
            tree,
            text: text.to_string(),
            starts,
            config,
            classes,
            cursor: tree_sitter::QueryCursor::new(),
            edited: false,
        }))
    }

    fn update(&mut self) {
        if self.edited {
            if let Some(t) = self.parser.parse(&self.text, Some(&self.tree)) {
                self.tree = t;
            }
            self.edited = false;
        }
    }
}

impl Session for TreeSitter {
    fn line_count(&self) -> usize {
        self.starts.len() - 1
    }

    fn line(&self, i: usize) -> &str {
        self.text[self.starts[i]..self.starts[i + 1]].trim_end_matches('\n')
    }

    fn type_at(&mut self, line: usize, column: usize, text: &str) {
        use tree_sitter::{InputEdit, Point};
        let at = self.starts[line] + column;
        self.text.insert_str(at, text);
        let point = Point::new(line, column);
        self.tree.edit(&InputEdit {
            start_byte: at,
            old_end_byte: at,
            new_end_byte: at + text.len(),
            start_position: point,
            old_end_position: point,
            new_end_position: Point::new(line, column + text.len()),
        });
        for s in &mut self.starts[line + 1..] {
            *s += text.len();
        }
        self.edited = true;
    }

    fn paint(&mut self, lines: Range<usize>) -> String {
        use tree_sitter::StreamingIterator;
        self.update();
        let (from, to) = (self.starts[lines.start], self.starts[lines.end]);
        self.cursor.set_byte_range(from..to);
        let source = self.text.as_bytes();
        let mut captures = self
            .cursor
            .captures(&self.config.query, self.tree.root_node(), source);
        // Highlights in order, an inner one inside an outer one's span; text
        // between them escaped.
        let mut html = String::new();
        let mut at = from;
        let mut open: Vec<usize> = Vec::new();
        let escape = |html: &mut String, s: &str| {
            for c in s.chars() {
                match c {
                    '<' => html.push_str("&lt;"),
                    '>' => html.push_str("&gt;"),
                    '&' => html.push_str("&amp;"),
                    _ => html.push(c),
                }
            }
        };
        let text = &self.text;
        let mut last = (usize::MAX, 0);
        while let Some((m, i)) = captures.next() {
            let c = m.captures()[*i];
            let Some(class) = &self.classes[c.index as usize] else {
                continue;
            };
            let (start, end) = (c.node.start_byte().max(from), c.node.end_byte().min(to));
            // The first pattern to capture a node wins, as in
            // tree-sitter-highlight.
            if start < at || start >= end || (start, end) == last {
                continue;
            }
            last = (start, end);
            while let Some(&e) = open.last() {
                if e > start {
                    break;
                }
                escape(&mut html, &text[at..e]);
                html.push_str("</span>");
                at = e;
                open.pop();
            }
            escape(&mut html, &text[at..start]);
            html.push_str("<span class=\"");
            html.push_str(class);
            html.push_str("\">");
            at = start;
            open.push(end);
        }
        while let Some(e) = open.pop() {
            escape(&mut html, &text[at..e]);
            html.push_str("</span>");
            at = e;
        }
        escape(&mut html, &text[at..to]);
        html
    }

    fn finish(&mut self) {
        self.update();
    }
}

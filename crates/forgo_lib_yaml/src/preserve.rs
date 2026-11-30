//! Format-preserving output.
//!
//! A parsed [`Document`] keeps its source text (`ast::Origin`). Writing it back:
//!
//! - an untouched document is its source text, byte for byte;
//! - an edited document is compared with the document as parsed (kept
//!   when it was first changed, so the source isn't parsed again). In each
//!   block collection that changed:
//!   - an entry that didn't change is copied, with the comments and blank
//!     lines above it;
//!   - a changed scalar, alias or flow value whose new text fits on one
//!     line replaces the old text in place, keeping what surrounds it;
//!   - in a flow collection that kept its shape (a JSON-style document,
//!     say), each changed scalar is replaced in place, at any depth;
//!   - a changed nested block collection is handled the same way, inside;
//!   - anything else (new entries, other changes) is rendered by the
//!     emitter, in the indentation style the file uses.
//!
//! The result must read back as the edited document, comments and styles
//! included. Otherwise the caller renders the whole document instead.
//! When every change is a scalar replaced in place, each new value is
//! checked on its own, in a mapping or a flow collection like its own (the
//! rest is the source's text), and the document isn't parsed again; any
//! other change parses the whole result. Debug builds always parse it, and
//! assert that both checks agree. In a stream, documents that meet at a
//! `---` line the text can be cut before read as they do alone, so only
//! the changed documents are read again.

use crate::ast::{Document, Elem, MapKey, Meta, Node};
use crate::compose::{compose, line_end_after, text_end};
use crate::emitter::Emitter;
use std::collections::HashMap;

/// The document's text keeping its source layout. `None` when it has no
/// source, or the spliced text doesn't read back as the document.
pub(crate) fn doc_text(doc: &Document) -> Option<String> {
    if let Some(src) = untouched(doc) {
        return Some(src.to_string());
    }
    let o = &doc.origin;
    let src = o.source.as_deref()?.get(o.range.0..o.range.1)?;
    // The document as parsed: kept when it was first changed, else (a
    // document changed some other way) parsed again.
    let parsed;
    let orig: &Document = match &o.original {
        Some(d) => d,
        None => {
            parsed = reparse(src)?;
            &parsed
        }
    };
    if doc == orig {
        return Some(src.to_string());
    }
    if orig.is_placeholder() && !doc.is_placeholder() {
        return content_after_comments(doc, orig, src);
    }
    let (text, in_place) = splice_doc(doc, orig, src, o.range.0)?;
    // Values replaced in place, each checked on its own as it was written,
    // in a document whose text reads on its own as it does in its stream:
    // the rest is the source's text, so the document reads back as the
    // edited one without being read again. Debug builds check everything,
    // and that the two checks agree.
    let in_place = in_place && self_contained(o);
    if in_place && !cfg!(debug_assertions) {
        return Some(text);
    }
    let ok = reparse(&text).is_some_and(|back| equivalent_doc(doc, &back));
    debug_assert!(
        ok || !in_place,
        "an in-place edit that doesn't read back:\n{text}"
    );
    ok.then_some(text)
}

/// Whether a document's text, cut from its stream, reads on its own as it
/// does there: it starts the stream or at a `---` line the stream can be
/// cut before, and ends the stream or where such a line starts.
fn self_contained(o: &crate::ast::Origin) -> bool {
    let Some(source) = o.source.as_deref() else {
        return false;
    };
    let b = source.as_bytes();
    let (start, end) = o.range;
    (start == 0 || crate::stream_parallel::cut_before(b, start))
        && (end >= b.len() || crate::stream_parallel::cut_before(b, end))
}

/// A document that had only comments (`orig`), now with content: the
/// comment lines stay as they were, and the content goes below them.
fn content_after_comments(doc: &Document, orig: &Document, src: &str) -> Option<String> {
    if doc.footer_comments != orig.footer_comments
        || doc.yaml_version.is_some()
        || !doc.tag_handles.is_empty()
        || doc.explicit_start
        || doc.explicit_end
    {
        return None;
    }
    let mut body = String::new();
    Emitter::default().emit_root(&doc.root, false, false, &mut body);
    // Comments above it don't change what the content reads as.
    if !equivalent(&doc.root, &reparse(&body)?.root) {
        return None;
    }
    let mut text = src.to_string();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&body);
    Some(text)
}

/// The source text of a parsed document that hasn't been changed (no
/// mutable borrow of its tree was handed out, and its document-level
/// fields are as parsed).
pub(crate) fn untouched(doc: &Document) -> Option<&str> {
    let o = &doc.origin;
    let src = o.source.as_deref()?.get(o.range.0..o.range.1)?;
    let fields_same = doc.yaml_version == o.yaml_version
        && doc.tag_handles == o.tag_handles
        && doc.explicit_start == o.explicit_start
        && doc.explicit_end == o.explicit_end;
    (!o.touched && fields_same).then_some(src)
}

/// A stream of documents, each keeping its source layout where it has
/// one, with `---` or `...` added where documents now meet differently.
///
/// - `Ok(None)`: no document has a source (the caller renders them).
/// - Not `strict`: a document whose layout can't be kept is rendered, and
///   `Ok(None)` is returned when the result doesn't read back.
/// - `strict`: those cases are errors instead; documents without a source
///   are still rendered (they have no layout to keep).
pub(crate) fn stream_text(docs: &[Document], strict: bool) -> Result<Option<String>, String> {
    if docs.iter().all(|d| d.origin.source.is_none()) {
        return Ok(None);
    }
    // Untouched documents that make up a whole source: that source.
    if let Some(text) = whole_source(docs) {
        return Ok(Some(text.to_string()));
    }
    // A tree too deep for the emitter's recursion (built in code): the
    // caller writes the stream without recursion.
    let deep = docs
        .iter()
        .position(|d| untouched(d).is_none() && d.depth() > crate::ast::EMIT_DEPTH);
    if let Some(i) = deep {
        return if strict {
            Err(format!(
                "document {} is nested too deeply to keep its layout",
                i + 1
            ))
        } else {
            Ok(None)
        };
    }
    let mut out = String::new();
    let mut prev_from_source = false;
    // Where each document's text starts in `out`, whether it was changed,
    // and whether every document follows the one before it in the source.
    let mut starts = Vec::with_capacity(docs.len());
    let mut changed = Vec::with_capacity(docs.len());
    let mut all_adjacent = true;
    for (i, d) in docs.iter().enumerate() {
        changed.push(untouched(d).is_none());
        let (text, from_source) = match doc_text(d) {
            Some(t) => (t, true),
            None if strict && d.origin.source.is_some() => {
                return Err(format!(
                    "document {} can't keep its source layout after this edit",
                    i + 1
                ));
            }
            None => (d.render(), false),
        };
        // Documents that follow each other in the same source already
        // carry what separates them.
        let adjacent = i > 0 && from_source && prev_from_source && {
            let (p, o) = (&docs[i - 1].origin, &d.origin);
            matches!((&p.source, &o.source), (Some(a), Some(b)) if std::sync::Arc::ptr_eq(a, b))
                && p.range.1 == o.range.0
        };
        prev_from_source = from_source;
        all_adjacent &= i == 0 || adjacent;
        if i > 0 && !adjacent {
            let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
            if !out.is_empty() && !out.ends_with(['\n', '\r']) {
                out.push_str(nl);
            }
            if !docs[i - 1].explicit_end {
                match first_line(&text) {
                    Some(l) if l.starts_with('%') => {
                        out.push_str("...");
                        out.push_str(nl);
                    }
                    Some(l) if is_marker(l) => {}
                    _ => {
                        out.push_str("---");
                        out.push_str(nl);
                    }
                }
            }
        }
        starts.push(out.len());
        out.push_str(&text);
    }
    // Each changed document read back as itself on its own (`doc_text`).
    // Where every document still follows the one before it, and every
    // boundary next to a changed one is a `---` line the text can be cut
    // before, each reads as it does alone: no need to read them all again.
    let b = out.as_bytes();
    let clean = all_adjacent
        && (1..docs.len()).all(|i| {
            !(changed[i - 1] || changed[i]) || crate::stream_parallel::cut_before(b, starts[i])
        });
    if clean {
        return Ok(Some(out));
    }
    let back = compose(&out, &crate::ParseOptions::default(), false).ok();
    let back: Vec<Document> = back
        .unwrap_or_default()
        .into_iter()
        .filter(|d| !d.is_placeholder())
        .collect();
    let docs: Vec<&Document> = docs.iter().filter(|d| !d.is_placeholder()).collect();
    let ok = back.len() == docs.len() && docs.iter().zip(&back).all(|(d, b)| equivalent_doc(d, b));
    match (ok, strict) {
        (true, _) => Ok(Some(out)),
        (false, true) => Err("the documents don't read back as written after this edit".into()),
        (false, false) => Ok(None),
    }
}

/// The source of `docs` when they are all of it, untouched and in order.
fn whole_source(docs: &[Document]) -> Option<&str> {
    let first = docs.first()?.origin.source.as_ref()?;
    let mut at = 0;
    for d in docs {
        let o = &d.origin;
        let untouched = !o.touched
            && d.yaml_version == o.yaml_version
            && d.tag_handles == o.tag_handles
            && d.explicit_start == o.explicit_start
            && d.explicit_end == o.explicit_end;
        let same = o
            .source
            .as_ref()
            .is_some_and(|s| std::sync::Arc::ptr_eq(s, first));
        if !untouched || !same || o.range.0 != at {
            return None;
        }
        at = o.range.1;
    }
    (at == first.len()).then_some(&**first)
}

/// The first line that isn't blank or a comment.
fn first_line(text: &str) -> Option<&str> {
    text.trim_start_matches('\u{FEFF}')
        .lines()
        .find(|l| !trivia(l))
}

/// `---` followed by white space or the end of the line.
fn is_marker(line: &str) -> bool {
    line.starts_with("---") && matches!(line.as_bytes().get(3), None | Some(b' ' | b'\t' | b'\r'))
}

fn reparse(src: &str) -> Option<Document> {
    let mut docs = compose(src, &crate::ParseOptions::default(), false).ok()?;
    (docs.len() == 1).then(|| docs.swap_remove(0))
}

/// `back` (parsed from what was written for `doc`) reads as `doc`: equal,
/// except where `doc` leaves a choice to the emitter (no recorded style or
/// spelling, or a plain string key).
pub(crate) fn equivalent_doc(doc: &Document, back: &Document) -> bool {
    equivalent(&doc.root, &back.root)
        && doc.footer_comments == back.footer_comments
        && doc.yaml_version == back.yaml_version
        && doc.tag_handles == back.tag_handles
        && doc.explicit_start == back.explicit_start
        && doc.explicit_end == back.explicit_end
        && doc.is_placeholder() == back.is_placeholder()
}

fn equivalent(a: &Elem, b: &Elem) -> bool {
    let (m, n) = (&a.meta, &b.meta);
    // An empty collection can only be written in flow style (`[]`, `{}`).
    let emptied = m.style == Some(crate::ast::Style::Block)
        && n.is_flow()
        && match &a.node {
            Node::Seq(s) => s.is_empty(),
            Node::Map(e) => e.is_empty(),
            _ => false,
        };
    let meta = m.leading_comments() == n.leading_comments()
        && m.trailing_comment() == n.trailing_comment()
        && m.anchor() == n.anchor()
        && m.tag() == n.tag()
        && (m.style.is_none() || m.style == n.style || emptied)
        && (m.spelling().is_none() || m.spelling() == n.spelling());
    meta && match (&a.node, &b.node) {
        (Node::Seq(x), Node::Seq(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| equivalent(p, q))
        }
        (Node::Map(x), Node::Map(y)) => {
            x.len() == y.len()
                && x.iter()
                    .zip(y)
                    .all(|((k, v), (l, w))| equivalent_key(k, l) && equivalent(v, w))
        }
        (x, y) => x == y,
    }
}

/// A string key without properties or comments, however it is quoted.
fn bare_string(k: &MapKey) -> Option<&str> {
    match k {
        MapKey::Str(s) => Some(s),
        MapKey::Complex(e) => match &e.node {
            Node::Scalar(crate::ast::Scalar::Str(s))
                if e.meta.anchor().is_none()
                    && e.meta.tag().is_none()
                    && e.meta.leading_comments().is_empty()
                    && e.meta.trailing_comment().is_none() =>
            {
                Some(s)
            }
            _ => None,
        },
    }
}

fn equivalent_key(a: &MapKey, b: &MapKey) -> bool {
    match (a, b) {
        (MapKey::Complex(x), MapKey::Complex(y)) if equivalent(x, y) => true,
        // The emitter picks how a `MapKey::Str` (or an unstyled string
        // key) is quoted.
        (MapKey::Str(_), _) | (MapKey::Complex(_), MapKey::Str(_)) => {
            let unstyled = match a {
                MapKey::Complex(e) => e.meta.style.is_none() || b.is_str(),
                MapKey::Str(_) => true,
            };
            unstyled && bare_string(a).is_some() && bare_string(a) == bare_string(b)
        }
        _ => false,
    }
}

/// A blank line or a comment line.
fn trivia(line: &str) -> bool {
    let t = line.trim_matches([' ', '\t', '\r', '\n']);
    t.is_empty() || t.starts_with('#')
}

fn line_start(src: &str, pos: usize) -> usize {
    src[..pos].rfind('\n').map_or(0, |i| i + 1)
}

fn column(src: &str, pos: usize) -> usize {
    pos - line_start(src, pos)
}

fn indentation(s: &str) -> usize {
    s.len() - s.trim_start_matches(' ').len()
}

fn has_props(e: &Elem) -> bool {
    e.meta.anchor().is_some() || e.meta.tag().is_some()
}

fn block_collection(e: &Elem) -> bool {
    match &e.node {
        Node::Map(m) => !m.is_empty() && !e.meta.is_flow(),
        Node::Seq(s) => !s.is_empty() && !e.meta.is_flow(),
        _ => false,
    }
}

/// A value that may be replaced within its line: not a block scalar and
/// not a block collection.
fn one_line_kind(e: &Elem) -> bool {
    match &e.node {
        Node::Scalar(_) => !matches!(
            e.meta.style,
            Some(crate::ast::Style::Literal(_) | crate::ast::Style::Folded(_))
        ),
        Node::Alias(_) => true,
        Node::Seq(_) | Node::Map(_) => !block_collection(e),
    }
}

/// Everything but the leading comments (which belong to the entry).
fn same_meta(a: &Meta, b: &Meta) -> bool {
    a.trailing_comment() == b.trailing_comment()
        && a.anchor() == b.anchor()
        && a.tag() == b.tag()
        && a.style == b.style
        && a.spelling() == b.spelling()
}

fn same_value(a: &Elem, b: &Elem) -> bool {
    a.node == b.node && same_meta(&a.meta, &b.meta)
}

/// Whether `token`, the new text of a block value on one line, reads back
/// as `v` on its own (its comments aside): the check for a value replaced
/// in place. Nothing around it changed, and a value on one line ends with
/// its line or its comment.
fn reads_as(token: &str, v: &Elem) -> bool {
    reads_as_in(token, v, "k: ", "")
}

/// Whether `token` reads back as `v` between `open` and `close`: as the
/// value of a one-entry mapping (`k: `, `{k: `), or the item of a one-item
/// sequence (`[`).
fn reads_as_in(token: &str, v: &Elem, open: &str, close: &str) -> bool {
    if token.contains(['\n', '\r']) {
        return false;
    }
    let text = format!("{open}{token}{close}\n");
    let Ok(docs) = compose(&text, &crate::ParseOptions::default(), false) else {
        return false;
    };
    let [doc] = docs.as_slice() else {
        return false;
    };
    let back = match &doc.root.node {
        Node::Map(entries) => match &entries[..] {
            [(_, back)] => back,
            _ => return false,
        },
        Node::Seq(items) => match &items[..] {
            [back] => back,
            _ => return false,
        },
        _ => return false,
    };
    let (m, n) = (&v.meta, &back.meta);
    v.node == back.node
        && m.anchor() == n.anchor()
        && m.tag() == n.tag()
        && (m.style.is_none() || m.style == n.style)
        && (m.spelling().is_none() || m.spelling() == n.spelling())
}

/// Pair each current entry with the source entry it came from: the one
/// whose value has the same source position, else (maps) the first
/// unused one with an equal key.
fn pair<T>(
    cur: &[T],
    orig: &[T],
    base: usize,
    value: impl Fn(&T) -> &Elem,
    same_key: impl Fn(&T, &T) -> bool,
) -> Vec<Option<usize>> {
    let span = |e: &Elem, base: usize| {
        let r = e.meta.span.range()?;
        Some((r.start.checked_sub(base)?, r.end.checked_sub(base)?))
    };
    let mut at: HashMap<(usize, usize), usize> = HashMap::new();
    for (j, o) in orig.iter().enumerate() {
        if let Some(s) = span(value(o), 0) {
            at.entry(s).or_insert(j);
        }
    }
    let mut used = vec![false; orig.len()];
    let mut pairs: Vec<Option<usize>> = cur
        .iter()
        .map(|c| {
            let j = *at.get(&span(value(c), base)?)?;
            (!std::mem::replace(&mut used[j], true)).then_some(j)
        })
        .collect();
    for (i, c) in cur.iter().enumerate() {
        if pairs[i].is_none()
            && let Some(j) = (0..orig.len()).find(|&j| !used[j] && same_key(c, &orig[j]))
        {
            used[j] = true;
            pairs[i] = Some(j);
        }
    }
    pairs
}

/// `cur`'s text, spliced into `orig`'s source `src` (at `base` in its
/// stream), and whether every change was a value replaced in place and
/// checked on its own (so the text needn't be read again).
fn splice_doc(cur: &Document, orig: &Document, src: &str, base: usize) -> Option<(String, bool)> {
    // Bare CR line breaks aren't handled line by line here.
    let bytes = src.as_bytes();
    if (0..bytes.len()).any(|i| bytes[i] == b'\r' && bytes.get(i + 1) != Some(&b'\n')) {
        return None;
    }
    if cur.yaml_version != orig.yaml_version
        || cur.tag_handles != orig.tag_handles
        || cur.explicit_start != orig.explicit_start
        || cur.is_placeholder()
        || orig.is_placeholder()
    {
        return None;
    }
    let (r, o) = (&cur.root, &orig.root);
    let sp = Splicer {
        src,
        base,
        em: infer_layout(o, src),
        crlf: src.contains("\r\n"),
        rewrote: std::cell::Cell::new(false),
    };
    // A flow root (a JSON-style document) that kept its shape.
    if o.meta.is_flow()
        && cur.footer_comments == orig.footer_comments
        && cur.explicit_end == orig.explicit_end
        && let (Some(range), Some(text)) = (o.meta.span.range(), sp.patch_flow(r, o))
    {
        let text = format!("{}{text}{}", &src[..range.start], &src[range.end..]);
        return Some((text, !sp.rewrote.get()));
    }
    if !block_collection(r)
        || !block_collection(o)
        || r.node.is_map() != o.node.is_map()
        || !same_meta(&r.meta, &o.meta)
        || r.meta.leading_comments() != o.meta.leading_comments()
    {
        return None;
    }
    let first = sp.first_head(o);
    let b0 = if has_props(o) {
        sp.after_props(o, o.meta.span.range()?.start)
    } else {
        sp.trivia_above(first)
    };
    let mut out = String::from(&src[..b0]);
    let end = sp.block(r, o, column(src, first), b0, false, &mut out)?;
    if cur.footer_comments == orig.footer_comments && cur.explicit_end == orig.explicit_end {
        out.push_str(&src[end..]);
    } else {
        let mut f = String::new();
        if !out.is_empty() && !out.ends_with('\n') {
            f.push('\n');
        }
        for c in &cur.footer_comments {
            f.push('#');
            if !c.is_empty() {
                f.push(' ');
                f.push_str(c);
            }
            f.push('\n');
        }
        if cur.explicit_end {
            f.push_str("...\n");
        }
        sp.rewrite(&f, &mut out);
    }
    Some((out, !sp.rewrote.get()))
}

/// The indentation the source uses: the most common step for nested
/// mappings, and for sequences under a key (0 when `- ` sits at the key's
/// column).
fn infer_layout(root: &Elem, src: &str) -> Emitter {
    let mut map_steps = [0usize; 9];
    let mut seq_steps = [0usize; 9];
    let sp = Splicer {
        src,
        base: 0,
        em: Emitter::default(),
        crlf: false,
        rewrote: std::cell::Cell::new(false),
    };
    let mut stack = vec![(root, column(src, sp.first_head(root)))];
    while let Some((e, col)) = stack.pop() {
        let children: Vec<(&Elem, bool)> = match &e.node {
            Node::Map(entries) => entries.iter().map(|(_, v)| (v, true)).collect(),
            Node::Seq(items) => items.iter().map(|v| (v, false)).collect(),
            _ => Vec::new(),
        };
        for (child, in_map) in children {
            if !block_collection(child) || child.meta.span.range().is_none() {
                continue;
            }
            let c = column(src, sp.first_head(child));
            if in_map && c >= col && c - col < 9 {
                if child.node.is_seq() {
                    seq_steps[c - col] += 1;
                } else {
                    map_steps[c - col] += 1;
                }
            }
            stack.push((child, c));
        }
    }
    // The most common step; ties go to the smaller one.
    let mode = |steps: &[usize], from: usize| {
        (from..steps.len())
            .filter(|&i| steps[i] > 0)
            .max_by_key(|&i| (steps[i], std::cmp::Reverse(i)))
    };
    let indent = mode(&map_steps, 1).unwrap_or(2);
    Emitter {
        indent,
        seq_indent: mode(&seq_steps, 0).unwrap_or(indent),
    }
}

struct Splicer<'s> {
    /// The document's source text; spans of the re-parsed tree index it.
    src: &'s str,
    /// Where `src` starts in the edited tree's source (its spans).
    base: usize,
    /// Renders new and rewritten parts.
    em: Emitter,
    /// The source uses CRLF line breaks.
    crlf: bool,
    /// Something was written other than values replaced in place and
    /// checked on their own: the text must be read again to be checked.
    rewrote: std::cell::Cell<bool>,
}

impl Splicer<'_> {
    fn push_fresh(&self, s: &str, out: &mut String) {
        if self.crlf {
            out.push_str(&s.replace('\n', "\r\n"));
        } else {
            out.push_str(s);
        }
    }

    /// New text that isn't a value replaced in place: the result must be
    /// read again to be checked.
    fn rewrite(&self, s: &str, out: &mut String) {
        self.rewrote.set(true);
        self.push_fresh(s, out);
    }

    /// Render with the emitter.
    fn fresh(&self, f: impl FnOnce(&Emitter, &mut String), out: &mut String) -> Option<()> {
        let mut s = String::new();
        f(&self.em, &mut s);
        self.rewrite(&s, out);
        Some(())
    }

    /// The start of the first line at or after `pos` that isn't blank or
    /// a comment (`end` if there is none before it).
    fn head_line(&self, mut pos: usize, end: usize) -> usize {
        while pos < end {
            let next = line_end_after(self.src, pos + 1);
            if !trivia(&self.src[pos..next]) {
                return pos;
            }
            pos = next;
        }
        end
    }

    /// The start of the run of blank and comment lines right above `pos`'s
    /// line.
    fn trivia_above(&self, pos: usize) -> usize {
        let mut start = line_start(self.src, pos);
        while start > 0 {
            let prev = line_start(self.src, start - 1);
            if !trivia(&self.src[prev..start]) {
                break;
            }
            start = prev;
        }
        start
    }

    /// Where a block collection's first entry (key, `?` or `-`) starts.
    fn first_head(&self, e: &Elem) -> usize {
        let start = e.meta.span.range().map_or(0, |r| r.start);
        if !has_props(e) {
            return start;
        }
        let line = self.head_line(self.after_props(e, start), self.src.len());
        line + indentation(&self.src[line..])
    }

    /// The start of the line after the properties of `e` (`&anchor`,
    /// `!tag`; they may be on separate lines), which start at `start`.
    fn after_props(&self, e: &Elem, start: usize) -> usize {
        let b = self.src.as_bytes();
        let (mut anchor, mut tag) = (e.meta.anchor().is_some(), e.meta.tag().is_some());
        let (mut i, mut last) = (start, start);
        while anchor || tag {
            while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            match b.get(i) {
                Some(b'&') if anchor => anchor = false,
                Some(b'!') if tag => tag = false,
                _ => break,
            }
            if b.get(i + 1) == Some(&b'<') {
                i += self.src[i..].find('>').map_or(b.len() - i, |j| j + 1);
            } else {
                while i < b.len() && !matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
                    i += 1;
                }
            }
            last = i;
        }
        line_end_after(self.src, last.max(start + 1))
    }

    /// The source chunks of a block collection's entries: each runs from
    /// the end of the previous one (`b0` for the first) through the line
    /// of its last token, so it holds the comments and blank lines above
    /// the entry. With `inline_first`, the first entry starts at `b0`.
    fn chunks(&self, orig: &Elem, b0: usize, inline_first: bool) -> Vec<(usize, usize)> {
        let parts: Vec<(Option<&Elem>, &Elem)> = match &orig.node {
            Node::Map(entries) => entries
                .iter()
                .map(|(k, v)| {
                    let key = match k {
                        MapKey::Complex(ke) => Some(&**ke),
                        MapKey::Str(_) => None,
                    };
                    (key, v)
                })
                .collect(),
            Node::Seq(items) => items.iter().map(|v| (None, v)).collect(),
            _ => Vec::new(),
        };
        let mut out = Vec::with_capacity(parts.len());
        let mut start = b0;
        for (i, (key, value)) in parts.into_iter().enumerate() {
            let head = if inline_first && i == 0 {
                start
            } else {
                self.head_line(start, self.src.len())
            };
            let mut end = line_end_after(self.src, (head + 1).min(self.src.len()));
            for e in key.into_iter().chain([value]) {
                if let Some(e) = text_end(self.src, &e.meta.span) {
                    end = end.max(line_end_after(self.src, e));
                }
            }
            if keeps_trailing_lines(value) {
                // Blank lines after a `|+` scalar are its content.
                while end < self.src.len() {
                    let next = line_end_after(self.src, end + 1);
                    if !self.src[end..next]
                        .trim_matches([' ', '\t', '\r', '\n'])
                        .is_empty()
                    {
                        break;
                    }
                    end = next;
                }
            }
            out.push((start, end));
            start = end;
        }
        out
    }

    /// Write a changed block collection: `cur`, parsed as `orig` with
    /// entries at column `col` from `b0`. Returns where `orig`'s text ends.
    fn block(
        &self,
        cur: &Elem,
        orig: &Elem,
        col: usize,
        b0: usize,
        inline_first: bool,
        out: &mut String,
    ) -> Option<usize> {
        let chunks = self.chunks(orig, b0, inline_first);
        let end = chunks.last().map_or(b0, |c| c.1);
        match (&cur.node, &orig.node) {
            (Node::Map(ce), Node::Map(oe)) => {
                let pairs = pair(ce, oe, self.base, |e| &e.1, |a, b| a.0 == b.0);
                self.note_removals(&pairs, oe.len());
                for (i, (k, v)) in ce.iter().enumerate() {
                    let inline = inline_first && i == 0;
                    line_break_before(inline, self.crlf, out);
                    match pairs[i] {
                        Some(j) => {
                            let (k0, v0) = &oe[j];
                            let at = Pos {
                                chunk: chunks[j],
                                was_inline: inline_first && j == 0,
                                inline,
                                col,
                            };
                            self.entry(k, v, k0, v0, at, out)?;
                        }
                        None => {
                            if inline && !v.meta.leading_comments().is_empty() {
                                return None;
                            }
                            self.fresh(|em, s| em.emit_entry(k, v, col, inline, s), out)?;
                        }
                    }
                }
            }
            (Node::Seq(ci), Node::Seq(oi)) => {
                let pairs = pair(ci, oi, self.base, |e| e, |_, _| false);
                self.note_removals(&pairs, oi.len());
                for (i, it) in ci.iter().enumerate() {
                    let inline = inline_first && i == 0;
                    line_break_before(inline, self.crlf, out);
                    match pairs[i] {
                        Some(j) => {
                            let at = Pos {
                                chunk: chunks[j],
                                was_inline: inline_first && j == 0,
                                inline,
                                col,
                            };
                            self.item(it, &oi[j], at, out)?;
                        }
                        None => {
                            if inline && !it.meta.leading_comments().is_empty() {
                                return None;
                            }
                            self.fresh(|em, s| em.emit_item(it, col, inline, s), out)?;
                        }
                    }
                }
            }
            _ => return None,
        }
        Some(end)
    }

    /// Entries or items of the source that `pairs` leaves out were
    /// removed: the text must be read again to be checked.
    fn note_removals(&self, pairs: &[Option<usize>], orig_len: usize) {
        if pairs.iter().flatten().count() < orig_len {
            self.rewrote.set(true);
        }
    }

    /// The start of an entry's own line (after its leading lines).
    fn head(&self, at: &Pos) -> usize {
        if at.was_inline {
            at.chunk.0
        } else {
            self.head_line(at.chunk.0, at.chunk.1)
        }
    }

    /// Copy an unchanged entry, moving it on or off a `- ` line if needed.
    fn copy(&self, at: &Pos, out: &mut String) -> Option<()> {
        let (cs, ce) = at.chunk;
        let head = self.head(at);
        match (at.was_inline, at.inline) {
            (false, false) | (true, true) => out.push_str(&self.src[cs..ce]),
            (true, false) => {
                self.rewrote.set(true);
                out.extend(std::iter::repeat_n(' ', at.col));
                out.push_str(&self.src[cs..ce]);
            }
            (false, true) => {
                self.rewrote.set(true);
                if self.src[cs..head].contains('#') {
                    return None;
                }
                let first = head + indentation(&self.src[head..]);
                out.push_str(&self.src[first..ce]);
            }
        }
        Some(())
    }

    /// The lines above an entry: kept when its comments didn't change.
    /// Returns where the entry's own text starts, having written the line
    /// prefix (indentation) unless it goes on a `- ` line.
    fn lead(&self, cur: &[String], orig: &[String], at: &Pos, out: &mut String) -> Option<usize> {
        let (cs, _) = at.chunk;
        let head = self.head(at);
        let above = &self.src[cs..head];
        if at.inline {
            // Nothing can sit between `- ` and the first entry.
            if !cur.is_empty() || above.contains('#') {
                return None;
            }
        } else if cur == orig {
            out.push_str(above);
        } else {
            let blank = above.lines().take_while(|l| l.trim().is_empty()).count();
            let mut s = "\n".repeat(blank);
            for c in cur {
                s.extend(std::iter::repeat_n(' ', at.col));
                s.push('#');
                if !c.is_empty() {
                    s.push(' ');
                    s.push_str(c);
                }
                s.push('\n');
            }
            self.rewrite(&s, out);
        }
        if at.was_inline {
            if !at.inline {
                out.extend(std::iter::repeat_n(' ', at.col));
            }
            return Some(head);
        }
        let first = head + indentation(&self.src[head..]);
        if !at.inline {
            out.push_str(&self.src[head..first]);
        }
        Some(first)
    }

    fn entry(
        &self,
        k: &MapKey,
        v: &Elem,
        k0: &MapKey,
        v0: &Elem,
        at: Pos,
        out: &mut String,
    ) -> Option<()> {
        if k == k0 && v == v0 {
            return self.copy(&at, out);
        }
        let body = self.lead(
            v.meta.leading_comments(),
            v0.meta.leading_comments(),
            &at,
            out,
        )?;
        let mark = out.len();
        let kept = if k == k0 {
            self.value(v, v0, body, at.chunk.1, at.col, out)
        } else if same_value(v, v0) {
            self.rekey(k, k0, body, at.chunk.1, at.col, out)
        } else {
            None
        };
        if kept.is_some() {
            return Some(());
        }
        out.truncate(mark);
        self.fresh(|em, s| em.emit_entry(k, v, at.col, true, s), out)?;
        self.keep_missing_newline(&at, out);
        Some(())
    }

    fn item(&self, it: &Elem, it0: &Elem, at: Pos, out: &mut String) -> Option<()> {
        if it == it0 {
            return self.copy(&at, out);
        }
        let body = self.lead(
            it.meta.leading_comments(),
            it0.meta.leading_comments(),
            &at,
            out,
        )?;
        let mark = out.len();
        if self.value(it, it0, body, at.chunk.1, at.col, out).is_some() {
            return Some(());
        }
        out.truncate(mark);
        self.fresh(|em, s| em.emit_item(it, at.col, true, s), out)?;
        self.keep_missing_newline(&at, out);
        Some(())
    }

    /// A re-rendered entry ends with a line break; drop it if the entry
    /// ended the source without one.
    fn keep_missing_newline(&self, at: &Pos, out: &mut String) {
        if at.chunk.1 == self.src.len() && !self.src.ends_with('\n') && out.ends_with('\n') {
            out.pop();
            if out.ends_with('\r') {
                out.pop();
            }
        }
    }

    /// Write a changed value whose entry text (key or `-`) starts at
    /// `body` and runs to `end`, keeping what can be kept.
    #[allow(clippy::too_many_arguments)]
    fn value(
        &self,
        v: &Elem,
        v0: &Elem,
        body: usize,
        end: usize,
        col: usize,
        out: &mut String,
    ) -> Option<()> {
        let src = self.src;
        let r = v0.meta.span.range()?;
        let (vs, ve) = (r.start, r.end);
        if vs < body || ve > end {
            return None;
        }
        // A nested block collection: keep its header line, splice inside.
        if block_collection(v)
            && block_collection(v0)
            && v.node.is_map() == v0.node.is_map()
            && same_meta(&v.meta, &v0.meta)
        {
            // Compact: it starts on the line of its indicator (`- a: 1`,
            // `: - b` after `? key`).
            let before = src[line_start(src, vs)..vs].trim_matches([' ', '\t']);
            let compact = !has_props(v0)
                && vs > body
                && !before.is_empty()
                && before
                    .bytes()
                    .all(|c| matches!(c, b'-' | b':' | b'?' | b' ' | b'\t'));
            if compact {
                out.push_str(&src[body..vs]);
                self.block(v, v0, column(src, vs), vs, true, out)?;
            } else {
                let b0 = if has_props(v0) {
                    self.after_props(v0, vs)
                } else {
                    line_end_after(src, body + 1)
                };
                if b0 > end {
                    return None;
                }
                out.push_str(&src[body..b0]);
                let first = self.first_head(v0);
                self.block(v, v0, column(src, first), b0, false, out)?;
            }
            return Some(());
        }
        // A scalar, alias or flow value (on the entry's line or below it):
        // replace its text, keeping what surrounds it. A flow collection
        // that kept its shape keeps its layout too.
        if one_line_kind(v0) && ve > vs && line_end_after(src, ve) == end {
            // A flow collection that kept its shape: its scalars patched,
            // each checked on its own (`flow_patch`).
            let (text, patched) = match self.patch_flow(v, v0) {
                Some(t) => (t, true),
                None => (self.padded_like(self.em.inline_value(v, col)?, v0), false),
            };
            // A scalar for a scalar, on one line, its comments and
            // properties as they were: checked on its own.
            let same_comment = v.meta.trailing_comment() == v0.meta.trailing_comment();
            let checked = same_comment
                && (patched || matches!((&v.node, &v0.node), (Node::Scalar(_), Node::Scalar(_))))
                && v.meta.leading_comments() == v0.meta.leading_comments()
                && v.meta.anchor() == v0.meta.anchor()
                && v.meta.tag() == v0.meta.tag()
                && !src[vs..ve].contains(['\n', '\r'])
                && (patched || reads_as(&text, v));
            if !checked {
                self.rewrote.set(true);
            }
            out.push_str(&src[body..vs]);
            self.push_fresh(&text, out);
            if same_comment {
                out.push_str(&src[ve..end]);
            } else {
                let mut s = String::new();
                if let Some(tc) = v.meta.trailing_comment() {
                    s.push_str(" # ");
                    s.push_str(tc);
                }
                s.push('\n');
                self.rewrite(&s, out);
            }
            return Some(());
        }
        None
    }

    /// `text`, a flow collection as the emitter writes it (`{a: 1}`), with
    /// spaces inside its brackets if the source wrote `orig` so
    /// (`{ a: 1 }`).
    fn padded_like(&self, text: String, orig: &Elem) -> String {
        let Some(o) = orig.meta.span.range().and_then(|r| self.src.get(r)) else {
            return text;
        };
        let padded = |s: &str| {
            (s.starts_with("{ ") && s.ends_with(" }")) || (s.starts_with("[ ") && s.ends_with(" ]"))
        };
        let b = text.as_bytes();
        let bare = b.len() > 2
            && matches!((b[0], b[b.len() - 1]), (b'{', b'}') | (b'[', b']'))
            && b[1] != b' '
            && b[b.len() - 2] != b' ';
        if padded(o) && bare {
            let (open, inner, close) = (
                &text[..1],
                &text[1..text.len() - 1],
                &text[text.len() - 1..],
            );
            format!("{open} {inner} {close}")
        } else {
            text
        }
    }

    /// The text of flow collection `orig` with the changes in `cur` made in
    /// place, when its shape (length, keys, properties, comments) didn't
    /// change: changed scalars and aliases are replaced, nested flow
    /// collections patched the same way.
    fn patch_flow(&self, cur: &Elem, orig: &Elem) -> Option<String> {
        let r = orig.meta.span.range()?;
        let mut patches = Vec::new();
        self.flow_patches(cur, orig, &mut patches)?;
        patches.sort_by_key(|p| p.0);
        let mut out = String::new();
        let mut at = r.start;
        for (s, e, text) in patches {
            if s < at || e > r.end {
                return None;
            }
            out.push_str(&self.src[at..s]);
            out.push_str(&text);
            at = e;
        }
        out.push_str(&self.src[at..r.end]);
        Some(out)
    }

    fn flow_patches(
        &self,
        cur: &Elem,
        orig: &Elem,
        patches: &mut Vec<(usize, usize, String)>,
    ) -> Option<()> {
        if !orig.meta.is_flow()
            || !same_meta(&cur.meta, &orig.meta)
            || cur.meta.leading_comments() != orig.meta.leading_comments()
        {
            return None;
        }
        match (&cur.node, &orig.node) {
            (Node::Seq(a), Node::Seq(b)) if a.len() == b.len() => {
                for (x, y) in a.iter().zip(b) {
                    self.flow_patch(x, y, false, patches)?;
                }
            }
            (Node::Map(a), Node::Map(b)) if a.len() == b.len() => {
                for ((k, x), (l, y)) in a.iter().zip(b) {
                    if k != l {
                        return None;
                    }
                    self.flow_patch(x, y, true, patches)?;
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn flow_patch(
        &self,
        cur: &Elem,
        orig: &Elem,
        in_map: bool,
        patches: &mut Vec<(usize, usize, String)>,
    ) -> Option<()> {
        if cur == orig {
            return Some(());
        }
        let collection = |e: &Elem| matches!(e.node, Node::Seq(_) | Node::Map(_));
        if collection(cur) && collection(orig) {
            return self.flow_patches(cur, orig, patches);
        }
        let r = orig.meta.span.range()?;
        let comments_same = cur.meta.leading_comments() == orig.meta.leading_comments()
            && cur.meta.trailing_comment() == orig.meta.trailing_comment();
        if collection(cur) || collection(orig) || !comments_same || r.end <= r.start {
            return None;
        }
        let text = self.em.flow_text(cur, in_map)?;
        // A scalar for a scalar, on one line, its properties as they were:
        // checked on its own, in a flow collection.
        let checked = matches!((&cur.node, &orig.node), (Node::Scalar(_), Node::Scalar(_)))
            && cur.meta.anchor() == orig.meta.anchor()
            && cur.meta.tag() == orig.meta.tag()
            && !self.src[r.start..r.end].contains(['\n', '\r'])
            && reads_as_in(
                &text,
                cur,
                if in_map { "{k: " } else { "[" },
                if in_map { "}" } else { "]" },
            );
        if !checked {
            self.rewrote.set(true);
        }
        patches.push((r.start, r.end, text));
        Some(())
    }

    /// A renamed key whose value didn't change: write the new key, keep
    /// everything after the old one (`:`, the value, comments).
    fn rekey(
        &self,
        k: &MapKey,
        k0: &MapKey,
        body: usize,
        end: usize,
        col: usize,
        out: &mut String,
    ) -> Option<()> {
        let src = self.src;
        let key = self.em.implicit_key(k, col)?;
        // Where the old key's text ends: a plain key is its own text.
        let key_end = match k0 {
            MapKey::Str(t) if !t.is_empty() && src[body..end].starts_with(t.as_str()) => {
                body + t.len()
            }
            MapKey::Complex(ke) => {
                let r = ke.meta.span.range()?;
                (r.start == body && r.end > r.start).then_some(r.end)?
            }
            MapKey::Str(_) => return None,
        };
        // An implicit key: `:` follows on the same line.
        if !src[key_end..end]
            .trim_start_matches([' ', '\t'])
            .starts_with(':')
        {
            return None;
        }
        self.rewrite(&key, out);
        out.push_str(&src[key_end..end]);
        Some(())
    }
}

/// An entry on its own line needs the line before it ended (the source's
/// last line may lack a line break).
fn line_break_before(inline: bool, crlf: bool, out: &mut String) {
    if !inline && !out.is_empty() && !out.ends_with(['\n', '\r']) {
        out.push_str(if crlf { "\r\n" } else { "\n" });
    }
}

/// Where an entry goes: its source chunk, whether it sat right after
/// `- ` in the source, whether it goes there now, and the entries' column.
struct Pos {
    chunk: (usize, usize),
    was_inline: bool,
    inline: bool,
    col: usize,
}

/// The node's text ends in a `|+`/`>+` block scalar, whose trailing blank
/// lines are content.
fn keeps_trailing_lines(e: &Elem) -> bool {
    let mut e = e;
    loop {
        match &e.node {
            Node::Map(m) if !e.meta.is_flow() => match m.last() {
                Some((_, v)) => e = v,
                None => return false,
            },
            Node::Seq(s) if !e.meta.is_flow() => match s.last() {
                Some(v) => e = v,
                None => return false,
            },
            _ => {
                return matches!(
                    e.meta.style,
                    Some(
                        crate::ast::Style::Literal(h) | crate::ast::Style::Folded(h)
                    ) if h.chomping == crate::ast::Chomping::Keep
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Stream;

    /// The splice of `doc` (its kept original), and whether it was all
    /// values replaced in place and checked on their own.
    fn splice(doc: &Document) -> (String, bool) {
        let o = &doc.origin;
        let src = &o.source.as_deref().unwrap()[o.range.0..o.range.1];
        let orig = o.original.as_deref().expect("kept when first changed");
        let (text, in_place) = splice_doc(doc, orig, src, o.range.0).unwrap();
        (text, in_place && self_contained(o))
    }

    #[test]
    fn values_replaced_in_place_are_checked_on_their_own() {
        let src =
            "name: web   # the service\nversion: 1.4.2\nports: [80]\nlabels:\n  tier: backend\n";
        let mut doc = Document::parse(src).unwrap();
        doc.set("version", "1.5.0").unwrap();
        doc.set("labels.tier", "1.10").unwrap();
        doc.set("name", "api").unwrap();
        doc.set("ports[0]", 8080).unwrap();
        let (text, in_place) = splice(&doc);
        assert!(in_place);
        assert_eq!(
            text,
            "name: api   # the service\nversion: 1.5.0\nports: [8080]\nlabels:\n  tier: \"1.10\"\n"
        );
        // Anything else is read back in full.
        for edit in [
            |d: &mut Document| d.set("replicas", 3).map(drop),
            |d: &mut Document| d.remove("labels.tier").map(drop),
            |d: &mut Document| d.edit_array("ports", |p| p.push(443.into())).map(drop),
            |d: &mut Document| {
                d.get_mut("name")
                    .unwrap()
                    .meta_mut()
                    .set_trailing_comment(Some("api".into()));
                Ok(())
            },
            |d: &mut Document| d.set("labels", crate::Elem::from(vec!["a"])).map(drop),
        ] {
            let mut doc = Document::parse(src).unwrap();
            edit(&mut doc).unwrap();
            assert!(!splice(&doc).1, "{}", doc.to_string());
        }
    }

    #[test]
    fn a_new_token_must_read_back_as_the_value() {
        let v = |s: &str| crate::Elem::from(s);
        assert!(reads_as("web", &v("web")));
        assert!(reads_as("\"1.10\"", &v("1.10")));
        assert!(!reads_as("1.10", &v("1.10")), "a float, not the string");
        assert!(!reads_as("a: b", &v("a: b")), "a mapping");
        assert!(!reads_as("a\nb", &v("a b")), "two lines");
    }

    #[test]
    fn only_documents_cut_cleanly_from_their_stream_read_alone() {
        let s = Stream::parse("a: 1\n---\nb: 2\n# about c\n---\nc: 3\n...\n%YAML 1.2\n---\nd: 4\n")
            .unwrap();
        let alone: Vec<bool> = s.iter().map(|d| self_contained(&d.origin)).collect();
        // `b` ends where a comment comes before the next `---`; `c` and `d`
        // meet at a directive.
        assert_eq!(alone, [true, false, false, false]);
        assert!(self_contained(&Document::parse("a: 1\n").unwrap().origin));
    }
}

//! Views: a document's values as YAML means them, with aliases resolved
//! and `<<` merge keys applied. [`Value`], [`Map`] and [`Seq`] borrow the
//! document; reading through them allocates only to merge mappings.

use crate::ast::{Document, Elem, MapKey, Mapping, Node};
use crate::error::{Error, ErrorKind, Result};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::OnceLock;

/// How many merge keys deep a lookup follows (`<<` in a mapping merged
/// by a `<<`...). Merges deeper than this are ignored; it also stops a
/// mapping that merges itself.
const MERGE_DEPTH: usize = 32;

/// How many nodes reading a value into a Rust type may copy through
/// aliases, in all: an alias is copied wherever it's used, so a small text
/// can describe a huge value (the "billion laughs").
pub(crate) const ALIAS_EXPANSION: u64 = 1_000_000;

/// One step from a node to a child.
#[derive(Clone, Copy, Debug)]
enum Step {
    Key(usize),
    Value(usize),
    Item(usize),
}

/// Where each alias in a document points (its anchored node, as steps
/// from the root), by the alias node's address. Built on the first read
/// that meets an alias, and dropped when the tree is changed.
#[derive(Default)]
#[allow(
    clippy::box_collection,
    reason = "most documents never build it: boxed, it adds 16 bytes to a document, not 56"
)]
pub(crate) struct Anchors(OnceLock<Box<HashMap<usize, Vec<Step>>>>);

impl Clone for Anchors {
    /// Empty: the addresses belong to the original tree.
    fn clone(&self) -> Anchors {
        Anchors::default()
    }
}

impl fmt::Debug for Anchors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Anchors")
    }
}

fn addr(e: &Elem) -> usize {
    std::ptr::from_ref(e).addr()
}

/// The aliases under `root` and the anchored nodes they name: for each,
/// the latest node with that anchor before it in document order (YAML
/// 1.2.2 §3.2.2.2). Walks without recursion.
fn index(root: &Elem) -> HashMap<usize, Vec<Step>> {
    enum Work<'a> {
        Enter(Option<Step>, &'a Elem),
        Leave(bool),
    }
    let mut targets = HashMap::new();
    let mut latest: HashMap<&str, Vec<Step>> = HashMap::new();
    let mut path = Vec::new();
    let mut work = vec![Work::Enter(None, root)];
    while let Some(w) = work.pop() {
        let (step, e) = match w {
            Work::Leave(stepped) => {
                if stepped {
                    path.pop();
                }
                continue;
            }
            Work::Enter(step, e) => (step, e),
        };
        if let Some(s) = step {
            path.push(s);
        }
        work.push(Work::Leave(step.is_some()));
        // The anchor is defined from the node's start, so an alias inside
        // the node refers to it.
        if let Some(a) = e.meta.anchor() {
            latest.insert(a, path.clone());
        }
        match &e.node {
            Node::Alias(name) => {
                if let Some(to) = latest.get(name.as_str()) {
                    targets.insert(addr(e), to.clone());
                }
            }
            Node::Seq(items) => {
                for (i, item) in items.iter().enumerate().rev() {
                    work.push(Work::Enter(Some(Step::Item(i)), item));
                }
            }
            Node::Map(entries) => {
                for (i, (k, v)) in entries.iter().enumerate().rev() {
                    work.push(Work::Enter(Some(Step::Value(i)), v));
                    if let MapKey::Complex(ke) = k {
                        work.push(Work::Enter(Some(Step::Key(i)), ke));
                    }
                }
            }
            Node::Scalar(_) => {}
        }
    }
    targets
}

fn follow<'a>(mut e: &'a Elem, steps: &[Step]) -> Option<&'a Elem> {
    for s in steps {
        e = match (s, &e.node) {
            (Step::Item(i), Node::Seq(items)) => items.get(*i)?,
            (Step::Value(i), Node::Map(entries)) => &entries[..].get(*i)?.1,
            (Step::Key(i), Node::Map(entries)) => entries[..].get(*i)?.0.as_elem()?,
            _ => return None,
        };
    }
    Some(e)
}

impl Document {
    /// The document's root, to read: a [`Value`], with aliases resolved
    /// and merge keys applied. [`Value::elem`] is the element as written,
    /// with its comments, style and span; [`Document::root_mut`] changes
    /// it.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("# Jobs\ntest: {runs-on: ubuntu-latest}\nlint: {runs-on: macos-latest}\n")?;
    /// for (name, job) in doc.root().as_map().unwrap() {
    ///     println!("{name}: {}", job.get("runs-on").unwrap());
    /// }
    /// // The comment above `test` is on its element, as written.
    /// let test = doc.root().get("test").unwrap();
    /// assert_eq!(test.elem().meta().leading_comments(), ["Jobs"]);
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    #[inline]
    pub fn root(&self) -> Value<'_> {
        Value::new(self, &self.root)
    }

    /// The node `e` stands for: its anchored node if it's an alias (as
    /// far as one can be found), else itself.
    pub(crate) fn resolve<'a>(&'a self, mut e: &'a Elem) -> &'a Elem {
        // An anchored node can't be an alias in parsed YAML; one built in
        // code can, so follow a few.
        for _ in 0..16 {
            if !matches!(e.node, Node::Alias(_)) {
                return e;
            }
            let targets = self.anchors.0.get_or_init(|| Box::new(index(&self.root)));
            match targets
                .get(&addr(e))
                .and_then(|steps| follow(&self.root, steps))
            {
                Some(to) if !std::ptr::eq(to, e) => e = to,
                _ => return e,
            }
        }
        e
    }
}

// ---------------------------------------------------------------------
// Value
// ---------------------------------------------------------------------

/// A value in a [`Document`], as YAML means it: an alias reads as the node
/// it names, and a mapping's `<<` merge keys add the entries of the
/// mappings they name. What [`Document::get`] and [`Document::select`]
/// give.
///
/// The scalar accessors are those of [`Elem`] (`as_str` is a string's
/// text, and `None` for a number or boolean; [`Value::get_as`] with
/// `&str` reads any scalar's text). [`Value::as_map`] and
/// [`Value::as_seq`] give the collections, and [`Value::get`] reads below
/// by path. [`Value::elem`] is the element itself, with its comments and
/// style.
///
/// ```
/// use forgo_lib_yaml::Document;
///
/// let doc = Document::parse("\
/// defaults: &defaults
///   restart: always
///   image: app:1.0
/// web:
///   <<: *defaults
///   image: app:1.1
/// ")?;
/// let web = doc.get("web").unwrap();
/// assert_eq!(web.get("restart").and_then(|v| v.as_str()), Some("always"));
/// assert_eq!(web.get("image").and_then(|v| v.as_str()), Some("app:1.1"));
/// let keys: Vec<String> = web.as_map().unwrap().keys().map(|k| k.to_string()).collect();
/// assert_eq!(keys, ["restart", "image"]);
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
#[derive(Clone, Copy)]
pub struct Value<'a> {
    elem: &'a Elem,
    doc: &'a Document,
}

impl<'a> Value<'a> {
    #[inline]
    pub(crate) fn new(doc: &'a Document, elem: &'a Elem) -> Value<'a> {
        Value {
            elem: doc.resolve(elem),
            doc,
        }
    }

    #[inline]
    pub(crate) fn doc(&self) -> &'a Document {
        self.doc
    }

    /// The element: for an alias, the anchored element it names.
    #[inline]
    pub fn elem(&self) -> &'a Elem {
        self.elem
    }

    /// The node: for an alias, the anchored node it names.
    #[inline]
    pub fn node(&self) -> &'a Node {
        &self.elem.node
    }

    /// The string, if this is one ([`Node::as_str`]).
    #[inline]
    pub fn as_str(&self) -> Option<&'a str> {
        self.elem.node.as_str()
    }

    /// The boolean, if this is one.
    #[inline]
    pub fn as_bool(&self) -> Option<bool> {
        self.elem.node.as_bool()
    }

    /// The integer, if this is one that fits an `i64`.
    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        self.elem.node.as_i64()
    }

    /// The integer, if this is one that fits a `u64`.
    #[inline]
    pub fn as_u64(&self) -> Option<u64> {
        self.elem.node.as_u64()
    }

    /// The number as a float: a float, or an integer.
    #[inline]
    pub fn as_f64(&self) -> Option<f64> {
        self.elem.node.as_f64()
    }

    /// Whether this is a null.
    #[inline]
    pub fn is_null(&self) -> bool {
        self.elem.node.is_null()
    }

    /// The mapping, if this is one, with its merge keys applied.
    pub fn as_map(&self) -> Option<Map<'a>> {
        match &self.elem.node {
            Node::Map(map) => Some(Map {
                map,
                doc: self.doc,
                depth: 0,
            }),
            _ => None,
        }
    }

    /// The sequence, if this is one.
    pub fn as_seq(&self) -> Option<Seq<'a>> {
        match &self.elem.node {
            Node::Seq(items) => Some(Seq {
                items,
                doc: self.doc,
            }),
            _ => None,
        }
    }

    /// Where the element was in the text it was parsed from, as a byte
    /// range ([`Elem::span`]): for an alias, where its anchored node is.
    #[inline]
    pub fn span(&self) -> Option<std::ops::Range<usize>> {
        self.elem.span()
    }

    /// The type, as [`Node::type_name`] names it (an alias that names no
    /// anchor stays an `alias`).
    #[inline]
    pub fn type_name(&self) -> &'static str {
        self.elem.node.type_name()
    }
}

impl fmt::Display for Value<'_> {
    /// The value as flow YAML, as [`Elem`]'s `Display` writes it (aliases
    /// inside it as written).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.elem, f)
    }
}

impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Value").field(self.elem).finish()
    }
}

// ---------------------------------------------------------------------
// Map
// ---------------------------------------------------------------------

/// A mapping in a [`Document`], with its `<<` merge keys applied: the
/// entries of the mappings a merge key names are added, except for keys
/// the mapping has itself; with a list of mappings, an earlier one wins.
/// From [`Value::as_map`].
#[derive(Clone, Copy)]
pub struct Map<'a> {
    map: &'a Mapping,
    doc: &'a Document,
    depth: usize,
}

/// The mappings a merge entry's value names: one mapping, or a sequence of
/// mappings (each may be an alias). `None` if it's anything else, which
/// makes `<<` an ordinary key.
fn merged<'a>(doc: &'a Document, v: &'a Elem) -> Option<Vec<&'a Mapping>> {
    match &doc.resolve(v).node {
        Node::Map(m) => Some(vec![m]),
        Node::Seq(items) => items
            .iter()
            .map(|i| match &doc.resolve(i).node {
                Node::Map(m) => Some(m),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

/// A plain `<<` key, or one tagged `!!merge`.
fn is_merge_key(k: &MapKey) -> bool {
    match k {
        MapKey::Str(s) => s == "<<",
        MapKey::Complex(e) => {
            e.as_str() == Some("<<")
                && matches!(e.meta.tag(), Some("!!merge" | "!<tag:yaml.org,2002:merge>"))
        }
    }
}

impl<'a> Map<'a> {
    /// The merge entry that counts (the last `<<` whose value is a mapping
    /// or a list of them), and the mappings it names: none when merges
    /// nest too deep.
    fn merge(&self) -> Option<(usize, Vec<&'a Mapping>)> {
        merge_of(self.doc, self.map, self.depth)
    }

    /// The value of `key`: one key, as it is (`"app.kubernetes.io/name"`
    /// is a key with dots). The mapping's own entry (the last, if the key
    /// repeats), else the first merged mapping's that has it. To read
    /// below a value by path, use [`Value::get`].
    #[inline]
    pub fn get(&self, key: &str) -> Option<Value<'a>> {
        get_in(self.doc, self.map, key, self.depth, &mut None)
    }

    /// Whether `key` has a value.
    #[inline]
    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// The entries, in order: the mapping's own entries where they are
    /// written, and the merged entries where the merge key is. A repeated
    /// key appears as often as it's written ([`Map::get`] finds the last).
    pub fn iter(&self) -> MapIter<'a> {
        if self.merge().is_none() {
            return MapIter {
                inner: Inner::Plain(self.map.iter(), self.doc),
            };
        }
        let mut out = Vec::with_capacity(self.map.len());
        entries_in(
            self.doc,
            self.map,
            self.depth,
            &mut HashSet::new(),
            &mut out,
        );
        MapIter {
            inner: Inner::Merged(out.into_iter()),
        }
    }

    /// The keys, in the order of [`Map::iter`].
    #[inline]
    pub fn keys(&self) -> impl Iterator<Item = &'a MapKey> + 'a {
        self.iter().map(|(k, _)| k)
    }

    /// The values, in the order of [`Map::iter`].
    #[inline]
    pub fn values(&self) -> impl Iterator<Item = Value<'a>> + 'a {
        self.iter().map(|(_, v)| v)
    }

    /// How many entries [`Map::iter`] gives.
    #[inline]
    pub fn len(&self) -> usize {
        match self.merge() {
            None => self.map.len(),
            Some(_) => self.iter().len(),
        }
    }

    /// Whether there are no entries.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The mapping as written: its own entries, merge keys included.
    #[inline]
    pub fn mapping(&self) -> &'a Mapping {
        self.map
    }
}

fn merge_of<'a>(
    doc: &'a Document,
    map: &'a Mapping,
    depth: usize,
) -> Option<(usize, Vec<&'a Mapping>)> {
    let (i, maps) = map
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, (k, _))| is_merge_key(k))
        .find_map(|(i, (_, v))| merged(doc, v).map(|m| (i, m)))?;
    Some((
        i,
        if depth < MERGE_DEPTH {
            maps
        } else {
            Vec::new()
        },
    ))
}

/// `key` in `map`: its own entry, else the merged mappings', in order.
/// A mapping whose merges were already searched (`seen`, by address) has
/// nothing new there, which also ends a mapping that merges itself.
fn get_in<'a>(
    doc: &'a Document,
    map: &'a Mapping,
    key: &str,
    depth: usize,
    seen: &mut Option<HashSet<usize>>,
) -> Option<Value<'a>> {
    // One pass from the end: the last `<<` that names mappings is the
    // merge entry; any other entry with the key is the mapping's own.
    let mut merge = None;
    for (k, v) in map.iter().rev() {
        if merge.is_none()
            && is_merge_key(k)
            && let Some(maps) = merged(doc, v)
        {
            merge = Some(maps);
            continue;
        }
        if k.matches_text(key) {
            return Some(Value::new(doc, v));
        }
    }
    let maps = merge?;
    if depth >= MERGE_DEPTH
        || !seen
            .get_or_insert_with(HashSet::new)
            .insert(std::ptr::from_ref(map).addr())
    {
        return None;
    }
    maps.into_iter()
        .find_map(|m| get_in(doc, m, key, depth + 1, seen))
}

/// The entries of `map` with its merges applied, onto `out`, skipping keys
/// already there; `seen` as for [`get_in`].
fn entries_in<'a>(
    doc: &'a Document,
    map: &'a Mapping,
    depth: usize,
    seen: &mut HashSet<usize>,
    out: &mut Vec<(&'a MapKey, Value<'a>)>,
) {
    if !seen.insert(std::ptr::from_ref(map).addr()) {
        return;
    }
    let Some((at, maps)) = merge_of(doc, map, depth) else {
        out.extend(map.iter().map(|(k, v)| (k, Value::new(doc, v))));
        return;
    };
    let own: HashSet<&str> = map
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != at)
        .filter_map(|(_, (k, _))| k.as_str())
        .collect();
    for (i, (k, v)) in map.iter().enumerate() {
        if i != at {
            out.push((k, Value::new(doc, v)));
            continue;
        }
        // The merged entries, minus keys this mapping has or an earlier
        // merged mapping gave.
        let mut merged = Vec::new();
        for m in &maps {
            entries_in(doc, m, depth + 1, seen, &mut merged);
        }
        let mut given: HashSet<&str> = HashSet::new();
        for (mk, mv) in merged {
            if let Some(t) = mk.as_str()
                && (own.contains(t) || !given.insert(t))
            {
                continue;
            }
            out.push((mk, mv));
        }
    }
}

impl fmt::Debug for Map<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<'a> IntoIterator for Map<'a> {
    type Item = (&'a MapKey, Value<'a>);
    type IntoIter = MapIter<'a>;

    fn into_iter(self) -> MapIter<'a> {
        self.iter()
    }
}

/// The entries of a [`Map`]: see [`Map::iter`].
pub struct MapIter<'a> {
    inner: Inner<'a>,
}

enum Inner<'a> {
    Plain(std::slice::Iter<'a, (MapKey, Elem)>, &'a Document),
    Merged(std::vec::IntoIter<(&'a MapKey, Value<'a>)>),
}

impl<'a> Iterator for MapIter<'a> {
    type Item = (&'a MapKey, Value<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.inner {
            Inner::Plain(it, doc) => it.next().map(|(k, v)| (k, Value::new(doc, v))),
            Inner::Merged(it) => it.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.inner {
            Inner::Plain(it, _) => it.size_hint(),
            Inner::Merged(it) => it.size_hint(),
        }
    }
}

impl ExactSizeIterator for MapIter<'_> {}

impl DoubleEndedIterator for MapIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        match &mut self.inner {
            Inner::Plain(it, doc) => it.next_back().map(|(k, v)| (k, Value::new(doc, v))),
            Inner::Merged(it) => it.next_back(),
        }
    }
}

// ---------------------------------------------------------------------
// Seq
// ---------------------------------------------------------------------

/// A sequence in a [`Document`], its items read as [`Value`]s. From
/// [`Value::as_seq`].
#[derive(Clone, Copy)]
pub struct Seq<'a> {
    items: &'a [Elem],
    doc: &'a Document,
}

impl<'a> Seq<'a> {
    /// The item at `index`.
    #[inline]
    pub fn get(&self, index: usize) -> Option<Value<'a>> {
        self.items.get(index).map(|e| Value::new(self.doc, e))
    }

    /// The items, in order. (`for item in seq` does the same.)
    #[inline]
    pub fn iter(&self) -> SeqIter<'a> {
        SeqIter {
            items: self.items.iter(),
            doc: self.doc,
        }
    }

    /// How many items.
    #[inline]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether there are no items.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items as written.
    #[inline]
    pub fn items(&self) -> &'a [Elem] {
        self.items
    }
}

/// The items of a [`Seq`], in order: see [`Seq::iter`].
#[derive(Clone)]
pub struct SeqIter<'a> {
    items: std::slice::Iter<'a, Elem>,
    doc: &'a Document,
}

impl<'a> Iterator for SeqIter<'a> {
    type Item = Value<'a>;

    #[inline]
    fn next(&mut self) -> Option<Value<'a>> {
        self.items.next().map(|e| Value::new(self.doc, e))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.items.size_hint()
    }

    // The slice's own loop, for `for_each` and the like.
    #[inline]
    fn fold<B, F: FnMut(B, Value<'a>) -> B>(self, init: B, mut f: F) -> B {
        let doc = self.doc;
        self.items
            .fold(init, move |acc, e| f(acc, Value::new(doc, e)))
    }
}

impl DoubleEndedIterator for SeqIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.items.next_back().map(|e| Value::new(self.doc, e))
    }
}

impl ExactSizeIterator for SeqIter<'_> {}

impl<'a> IntoIterator for Seq<'a> {
    type Item = Value<'a>;
    type IntoIter = SeqIter<'a>;

    #[inline]
    fn into_iter(self) -> SeqIter<'a> {
        self.iter()
    }
}

impl fmt::Debug for Seq<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

// ---------------------------------------------------------------------
// Expansion
// ---------------------------------------------------------------------

/// Check that copying `value` into a Rust type copies at most
/// [`ALIAS_EXPANSION`] nodes through aliases (an alias that names a node
/// containing it never ends). Walks without recursion.
pub(crate) fn check_expansion(value: Value<'_>) -> Result<()> {
    let doc = value.doc;
    let mut budget = ALIAS_EXPANSION;
    let mut work: Vec<(&Elem, bool)> = vec![(value.elem, false)];
    while let Some((e, via_alias)) = work.pop() {
        if via_alias {
            budget = budget.checked_sub(1).ok_or_else(|| {
                Error::new(
                    ErrorKind::Alias,
                    format!(
                        "its aliases expand to more than {ALIAS_EXPANSION} nodes (or one names a node that contains it)"
                    ),
                )
            })?;
        }
        match &e.node {
            Node::Seq(items) => {
                for i in items {
                    let to = doc.resolve(i);
                    work.push((to, via_alias || !std::ptr::eq(to, i)));
                }
            }
            Node::Map(entries) => {
                for (k, v) in entries {
                    if let MapKey::Complex(ke) = k {
                        let to = doc.resolve(ke);
                        work.push((to, via_alias || !std::ptr::eq(to, &**ke)));
                    }
                    let to = doc.resolve(v);
                    work.push((to, via_alias || !std::ptr::eq(to, v)));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

impl Document {
    /// Whether the document may hold an alias: parsed documents know;
    /// edited and built ones may.
    #[inline]
    pub(crate) fn may_alias(&self) -> bool {
        self.may_alias
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_name_the_latest_anchor_before_them() {
        let doc = Document::parse("a: &x 1\nb: *x\nc: &x 2\nd: *x\n").unwrap();
        let v = doc.root();
        assert_eq!(v.get("b").and_then(|v| v.as_i64()), Some(1));
        assert_eq!(v.get("d").and_then(|v| v.as_i64()), Some(2));
    }

    #[test]
    fn a_recursive_alias_is_an_expansion_error() {
        let doc = Document::parse("a: &a [x, *a]\n").unwrap();
        let a = doc.get("a").unwrap();
        assert_eq!(a.get("[1][1][1][0]").and_then(|v| v.as_str()), Some("x"));
        let err = check_expansion(a).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Alias);
    }

    #[test]
    fn copies_of_a_clone_resolve_in_their_own_tree() {
        let doc = Document::parse("a: &x {k: 1}\nb: *x\n").unwrap();
        assert_eq!(doc.get("b.k").and_then(|v| v.as_i64()), Some(1));
        let copy = doc.clone();
        drop(doc);
        assert_eq!(copy.get("b.k").and_then(|v| v.as_i64()), Some(1));
    }
}

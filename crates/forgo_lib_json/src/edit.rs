//! Editing a [`Document`] while keeping its text.
//!
//! An edit changes only the text it must: a value, a member, an item.
//! Everything else stays byte for byte: comments, blank lines,
//! indentation, key order, line endings, a missing final newline. The
//! edited text is then parsed again and compared with the old document:
//! it must hold exactly the change asked for, or the edit fails and the
//! document is left as it was.

use crate::ParseOptions;
use crate::doc::{Document, Node, Spans};
use crate::error::{Error, ErrorKind, Result};
use crate::item::Item;
use crate::path::{IntoPath, Path, Seg};
use crate::typed::a;
use crate::write::{Layout, Tree, write};
use std::path::Path as FilePath;

// ---------------------------------------------------------------------
// The editing API
// ---------------------------------------------------------------------

impl Document {
    /// An empty object, `{}`, to build up with [`Document::set`].
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let mut doc = Document::new();
    /// doc.set("name", "demo")?;
    /// doc.set("scripts.build", "tsc")?;
    /// assert_eq!(doc.to_string(), r#"{"name": "demo", "scripts": {"build": "tsc"}}"#);
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    pub fn new() -> Document {
        Document::parse("{}").expect("`{}` is a document")
    }

    /// Set the value at `path`, keeping the rest of the text.
    ///
    /// - An existing value is replaced where it is written; its key, the
    ///   spacing and any comment around it stay.
    /// - A new key goes after the last member of its object, on a line of
    ///   its own with the same indentation when the object is written one
    ///   member per line.
    /// - Missing objects on the way are made (`set("a.b.c", 1)` makes
    ///   `"b": {"c": 1}` in `a`).
    ///
    /// New values are written in the document's style: its indentation,
    /// line endings and spacing, on one line or one item per line as
    /// their surroundings are. With a wildcard, every match is set, or
    /// none.
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let mut doc = Document::parse(r#"{
    ///   "name": "demo",
    ///   "version": "0.1.0"
    /// }"#)?;
    /// doc.set("version", "0.2.0")?;
    /// doc.set("scripts.test", "vitest")?;
    /// assert_eq!(doc.to_string(), r#"{
    ///   "name": "demo",
    ///   "version": "0.2.0",
    ///   "scripts": {
    ///     "test": "vitest"
    ///   }
    /// }"#);
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The document is unchanged after any error:
    ///
    /// - [`ErrorKind::Path`]: `path` isn't a path, or is the root.
    /// - [`ErrorKind::Type`]: a step meets a value that isn't an object
    ///   or array.
    /// - [`ErrorKind::NotFound`]: an index past the end of an array (add
    ///   items with [`edit_array`](Document::edit_array)).
    /// - [`ErrorKind::Verify`]: the edited text didn't read back as
    ///   intended (a bug in the editor).
    pub fn set<'p>(&mut self, path: impl IntoPath<'p>, value: impl Into<Item>) -> Result<()> {
        let value = value.into();
        let r = path.into_path().and_then(|path| {
            self.each(&path, |doc, segs| {
                doc.set_segs(segs, value.clone()).map(|()| true)
            })
            .map(|_| ())
        });
        r.map_err(|e| self.tag(e))
    }

    /// Set the value at `path` only if nothing is there: like
    /// [`Document::set`], but never replacing a value. Returns whether it
    /// set one.
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let mut doc = Document::parse(r#"{"license": "MIT"}"#)?;
    /// assert!(doc.insert("private", true)?);
    /// assert!(!doc.insert("license", "Apache-2.0")?);
    /// assert_eq!(doc.to_string(), r#"{"license": "MIT", "private": true}"#);
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::set`].
    pub fn insert<'p>(&mut self, path: impl IntoPath<'p>, value: impl Into<Item>) -> Result<bool> {
        let value = value.into();
        let r = path.into_path().and_then(|path| {
            self.each(&path, |doc, segs| {
                if doc.lookup(&Path::from(segs.to_vec()))?.is_some() {
                    return Ok(false);
                }
                doc.set_segs(segs, value.clone()).map(|()| true)
            })
        });
        r.map_err(|e| self.tag(e))
    }

    /// Remove the value at `path`: its member (with its comma, and its
    /// line, and the comment lines directly above it, when it is on a
    /// line of its own) or its array item. A key that repeats is removed
    /// every time. Returns whether anything was there.
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let mut doc = Document::parse_jsonc(r#"{
    ///   "a": 1,
    ///   // Only for tests.
    ///   "b": 2,
    ///   "c": 3
    /// }"#)?;
    /// assert!(doc.remove("b")?);
    /// assert!(doc.remove("c")?);
    /// assert!(!doc.remove("d")?);
    /// assert_eq!(doc.to_string(), "{\n  \"a\": 1\n}");
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::set`].
    pub fn remove<'p>(&mut self, path: impl IntoPath<'p>) -> Result<bool> {
        let r = path
            .into_path()
            .and_then(|path| self.each(&path, |doc, segs| doc.remove_segs(segs)));
        r.map_err(|e| self.tag(e))
    }

    /// Change the array at `path` as a list of items. Items that stay
    /// keep their text, and in an array written one item per line, the
    /// comments around them; new items are written in the array's style
    /// (indentation, trailing comma). Returns whether anything changed.
    ///
    /// When nothing is at `path` and `f` adds items, the array is made as
    /// by [`set`](Document::set). With a wildcard, `f` is called for each
    /// match, so it is an `FnMut`.
    ///
    /// ```
    /// use forgo_lib_json::{Document, Item};
    ///
    /// let mut doc = Document::parse_jsonc(r#"{
    ///   "files": [
    ///     "dist", // built
    ///     "src"
    ///   ]
    /// }"#)?;
    /// doc.edit_array("files", |items| {
    ///     items.retain(|i| i.as_str() != Some("src"));
    ///     items.push(Item::from("README.md"));
    /// })?;
    /// assert_eq!(doc.to_string(), r#"{
    ///   "files": [
    ///     "dist", // built
    ///     "README.md"
    ///   ]
    /// }"#);
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::set`]; [`ErrorKind::Type`] when the value isn't an
    /// array.
    pub fn edit_array<'p>(
        &mut self,
        path: impl IntoPath<'p>,
        mut f: impl FnMut(&mut Vec<Item>),
    ) -> Result<bool> {
        let r = path
            .into_path()
            .and_then(|path| self.each(&path, |doc, segs| doc.edit_array_segs(segs, &mut f)));
        r.map_err(|e| self.tag(e))
    }

    /// Change an array of strings as a sorted set: `f` edits the strings,
    /// then they are sorted and duplicates dropped, keeping each one's
    /// text and comments as [`edit_array`](Document::edit_array) does.
    /// Returns whether anything changed.
    ///
    /// ```
    /// use forgo_lib_json::Document;
    ///
    /// let mut doc = Document::parse(r#"{"workspaces": ["packages/b", "packages/a"]}"#)?;
    /// doc.edit_string_set("workspaces", |w| w.push("packages/c".into()))?;
    /// assert_eq!(doc.to_string(), r#"{"workspaces": ["packages/a", "packages/b", "packages/c"]}"#);
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::edit_array`]; [`ErrorKind::Type`] when an item isn't
    /// a string.
    pub fn edit_string_set<'p>(
        &mut self,
        path: impl IntoPath<'p>,
        mut f: impl FnMut(&mut Vec<String>),
    ) -> Result<bool> {
        let r = path.into_path().and_then(|path| {
            self.each(&path, |doc, segs| {
                // The first item that isn't a string: its index and type.
                let mut other = None;
                let changed = doc.edit_array_segs(segs, &mut |items: &mut Vec<Item>| {
                    if let Some((i, item)) =
                        items.iter().enumerate().find(|(_, i)| i.as_str().is_none())
                    {
                        other = Some((i, item.type_name()));
                        return;
                    }
                    let mut strings: Vec<String> = items
                        .iter()
                        .filter_map(|i| i.as_str().map(str::to_string))
                        .collect();
                    f(&mut strings);
                    strings.sort();
                    strings.dedup();
                    *items = strings.into_iter().map(Item::String).collect();
                })?;
                if let Some((i, found)) = other {
                    let item = Path::from(segs.to_vec()).join(i);
                    return Err(Error::at_path(
                        ErrorKind::Type,
                        &item,
                        format!("expected a string, found {}", a(found)),
                    ));
                }
                Ok(changed)
            })
        });
        r.map_err(|e| self.tag(e))
    }

    /// An error from this document: with where its value is written (for
    /// an error about the value at its path), and the document's file.
    pub(crate) fn tag(&self, e: Error) -> Error {
        self.tag_from(self.nodes[self.root as usize], e)
    }
}

impl Default for Document {
    /// An empty object, `{}` ([`Document::new`]).
    fn default() -> Document {
        Document::new()
    }
}

/// Read a JSON file, edit it with `f`, and write it back if anything
/// changed: atomically (a temporary file renamed over it), keeping its
/// permissions. Returns whether it changed. For JSONC files
/// (`tsconfig.json`, VS Code's settings), use
/// [`edit_file_in_place_with`] and [`ParseOptions::jsonc`].
///
/// A symbolic link is followed: the file it points to is replaced, and
/// the link stays. A failed edit, or an edit that changes nothing, leaves
/// the file untouched. Errors name the file.
///
/// ```no_run
/// use forgo_lib_json::edit_file_in_place;
///
/// let changed = edit_file_in_place("package.json", |doc| doc.set("version", "0.2.0"))?;
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
///
/// # Errors
///
/// [`ErrorKind::Io`] when the file can't be read or written (with the I/O
/// error as the source), a parse error, or `f`'s error; each with the
/// file ([`Error::file`]).
pub fn edit_file_in_place<T>(
    path: impl AsRef<FilePath>,
    f: impl FnOnce(&mut Document) -> Result<T>,
) -> Result<bool> {
    edit_file_in_place_with(path, &ParseOptions::default(), f)
}

/// [`edit_file_in_place`], parsing the file with `options` (as JSONC, for
/// example).
///
/// ```no_run
/// use forgo_lib_json::{ParseOptions, edit_file_in_place_with};
///
/// edit_file_in_place_with("tsconfig.json", &ParseOptions::jsonc(), |doc| {
///     doc.set("compilerOptions.strict", true)
/// })?;
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
///
/// # Errors
///
/// As [`edit_file_in_place`].
pub fn edit_file_in_place_with<T>(
    path: impl AsRef<FilePath>,
    options: &ParseOptions,
    f: impl FnOnce(&mut Document) -> Result<T>,
) -> Result<bool> {
    let path = path.as_ref();
    let mut doc = Document::read_with(path, options)?;
    let before = doc.src.clone();
    f(&mut doc).map_err(|e| e.with_file(path))?;
    if doc.src == before {
        return Ok(false);
    }
    write_atomically(path, doc.src.as_bytes()).map_err(|e| Error::from(e).with_file(path))?;
    Ok(true)
}

/// Write `bytes` over `path` atomically: to a temporary file in the same
/// directory (with `path`'s permissions), flushed to disk, then renamed
/// over `path`, and the directory flushed where that's possible. A
/// symbolic link is followed: the file it points to is replaced, and the
/// link stays.
fn write_atomically(path: &FilePath, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = &std::fs::canonicalize(path)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let permissions = std::fs::metadata(path)?.permissions();
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        file.write_all(bytes)?;
        file.set_permissions(permissions)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)?;
        // The rename itself is durable once the directory is flushed (on
        // Unix; Windows can't open a directory as a file).
        #[cfg(unix)]
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty())
            && let Ok(d) = std::fs::File::open(dir)
        {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

// ---------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------

/// A change to the array or object at the end of a path.
#[derive(Debug)]
enum Op {
    /// The member `key` holds the item: the last member with the key,
    /// replaced where it is, or a new member at the end.
    Set(String, Item),
    /// The last member with `key` is gone.
    Remove(String),
    /// Item `index` is replaced.
    SetItem(usize, Item),
    /// Item `index` is gone.
    RemoveItem(usize),
    /// The array holds these items.
    Items(Vec<Item>),
}

/// What the steps of a path lead to.
enum Walk {
    /// The node at the end, with the nodes on the way (the root first).
    Found(Vec<u32>),
    /// The object at step `at` has no member for the key of step `at`.
    NoKey { at: usize },
    /// The array at step `at` has no item at its index.
    NoIndex { at: usize, len: usize },
}

impl Document {
    /// Apply `f` to `path`, or with wildcards, to every path they match
    /// (in reverse document order, so removing items doesn't move the
    /// ones still to do): all or nothing.
    fn each(
        &mut self,
        path: &Path<'_>,
        mut f: impl FnMut(&mut Document, &[Seg<'_>]) -> Result<bool>,
    ) -> Result<bool> {
        if !path.has_wildcard() {
            return f(self, path.segments());
        }
        let mut paths = Vec::new();
        self.expand(path.segments(), &mut Path::root(), &mut paths);
        let backup = self.clone();
        let mut changed = false;
        for p in paths.iter().rev() {
            match f(self, p.segments()) {
                Ok(c) => changed |= c,
                Err(e) => {
                    *self = backup;
                    return Err(e);
                }
            }
        }
        Ok(changed)
    }

    /// The paths a path with wildcards matches: each wildcard stands for
    /// every key of an object or index of an array there; the steps after
    /// it need not exist.
    fn expand(&self, segs: &[Seg<'_>], prefix: &mut Path<'static>, out: &mut Vec<Path<'static>>) {
        let Some(w) = segs.iter().position(|s| matches!(s, Seg::Wildcard)) else {
            let mut p = prefix.clone();
            for s in segs {
                p.push(s.clone().into_owned());
            }
            out.push(p);
            return;
        };
        let mut base = prefix.clone();
        for s in &segs[..w] {
            base.push(s.clone().into_owned());
        }
        let children: Vec<Seg<'static>> = match self.lookup(&base) {
            Ok(Some(crate::Value::Object(o))) => {
                let mut keys: Vec<Seg<'static>> = Vec::new();
                for k in o.keys() {
                    let seg = Seg::key(k.to_string());
                    if !keys.contains(&seg) {
                        keys.push(seg);
                    }
                }
                keys
            }
            Ok(Some(crate::Value::Array(arr))) => (0..arr.len()).map(Seg::Index).collect(),
            _ => return,
        };
        for child in children {
            let mut p = base.clone();
            p.push(child);
            self.expand(&segs[w + 1..], &mut p, out);
        }
    }

    /// Follow `segs` from the root.
    fn walk(&self, segs: &[Seg<'_>]) -> Result<Walk> {
        let mut nodes = vec![self.root];
        for (at, seg) in segs.iter().enumerate() {
            let node = *nodes.last().expect("the root is there");
            let next = match (seg, self.nodes[node as usize]) {
                (Seg::Key(k), Node::Object(id)) => match self.find_index(id, k) {
                    Some(m) => self.members[m].node,
                    None => return Ok(Walk::NoKey { at }),
                },
                (Seg::Index(i), Node::Array(id)) => match self.items_of(id).get(*i) {
                    Some(&n) => n,
                    None => {
                        let len = self.items_of(id).len();
                        return Ok(Walk::NoIndex { at, len });
                    }
                },
                (seg, _) => {
                    let found = a(self.value(node).type_name());
                    let what = match seg {
                        Seg::Key(k) => {
                            format!("expected an object (for the key `{k}`), found {found}")
                        }
                        Seg::Index(i) => {
                            format!("expected an array (for index {i}), found {found}")
                        }
                        Seg::Wildcard => unreachable!("wildcards are expanded first"),
                    };
                    return Err(Error::at_path(
                        ErrorKind::Type,
                        &Path::from(segs[..at].to_vec()),
                        what,
                    ));
                }
            };
            nodes.push(next);
        }
        Ok(Walk::Found(nodes))
    }

    fn set_segs(&mut self, segs: &[Seg<'_>], item: Item) -> Result<()> {
        let Some((last, parent)) = segs.split_last() else {
            return Err(Error::at_path(
                ErrorKind::Path,
                &Path::root(),
                "can't be replaced by an edit (parse a new document instead)",
            ));
        };
        match self.walk(segs)? {
            Walk::Found(_) => {
                let op = match last {
                    Seg::Key(k) => Op::Set(k.to_string(), item),
                    Seg::Index(i) => Op::SetItem(*i, item),
                    Seg::Wildcard => unreachable!("wildcards are expanded first"),
                };
                self.apply(parent, op)
            }
            Walk::NoKey { at, .. } => {
                // Make the objects on the way: the member at step `at`
                // holds the rest of the path.
                let mut item = item;
                for (i, seg) in segs[at + 1..].iter().enumerate().rev() {
                    match seg {
                        Seg::Key(k) => item = Item::object([(k.to_string(), item)]),
                        _ => {
                            let missing = Path::from(segs[..at + 1 + i].to_vec());
                            return Err(Error::at_path(
                                ErrorKind::NotFound,
                                &missing,
                                "not set, so it has no items (set the whole array, or add items with `edit_array`)",
                            ));
                        }
                    }
                }
                let Seg::Key(k) = &segs[at] else {
                    unreachable!("a missing member is at a key")
                };
                self.apply(&segs[..at], Op::Set(k.to_string(), item))
            }
            Walk::NoIndex { at, len } => Err(Error::at_path(
                ErrorKind::NotFound,
                &Path::from(segs[..=at].to_vec()),
                format!(
                    "past the end of the array ({len} item{}); add items with `edit_array`",
                    if len == 1 { "" } else { "s" }
                ),
            )),
        }
    }

    fn remove_segs(&mut self, segs: &[Seg<'_>]) -> Result<bool> {
        let Some((last, parent)) = segs.split_last() else {
            return Err(Error::at_path(
                ErrorKind::Path,
                &Path::root(),
                "can't be removed (parse a new document instead)",
            ));
        };
        let mut removed = false;
        loop {
            match self.walk(segs)? {
                Walk::Found(_) => {}
                Walk::NoKey { .. } | Walk::NoIndex { .. } => return Ok(removed),
            }
            let op = match last {
                Seg::Key(k) => Op::Remove(k.to_string()),
                Seg::Index(i) => Op::RemoveItem(*i),
                Seg::Wildcard => unreachable!("wildcards are expanded first"),
            };
            self.apply(parent, op)?;
            removed = true;
            // An index is removed once; a key, until no member has it.
            if matches!(last, Seg::Index(_)) {
                return Ok(true);
            }
        }
    }

    fn edit_array_segs(
        &mut self,
        segs: &[Seg<'_>],
        f: &mut dyn FnMut(&mut Vec<Item>),
    ) -> Result<bool> {
        let nodes = match self.walk(segs)? {
            Walk::Found(nodes) => nodes,
            Walk::NoKey { .. } | Walk::NoIndex { .. } => {
                let mut items = Vec::new();
                f(&mut items);
                if items.is_empty() {
                    return Ok(false);
                }
                self.set_segs(segs, Item::Array(items))?;
                return Ok(true);
            }
        };
        let node = *nodes.last().expect("the path's node");
        let crate::Value::Array(array) = self.value(node) else {
            let found = a(self.value(node).type_name());
            return Err(Error::at_path(
                ErrorKind::Type,
                &Path::from(segs.to_vec()),
                format!("expected an array, found {found}"),
            ));
        };
        let old: Vec<Item> = array.iter().map(|v| v.to_item()).collect();
        let mut new = old.clone();
        f(&mut new);
        if new.len() == old.len() && new.iter().zip(&old).all(|(x, y)| x.same(y)) {
            return Ok(false);
        }
        self.apply(segs, Op::Items(new))?;
        Ok(true)
    }

    /// Make `op` at the array or object `at` leads to: edit the text,
    /// parse it again, and check it holds exactly the change.
    fn apply(&mut self, at: &[Seg<'_>], op: Op) -> Result<()> {
        if self.spans.is_none() {
            // Parse again, recording where each part is.
            let again = crate::parse::parse(&self.src, &self.options, true)?;
            self.spans = again.spans;
        }
        let Walk::Found(nodes) = self.walk(at)? else {
            unreachable!("the container was found first")
        };
        let edits = Editor::new(self).edits(&nodes, &op);
        let text = splice(&self.src, edits);
        let failed = |why: String| {
            Error::at_path(
                ErrorKind::Verify,
                &Path::from(at.to_vec()),
                format!("the edit didn't read back as intended ({why}); a bug in forgo_lib_json"),
            )
        };
        let mut new = crate::parse::parse(&text, &self.options, true)
            .map_err(|e| failed(format!("the edited text doesn't parse: {e}")))?;
        if !same_along(self, self.root, &new, new.root, at, &op) {
            return Err(failed("it holds something else".into()));
        }
        new.file = self.file.take();
        new.base = self.base;
        *self = new;
        Ok(())
    }
}

/// `src` with each `(start, end, text)` replacing its range (ranges in
/// order, not overlapping).
fn splice(src: &str, mut edits: Vec<(usize, usize, String)>) -> String {
    edits.sort_by_key(|e| (e.0, e.1));
    let mut out = String::with_capacity(src.len() + edits.iter().map(|e| e.2.len()).sum::<usize>());
    let mut at = 0;
    for (start, end, text) in edits {
        debug_assert!(start >= at && end >= start, "edits overlap");
        out.push_str(&src[at..start]);
        out.push_str(&text);
        at = end;
    }
    out.push_str(&src[at..]);
    out
}

// ---------------------------------------------------------------------
// Editing the text
// ---------------------------------------------------------------------

/// An array item or object member, where it is written: from its key (or
/// its value, in an array) to the end of its value.
#[derive(Clone, Copy)]
struct Child {
    start: usize,
    end: usize,
}

/// The text edits for a change, in the document's style.
struct Editor<'d> {
    doc: &'d Document,
    src: &'d str,
    b: &'d [u8],
    spans: &'d Spans,
    newline: &'static str,
    indent: String,
    colon_space: bool,
    comma_space: bool,
}

impl<'d> Editor<'d> {
    fn new(doc: &'d Document) -> Editor<'d> {
        let spans = doc.spans.as_deref().expect("spans are recorded first");
        let mut e = Editor {
            doc,
            src: &doc.src,
            b: doc.src.as_bytes(),
            spans,
            newline: if doc.src.contains("\r\n") {
                "\r\n"
            } else {
                "\n"
            },
            indent: "  ".to_string(),
            colon_space: true,
            comma_space: true,
        };
        e.learn_style();
        e
    }

    /// The document's indentation and spacing, from the first places that
    /// show them.
    fn learn_style(&mut self) {
        let (mut indent, mut colon, mut comma) = (None, None, None);
        for n in 0..self.doc.nodes.len() as u32 {
            let kids = match self.doc.nodes[n as usize] {
                Node::Array(_) | Node::Object(_) => self.children(n),
                _ => continue,
            };
            if indent.is_none()
                && let Some(first) = kids.first()
                && self.own_line(first.start)
            {
                let outer = self.line_indent(self.span(n).0);
                let inner = self.line_indent(first.start);
                if let Some(unit) = inner.strip_prefix(outer).filter(|u| !u.is_empty()) {
                    indent = Some(unit.to_string());
                }
            }
            if colon.is_none()
                && let Node::Object(id) = self.doc.nodes[n as usize]
                && let Some(m) = self.doc.members_of(id).first()
            {
                let value = self.span(m.node).0;
                colon = Some(matches!(self.b[value - 1], b' ' | b'\t'));
            }
            if comma.is_none()
                && let [x, y, ..] = kids[..]
                && !self.src[x.end..y.start].contains('\n')
            {
                let c = self.trivia_end(x.end);
                comma = Some(matches!(self.b.get(c + 1), Some(b' ' | b'\t')));
            }
            if indent.is_some() && colon.is_some() && comma.is_some() {
                break;
            }
        }
        if let Some(indent) = indent {
            self.indent = indent;
        }
        self.colon_space = colon.unwrap_or(true);
        self.comma_space = comma.unwrap_or(true);
    }

    fn span(&self, n: u32) -> (usize, usize) {
        let (s, e) = self.spans.node[n as usize];
        (s as usize, e as usize)
    }

    /// The items or members of array or object `n`.
    fn children(&self, n: u32) -> Vec<Child> {
        match self.doc.nodes[n as usize] {
            Node::Array(id) => self
                .doc
                .items_of(id)
                .iter()
                .map(|&i| {
                    let (start, end) = self.span(i);
                    Child { start, end }
                })
                .collect(),
            Node::Object(id) => {
                let start = self.doc.objects[id as usize].start as usize;
                self.doc
                    .members_of(id)
                    .iter()
                    .enumerate()
                    .map(|(i, m)| Child {
                        start: self.spans.key[start + i] as usize,
                        end: self.span(m.node).1,
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The start of the line `at` is on.
    fn line_start(&self, at: usize) -> usize {
        self.b[..at]
            .iter()
            .rposition(|&c| c == b'\n')
            .map_or(0, |i| i + 1)
    }

    /// The indentation of the line `at` is on.
    fn line_indent(&self, at: usize) -> &'d str {
        let start = self.line_start(at);
        let len = self.b[start..]
            .iter()
            .position(|&c| c != b' ' && c != b'\t')
            .unwrap_or(self.b.len() - start);
        &self.src[start..start + len]
    }

    /// Whether only spaces and tabs are before `at` on its line.
    fn own_line(&self, at: usize) -> bool {
        self.b[self.line_start(at)..at]
            .iter()
            .all(|&c| c == b' ' || c == b'\t')
    }

    /// From `at`, past whitespace and comments: the next token.
    fn trivia_end(&self, mut at: usize) -> usize {
        loop {
            match self.b.get(at) {
                Some(b' ' | b'\t' | b'\n' | b'\r') => at += 1,
                Some(b'/') => match self.comment_end(at) {
                    Some(end) => at = end,
                    None => return at,
                },
                _ => return at,
            }
        }
    }

    /// The end of the comment at `at`, if one is there.
    fn comment_end(&self, at: usize) -> Option<usize> {
        match self.b.get(at + 1) {
            Some(b'/') => Some(
                self.b[at..]
                    .iter()
                    .position(|&c| c == b'\n' || c == b'\r')
                    .map_or(self.b.len(), |i| at + i),
            ),
            Some(b'*') => self.src[at + 2..].find("*/").map(|i| at + 2 + i + 2),
            _ => None,
        }
    }

    /// From `at`, past spaces, tabs and comments on the same line.
    fn line_rest(&self, mut at: usize) -> usize {
        loop {
            match self.b.get(at) {
                Some(b' ' | b'\t') => at += 1,
                Some(b'/') => match self.comment_end(at) {
                    Some(end) if !self.src[at..end].contains('\n') => at = end,
                    _ => return at,
                },
                _ => return at,
            }
        }
    }

    /// Whether `at` is at a line break or the end of the text.
    fn at_line_end(&self, at: usize) -> bool {
        matches!(self.b.get(at), None | Some(b'\n' | b'\r'))
    }

    /// Past the line break at `at` (or the end of the text).
    fn past_line_end(&self, at: usize) -> usize {
        match self.b.get(at) {
            Some(b'\r') if self.b.get(at + 1) == Some(&b'\n') => at + 2,
            Some(b'\n' | b'\r') => at + 1,
            _ => at,
        }
    }

    /// The start of the lines directly above the line starting at `line`
    /// that hold only a comment (and, with `blank`, blank lines), or
    /// `line`.
    fn lines_above(&self, mut line: usize, blank: bool) -> usize {
        while line > 0 {
            let above = self.line_start(line - 1);
            let text = self.src[above..line].trim();
            let comment = text.starts_with("//")
                || (text.len() >= 4
                    && text.starts_with("/*")
                    && text.ends_with("*/")
                    && !text[2..text.len() - 2].contains("*/"));
            if !(comment || (blank && text.is_empty())) {
                return line;
            }
            line = above;
        }
        line
    }

    /// Whether array or object `n` is written one child per line: its
    /// first child is on a line of its own, or, empty, it spans lines.
    fn multiline(&self, n: u32) -> bool {
        match self.children(n).first() {
            Some(first) => self.own_line(first.start),
            None => {
                let (s, e) = self.span(n);
                self.src[s..e].contains('\n')
            }
        }
    }

    /// `item` written in the document's style, starting on a line with
    /// indentation `base`; over several lines if `multiline`.
    fn render(&self, item: &Item, multiline: bool, base: &str) -> String {
        let layout = Layout {
            multiline,
            indent: &self.indent,
            base,
            newline: self.newline,
            colon_space: self.colon_space,
            comma_space: self.comma_space,
        };
        let mut out = String::new();
        write(Tree::Item(item), &mut out, &layout);
        out
    }

    /// A member `"key": item`, starting on a line with indentation `base`.
    fn member(&self, key: &str, item: &Item, multiline: bool, base: &str) -> String {
        let mut out = String::new();
        crate::write::string(key, &mut out);
        out.push(':');
        if self.colon_space {
            out.push(' ');
        }
        out.push_str(&self.render(item, multiline, base));
        out
    }

    /// The edits for `op` at the last of `nodes` (its parent before it).
    fn edits(&self, nodes: &[u32], op: &Op) -> Vec<(usize, usize, String)> {
        let node = *nodes.last().expect("the container");
        let parent = nodes.len().checked_sub(2).map(|i| nodes[i]);
        match op {
            Op::Set(key, item) => {
                let Node::Object(id) = self.doc.nodes[node as usize] else {
                    unreachable!("a member is set in an object")
                };
                match self.doc.find_index(id, key) {
                    Some(m) => self.replace(node, self.doc.members[m].node, item),
                    None => self.add_member(node, parent, key, item),
                }
            }
            Op::SetItem(i, item) => {
                let Node::Array(id) = self.doc.nodes[node as usize] else {
                    unreachable!("an item is set in an array")
                };
                self.replace(node, self.doc.items_of(id)[*i], item)
            }
            Op::Remove(key) => {
                let Node::Object(id) = self.doc.nodes[node as usize] else {
                    unreachable!("a member is removed from an object")
                };
                let m = self.doc.find_index(id, key).expect("the member is there");
                let j = m - self.doc.objects[id as usize].start as usize;
                self.remove(node, j)
            }
            Op::RemoveItem(i) => self.remove(node, *i),
            Op::Items(items) => self.items(node, parent, items),
        }
    }

    /// Replace the value `value` in container `container` with `item`.
    fn replace(&self, container: u32, value: u32, item: &Item) -> Vec<(usize, usize, String)> {
        let (s, e) = self.span(value);
        let multiline = self.multiline(container) || self.src[s..e].contains('\n');
        vec![(s, e, self.render(item, multiline, self.line_indent(s)))]
    }

    /// Add the member `key: item` at the end of object `object`.
    fn add_member(
        &self,
        object: u32,
        parent: Option<u32>,
        key: &str,
        item: &Item,
    ) -> Vec<(usize, usize, String)> {
        let kids = self.children(object);
        let (os, oe) = self.span(object);
        let Some(&last) = kids.last() else {
            let inner = os + 1..oe - 1;
            let only_space = self.src[inner.clone()].trim().is_empty();
            let multiline = self.multiline(object) || parent.is_some_and(|p| self.multiline(p));
            if !multiline {
                let text = self.member(key, item, false, "");
                return if only_space {
                    vec![(inner.start, inner.end, text)]
                } else {
                    vec![(inner.end, inner.end, text)]
                };
            }
            let base = self.line_indent(os);
            let line = format!("{base}{}", self.indent);
            let text = self.member(key, item, true, &line);
            let nl = self.newline;
            // Keep any comments inside: the member goes after them.
            let from = if only_space {
                inner.start
            } else {
                inner.start + self.src[inner.clone()].trim_end().len()
            };
            return vec![(from, inner.end, format!("{nl}{line}{text}{nl}{base}"))];
        };
        let c = self.trivia_end(last.end);
        let trailing = self.b[c] == b',';
        if self.own_line(last.start) {
            let line = self.line_indent(last.start);
            let text = self.member(key, item, true, line);
            let nl = self.newline;
            if trailing {
                let at = self.line_rest(c + 1);
                return vec![(at, at, format!("{nl}{line}{text},"))];
            }
            let at = self.line_rest(last.end);
            if at == last.end {
                return vec![(at, at, format!(",{nl}{line}{text}"))];
            }
            return vec![
                (last.end, last.end, ",".to_string()),
                (at, at, format!("{nl}{line}{text}")),
            ];
        }
        let space = if self.comma_space { " " } else { "" };
        let text = self.member(key, item, false, "");
        if trailing {
            vec![(c + 1, c + 1, format!("{space}{text},"))]
        } else {
            vec![(last.end, last.end, format!(",{space}{text}"))]
        }
    }

    /// Remove child `j` of array or object `container`.
    fn remove(&self, container: u32, j: usize) -> Vec<(usize, usize, String)> {
        let kids = self.children(container);
        let (os, oe) = self.span(container);
        let child = kids[j];
        let c = self.trivia_end(child.end);
        let comma = self.b[c] == b',';
        let after = if comma { c + 1 } else { child.end };
        let rest = self.line_rest(after);
        if self.own_line(child.start) && self.at_line_end(rest) {
            // The child's lines, and the comment lines directly above.
            let from = self.lines_above(self.line_start(child.start), false);
            let to = self.past_line_end(rest);
            if kids.len() == 1
                && self.src[os + 1..from].trim().is_empty()
                && self.src[to..oe - 1].trim().is_empty()
            {
                return vec![(os + 1, oe - 1, String::new())];
            }
            let mut edits = vec![(from, to, String::new())];
            // Removing the last child leaves the comma before it trailing.
            if j + 1 == kids.len() && j > 0 && !comma {
                let pc = self.trivia_end(kids[j - 1].end);
                edits.push((pc, pc + 1, String::new()));
            }
            return edits;
        }
        if j + 1 < kids.len() {
            vec![(child.start, kids[j + 1].start, String::new())]
        } else if j > 0 {
            vec![(kids[j - 1].end, child.end, String::new())]
        } else {
            vec![(os + 1, oe - 1, String::new())]
        }
    }

    /// Make array `array` hold `items`, keeping the text of the items
    /// that stay.
    fn items(
        &self,
        array: u32,
        parent: Option<u32>,
        items: &[Item],
    ) -> Vec<(usize, usize, String)> {
        let kids = self.children(array);
        let (os, oe) = self.span(array);
        if items.is_empty() {
            return vec![(os + 1, oe - 1, String::new())];
        }
        if kids.is_empty() {
            let multiline = self.multiline(array) || parent.is_some_and(|p| self.multiline(p));
            let text = self.render(
                &Item::Array(items.to_vec()),
                multiline,
                self.line_indent(os),
            );
            return vec![(os, oe, text)];
        }
        // Which old item each new one keeps the text of.
        let Node::Array(id) = self.doc.nodes[array as usize] else {
            unreachable!("edit_array edits an array")
        };
        let old: Vec<Item> = self
            .doc
            .items_of(id)
            .iter()
            .map(|&n| self.doc.value(n).to_item())
            .collect();
        let mut used = vec![false; old.len()];
        let kept: Vec<Option<usize>> = items
            .iter()
            .map(|item| {
                let j = (0..old.len()).find(|&j| !used[j] && old[j].same(item))?;
                used[j] = true;
                Some(j)
            })
            .collect();
        let last = *kids.last().expect("not empty");
        let lc = self.trivia_end(last.end);
        let trailing = self.b[lc] == b',';
        let nl = self.newline;
        let mut out = String::new();
        if self.own_line(kids[0].start) {
            // One item per line: each kept item brings the comment lines
            // above it and the comment after it on its line.
            // An item on a line of its own starts with that line, and the
            // comment and blank lines above it.
            let line_of = |k: Child| {
                let c = self.trivia_end(k.end);
                let after = if self.b[c] == b',' { c + 1 } else { k.end };
                let rest = self.line_rest(after);
                let lead = if self.own_line(k.start) {
                    self.lines_above(self.line_start(k.start), true)
                } else {
                    k.start
                };
                (lead, after, rest)
            };
            let (first_lead, _, _) = line_of(kids[0]);
            let (_, _, last_rest) = line_of(last);
            let close_on_last_line = !self.at_line_end(last_rest);
            let suffix_start = if close_on_last_line {
                last_rest
            } else {
                self.past_line_end(last_rest)
            };
            let indent = self.line_indent(kids[0].start);
            out.push_str(&self.src[os + 1..first_lead]);
            for (k, item) in items.iter().enumerate() {
                let more = k + 1 < items.len();
                match kept[k] {
                    Some(j) => {
                        let (lead, after, rest) = line_of(kids[j]);
                        if lead == kids[j].start {
                            out.push_str(indent);
                        }
                        out.push_str(&self.src[lead..kids[j].end]);
                        if more || trailing {
                            out.push(',');
                        }
                        if self.at_line_end(rest) {
                            out.push_str(&self.src[after..rest]);
                        }
                    }
                    None => {
                        out.push_str(indent);
                        out.push_str(&self.render(item, true, indent));
                        if more || trailing {
                            out.push(',');
                        }
                    }
                }
                if more || !close_on_last_line {
                    out.push_str(nl);
                }
            }
            out.push_str(&self.src[suffix_start..oe - 1]);
        } else {
            // On one line: the text before the first item and after the
            // last stays, and the items are joined as the first two are.
            let sep = match kids[..] {
                [x, y, ..] if !self.src[x.end..y.start].contains('/') => &self.src[x.end..y.start],
                _ if self.comma_space => ", ",
                _ => ",",
            };
            out.push_str(&self.src[os + 1..kids[0].start]);
            for (k, item) in items.iter().enumerate() {
                if k > 0 {
                    out.push_str(sep);
                }
                match kept[k] {
                    Some(j) => out.push_str(&self.src[kids[j].start..kids[j].end]),
                    None => out.push_str(&self.render(item, false, "")),
                }
            }
            if trailing {
                out.push(',');
            }
            let end = if trailing { lc + 1 } else { last.end };
            out.push_str(&self.src[end..oe - 1]);
        }
        vec![(os + 1, oe - 1, out)]
    }
}

// ---------------------------------------------------------------------
// Checking an edit
// ---------------------------------------------------------------------

/// Whether node `y` of `b` is node `x` of `a` with `op` made at the end
/// of `path`, and nothing else changed.
fn same_along(a: &Document, x: u32, b: &Document, y: u32, path: &[Seg<'_>], op: &Op) -> bool {
    let Some((seg, rest)) = path.split_first() else {
        return changed(a, x, b, y, op);
    };
    match (a.nodes[x as usize], b.nodes[y as usize], seg) {
        (Node::Object(i), Node::Object(j), Seg::Key(k)) => {
            let Some(t) = a.find_index(i, k) else {
                return false;
            };
            let start = a.objects[i as usize].start as usize;
            let (ma, mb) = (a.members_of(i), b.members_of(j));
            ma.len() == mb.len()
                && ma.iter().zip(mb).enumerate().all(|(n, (p, q))| {
                    a.text(p.key) == b.text(q.key)
                        && if start + n == t {
                            same_along(a, p.node, b, q.node, rest, op)
                        } else {
                            same(a, p.node, b, q.node)
                        }
                })
        }
        (Node::Array(i), Node::Array(j), Seg::Index(t)) => {
            let (ia, ib) = (a.items_of(i), b.items_of(j));
            ia.len() == ib.len()
                && ia.iter().zip(ib).enumerate().all(|(n, (&p, &q))| {
                    if n == *t {
                        same_along(a, p, b, q, rest, op)
                    } else {
                        same(a, p, b, q)
                    }
                })
        }
        _ => false,
    }
}

/// Whether node `y` of `b` is node `x` of `a` with `op` made to it.
fn changed(a: &Document, x: u32, b: &Document, y: u32, op: &Op) -> bool {
    match (a.nodes[x as usize], b.nodes[y as usize], op) {
        (Node::Object(i), Node::Object(j), Op::Set(key, item)) => {
            let (ma, mb) = (a.members_of(i), b.members_of(j));
            let same_member = |p: &crate::doc::Member, q: &crate::doc::Member| {
                a.text(p.key) == b.text(q.key) && same(a, p.node, b, q.node)
            };
            match a.find_index(i, key) {
                Some(t) => {
                    let t = t - a.objects[i as usize].start as usize;
                    ma.len() == mb.len()
                        && ma.iter().zip(mb).enumerate().all(|(n, (p, q))| {
                            if n == t {
                                b.text(q.key) == key && same_item(b, q.node, item)
                            } else {
                                same_member(p, q)
                            }
                        })
                }
                None => {
                    mb.len() == ma.len() + 1
                        && ma.iter().zip(mb).all(|(p, q)| same_member(p, q))
                        && b.text(mb[ma.len()].key) == key
                        && same_item(b, mb[ma.len()].node, item)
                }
            }
        }
        (Node::Object(i), Node::Object(j), Op::Remove(key)) => {
            let Some(t) = a.find_index(i, key) else {
                return false;
            };
            let t = t - a.objects[i as usize].start as usize;
            let (ma, mb) = (a.members_of(i), b.members_of(j));
            mb.len() + 1 == ma.len()
                && ma
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| *n != t)
                    .zip(mb)
                    .all(|((_, p), q)| a.text(p.key) == b.text(q.key) && same(a, p.node, b, q.node))
        }
        (Node::Array(i), Node::Array(j), Op::SetItem(t, item)) => {
            let (ia, ib) = (a.items_of(i), b.items_of(j));
            ia.len() == ib.len()
                && ia.iter().zip(ib).enumerate().all(|(n, (&p, &q))| {
                    if n == *t {
                        same_item(b, q, item)
                    } else {
                        same(a, p, b, q)
                    }
                })
        }
        (Node::Array(i), Node::Array(j), Op::RemoveItem(t)) => {
            let (ia, ib) = (a.items_of(i), b.items_of(j));
            ib.len() + 1 == ia.len()
                && ia
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| n != t)
                    .zip(ib)
                    .all(|((_, &p), &q)| same(a, p, b, q))
        }
        (Node::Array(_), Node::Array(j), Op::Items(items)) => {
            let ib = b.items_of(j);
            ib.len() == items.len() && ib.iter().zip(items).all(|(&q, item)| same_item(b, q, item))
        }
        _ => false,
    }
}

/// Whether node `x` of `a` and node `y` of `b` are exactly the same JSON
/// (numbers written the same, members in the same order).
fn same(a: &Document, x: u32, b: &Document, y: u32) -> bool {
    match (a.nodes[x as usize], b.nodes[y as usize]) {
        (Node::Null { .. }, Node::Null { .. }) => true,
        (Node::Bool { value: p, .. }, Node::Bool { value: q, .. }) => p == q,
        (Node::Number(p), Node::Number(q)) | (Node::String(p), Node::String(q)) => {
            a.text(p) == b.text(q)
        }
        (Node::Array(i), Node::Array(j)) => {
            let (ia, ib) = (a.items_of(i), b.items_of(j));
            ia.len() == ib.len() && ia.iter().zip(ib).all(|(&p, &q)| same(a, p, b, q))
        }
        (Node::Object(i), Node::Object(j)) => {
            let (ma, mb) = (a.members_of(i), b.members_of(j));
            ma.len() == mb.len()
                && ma
                    .iter()
                    .zip(mb)
                    .all(|(p, q)| a.text(p.key) == b.text(q.key) && same(a, p.node, b, q.node))
        }
        _ => false,
    }
}

/// Whether node `y` of `b` is exactly `item`.
fn same_item(b: &Document, y: u32, item: &Item) -> bool {
    match (b.nodes[y as usize], item) {
        (Node::Null { .. }, Item::Null) => true,
        (Node::Bool { value, .. }, Item::Bool(v)) => value == *v,
        (Node::Number(t), Item::Number(n)) => b.text(t) == n.as_str(),
        (Node::String(t), Item::String(s)) => b.text(t) == s,
        (Node::Array(j), Item::Array(items)) => {
            let ib = b.items_of(j);
            ib.len() == items.len() && ib.iter().zip(items).all(|(&q, i)| same_item(b, q, i))
        }
        (Node::Object(j), Item::Object(members)) => {
            let mb = b.members_of(j);
            mb.len() == members.len()
                && mb
                    .iter()
                    .zip(members)
                    .all(|(q, (k, i))| b.text(q.key) == k && same_item(b, q.node, i))
        }
        _ => false,
    }
}

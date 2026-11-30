//! Editing a [`Document`] by path, and files in place.
//!
//! Edits change the tree; writing the document then keeps the source text
//! of everything that didn't change (comments, blank lines, quoting,
//! indentation) and rewrites only the entries that did.

use crate::ast::{Document, Elem, Mapping, Node, Scalar};
use crate::error::{Error, ErrorKind, Result};
use crate::path::{IntoPath, Path, Seg};
use crate::stream::Stream;
use crate::typed::a;
use std::path::Path as FilePath;

impl Document {
    /// Set the value at `path`, keeping the rest of the document.
    ///
    /// - An existing value is replaced; its entry keeps its comments and
    ///   anchor, a string keeps its quoting and a collection its flow or
    ///   block style.
    /// - A missing key is added at the end of its mapping; missing mappings
    ///   on the way are made (a null becomes a mapping too).
    /// - The empty path replaces the root.
    ///
    /// With a wildcard, every match is set, or none (see
    /// [Wildcards](Document#wildcards)).
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let mut doc = Document::parse("\
    /// spec:
    ///   replicas: 2   # scaled by CI
    /// ")?;
    /// doc.set("spec.replicas", 3)?;
    /// doc.set("spec.paused", false)?;
    /// doc.set("metadata.labels.app", "web")?;
    /// assert_eq!(doc.to_string(), "\
    /// spec:
    ///   replicas: 3   # scaled by CI
    ///   paused: false
    /// metadata:
    ///   labels:
    ///     app: web
    /// ");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The document is unchanged after any error:
    ///
    /// - [`ErrorKind::Path`]: `path` isn't a path.
    /// - [`ErrorKind::Type`]: a step meets a value that isn't a mapping or
    ///   sequence.
    /// - [`ErrorKind::NotFound`]: an index past the end of a sequence.
    pub fn set<'p>(&mut self, path: impl IntoPath<'p>, value: impl Into<Elem>) -> Result<()> {
        let value = value.into();
        let r = path.into_path().and_then(|path| {
            if !path.has_wildcard() {
                return self.set_one(&path, value);
            }
            self.each(&path, true, |doc, p| {
                doc.set_one(p, value.clone()).map(|()| true)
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
    /// use forgo_lib_yaml::Document;
    ///
    /// let mut doc = Document::parse("replicas: 2\n")?;
    /// assert!(doc.insert("paused", false)?);
    /// assert!(!doc.insert("replicas", 5)?);
    /// assert_eq!(doc.to_string(), "replicas: 2\npaused: false\n");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::set`].
    pub fn insert<'p>(&mut self, path: impl IntoPath<'p>, value: impl Into<Elem>) -> Result<bool> {
        let value = value.into();
        let r = path.into_path().and_then(|path| {
            if !path.has_wildcard() {
                if self.lookup(&path)?.is_some() {
                    return Ok(false);
                }
                return self.set_one(&path, value).map(|()| true);
            }
            self.each(&path, true, |doc, p| {
                if doc.lookup(p)?.is_some() {
                    return Ok(false);
                }
                doc.set_one(p, value.clone()).map(|()| true)
            })
        });
        r.map_err(|e| self.tag(e))
    }

    /// Remove the value at `path`: its mapping entry or sequence item, with
    /// its comments (above it, and on its line). Returns whether it was
    /// there.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let mut doc = Document::parse("\
    /// metadata:
    ///   name: web
    ///   ## set by the old deploy tool
    ///   annotations:
    ///     revision: \"3\"
    /// ")?;
    /// assert!(doc.remove("metadata.annotations")?);
    /// assert!(!doc.remove("metadata.labels")?);
    /// assert_eq!(doc.to_string(), "metadata:\n  name: web\n");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::set`]; [`ErrorKind::Path`] for the empty path.
    pub fn remove<'p>(&mut self, path: impl IntoPath<'p>) -> Result<bool> {
        let r = path
            .into_path()
            .and_then(|path| self.each(&path, false, |doc, p| doc.remove_one(p)));
        r.map_err(|e| self.tag(e))
    }

    /// Change the sequence at `path` as a list of items. Items that stay
    /// keep their text and comments; new items are written in the
    /// sequence's style. Returns whether anything changed.
    ///
    /// When the sequence is missing (or null) and `f` adds items, it is
    /// made as by [`Document::set`]. With a wildcard, `f` is called for each
    /// match, so it is an `FnMut`: build new items inside it, or clone
    /// them.
    ///
    /// ```
    /// use forgo_lib_yaml::{Document, Elem};
    ///
    /// let mut doc = Document::parse("args: [--port, \"8080\"]\n")?;
    /// doc.edit_array("args", |items| items.push(Elem::string("--verbose")))?;
    /// assert_eq!(doc.to_string(), "args: [--port, \"8080\", --verbose]\n");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::set`]; [`ErrorKind::Type`] when the value isn't a
    /// sequence.
    pub fn edit_array<'p>(
        &mut self,
        path: impl IntoPath<'p>,
        mut f: impl FnMut(&mut Vec<Elem>),
    ) -> Result<bool> {
        let r = path
            .into_path()
            .and_then(|path| self.each(&path, true, |doc, p| doc.edit_array_one(p, &mut f)));
        r.map_err(|e| self.tag(e))
    }

    /// Change a sequence of strings as a sorted set: `f` edits the strings,
    /// then they are sorted and duplicates dropped; strings that stay keep
    /// their text and comments. Returns whether anything changed.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let mut doc = Document::parse("\
    /// project:
    ///   - forgo_lib_yaml
    ///   - forgo   # the CLI
    /// ")?;
    /// doc.edit_string_set("project", |names| names.push("forgo_dev".into()))?;
    /// assert_eq!(doc.to_string(), "\
    /// project:
    ///   - forgo   # the CLI
    ///   - forgo_dev
    ///   - forgo_lib_yaml
    /// ");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::edit_array`]; [`ErrorKind::Type`] when an item isn't a
    /// string (with the item's path), before anything changes.
    pub fn edit_string_set<'p>(
        &mut self,
        path: impl IntoPath<'p>,
        mut f: impl FnMut(&mut Vec<String>),
    ) -> Result<bool> {
        let r = path.into_path().and_then(|path| {
            self.each(&path, true, |doc, p| {
                // Only strings: check before changing anything.
                if let Some(Node::Seq(items)) = doc.lookup_raw(p)?.map(Elem::node) {
                    let other = items
                        .iter()
                        .enumerate()
                        .find(|(_, e)| !matches!(e.node, Node::Scalar(Scalar::Str(_))));
                    if let Some((i, e)) = other {
                        return Err(Error::at_path(
                            ErrorKind::Type,
                            &p.clone().join(i),
                            format!("expected a string, found {}", a(e.type_name())),
                        ));
                    }
                }
                doc.edit_array_one(p, &mut |items: &mut Vec<Elem>| {
                    let mut strings: Vec<String> = items
                        .iter()
                        .filter_map(|e| e.as_str().map(str::to_string))
                        .collect();
                    f(&mut strings);
                    strings.sort();
                    strings.dedup();
                    let mut old: Vec<Option<Elem>> = items.drain(..).map(Some).collect();
                    *items = strings
                        .into_iter()
                        .map(|s| {
                            let kept = old.iter().position(|o| {
                                o.as_ref().is_some_and(|e| e.as_str() == Some(s.as_str()))
                            });
                            match kept {
                                Some(i) => old[i].take().expect("unused"),
                                None => Elem::string(s),
                            }
                        })
                        .collect();
                })
            })
        });
        r.map_err(|e| self.tag(e))
    }

    /// Runs `edit` on the path, or on every match of a wildcard: all of
    /// them or, if one fails, none. The steps up to the last `*` select what
    /// exists; with `extend`, the steps after it may lead to new values.
    /// Returns whether any edit changed the document.
    fn each(
        &mut self,
        path: &Path<'_>,
        extend: bool,
        mut edit: impl FnMut(&mut Document, &Path<'_>) -> Result<bool>,
    ) -> Result<bool> {
        if !path.has_wildcard() {
            return edit(self, path);
        }
        let last = path
            .segments()
            .iter()
            .rposition(|s| *s == Seg::Wildcard)
            .expect("a wildcard");
        let (prefix, suffix) = if extend {
            (&path.segments()[..=last], &path.segments()[last + 1..])
        } else {
            (path.segments(), &[][..])
        };
        let prefix: Path<'_> = prefix.iter().cloned().collect();
        let mut targets: Vec<Path<'static>> = self.select(&prefix).map(|(p, _)| p).collect();
        for t in &mut targets {
            for seg in suffix {
                t.push(seg.clone().into_owned());
            }
        }
        // Later matches first, so removing one doesn't move the others.
        let before = self.clone();
        let mut changed = false;
        for target in targets.iter().rev() {
            match edit(self, target) {
                Ok(c) => changed |= c,
                Err(e) => {
                    *self = before;
                    return Err(e);
                }
            }
        }
        Ok(changed)
    }

    fn set_one(&mut self, path: &Path<'_>, value: Elem) -> Result<()> {
        // Check first, so a failed edit changes nothing.
        self.check_set(path)?;
        let Some((last, parents)) = path.segments().split_last() else {
            self.root_mut().set(value);
            return Ok(());
        };
        let parent = descend(self.root_mut(), parents, true)?.expect("checked");
        match last {
            Seg::Key(k) => {
                if matches!(parent.node, Node::Scalar(Scalar::Null)) {
                    fill(parent, Node::map());
                }
                as_mapping(parent, parents, k)?.set(k, value);
            }
            Seg::Index(i) => as_sequence(parent, parents, *i)?[*i].set(value),
            Seg::Wildcard => unreachable!("wildcards are expanded first"),
        }
        Ok(())
    }

    /// Whether [`Document::set`] can put a value at `path` (no wildcards):
    /// each step that exists must be a mapping (or a null, which becomes
    /// one) for a key, or a sequence holding the index; missing keys are
    /// made.
    fn check_set(&self, path: &Path<'_>) -> Result<()> {
        let segs = path.segments();
        // `None` once the path leaves what exists: mappings made by `set`.
        let mut at = Some(&self.root);
        for (i, seg) in segs.iter().enumerate() {
            let here = || segs[..i].iter().cloned().collect::<Path<'_>>();
            at = match (seg, at) {
                (Seg::Key(_), None) => None,
                (Seg::Key(k), Some(e)) => match &e.node {
                    Node::Map(m) => m.get(k),
                    Node::Scalar(Scalar::Null) => None,
                    other => {
                        return Err(Error::at_path(
                            ErrorKind::Type,
                            &here(),
                            format!(
                                "expected a mapping (for the key `{k}`), found {}",
                                a(other.type_name())
                            ),
                        ));
                    }
                },
                (Seg::Index(n), None) => {
                    return Err(Error::at_path(
                        ErrorKind::NotFound,
                        &here(),
                        format!("not set, so there is no item {n}"),
                    ));
                }
                (Seg::Index(n), Some(e)) => match &e.node {
                    Node::Seq(items) => match items.get(*n) {
                        Some(item) => Some(item),
                        None => {
                            return Err(Error::at_path(
                                ErrorKind::NotFound,
                                &here(),
                                format!("no item {n} (it has {})", items.len()),
                            ));
                        }
                    },
                    other => {
                        return Err(Error::at_path(
                            ErrorKind::Type,
                            &here(),
                            format!(
                                "expected a sequence (for index {n}), found {}",
                                a(other.type_name())
                            ),
                        ));
                    }
                },
                (Seg::Wildcard, _) => unreachable!("wildcards are expanded first"),
            };
        }
        Ok(())
    }

    fn remove_one(&mut self, path: &Path<'_>) -> Result<bool> {
        let Some((last, parents)) = path.segments().split_last() else {
            return Err(Error::new(ErrorKind::Path, "the root can't be removed"));
        };
        // Walk without changing anything: nothing to remove isn't an edit.
        if self.lookup_raw(path)?.is_none() {
            return Ok(false);
        }
        let parent = descend(self.root_mut(), parents, false)?.expect("found");
        Ok(match (last, &mut parent.node) {
            (Seg::Key(k), Node::Map(entries)) => entries.remove(k).is_some(),
            (Seg::Index(i), Node::Seq(items)) if *i < items.len() => {
                items.remove(*i);
                true
            }
            _ => false,
        })
    }

    fn edit_array_one(
        &mut self,
        path: &Path<'_>,
        f: &mut dyn FnMut(&mut Vec<Elem>),
    ) -> Result<bool> {
        match self.lookup_raw(path)? {
            None => {
                let mut items = Vec::new();
                f(&mut items);
                if items.is_empty() {
                    return Ok(false);
                }
                self.set_one(path, Elem::new(Node::Seq(items)))?;
                Ok(true)
            }
            Some(e) => {
                let found = e.node.type_name();
                if !matches!(e.node, Node::Seq(_) | Node::Scalar(Scalar::Null)) {
                    return Err(Error::at_path(
                        ErrorKind::Type,
                        path,
                        format!("expected a sequence, found {}", a(found)),
                    ));
                }
                let e = descend(self.root_mut(), path.segments(), false)?.expect("found");
                if matches!(e.node, Node::Scalar(Scalar::Null)) {
                    let mut items = Vec::new();
                    f(&mut items);
                    if items.is_empty() {
                        return Ok(false);
                    }
                    fill(e, Node::Seq(items));
                    return Ok(true);
                }
                let Node::Seq(items) = &mut e.node else {
                    unreachable!("checked")
                };
                let before = items.clone();
                f(items);
                Ok(*items != before)
            }
        }
    }
}

/// A null becomes a collection: it keeps its comments and anchor, but not
/// how the null was written (`~`, an empty value).
fn fill(e: &mut Elem, node: Node) {
    e.node = node;
    e.meta.style = None;
    e.meta.set_spelling(None);
    if e.meta
        .tag()
        .is_some_and(|t| t == "!!null" || t == "tag:yaml.org,2002:null")
    {
        e.meta.set_tag(None);
    }
}

/// Follow `segs` from `e`; with `make`, missing keys are added as empty
/// mappings (and nulls become mappings). `Ok(None)` when something is
/// missing and `make` is off.
fn descend<'a>(mut e: &'a mut Elem, segs: &[Seg<'_>], make: bool) -> Result<Option<&'a mut Elem>> {
    for (i, seg) in segs.iter().enumerate() {
        e = match seg {
            Seg::Key(k) => {
                if make && matches!(e.node, Node::Scalar(Scalar::Null)) {
                    fill(e, Node::map());
                }
                let entries = as_mapping(e, &segs[..i], k)?;
                if make && !entries.contains_key(k) {
                    entries.push(k.as_ref(), Elem::map());
                }
                match entries.get_mut(k) {
                    Some(v) => v,
                    None => return Ok(None),
                }
            }
            Seg::Index(n) => {
                let items = as_sequence(e, &segs[..i], *n)?;
                let len = items.len();
                match items.get_mut(*n) {
                    Some(item) => item,
                    None if make => {
                        return Err(Error::at_path(
                            ErrorKind::NotFound,
                            &segs[..i].iter().cloned().collect(),
                            format!("no item {n} (it has {len})"),
                        ));
                    }
                    None => return Ok(None),
                }
            }
            Seg::Wildcard => unreachable!("wildcards are expanded first"),
        };
    }
    Ok(Some(e))
}

fn as_mapping<'a>(e: &'a mut Elem, at: &[Seg<'_>], key: &str) -> Result<&'a mut Mapping> {
    let found = e.node.type_name();
    match &mut e.node {
        Node::Map(entries) => Ok(entries),
        _ => Err(Error::at_path(
            ErrorKind::Type,
            &at.iter().cloned().collect(),
            format!(
                "expected a mapping (for the key `{key}`), found {}",
                a(found)
            ),
        )),
    }
}

fn as_sequence<'a>(e: &'a mut Elem, at: &[Seg<'_>], index: usize) -> Result<&'a mut Vec<Elem>> {
    let found = e.node.type_name();
    match &mut e.node {
        Node::Seq(items) => Ok(items),
        _ => Err(Error::at_path(
            ErrorKind::Type,
            &at.iter().cloned().collect(),
            format!(
                "expected a sequence (for index {index}), found {}",
                a(found)
            ),
        )),
    }
}

// ---------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------

/// Read a file holding one YAML document, let `f` edit it, and write it
/// back if it changed. Returns whether the file changed.
///
/// `f` can end with an edit (`|doc| doc.set(...)`): what its `Ok` holds is
/// dropped. The edit must keep the file's layout: only the edited entries
/// are rewritten, and an edit that can't keep the rest as it was fails
/// ([`ErrorKind::Unsupported`]) instead of rewriting the file
/// ([`Document::reformat`] asks for a rewrite, so it is one). The file is
/// replaced atomically (a temporary file next to it, with its permissions,
/// flushed to disk and renamed over it), and written as UTF-8. A symbolic
/// link is followed: the file it points to is replaced, and the link
/// stays. A failed edit, or one that changes nothing, leaves the file
/// untouched.
///
/// ```no_run
/// use forgo_lib_yaml::edit_file_in_place;
///
/// let changed = edit_file_in_place(".github/workflows/ci.yaml", |doc| {
///     doc.set("jobs.test.runs-on", "ubuntu-24.04")
/// })?;
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
///
/// # Errors
///
/// [`ErrorKind::Io`] when the file can't be read or written,
/// [`ErrorKind::MultipleDocuments`] for a file with several documents (use
/// [`edit_stream_in_place`]), a parse error, `f`'s error, or
/// [`ErrorKind::Unsupported`]; each with the file ([`Error::file`]).
pub fn edit_file_in_place<T>(
    path: impl AsRef<std::path::Path>,
    f: impl FnOnce(&mut Document) -> Result<T>,
) -> Result<bool> {
    let path = path.as_ref();
    let mut doc = Document::read(path)?;
    let before = doc.to_string();
    f(&mut doc).map_err(|e| e.with_file(path))?;
    let after = doc.to_string_preserving().map_err(|e| e.with_file(path))?;
    if after == before {
        return Ok(false);
    }
    write_atomically(path, after.as_bytes()).map_err(|e| Error::from(e).with_file(path))?;
    Ok(true)
}

/// [`edit_file_in_place`] for a file of several documents: `f` edits the
/// [`Stream`]; documents it doesn't change are written back byte for byte.
///
/// ```no_run
/// use forgo_lib_yaml::edit_stream_in_place;
///
/// edit_stream_in_place("deploy.yaml", |stream| {
///     for doc in stream.iter_mut() {
///         doc.set("metadata.namespace", "production")?;
///     }
///     Ok(())
/// })?;
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
///
/// # Errors
///
/// As [`edit_file_in_place`], without [`ErrorKind::MultipleDocuments`].
pub fn edit_stream_in_place<T>(
    path: impl AsRef<std::path::Path>,
    f: impl FnOnce(&mut Stream) -> Result<T>,
) -> Result<bool> {
    let path = path.as_ref();
    let mut stream = Stream::read(path)?;
    let before = stream.to_string();
    f(&mut stream).map_err(|e| e.with_file(path))?;
    let after = stream
        .to_string_preserving()
        .map_err(|e| e.with_file(path))?;
    if after == before {
        return Ok(false);
    }
    write_atomically(path, after.as_bytes()).map_err(|e| Error::from(e).with_file(path))?;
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

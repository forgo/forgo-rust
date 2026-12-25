//! Reading a [`Document`] by path: [`Document::get`], [`Document::get_as`],
//! [`Document::contains`] and [`Document::select`], which read values as
//! YAML means them (aliases resolved, merge keys applied), and
//! [`Document::get_mut`] and [`Document::select_mut`], which hand out the
//! elements as written, to change.

use crate::ast::{Document, Elem, MapKey, Node, Scalar};
use crate::error::{Error, ErrorKind, Result};
use crate::path::{IntoPath, Path, Seg};
use crate::typed::{FromValue, a};
use crate::view::Value;

impl Document {
    /// The value at `path`, or `None` if nothing is there.
    ///
    /// `path` is a string in the [`Path`] syntax (`"spec.replicas"`,
    /// `"steps[0].uses"`), keys as they are (`["metadata", "labels"]`), or
    /// a [`Path`]. A key matches a string key, or a scalar key by its text;
    /// if a key repeats, the last entry counts. Aliases read as the nodes
    /// they name, and `<<` merge keys add their mappings' entries (see
    /// [`Value`]). A malformed string reads as nothing
    /// ([`Document::get_as`] and [`Path::parse`] say what is wrong with
    /// it). With a wildcard, this is the first match ([`Document::select`]
    /// gives them all).
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("\
    /// steps:
    ///   - uses: actions/checkout@v7
    ///   - run: cargo test
    /// ")?;
    /// assert_eq!(doc.get("steps[0].uses").and_then(|v| v.as_str()), Some("actions/checkout@v7"));
    /// assert!(doc.get("steps[2]").is_none());
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn get<'p>(&self, path: impl IntoPath<'p>) -> Option<Value<'_>> {
        let path = path.into_path().map_err(crate::Error::from).ok()?;
        self.lookup(&path).ok().flatten()
    }

    /// The element at `path`, as written, to change in place: the path
    /// doesn't go through aliases or merge keys (an edit through one would
    /// change every place that uses it). The document's other entries keep
    /// their text when it's written. [`Elem::set`] replaces the value and
    /// keeps the element's comments, as [`Document::set`] does.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let mut doc = Document::parse("image: app:1.0  # pinned\nreplicas: 2\n")?;
    /// doc.get_mut("image").unwrap().set("app:1.1");
    /// doc.get_mut("replicas").unwrap().meta_mut().set_trailing_comment(Some("scaled by CI".into()));
    /// assert_eq!(doc.to_string(), "image: app:1.1  # pinned\nreplicas: 2 # scaled by CI\n");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn get_mut<'p>(&mut self, path: impl IntoPath<'p>) -> Option<&mut Elem> {
        let path = path.into_path().map_err(crate::Error::from).ok()?;
        let at = self.select_mut(&path).into_iter().next()?;
        Some(at.1)
    }

    /// The value at `path`, read as `T`: a string (a plain scalar reads as
    /// the text it was written as, so `version: 1.10` is `"1.10"`), a
    /// number, a boolean, a [`Value`] or element, or an `Option`, `Vec` or
    /// map of these (see [`FromValue`]). `Option<T>` reads a missing value,
    /// or a null, as `None`.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("name: demo\nversion: 1.10\nreplicas: 3\n")?;
    /// let version: String = doc.get_as("version")?;
    /// let replicas: u8 = doc.get_as("replicas")?;
    /// let missing: Option<bool> = doc.get_as("debug")?;
    /// assert_eq!((version.as_str(), replicas, missing), ("1.10", 3, None));
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - [`ErrorKind::Path`]: `path` is a string that isn't a path.
    /// - [`ErrorKind::NotFound`]: nothing is at `path` (unless `T` is an
    ///   `Option`).
    /// - [`ErrorKind::Type`]: the value isn't a `T` (or is out of its
    ///   range), or a step of `path` meets a value that isn't a mapping or
    ///   sequence.
    /// - [`ErrorKind::Alias`]: reading the value copies more than a million
    ///   nodes through aliases (a few lines of YAML can describe a huge
    ///   value), or an alias names a node that contains it.
    ///
    /// Every error has the path ([`Error::path`]).
    pub fn get_as<'a, 'p, T: FromValue<'a>>(&'a self, path: impl IntoPath<'p>) -> Result<T> {
        self.root().get_as(path)
    }

    /// Whether anything is at `path`.
    pub fn contains<'p>(&self, path: impl IntoPath<'p>) -> bool {
        self.get(path).is_some()
    }

    /// Every value a path matches, with its path, in document order: `*`
    /// steps through every value of a mapping (merged entries included) or
    /// item of a sequence. Without a wildcard, it matches at most one. A
    /// malformed string matches nothing.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("\
    /// jobs:
    ///   test: { runs-on: ubuntu-latest }
    ///   lint: { runs-on: macos-latest }
    /// ")?;
    /// let found: Vec<String> = doc
    ///     .select("jobs.*.runs-on")
    ///     .map(|(path, v)| format!("{path} = {v}"))
    ///     .collect();
    /// assert_eq!(found, ["jobs.test.runs-on = ubuntu-latest", "jobs.lint.runs-on = macos-latest"]);
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn select<'p>(&self, path: impl IntoPath<'p>) -> Select<'_> {
        self.root().select(path)
    }

    /// Every element a path matches, as written, to change in place, with
    /// their paths, in document order. Like [`Document::get_mut`], the path
    /// doesn't go through aliases or merge keys. The matches never overlap:
    /// they are all at the same depth.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let mut doc = Document::parse("\
    /// jobs:
    ///   test:
    ///     runs-on: ubuntu-22.04
    ///   lint:
    ///     runs-on: ubuntu-22.04
    /// ")?;
    /// for (_, runner) in doc.select_mut("jobs.*.runs-on") {
    ///     runner.set("ubuntu-24.04");
    /// }
    /// assert_eq!(doc.select("jobs.*.runs-on").filter(|(_, v)| v.as_str() == Some("ubuntu-24.04")).count(), 2);
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn select_mut<'p>(&mut self, path: impl IntoPath<'p>) -> Vec<(Path<'static>, &mut Elem)> {
        let mut out = Vec::new();
        if let Ok(path) = path.into_path().map_err(crate::Error::from) {
            collect_mut(
                self.root_mut(),
                path.segments(),
                &mut Path::root(),
                &mut out,
            );
        }
        out
    }

    /// The value at `path`: `Ok(None)` when a key or index is missing; an
    /// error when a step meets a value that isn't a mapping or sequence.
    /// With a wildcard, the first match.
    pub(crate) fn lookup(&self, path: &Path<'_>) -> Result<Option<Value<'_>>> {
        walk(self.root(), path.segments())
    }

    /// The element at `path` as written (no aliases followed, no merge keys
    /// applied), for edits; no wildcards. Errors as [`Document::lookup`].
    pub(crate) fn lookup_raw(&self, path: &Path<'_>) -> Result<Option<&Elem>> {
        let segs = path.segments();
        let mut e = &self.root;
        for (i, seg) in segs.iter().enumerate() {
            let next = match (seg, &e.node) {
                (Seg::Key(k), Node::Map(entries)) => entries.get(k),
                (Seg::Index(n), Node::Seq(items)) => items.get(*n),
                (Seg::Wildcard, _) => unreachable!("wildcards are expanded first"),
                // A null (`key:` with nothing after it) holds nothing.
                (_, Node::Scalar(Scalar::Null)) => None,
                (_, other) => return Err(step_error(segs, i, other)),
            };
            match next {
                Some(n) => e = n,
                None => return Ok(None),
            }
        }
        Ok(Some(e))
    }
}

/// Reading under a value, as [`Document`] reads under its root. Paths are
/// relative to the value, and so are the paths in errors.
impl<'a> Value<'a> {
    /// The value at `path` from here, as [`Document::get`] finds it.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("jobs:\n  test:\n    steps: [{run: make}]\n")?;
    /// let test = doc.get("jobs.test").unwrap();
    /// assert_eq!(test.get("steps[0].run").and_then(|v| v.as_str()), Some("make"));
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    #[inline]
    pub fn get<'p>(&self, path: impl IntoPath<'p>) -> Option<Value<'a>> {
        let path = path.into_path().map_err(crate::Error::from).ok()?;
        walk(*self, path.segments()).ok().flatten()
    }

    /// The value at `path` from here, read as `T`, as
    /// [`Document::get_as`] reads it.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("\
    /// steps:
    ///   - name: Test
    ///     run: cargo test
    ///   - uses: actions/checkout@v7
    /// ")?;
    /// for (_, step) in doc.select("steps[*]") {
    ///     let name: Option<&str> = step.get_as("name")?;
    ///     println!("{}", name.unwrap_or("(unnamed)"));
    /// }
    /// let err = doc.get("steps[1]").unwrap().get_as::<&str>("run").unwrap_err();
    /// assert_eq!(err.to_string(), "`run`: not set");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::get_as`].
    pub fn get_as<'p, T: FromValue<'a>>(&self, path: impl IntoPath<'p>) -> Result<T> {
        let read = || {
            let path = path.into_path()?;
            match walk(*self, path.segments())? {
                Some(v) => {
                    if T::COPIES
                        && self.doc().may_alias()
                        && matches!(v.node(), Node::Map(_) | Node::Seq(_))
                    {
                        crate::view::check_expansion(v).map_err(|e| e.within(&path))?;
                    }
                    T::from_value(v).map_err(|e| e.within(&path))
                }
                None => T::from_missing().ok_or_else(|| not_set(*self, &path)),
            }
        };
        read().map_err(|e| self.locate(e))
    }

    /// `e`, an error about the value at its path from here, with where
    /// that value is written and the document's file.
    #[cold]
    pub(crate) fn locate(&self, e: Error) -> Error {
        let doc = self.doc();
        let src = doc.origin.source.as_deref();
        let offset = match (e.offset(), e.path(), src) {
            (None, Some(path), Some(_)) => walk(*self, path.segments())
                .ok()
                .flatten()
                .and_then(|v| v.span())
                .map(|r| r.start),
            _ => None,
        };
        let e = match (offset, src) {
            (Some(offset), Some(src)) => e.or_at(src, offset),
            _ => e,
        };
        doc.tag_file(e)
    }

    /// Every value `path` matches from here, with its path (from here), as
    /// [`Document::select`] finds them.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("jobs:\n  test:\n    steps: [{run: make}, {run: make check}]\n")?;
    /// let test = doc.get("jobs.test").unwrap();
    /// let runs: Vec<String> = test.select("steps[*].run").map(|(path, v)| format!("{path}: {v}")).collect();
    /// assert_eq!(runs, ["steps[0].run: make", "steps[1].run: make check"]);
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn select<'p>(&self, path: impl IntoPath<'p>) -> Select<'a> {
        let mut out = Vec::new();
        if let Ok(path) = path.into_path().map_err(crate::Error::from) {
            collect(*self, path.segments(), &mut Path::root(), &mut out);
        }
        Select {
            matches: out.into_iter(),
        }
    }
}

/// The error for step `i` of `segs` meeting `found`, which isn't the
/// mapping or sequence the step needs.
fn step_error(segs: &[Seg<'_>], i: usize, found: &Node) -> Error {
    let at: Path<'_> = segs[..i].iter().cloned().collect();
    let what = match &segs[i] {
        Seg::Key(k) => format!("a mapping (for the key `{k}`)"),
        Seg::Index(n) => format!("a sequence (for index {n})"),
        Seg::Wildcard => "a mapping or a sequence".to_string(),
    };
    Error::at_path(
        ErrorKind::Type,
        &at,
        format!("expected {what}, found {}", a(found.type_name())),
    )
}

/// "not set", with a hint when `path` names a key with dots without
/// quoting it (`metadata.labels.app.kubernetes.io/name` for the key
/// `app.kubernetes.io/name`).
#[cold]
fn not_set(from: Value<'_>, path: &Path<'_>) -> Error {
    let segs = path.segments();
    for i in 0..segs.len().saturating_sub(1) {
        let Some(keys) = segs[i..]
            .iter()
            .map(|s| match s {
                Seg::Key(k) => Some(k.as_ref()),
                _ => None,
            })
            .collect::<Option<Vec<&str>>>()
        else {
            continue;
        };
        let key = keys.join(".");
        let parent: Path<'_> = segs[..i].iter().cloned().collect();
        if let Ok(Some(v)) = walk(from, parent.segments())
            && v.as_map().is_some_and(|m| m.contains_key(&key))
        {
            let quoted = parent.join(Seg::key(key.clone()));
            return Error::at_path(
                ErrorKind::NotFound,
                path,
                format!("not set (for the key `{key}`, quote it: `{quoted}`)"),
            );
        }
    }
    Error::at_path(ErrorKind::NotFound, path, "not set")
}

/// Follow `segs` from `from`, through aliases and merge keys: the value
/// there (with a wildcard, the first match), `Ok(None)` when a key or
/// index is missing.
pub(crate) fn walk<'a>(from: Value<'a>, segs: &[Seg<'_>]) -> Result<Option<Value<'a>>> {
    let mut v = from;
    for (i, seg) in segs.iter().enumerate() {
        let next = match seg {
            // A null (`key:` with nothing after it) holds nothing.
            Seg::Key(k) => match v.as_map() {
                Some(m) => m.get(k),
                None if v.is_null() => None,
                None => return Err(step_error(segs, i, v.node())),
            },
            Seg::Index(n) => match v.as_seq() {
                Some(s) => s.get(*n),
                None if v.is_null() => None,
                None => return Err(step_error(segs, i, v.node())),
            },
            Seg::Wildcard => {
                let mut out = Vec::new();
                collect(v, &segs[i..], &mut Path::root(), &mut out);
                return Ok(out.into_iter().next().map(|(_, v)| v));
            }
        };
        match next {
            Some(n) => v = n,
            None => return Ok(None),
        }
    }
    Ok(Some(v))
}

/// The text of a mapping key, for paths: its string, or a scalar key's
/// text (`200`, `true`); `None` for other keys.
fn key_text(k: &MapKey) -> Option<String> {
    k.as_str().map(str::to_string)
}

/// Every match of `segs` under `v` (at `at`), in document order.
fn collect<'a>(
    v: Value<'a>,
    segs: &[Seg<'_>],
    at: &mut Path<'static>,
    out: &mut Vec<(Path<'static>, Value<'a>)>,
) {
    let Some((seg, rest)) = segs.split_first() else {
        out.push((at.clone(), v));
        return;
    };
    match seg {
        Seg::Key(k) => {
            if let Some(child) = v.as_map().and_then(|m| m.get(k)) {
                at.push(Seg::key(k.to_string()));
                collect(child, rest, at, out);
                at.pop();
            }
        }
        Seg::Index(n) => {
            if let Some(child) = v.as_seq().and_then(|s| s.get(*n)) {
                at.push(Seg::Index(*n));
                collect(child, rest, at, out);
                at.pop();
            }
        }
        Seg::Wildcard => {
            if let Some(m) = v.as_map() {
                for (key, child) in m.iter() {
                    // Keys that aren't text (collections, aliases) can't
                    // be named by a path.
                    let Some(k) = key_text(key) else { continue };
                    at.push(Seg::key(k));
                    collect(child, rest, at, out);
                    at.pop();
                }
            } else if let Some(s) = v.as_seq() {
                for (n, child) in s.iter().enumerate() {
                    at.push(Seg::Index(n));
                    collect(child, rest, at, out);
                    at.pop();
                }
            }
        }
    }
}

fn collect_mut<'a>(
    e: &'a mut Elem,
    segs: &[Seg<'_>],
    at: &mut Path<'static>,
    out: &mut Vec<(Path<'static>, &'a mut Elem)>,
) {
    let Some((seg, rest)) = segs.split_first() else {
        out.push((at.clone(), e));
        return;
    };
    match (seg, &mut e.node) {
        (Seg::Key(k), Node::Map(entries)) => {
            if let Some(v) = entries.get_mut(k) {
                at.push(Seg::key(k.to_string()));
                collect_mut(v, rest, at, out);
                at.pop();
            }
        }
        (Seg::Index(n), Node::Seq(items)) => {
            if let Some(item) = items.get_mut(*n) {
                at.push(Seg::Index(*n));
                collect_mut(item, rest, at, out);
                at.pop();
            }
        }
        (Seg::Wildcard, Node::Map(entries)) => {
            for (key, v) in entries.iter_mut() {
                let Some(k) = key_text(key) else { continue };
                at.push(Seg::key(k));
                collect_mut(v, rest, at, out);
                at.pop();
            }
        }
        (Seg::Wildcard, Node::Seq(items)) => {
            for (n, item) in items.iter_mut().enumerate() {
                at.push(Seg::Index(n));
                collect_mut(item, rest, at, out);
                at.pop();
            }
        }
        _ => {}
    }
}

/// The values a path matches, with their paths: see
/// [`Document::select`].
#[derive(Clone, Debug)]
pub struct Select<'a> {
    matches: std::vec::IntoIter<(Path<'static>, Value<'a>)>,
}

impl<'a> Iterator for Select<'a> {
    type Item = (Path<'static>, Value<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        self.matches.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.matches.size_hint()
    }
}

impl ExactSizeIterator for Select<'_> {}

impl DoubleEndedIterator for Select<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.matches.next_back()
    }
}

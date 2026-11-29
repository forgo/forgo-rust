//! Reading a [`Document`] by path: [`Document::get`], [`Document::get_as`],
//! [`Document::contains`] and [`Document::select`], and their mutable
//! forms [`Document::get_mut`] and [`Document::select_mut`].

use crate::ast::{Document, Elem, Node};
use crate::error::{Error, ErrorKind, Result};
use crate::path::{IntoPath, Path, Seg};
use crate::typed::{FromValue, a};

impl Document {
    /// The element at `path`, or `None` if nothing is there.
    ///
    /// `path` is a string in the [`Path`] syntax (`"spec.replicas"`,
    /// `"steps[0].uses"`), keys as they are (`["metadata", "labels"]`), or
    /// a [`Path`]. A key matches a string key, or a scalar key by its text;
    /// if a key repeats, the last entry counts. A malformed string reads as
    /// nothing ([`Document::get_as`] and [`Path::parse`] say what is wrong
    /// with it). With a wildcard, this is the first match
    /// ([`Document::select`] gives them all).
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("\
    /// steps:
    ///   - uses: actions/checkout@v7
    ///   - run: cargo test
    /// ")?;
    /// assert_eq!(doc.get("steps[0].uses").and_then(|e| e.as_str()), Some("actions/checkout@v7"));
    /// assert!(doc.get("steps[2]").is_none());
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn get<'p>(&self, path: impl IntoPath<'p>) -> Option<&Elem> {
        let path = path.into_path().ok()?;
        self.lookup(&path).ok().flatten()
    }

    /// The element at `path`, to change in place. The document's other
    /// entries keep their text when it's written. [`Elem::set`] replaces
    /// the value and keeps the element's comments, as [`Document::set`]
    /// does.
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
        let path = path.into_path().ok()?;
        let at = self.select_mut(&path).into_iter().next()?;
        Some(at.1)
    }

    /// The value at `path`, read as `T`: a string (a plain scalar reads as
    /// the text it was written as, so `version: 1.10` is `"1.10"`), a
    /// number, a boolean, an element or node, or an `Option`, `Vec` or map
    /// of these (see [`FromValue`]). `Option<T>` reads a missing value, or a
    /// null, as `None`.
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
    ///
    /// Every error has the path ([`Error::path`]).
    pub fn get_as<'a, 'p, T: FromValue<'a>>(&'a self, path: impl IntoPath<'p>) -> Result<T> {
        let read = || {
            let path = path.into_path()?;
            match self.lookup(&path)? {
                Some(v) => T::from_value(v).map_err(|e| e.within(&path)),
                None => T::from_missing()
                    .ok_or_else(|| Error::at_path(ErrorKind::NotFound, &path, "not set")),
            }
        };
        read().map_err(|e| self.tag(e))
    }

    /// Whether anything is at `path`.
    pub fn contains<'p>(&self, path: impl IntoPath<'p>) -> bool {
        self.get(path).is_some()
    }

    /// Every element a path matches, with its path, in document order: `*`
    /// steps through every value of a mapping or item of a sequence.
    /// Without a wildcard, it matches at most one. A malformed string
    /// matches nothing.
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
    ///     .map(|(path, e)| format!("{path} = {}", e.as_str().unwrap()))
    ///     .collect();
    /// assert_eq!(found, ["jobs.test.runs-on = ubuntu-latest", "jobs.lint.runs-on = macos-latest"]);
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn select<'p>(&self, path: impl IntoPath<'p>) -> Select<'_> {
        let mut out = Vec::new();
        if let Ok(path) = path.into_path() {
            collect(&self.root, path.segments(), &mut Path::root(), &mut out);
        }
        Select {
            matches: out.into_iter(),
        }
    }

    /// Every element a path matches, to change in place, with their paths,
    /// in document order. The matches never overlap: they are all at the
    /// same depth.
    ///
    /// ```
    /// use forgo_lib_yaml::{Document, Elem};
    ///
    /// let mut doc = Document::parse("\
    /// jobs:
    ///   test:
    ///     runs-on: ubuntu-22.04
    ///   lint:
    ///     runs-on: ubuntu-22.04
    /// ")?;
    /// for (_, runner) in doc.select_mut("jobs.*.runs-on") {
    ///     *runner = Elem::string("ubuntu-24.04");
    /// }
    /// assert_eq!(doc.select("jobs.*.runs-on").filter(|(_, e)| e.as_str() == Some("ubuntu-24.04")).count(), 2);
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn select_mut<'p>(&mut self, path: impl IntoPath<'p>) -> Vec<(Path<'static>, &mut Elem)> {
        let mut out = Vec::new();
        if let Ok(path) = path.into_path() {
            collect_mut(
                self.root_mut(),
                path.segments(),
                &mut Path::root(),
                &mut out,
            );
        }
        out
    }

    /// The element at `path`: `Ok(None)` when a key or index is missing;
    /// an error when a step meets a value that isn't a mapping or
    /// sequence. With a wildcard, the first match.
    pub(crate) fn lookup(&self, path: &Path<'_>) -> Result<Option<&Elem>> {
        if path.has_wildcard() {
            return Ok(self.select(path).next().map(|(_, v)| v));
        }
        let mut e = &self.root;
        for (i, seg) in path.segments().iter().enumerate() {
            let next = match (seg, &e.node) {
                (Seg::Key(k), Node::Map(entries)) => entries
                    .iter()
                    .rev()
                    .find(|(key, _)| key.matches_text(k))
                    .map(|(_, v)| v),
                (Seg::Index(n), Node::Seq(items)) => items.get(*n),
                (Seg::Key(k), other) => {
                    let at: Path<'_> = path.segments()[..i].iter().cloned().collect();
                    return Err(Error::at_path(
                        ErrorKind::Type,
                        &at,
                        format!(
                            "expected a mapping (for the key `{k}`), found {}",
                            a(other.type_name())
                        ),
                    ));
                }
                (Seg::Index(n), other) => {
                    let at: Path<'_> = path.segments()[..i].iter().cloned().collect();
                    return Err(Error::at_path(
                        ErrorKind::Type,
                        &at,
                        format!(
                            "expected a sequence (for index {n}), found {}",
                            a(other.type_name())
                        ),
                    ));
                }
                (Seg::Wildcard, _) => unreachable!("handled above"),
            };
            match next {
                Some(n) => e = n,
                None => return Ok(None),
            }
        }
        Ok(Some(e))
    }
}

/// The text of a mapping key, for paths: its string, or a scalar key's
/// text (`200`, `true`); `None` for other keys.
fn key_text(k: &crate::ast::MapKey) -> Option<String> {
    k.as_str().map(str::to_string)
}

/// Every match of `segs` under `e` (at `at`), in document order.
fn collect<'a>(
    e: &'a Elem,
    segs: &[Seg<'_>],
    at: &mut Path<'static>,
    out: &mut Vec<(Path<'static>, &'a Elem)>,
) {
    let Some((seg, rest)) = segs.split_first() else {
        out.push((at.clone(), e));
        return;
    };
    match (seg, &e.node) {
        (Seg::Key(k), Node::Map(entries)) => {
            if let Some((key, v)) = entries.iter().rev().find(|(key, _)| key.matches_text(k)) {
                at.push(Seg::key(key_text(key).unwrap_or_else(|| k.to_string())));
                collect(v, rest, at, out);
                at.pop();
            }
        }
        (Seg::Index(n), Node::Seq(items)) => {
            if let Some(item) = items.get(*n) {
                at.push(Seg::Index(*n));
                collect(item, rest, at, out);
                at.pop();
            }
        }
        (Seg::Wildcard, Node::Map(entries)) => {
            for (key, v) in entries {
                // Keys that aren't text (collections, aliases) can't be
                // named by a path.
                let Some(k) = key_text(key) else { continue };
                at.push(Seg::key(k));
                collect(v, rest, at, out);
                at.pop();
            }
        }
        (Seg::Wildcard, Node::Seq(items)) => {
            for (n, item) in items.iter().enumerate() {
                at.push(Seg::Index(n));
                collect(item, rest, at, out);
                at.pop();
            }
        }
        _ => {}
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
            if let Some((key, v)) = entries
                .iter_mut()
                .rev()
                .find(|(key, _)| key.matches_text(k))
            {
                at.push(Seg::key(key_text(key).unwrap_or_else(|| k.to_string())));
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

/// The elements a path matches, with their paths: see
/// [`Document::select`].
#[derive(Clone, Debug)]
pub struct Select<'a> {
    matches: std::vec::IntoIter<(Path<'static>, &'a Elem)>,
}

impl<'a> Iterator for Select<'a> {
    type Item = (Path<'static>, &'a Elem);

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

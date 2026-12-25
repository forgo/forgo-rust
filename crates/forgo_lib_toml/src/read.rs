//! Reading a [`Document`] by path: [`Document::get`],
//! [`Document::get_as`], [`Document::contains`] and [`Document::select`].

use crate::doc::{Document, Node, Value};
use crate::error::{Error, ErrorKind, Result};
use crate::path::{IntoPath, Path, Seg};
use crate::typed::{FromValue, a};

impl Document {
    /// The value at `path`, or `None` if nothing is there.
    ///
    /// `path` is a string in the [`Path`] syntax (`"package.version"`,
    /// `"bin[0].name"`), keys as they are (`["package", "version"]`), or a
    /// [`Path`]. A malformed string reads as nothing; [`Document::get_as`]
    /// and [`Path::parse`] say what is wrong with it. With a wildcard, this
    /// is the first match ([`Document::select`] gives them all).
    ///
    /// ```
    /// use forgo_lib_toml::Document;
    ///
    /// let doc = Document::parse("[[bin]]\nname = \"a\"\n[[bin]]\nname = \"b\"\n")?;
    /// assert_eq!(doc.get("bin[1].name").and_then(|v| v.as_str()), Some("b"));
    /// assert_eq!(doc.get("bin").and_then(|v| v.as_array()).map(|a| a.len()), Some(2));
    /// assert!(doc.get("bin[2]").is_none());
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    pub fn get<'p>(&self, path: impl IntoPath<'p>) -> Option<Value<'_>> {
        let path = path.into_path().map_err(crate::Error::from).ok()?;
        self.lookup(&path).ok().flatten()
    }

    /// The value at `path`, read as `T`: a string, number, boolean,
    /// date-time, view, [`Item`](crate::Item), or an `Option`, `Vec` or
    /// map of these (see [`FromValue`]). `Option<T>` reads a missing value
    /// as `None`.
    ///
    /// ```
    /// use forgo_lib_toml::Document;
    ///
    /// let doc = Document::parse("[package]\nname = \"demo\"\nversion = \"0.1.0\"\n")?;
    /// let name: String = doc.get_as("package.name")?;
    /// let publish: Option<bool> = doc.get_as("package.publish")?;
    /// assert_eq!((name.as_str(), publish), ("demo", None));
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - [`ErrorKind::Path`]: `path` is a string that isn't a path.
    /// - [`ErrorKind::NotFound`]: nothing is at `path` (unless `T` is an
    ///   `Option`).
    /// - [`ErrorKind::Type`]: the value isn't a `T` (or is out of its
    ///   range), or a step of `path` meets a value that isn't a table or
    ///   array.
    ///
    /// Every error has the path ([`Error::path`]).
    pub fn get_as<'a, 'p, T: FromValue<'a>>(&'a self, path: impl IntoPath<'p>) -> Result<T> {
        Value::Table(self.root()).get_as(path)
    }

    /// Whether anything is at `path`.
    ///
    /// ```
    /// use forgo_lib_toml::Document;
    ///
    /// let doc = Document::parse("[dependencies]\nserde = \"1\"\n")?;
    /// assert!(doc.contains("dependencies.serde"));
    /// assert!(!doc.contains("dependencies.clap"));
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    pub fn contains<'p>(&self, path: impl IntoPath<'p>) -> bool {
        self.get(path).is_some()
    }

    /// Every value a path matches, with its path, in document order:
    /// `*` steps through every value of a table or item of an array.
    /// Without a wildcard, it matches at most one value. A malformed
    /// string matches nothing.
    ///
    /// ```
    /// use forgo_lib_toml::Document;
    ///
    /// let doc = Document::parse("\
    /// [target.'cfg(unix)'.dependencies]
    /// libc = \"0.2\"
    /// [target.'cfg(windows)'.dependencies]
    /// windows-sys = \"0.59\"
    /// ")?;
    /// let found: Vec<String> = doc
    ///     .select("target.*.dependencies.*")
    ///     .map(|(path, value)| format!("{path} = {value}"))
    ///     .collect();
    /// assert_eq!(found, [
    ///     r#"target."cfg(unix)".dependencies.libc = "0.2""#,
    ///     r#"target."cfg(windows)".dependencies.windows-sys = "0.59""#,
    /// ]);
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    pub fn select<'p>(&self, path: impl IntoPath<'p>) -> Select<'_> {
        Value::Table(self.root()).select(path)
    }

    /// The value at `path`: `Ok(None)` when a key or index is missing; an
    /// error when a step meets a value that isn't a table or array. With a
    /// wildcard, the first match.
    pub(crate) fn lookup(&self, path: &Path<'_>) -> Result<Option<Value<'_>>> {
        walk(Value::Table(self.root()), path)
    }
}

/// Reading under a value, as [`Document`] reads under its root. Paths are
/// relative to the value, and so are the paths in errors.
impl<'a> Value<'a> {
    /// The value at `path` from here, as [`Document::get`] finds it.
    ///
    /// ```
    /// use forgo_lib_toml::Document;
    ///
    /// let doc = Document::parse("[[bin]]\nname = \"a\"\npath = \"src/a.rs\"\n")?;
    /// let bin = doc.get("bin[0]").unwrap();
    /// assert_eq!(bin.get("path").and_then(|v| v.as_str()), Some("src/a.rs"));
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    #[inline]
    pub fn get<'p>(&self, path: impl IntoPath<'p>) -> Option<Value<'a>> {
        let path = path.into_path().map_err(crate::Error::from).ok()?;
        walk(*self, &path).ok().flatten()
    }

    /// The value at `path` from here, read as `T`, as
    /// [`Document::get_as`] reads it.
    ///
    /// ```
    /// use forgo_lib_toml::Document;
    ///
    /// let doc = Document::parse("\
    /// [[bin]]
    /// name = \"server\"
    /// test = false
    ///
    /// [[bin]]
    /// name = \"client\"
    /// ")?;
    /// for (_, bin) in doc.select("bin[*]") {
    ///     let name: &str = bin.get_as("name")?;
    ///     let test: Option<bool> = bin.get_as("test")?;
    ///     println!("{name}: tested {}", test.unwrap_or(true));
    /// }
    /// let err = doc.get("bin[1]").unwrap().get_as::<bool>("test").unwrap_err();
    /// assert_eq!(err.to_string(), "`test`: not set");
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Document::get_as`].
    pub fn get_as<'p, T: FromValue<'a>>(&self, path: impl IntoPath<'p>) -> Result<T> {
        let read = || {
            let path = path.into_path()?;
            match walk(*self, &path)? {
                Some(v) => T::from_value(v).map_err(|e| e.within(&path)),
                None => T::from_missing().ok_or_else(|| not_set(*self, &path)),
            }
        };
        read().map_err(|e| self.locate(e))
    }

    /// Every value `path` matches from here, with its path (from here), as
    /// [`Document::select`] finds them.
    ///
    /// ```
    /// use forgo_lib_toml::Document;
    ///
    /// let doc = Document::parse("[dependencies]\nserde = \"1\"\nanyhow = \"1\"\n")?;
    /// let deps = doc.get("dependencies").unwrap();
    /// let names: Vec<String> = deps.select("*").map(|(path, _)| path.to_string()).collect();
    /// assert_eq!(names, ["serde", "anyhow"]);
    /// # Ok::<(), forgo_lib_toml::Error>(())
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

    /// `e`, an error about the value at its path from here, with where
    /// that value is written and the document's file. (Only tables and
    /// arrays know their document.)
    pub(crate) fn locate(&self, e: Error) -> Error {
        let (doc, node) = match self {
            Value::Table(t) => (t.doc, Node::Table(t.id)),
            Value::Array(a) => (a.doc, Node::Array(a.id)),
            _ => return e,
        };
        doc.tag_from(node, e)
    }
}

/// "not set", with a hint when `path` names a key with dots without
/// quoting it (`dependencies.my.crate` for the key `my.crate`).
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
        if let Ok(Some(Value::Table(t))) = walk(from, &parent)
            && t.contains_key(&key)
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

/// Follow `path` from `from`: the value there (with a wildcard, the first
/// match), `Ok(None)` when a key or index is missing, an error when a step
/// meets a value that isn't a table or array.
fn walk<'a>(from: Value<'a>, path: &Path<'_>) -> Result<Option<Value<'a>>> {
    if path.has_wildcard() {
        return Ok(from.select(path).next().map(|(_, v)| v));
    }
    let mut v = from;
    for (i, seg) in path.segments().iter().enumerate() {
        let next = match (seg, v) {
            (Seg::Key(k), Value::Table(t)) => t.get(k),
            (Seg::Index(n), Value::Array(arr)) => arr.get(*n),
            (Seg::Key(k), other) => {
                let at: Path<'_> = path.segments()[..i].iter().cloned().collect();
                return Err(Error::at_path(
                    ErrorKind::Type,
                    &at,
                    format!(
                        "expected a table (for the key `{k}`), found {}",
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
                        "expected an array (for index {n}), found {}",
                        a(other.type_name())
                    ),
                ));
            }
            (Seg::Wildcard, _) => unreachable!("handled above"),
        };
        match next {
            Some(n) => v = n,
            None => return Ok(None),
        }
    }
    Ok(Some(v))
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
    let mut step = |seg: Seg<'static>, child: Value<'a>, out: &mut Vec<_>| {
        at.push(seg);
        collect(child, rest, at, out);
        at.pop();
    };
    match (seg, v) {
        (Seg::Key(k), Value::Table(t)) => {
            if let Some(child) = t.get(k) {
                step(Seg::key(k.to_string()), child, out);
            }
        }
        (Seg::Index(n), Value::Array(arr)) => {
            if let Some(child) = arr.get(*n) {
                step(Seg::Index(*n), child, out);
            }
        }
        (Seg::Wildcard, Value::Table(t)) => {
            for (k, child) in t.iter() {
                step(Seg::key(k.to_string()), child, out);
            }
        }
        (Seg::Wildcard, Value::Array(arr)) => {
            for (n, child) in arr.iter().enumerate() {
                step(Seg::Index(n), child, out);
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

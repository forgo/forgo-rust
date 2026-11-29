//! Reading a [`Document`] by path: [`Document::get`],
//! [`Document::get_as`], [`Document::contains`] and [`Document::select`].

use crate::doc::{Document, Value};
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
        let path = path.into_path().ok()?;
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
        let mut out = Vec::new();
        if let Ok(path) = path.into_path() {
            collect(
                Value::Table(self.root()),
                path.segments(),
                &mut Path::root(),
                &mut out,
            );
        }
        Select {
            matches: out.into_iter(),
        }
    }

    /// The value at `path`: `Ok(None)` when a key or index is missing; an
    /// error when a step meets a value that isn't a table or array. With a
    /// wildcard, the first match.
    pub(crate) fn lookup(&self, path: &Path<'_>) -> Result<Option<Value<'_>>> {
        if path.has_wildcard() {
            return Ok(self.select(path).next().map(|(_, v)| v));
        }
        let mut v = Value::Table(self.root());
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

//! serde: YAML into Rust types and back (the `serde` feature).
//!
//! - [`from_str`] deserializes straight from the parser's events, without
//!   building a tree, and lends unescaped strings from the text;
//!   [`from_str_all`] does so for every document of a stream.
//! - [`from_document`] and [`from_value`] deserialize what is already
//!   parsed, and lend the document's strings.
//! - [`to_string`] writes a value as YAML; [`to_elem`] builds an [`Elem`].
//!
//! Both readers read as YAML means: aliases expand to the nodes they name
//! (copying at most a million nodes through aliases), `<<` merge keys add
//! their mappings' entries, and plain scalars follow the core schema
//! (`0x1F` is an integer, `~` a null) while any scalar but a null reads
//! into a string as written. An enum is a string (a unit variant), a
//! mapping with one key, or a node tagged with its variant (`!Circle
//! 2.0`). An error says where: ``"`spec.replicas`: invalid type: string
//! "two", expected u32 at line 3, column 13"``.

mod events;
mod ser;
mod tree;
mod view;

use crate::ast::{Document, Elem};
use crate::error::{Error, ErrorKind, Result};
use crate::path::{Path, Seg};
use crate::view::Value;
use serde_core::de::{self, Deserialize, DeserializeOwned};
use serde_core::ser::{self as serde_ser, Serialize};
use std::fmt;

// ---------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------

/// Parse YAML text (one document) and deserialize it as `T`, which may
/// borrow strings without escapes from `text`.
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Deployment {
///     kind: String,
///     spec: Spec,
/// }
///
/// #[derive(Deserialize)]
/// struct Spec {
///     replicas: u32,
///     #[serde(default)]
///     paused: bool,
/// }
///
/// let d: Deployment = forgo_lib_yaml::from_str("kind: Deployment\nspec:\n  replicas: 3\n")?;
/// assert_eq!((d.kind.as_str(), d.spec.replicas, d.spec.paused), ("Deployment", 3, false));
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
///
/// # Errors
///
/// A syntax error; [`ErrorKind::MultipleDocuments`] for text with more
/// than one document; [`ErrorKind::Alias`] for an alias with no anchor
/// before it, inside the node it names, or expanding past a million nodes;
/// or the first value that doesn't fit `T`, with its path ([`Error::path`])
/// and position.
pub fn from_str<'de, T: Deserialize<'de>>(text: &'de str) -> Result<T> {
    let mut src = events::Source::new(text, crate::ParseOptions::default().max_depth);
    if !src.begin()? {
        // No document at all (empty, or only comments): a null.
        return T::deserialize(de::value::UnitDeserializer::<Error>::new());
    }
    let at = src.here();
    let value = T::deserialize(&mut src).map_err(|e| src.locate(e, at))?;
    src.end()?;
    Ok(value)
}

/// Parse YAML text of any number of documents (a [`Stream`](crate::Stream)'s
/// text) and deserialize each as `T`, straight from the parser's events.
/// Documents with no content (a `---` with nothing after it, or only
/// comments, as Helm writes) are skipped, as kubectl skips them; an
/// explicit `null` document is a value.
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Manifest {
///     kind: String,
/// }
///
/// let all: Vec<Manifest> = forgo_lib_yaml::from_str_all("kind: Deployment\n---\nkind: Service\n")?;
/// let kinds: Vec<&str> = all.iter().map(|m| m.kind.as_str()).collect();
/// assert_eq!(kinds, ["Deployment", "Service"]);
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
///
/// # Errors
///
/// As [`from_str`], without [`ErrorKind::MultipleDocuments`].
pub fn from_str_all<'de, T: Deserialize<'de>>(text: &'de str) -> Result<Vec<T>> {
    let mut src = events::Source::new(text, crate::ParseOptions::default().max_depth);
    let mut out = Vec::new();
    while src.begin()? {
        if src.skip_if_empty()? {
            continue;
        }
        let at = src.here();
        out.push(T::deserialize(&mut src).map_err(|e| src.locate(e, at))?);
        src.end_document()?;
    }
    Ok(out)
}

/// Decode bytes (UTF-8, UTF-16 or UTF-32, as [`Document::from_slice`])
/// and deserialize them as `T`.
///
/// # Errors
///
/// [`ErrorKind::Encoding`], and as [`from_str`].
pub fn from_slice<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let text = crate::syntax::input::decode(bytes)?;
    from_str(&text)
}

/// Deserialize a parsed document as `T`, which may borrow strings from it.
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Job<'a> {
///     #[serde(rename = "runs-on")]
///     runs_on: &'a str,
/// }
///
/// let doc = forgo_lib_yaml::Document::parse("runs-on: ubuntu-24.04\n")?;
/// let job: Job = forgo_lib_yaml::from_document(&doc)?;
/// assert_eq!(job.runs_on, "ubuntu-24.04");
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
///
/// # Errors
///
/// The first value that doesn't fit `T`, with its path and position, and
/// the document's file if it was read from one; [`ErrorKind::Alias`] as
/// for [`from_str`].
pub fn from_document<'de, T: Deserialize<'de>>(doc: &'de Document) -> Result<T> {
    from_value(doc.root()).map_err(|e| doc.tag(e))
}

/// Deserialize one value of a document as `T`.
///
/// ```
/// let doc = forgo_lib_yaml::Document::parse("spec:\n  ports: [80, 443]\n")?;
/// let ports: Vec<u16> = forgo_lib_yaml::from_value(doc.get("spec.ports").unwrap())?;
/// assert_eq!(ports, [80, 443]);
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
///
/// # Errors
///
/// As [`from_document`], with paths from `value`.
pub fn from_value<'de, T: Deserialize<'de>>(value: Value<'de>) -> Result<T> {
    view::from_value(value)
}

/// Serialize `value` as YAML: a document in the emitter's layout. Floats
/// are written so they read back as the same float (`1.0`, `.inf`), and a
/// string is quoted only when it would read back as something else
/// (`"1.10"`, `"true"`).
///
/// ```
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct Service {
///     image: &'static str,
///     replicas: u32,
///     version: &'static str,
///     ports: Vec<u16>,
/// }
///
/// let s = Service { image: "nginx:1.27", replicas: 3, version: "1.10", ports: vec![80, 443] };
/// assert_eq!(
///     forgo_lib_yaml::to_string(&s)?,
///     "image: nginx:1.27\nreplicas: 3\nversion: \"1.10\"\nports:\n  - 80\n  - 443\n"
/// );
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
///
/// # Errors
///
/// Any error of `value`'s `Serialize` implementation.
pub fn to_string<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    Ok(Document::new(to_elem(value)?).to_string())
}

/// Serialize `value` as an [`Elem`].
///
/// # Errors
///
/// As [`to_string`].
pub fn to_elem<T: Serialize + ?Sized>(value: &T) -> Result<Elem> {
    value.serialize(ser::ElemSer)
}

// ---------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------

impl de::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Error::custom(msg)
    }

    fn invalid_type(unexp: de::Unexpected<'_>, exp: &dyn de::Expected) -> Self {
        Error::new(
            ErrorKind::Type,
            format!("invalid type: {unexp}, expected {exp}"),
        )
    }

    fn invalid_value(unexp: de::Unexpected<'_>, exp: &dyn de::Expected) -> Self {
        Error::new(
            ErrorKind::Type,
            format!("invalid value: {unexp}, expected {exp}"),
        )
    }

    fn invalid_length(len: usize, exp: &dyn de::Expected) -> Self {
        Error::new(
            ErrorKind::Type,
            format!("invalid length {len}, expected {exp}"),
        )
    }

    fn missing_field(field: &'static str) -> Self {
        Error::new(ErrorKind::NotFound, format!("missing field `{field}`"))
    }

    fn duplicate_field(field: &'static str) -> Self {
        Error::new(ErrorKind::Duplicate, format!("duplicate field `{field}`"))
    }
}

impl serde_ser::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Error::custom(msg)
    }
}

/// An error under the step `seg`.
fn under(seg: Seg<'_>) -> impl FnOnce(Error) -> Error + '_ {
    move |e| e.within(&Path::from(vec![seg]))
}

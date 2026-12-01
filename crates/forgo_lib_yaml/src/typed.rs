//! [`FromValue`]: reading a value as a Rust type, for
//! [`Document::get_as`](crate::Document::get_as).

use crate::ast::{Elem, Node, Scalar};
use crate::error::{Error, ErrorKind, Result};
use crate::path::{Path, Seg};
use crate::text::Text;
use crate::view::{Map, Seq, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;

/// A type a value can be read as, with
/// [`Document::get_as`](crate::Document::get_as).
///
/// Implemented for strings (`&str`, borrowed from the document; `String`;
/// `Cow<str>`; [`Text`], which shares the document's text), `bool`, every
/// integer type (range-checked), `f64` and `f32`, the views ([`Value`],
/// [`Map`], [`Seq`]), the tree's own types ([`Elem`] and [`Node`], borrowed
/// or cloned, as written: aliases inside them stay aliases), and `Option`,
/// `Vec`, `BTreeMap` and `HashMap` of these.
///
/// - A string reads any plain scalar as the text it was written as
///   (`version: 1.10` is `"1.10"`, `on: true` is `"true"`), and quoted and
///   block scalars as their value; a null isn't a string.
/// - Numbers read the core schema's integers and floats (`0x1F`, `1e3`,
///   `.inf`); an integer reads as a float too.
/// - `Option<T>` reads a missing value or a null as `None`; every other
///   type makes a missing value an error.
/// - Aliases read as the nodes they name, and a mapping's `<<` merge keys
///   add their mappings' entries, as [`Value`] reads them.
///
/// ```
/// use forgo_lib_yaml::Document;
/// use std::collections::BTreeMap;
///
/// let doc = Document::parse("\
/// name: demo
/// version: 1.10
/// labels:
///   app: web
///   tier: backend
/// ports: [80, 443]
/// ")?;
/// let version: &str = doc.get_as("version")?;
/// let labels: BTreeMap<String, String> = doc.get_as("labels")?;
/// let ports: Vec<u16> = doc.get_as("ports")?;
/// assert_eq!((version, labels["app"].as_str(), ports), ("1.10", "web", vec![80, 443]));
///
/// let err = doc.get_as::<u16>("name").unwrap_err();
/// assert_eq!(err.to_string(), "`name`: expected an integer, found a string at line 1, column 7");
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
pub trait FromValue<'a>: Sized {
    /// Reads `value` as this type.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Type`] when the value is of another type, or out of
    /// this type's range.
    fn from_value(value: Value<'a>) -> Result<Self>;

    /// What a missing value reads as: `None` (so it's an error), except
    /// for `Option`.
    fn from_missing() -> Option<Self> {
        None
    }

    /// Whether reading copies a collection's contents, aliases expanded
    /// (`Vec`, maps): [`Document::get_as`](crate::Document::get_as) then
    /// checks first that the copy has a bounded size. Views and the
    /// tree's own types copy no alias.
    #[doc(hidden)]
    const COPIES: bool = false;
}

/// "a string", "an integer"...
pub(crate) fn a(type_name: &str) -> String {
    match type_name {
        "integer" | "alias" => format!("an {type_name}"),
        other => format!("a {other}"),
    }
}

fn expected(what: &str, found: Value<'_>) -> Error {
    Error::new(
        ErrorKind::Type,
        format!("expected {what}, found {}", a(found.type_name())),
    )
}

/// The text of a scalar, as [`FromValue`] for strings reads it.
pub(crate) fn text(e: &Elem) -> Option<&str> {
    match &e.node {
        Node::Scalar(Scalar::Str(s)) => Some(s),
        Node::Scalar(Scalar::Num { text }) => Some(text),
        Node::Scalar(Scalar::Bool(b)) => {
            Some(
                e.meta
                    .spelling()
                    .unwrap_or(if *b { "true" } else { "false" }),
            )
        }
        _ => None,
    }
}

impl<'a> FromValue<'a> for Value<'a> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        Ok(value)
    }
}

impl<'a> FromValue<'a> for Map<'a> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_map().ok_or_else(|| expected("a mapping", value))
    }
}

impl<'a> FromValue<'a> for Seq<'a> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_seq().ok_or_else(|| expected("a sequence", value))
    }
}

impl<'a> FromValue<'a> for &'a Elem {
    fn from_value(value: Value<'a>) -> Result<Self> {
        Ok(value.elem())
    }
}

impl<'a> FromValue<'a> for &'a Node {
    fn from_value(value: Value<'a>) -> Result<Self> {
        Ok(value.node())
    }
}

impl<'a> FromValue<'a> for Elem {
    fn from_value(value: Value<'a>) -> Result<Self> {
        Ok(value.elem().clone())
    }
}

impl<'a> FromValue<'a> for Node {
    fn from_value(value: Value<'a>) -> Result<Self> {
        Ok(value.node().clone())
    }
}

impl<'a> FromValue<'a> for &'a str {
    fn from_value(value: Value<'a>) -> Result<Self> {
        text(value.elem()).ok_or_else(|| expected("a string", value))
    }
}

impl<'a> FromValue<'a> for String {
    fn from_value(value: Value<'a>) -> Result<Self> {
        <&str>::from_value(value).map(str::to_string)
    }
}

impl<'a> FromValue<'a> for Cow<'a, str> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        <&str>::from_value(value).map(Cow::Borrowed)
    }
}

impl<'a> FromValue<'a> for Text {
    /// As `&str` reads it, sharing the document's text instead of copying
    /// it.
    fn from_value(value: Value<'a>) -> Result<Self> {
        match &value.elem().node {
            Node::Scalar(Scalar::Str(s) | Scalar::Num { text: s }) => Ok(s.clone()),
            _ => <&str>::from_value(value).map(Text::from),
        }
    }
}

impl<'a> FromValue<'a> for bool {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_bool().ok_or_else(|| expected("a boolean", value))
    }
}

macro_rules! integers {
    ($($t:ty),*) => {$(
        impl<'a> FromValue<'a> for $t {
            fn from_value(value: Value<'a>) -> Result<Self> {
                let Node::Scalar(Scalar::Num { text }) = value.node() else {
                    return Err(expected("an integer", value));
                };
                if !crate::schema::is_int(text) {
                    return Err(expected("an integer", value));
                }
                let n = match crate::schema::int_value(text) {
                    Some(i) => <$t>::try_from(i).ok(),
                    // Past `i128`: only a `u128` can hold it.
                    None => crate::schema::uint_value(text).and_then(|u| <$t>::try_from(u).ok()),
                };
                n.ok_or_else(|| {
                    Error::new(
                        ErrorKind::Type,
                        format!(
                            "{text} is out of range for {} (from {} to {})",
                            stringify!($t),
                            <$t>::MIN,
                            <$t>::MAX
                        ),
                    )
                })
            }
        }
    )*};
}

integers!(
    i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
);

impl<'a> FromValue<'a> for f64 {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_f64().ok_or_else(|| expected("a float", value))
    }
}

impl<'a> FromValue<'a> for f32 {
    fn from_value(value: Value<'a>) -> Result<Self> {
        f64::from_value(value).map(|f| f as f32)
    }
}

impl<'a, T: FromValue<'a>> FromValue<'a> for Option<T> {
    const COPIES: bool = T::COPIES;

    fn from_value(value: Value<'a>) -> Result<Self> {
        if value.is_null() {
            return Ok(None);
        }
        T::from_value(value).map(Some)
    }

    fn from_missing() -> Option<Self> {
        Some(None)
    }
}

impl<'a, T: FromValue<'a>> FromValue<'a> for Vec<T> {
    const COPIES: bool = true;

    fn from_value(value: Value<'a>) -> Result<Self> {
        let Some(items) = value.as_seq() else {
            return Err(expected("a sequence", value));
        };
        items
            .iter()
            .enumerate()
            .map(|(i, v)| T::from_value(v).map_err(|e| e.within(&Path::from(vec![Seg::Index(i)]))))
            .collect()
    }
}

fn entries<'a, T: FromValue<'a>>(value: Value<'a>) -> Result<Vec<(String, T)>> {
    let Some(map) = value.as_map() else {
        return Err(expected("a mapping", value));
    };
    map.iter()
        .map(|(k, v)| {
            let key = k.as_str().ok_or_else(|| {
                Error::new(
                    ErrorKind::Type,
                    "expected text keys, found a key that isn't a scalar",
                )
            })?;
            match T::from_value(v) {
                Ok(t) => Ok((key.to_string(), t)),
                Err(e) => Err(e.within(&Path::from(vec![Seg::key(key)]))),
            }
        })
        .collect()
}

impl<'a, T: FromValue<'a>> FromValue<'a> for BTreeMap<String, T> {
    const COPIES: bool = true;

    fn from_value(value: Value<'a>) -> Result<Self> {
        entries(value).map(|v| v.into_iter().collect())
    }
}

impl<'a, T: FromValue<'a>, S: BuildHasher + Default> FromValue<'a> for HashMap<String, T, S> {
    const COPIES: bool = true;

    fn from_value(value: Value<'a>) -> Result<Self> {
        entries(value).map(|v| v.into_iter().collect())
    }
}

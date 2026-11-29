//! [`FromValue`]: reading an element as a Rust type, for
//! [`Document::get_as`](crate::Document::get_as).

use crate::ast::{Elem, Node, Scalar};
use crate::error::{Error, ErrorKind, Result};
use crate::path::{Path, Seg};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;

/// A type an element can be read as, with
/// [`Document::get_as`](crate::Document::get_as).
///
/// Implemented for strings (`&str`, borrowed from the document; `String`;
/// `Cow<str>`), `bool`, every integer type (range-checked), `f64` and
/// `f32`, the tree's own types ([`Elem`] and [`Node`], borrowed or
/// cloned), and `Option`, `Vec`, `BTreeMap` and `HashMap` of these.
///
/// - A string reads any plain scalar as the text it was written as
///   (`version: 1.10` is `"1.10"`, `on: true` is `"true"`), and quoted and
///   block scalars as their value; a null isn't a string.
/// - Numbers read the core schema's integers and floats (`0x1F`, `1e3`,
///   `.inf`); an integer reads as a float too.
/// - `Option<T>` reads a missing value or a null as `None`; every other
///   type makes a missing value an error.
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
/// assert_eq!(err.to_string(), "`name`: expected an integer, found a string");
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
pub trait FromValue<'a>: Sized {
    /// Reads `elem` as this type.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Type`] when the element is of another type, or out of
    /// this type's range.
    fn from_value(elem: &'a Elem) -> Result<Self>;

    /// What a missing value reads as: `None` (so it's an error), except
    /// for `Option`.
    fn from_missing() -> Option<Self> {
        None
    }
}

/// "a string", "an integer"...
pub(crate) fn a(type_name: &str) -> String {
    match type_name {
        "integer" | "alias" => format!("an {type_name}"),
        other => format!("a {other}"),
    }
}

fn expected(what: &str, found: &Elem) -> Error {
    Error::new(
        ErrorKind::Type,
        format!("expected {what}, found {}", a(found.node.type_name())),
    )
}

/// The text of a scalar, as [`FromValue`] for strings reads it.
fn text(e: &Elem) -> Option<&str> {
    match &e.node {
        Node::Scalar(Scalar::Str(s)) => Some(s),
        Node::Scalar(Scalar::Num { text }) => Some(text),
        Node::Scalar(Scalar::Bool(b)) => {
            Some(
                e.meta
                    .spelling
                    .as_deref()
                    .unwrap_or(if *b { "true" } else { "false" }),
            )
        }
        _ => None,
    }
}

impl<'a> FromValue<'a> for &'a Elem {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        Ok(elem)
    }
}

impl<'a> FromValue<'a> for &'a Node {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        Ok(&elem.node)
    }
}

impl<'a> FromValue<'a> for Elem {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        Ok(elem.clone())
    }
}

impl<'a> FromValue<'a> for Node {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        Ok(elem.node.clone())
    }
}

impl<'a> FromValue<'a> for &'a str {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        text(elem).ok_or_else(|| expected("a string", elem))
    }
}

impl<'a> FromValue<'a> for String {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        <&str>::from_value(elem).map(str::to_string)
    }
}

impl<'a> FromValue<'a> for Cow<'a, str> {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        <&str>::from_value(elem).map(Cow::Borrowed)
    }
}

impl<'a> FromValue<'a> for bool {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        elem.node
            .as_bool()
            .ok_or_else(|| expected("a boolean", elem))
    }
}

macro_rules! integers {
    ($($t:ty),*) => {$(
        impl<'a> FromValue<'a> for $t {
            fn from_value(elem: &'a Elem) -> Result<Self> {
                let Node::Scalar(Scalar::Num { text }) = &elem.node else {
                    return Err(expected("an integer", elem));
                };
                if !crate::schema::is_int(text) {
                    return Err(expected("an integer", elem));
                }
                let value = match crate::schema::int_value(text) {
                    Some(i) => <$t>::try_from(i).ok(),
                    // Past `i128`: only a `u128` can hold it.
                    None => crate::schema::uint_value(text).and_then(|u| <$t>::try_from(u).ok()),
                };
                value.ok_or_else(|| {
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
    fn from_value(elem: &'a Elem) -> Result<Self> {
        elem.node.as_f64().ok_or_else(|| expected("a float", elem))
    }
}

impl<'a> FromValue<'a> for f32 {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        f64::from_value(elem).map(|f| f as f32)
    }
}

impl<'a, T: FromValue<'a>> FromValue<'a> for Option<T> {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        if matches!(elem.node, Node::Scalar(Scalar::Null)) {
            return Ok(None);
        }
        T::from_value(elem).map(Some)
    }

    fn from_missing() -> Option<Self> {
        Some(None)
    }
}

impl<'a, T: FromValue<'a>> FromValue<'a> for Vec<T> {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        let Node::Seq(items) = &elem.node else {
            return Err(expected("a sequence", elem));
        };
        items
            .iter()
            .enumerate()
            .map(|(i, v)| T::from_value(v).map_err(|e| e.within(&Path::from(vec![Seg::Index(i)]))))
            .collect()
    }
}

fn entries<'a, T: FromValue<'a>>(elem: &'a Elem) -> Result<Vec<(String, T)>> {
    let Node::Map(entries) = &elem.node else {
        return Err(expected("a mapping", elem));
    };
    entries
        .iter()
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
    fn from_value(elem: &'a Elem) -> Result<Self> {
        entries(elem).map(|v| v.into_iter().collect())
    }
}

impl<'a, T: FromValue<'a>, S: BuildHasher + Default> FromValue<'a> for HashMap<String, T, S> {
    fn from_value(elem: &'a Elem) -> Result<Self> {
        entries(elem).map(|v| v.into_iter().collect())
    }
}

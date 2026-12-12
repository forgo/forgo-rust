//! [`FromValue`]: reading a value as a Rust type, for
//! [`Document::get_as`](crate::Document::get_as).

use crate::doc::{Array, Number, Object, Value, expected};
use crate::error::{Error, ErrorKind, Result};
use crate::path::{Path, Seg};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;

/// A type a value can be read as, with
/// [`Document::get_as`](crate::Document::get_as).
///
/// Implemented for strings (`&str`, borrowed from the document; `String`;
/// `Cow<str>`), `bool`, every integer type (range-checked: a number with
/// a fraction or exponent isn't an integer), `f64` and `f32`, the views
/// ([`Value`], [`Object`], [`Array`], [`Number`]), and `Option`, `Vec`,
/// `BTreeMap` and `HashMap` of these. `Option<T>` reads a missing value,
/// or `null`, as `None`; every other type makes them errors.
///
/// ```
/// use forgo_lib_json::Document;
/// use std::collections::BTreeMap;
///
/// let doc = Document::parse(r#"{
///   "name": "demo",
///   "scripts": {"build": "tsc", "test": "vitest"},
///   "workspaces": null
/// }"#)?;
/// let name: &str = doc.get_as("name")?;
/// let workspaces: Option<Vec<String>> = doc.get_as("workspaces")?;
/// let scripts: BTreeMap<String, String> = doc.get_as("scripts")?;
/// assert_eq!((name, workspaces), ("demo", None));
/// assert_eq!(scripts["build"], "tsc");
///
/// let err = doc.get_as::<u32>("name").unwrap_err();
/// assert_eq!(err.to_string(), "`name`: expected an integer, found a string at line 2, column 11");
/// # Ok::<(), forgo_lib_json::Error>(())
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
}

/// "a string", "an integer"...
pub(crate) fn a(type_name: &str) -> String {
    match type_name {
        "integer" | "array" | "object" => format!("an {type_name}"),
        other => format!("a {other}"),
    }
}

impl<'a> FromValue<'a> for Value<'a> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        Ok(value)
    }
}

impl<'a> FromValue<'a> for &'a str {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_str().ok_or_else(|| expected("a string", &value))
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

impl<'a> FromValue<'a> for bool {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_bool().ok_or_else(|| expected("a boolean", &value))
    }
}

impl<'a> FromValue<'a> for Number<'a> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value
            .as_number()
            .ok_or_else(|| expected("a number", &value))
    }
}

macro_rules! integers {
    ($($t:ty),*) => {$(
        impl<'a> FromValue<'a> for $t {
            fn from_value(value: Value<'a>) -> Result<Self> {
                let n = match value {
                    Value::Number(n) if n.is_integer() => n,
                    Value::Number(n) => {
                        return Err(Error::new(
                            ErrorKind::Type,
                            format!("expected an integer, found {n}"),
                        ));
                    }
                    _ => return Err(expected("an integer", &value)),
                };
                n.as_str().parse::<$t>().map_err(|_| {
                    Error::new(
                        ErrorKind::Type,
                        format!(
                            "{n} is out of range for {} (from {} to {})",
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
        value.as_f64().ok_or_else(|| expected("a number", &value))
    }
}

impl<'a> FromValue<'a> for f32 {
    fn from_value(value: Value<'a>) -> Result<Self> {
        let n = Number::from_value(value)?;
        // Parsed as an `f32` directly: rounding through an `f64` first can
        // round twice.
        Ok(n.as_str().parse().unwrap_or(f32::NAN))
    }
}

impl<'a> FromValue<'a> for Object<'a> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value
            .as_object()
            .ok_or_else(|| expected("an object", &value))
    }
}

impl<'a> FromValue<'a> for Array<'a> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_array().ok_or_else(|| expected("an array", &value))
    }
}

/// `None` for `null` (and, at a path, for a missing value).
impl<'a, T: FromValue<'a>> FromValue<'a> for Option<T> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        match value {
            Value::Null => Ok(None),
            v => T::from_value(v).map(Some),
        }
    }

    fn from_missing() -> Option<Self> {
        Some(None)
    }
}

impl<'a, T: FromValue<'a>> FromValue<'a> for Vec<T> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        let array = Array::from_value(value)?;
        array
            .iter()
            .enumerate()
            .map(|(i, v)| T::from_value(v).map_err(|e| e.within(&Path::from(vec![Seg::Index(i)]))))
            .collect()
    }
}

impl<'a, T: FromValue<'a>> FromValue<'a> for BTreeMap<String, T> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        let object = Object::from_value(value)?;
        object
            .iter()
            .map(|(k, v)| match T::from_value(v) {
                Ok(t) => Ok((k.to_string(), t)),
                Err(e) => Err(e.within(&Path::from(vec![Seg::key(k)]))),
            })
            .collect()
    }
}

impl<'a, T: FromValue<'a>, S: BuildHasher + Default> FromValue<'a> for HashMap<String, T, S> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        let object = Object::from_value(value)?;
        object
            .iter()
            .map(|(k, v)| match T::from_value(v) {
                Ok(t) => Ok((k.to_string(), t)),
                Err(e) => Err(e.within(&Path::from(vec![Seg::key(k)]))),
            })
            .collect()
    }
}

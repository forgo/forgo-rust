//! [`FromValue`]: reading a value as a Rust type, for
//! [`Document::get_as`](crate::Document::get_as).

use crate::datetime::Datetime;
use crate::doc::{Array, Table, Value};
use crate::error::{Error, ErrorKind, Result};
use crate::item::Item;
use crate::path::{Path, Seg};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;

/// A type a value can be read as, with
/// [`Document::get_as`](crate::Document::get_as).
///
/// Implemented for strings (`&str`, borrowed from the document; `String`
/// and `Cow<str>`, which also read a date-time as its RFC 3339 text, as
/// serde does), `bool`, every integer type (range-checked), `f64` and
/// `f32` (an integer reads as a float when it fits exactly), [`Datetime`],
/// the views ([`Value`], [`Table`], [`Array`]), [`Item`], and `Option`,
/// `Vec`, `BTreeMap` and `HashMap` of these. `Option<T>` reads a missing
/// value as `None`; every other type makes it an error.
///
/// ```
/// use forgo_lib_toml::Document;
/// use std::collections::BTreeMap;
///
/// let doc = Document::parse("\
/// [package]
/// name = \"demo\"
/// rust-version = 1.88
/// [features]
/// default = [\"std\"]
/// std = []
/// ")?;
/// let name: &str = doc.get_as("package.name")?;
/// let edition: Option<String> = doc.get_as("package.edition")?;
/// let features: BTreeMap<String, Vec<String>> = doc.get_as("features")?;
/// assert_eq!((name, edition), ("demo", None));
/// assert_eq!(features["default"], ["std"]);
///
/// let err = doc.get_as::<u32>("package.name").unwrap_err();
/// assert_eq!(err.to_string(), "`package.name`: expected an integer, found a string at line 2, column 8");
/// # Ok::<(), forgo_lib_toml::Error>(())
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
        "integer" | "array" => format!("an {type_name}"),
        "datetime" => "a date-time".into(),
        other => format!("a {other}"),
    }
}

fn expected(what: &str, found: &Value<'_>) -> Error {
    Error::new(
        ErrorKind::Type,
        format!("expected {what}, found {}", a(found.type_name())),
    )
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

/// A string, or a date-time's text (RFC 3339, as serde reads it into a
/// `String`).
impl<'a> FromValue<'a> for String {
    fn from_value(value: Value<'a>) -> Result<Self> {
        match value {
            Value::Datetime(d) => Ok(d.to_string()),
            _ => <&str>::from_value(value).map(str::to_string),
        }
    }
}

/// A string (borrowed), or a date-time's text (owned).
impl<'a> FromValue<'a> for Cow<'a, str> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        match value {
            Value::Datetime(d) => Ok(Cow::Owned(d.to_string())),
            _ => <&str>::from_value(value).map(Cow::Borrowed),
        }
    }
}

impl<'a> FromValue<'a> for bool {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_bool().ok_or_else(|| expected("a boolean", &value))
    }
}

macro_rules! integers {
    ($($t:ty),*) => {$(
        impl<'a> FromValue<'a> for $t {
            fn from_value(value: Value<'a>) -> Result<Self> {
                let Value::Integer(i) = value else {
                    return Err(expected("an integer", &value));
                };
                <$t>::try_from(i).map_err(|_| {
                    Error::new(
                        ErrorKind::Type,
                        format!(
                            "{i} is out of range for {} (from {} to {})",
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
        value.as_f64().ok_or_else(|| expected("a float", &value))
    }
}

impl<'a> FromValue<'a> for f32 {
    fn from_value(value: Value<'a>) -> Result<Self> {
        f64::from_value(value).map(|f| f as f32)
    }
}

impl<'a> FromValue<'a> for Datetime {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value
            .as_datetime()
            .ok_or_else(|| expected("a date-time", &value))
    }
}

impl<'a> FromValue<'a> for Table<'a> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_table().ok_or_else(|| expected("a table", &value))
    }
}

impl<'a> FromValue<'a> for Array<'a> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        value.as_array().ok_or_else(|| expected("an array", &value))
    }
}

impl<'a> FromValue<'a> for Item {
    fn from_value(value: Value<'a>) -> Result<Self> {
        Ok(value.to_item())
    }
}

impl<'a, T: FromValue<'a>> FromValue<'a> for Option<T> {
    fn from_value(value: Value<'a>) -> Result<Self> {
        T::from_value(value).map(Some)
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
        let table = Table::from_value(value)?;
        table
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
        let table = Table::from_value(value)?;
        table
            .iter()
            .map(|(k, v)| match T::from_value(v) {
                Ok(t) => Ok((k.to_string(), t)),
                Err(e) => Err(e.within(&Path::from(vec![Seg::key(k)]))),
            })
            .collect()
    }
}

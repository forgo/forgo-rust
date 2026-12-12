//! [`Item`]: a JSON value built in code, to write out or to put into a
//! document; and [`NumberBuf`], an owned number.

use crate::doc::{Document, Number, Value};
use crate::error::{Error, ErrorKind, Result};
use crate::write::{Layout, Tree, write};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

/// A JSON value built in code: to write out (`to_string()`, or `{:#}`
/// for pretty), or to put into a document with [`Document::set`] and
/// [`Document::edit_array`].
///
/// Most Rust values convert with `.into()`: strings, numbers, booleans,
/// `Option` (`None` is `null`), `Vec`s and arrays of these, `BTreeMap`s
/// with string keys, and a document's [`Value`]s. An object keeps its
/// members in the order given.
///
/// ```
/// use forgo_lib_json::Item;
///
/// let item = Item::object([
///     ("name", "demo".into()),
///     ("version", Item::from("0.1.0")),
///     ("keywords", vec!["json", "parser"].into()),
///     ("private", true.into()),
///     ("license", None::<&str>.into()),
/// ]);
/// assert_eq!(
///     item.to_string(),
///     r#"{"name":"demo","version":"0.1.0","keywords":["json","parser"],"private":true,"license":null}"#
/// );
/// assert_eq!(format!("{:#}", Item::array([1, 2])), "[\n  1,\n  2\n]");
/// ```
///
/// `==` compares as [`Value`]'s does: numbers by value, objects by their
/// keys and values in any order.
#[derive(Clone, Debug)]
pub enum Item {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number.
    Number(NumberBuf),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Item>),
    /// An object: its members in order. A key may repeat; the last one is
    /// the one read.
    Object(Vec<(String, Item)>),
}

impl Item {
    /// An object of these members, in this order.
    pub fn object<K: Into<String>>(members: impl IntoIterator<Item = (K, Item)>) -> Item {
        Item::Object(members.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    /// An array of these items.
    pub fn array<T: Into<Item>>(items: impl IntoIterator<Item = T>) -> Item {
        Item::Array(items.into_iter().map(Into::into).collect())
    }

    /// `null`, `boolean`, `number`, `string`, `array` or `object`.
    pub fn type_name(&self) -> &'static str {
        match self {
            Item::Null => "null",
            Item::Bool(_) => "boolean",
            Item::Number(_) => "number",
            Item::String(_) => "string",
            Item::Array(_) => "array",
            Item::Object(_) => "object",
        }
    }

    /// Whether this is `null`.
    pub fn is_null(&self) -> bool {
        matches!(self, Item::Null)
    }

    /// The boolean, if this is one.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Item::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The string, if this is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Item::String(s) => Some(s),
            _ => None,
        }
    }

    /// The number, if this is one.
    pub fn as_number(&self) -> Option<Number<'_>> {
        match self {
            Item::Number(n) => Some(n.as_number()),
            _ => None,
        }
    }

    /// The number as an `i64`, if it is an integer that fits.
    pub fn as_i64(&self) -> Option<i64> {
        self.as_number()?.as_i64()
    }

    /// The number as a `u64`, if it is an integer that fits.
    pub fn as_u64(&self) -> Option<u64> {
        self.as_number()?.as_u64()
    }

    /// The number as an `f64` (the nearest one).
    pub fn as_f64(&self) -> Option<f64> {
        self.as_number().map(|n| n.as_f64())
    }

    /// The items, if this is an array.
    pub fn as_array(&self) -> Option<&[Item]> {
        match self {
            Item::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The members, if this is an object.
    pub fn as_object(&self) -> Option<&[(String, Item)]> {
        match self {
            Item::Object(o) => Some(o),
            _ => None,
        }
    }

    /// The value of `key` (the last member with it), if this is an
    /// object.
    pub fn get(&self, key: &str) -> Option<&Item> {
        self.as_object()?
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// Exactly the same JSON: numbers written the same way, members in
    /// the same order.
    pub(crate) fn same(&self, other: &Item) -> bool {
        match (self, other) {
            (Item::Number(a), Item::Number(b)) => a.0 == b.0,
            (Item::Array(a), Item::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same(y))
            }
            (Item::Object(a), Item::Object(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|((k, x), (l, y))| k == l && x.same(y))
            }
            (Item::Null, Item::Null) => true,
            (Item::Bool(a), Item::Bool(b)) => a == b,
            (Item::String(a), Item::String(b)) => a == b,
            _ => false,
        }
    }
}

impl PartialEq for Item {
    fn eq(&self, other: &Item) -> bool {
        match (self, other) {
            (Item::Null, Item::Null) => true,
            (Item::Bool(a), Item::Bool(b)) => a == b,
            (Item::Number(a), Item::Number(b)) => a == b,
            (Item::String(a), Item::String(b)) => a == b,
            (Item::Array(a), Item::Array(b)) => a == b,
            (Item::Object(a), Item::Object(b)) => {
                fn last<'o>(o: &'o [(String, Item)], k: &str) -> Option<&'o Item> {
                    o.iter().rev().find(|(key, _)| key == k).map(|(_, v)| v)
                }
                let distinct = |o: &[(String, Item)]| {
                    o.iter()
                        .enumerate()
                        .filter(|(i, (k, _))| !o[i + 1..].iter().any(|(l, _)| l == k))
                        .count()
                };
                distinct(a) == distinct(b) && a.iter().all(|(k, _)| last(a, k) == last(b, k))
            }
            _ => false,
        }
    }
}

impl fmt::Display for Item {
    /// The item as compact JSON; with `{:#}`, pretty, indented by two
    /// spaces.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let layout = if f.alternate() {
            Layout::PRETTY
        } else {
            Layout::COMPACT
        };
        let mut out = String::new();
        write(Tree::Item(self), &mut out, &layout);
        f.write_str(&out)
    }
}

impl Default for Item {
    /// `null`.
    fn default() -> Item {
        Item::Null
    }
}

impl From<bool> for Item {
    fn from(b: bool) -> Item {
        Item::Bool(b)
    }
}

impl From<&str> for Item {
    fn from(s: &str) -> Item {
        Item::String(s.to_string())
    }
}

impl From<&String> for Item {
    fn from(s: &String) -> Item {
        Item::String(s.clone())
    }
}

impl From<String> for Item {
    fn from(s: String) -> Item {
        Item::String(s)
    }
}

impl From<Cow<'_, str>> for Item {
    fn from(s: Cow<'_, str>) -> Item {
        Item::String(s.into_owned())
    }
}

impl From<NumberBuf> for Item {
    fn from(n: NumberBuf) -> Item {
        Item::Number(n)
    }
}

impl From<Number<'_>> for Item {
    fn from(n: Number<'_>) -> Item {
        Item::Number(NumberBuf(n.as_str().to_string()))
    }
}

macro_rules! integers {
    ($write:ident, $wide:ty: $($t:ty),*) => {$(
        impl From<$t> for NumberBuf {
            fn from(n: $t) -> NumberBuf {
                let mut text = String::new();
                crate::write::$write(n as $wide, &mut text);
                NumberBuf(text)
            }
        }

        impl From<$t> for Item {
            fn from(n: $t) -> Item {
                Item::Number(n.into())
            }
        }
    )*};
}

integers!(signed, i128: i8, i16, i32, i64, i128, isize);
integers!(unsigned, u128: u8, u16, u32, u64, u128, usize);

impl From<f64> for Item {
    /// The number; `null` for NaN and the infinities, which JSON can't
    /// write.
    fn from(x: f64) -> Item {
        NumberBuf::from_f64(x).map_or(Item::Null, Item::Number)
    }
}

impl From<f32> for Item {
    /// The number; `null` for NaN and the infinities, which JSON can't
    /// write.
    fn from(x: f32) -> Item {
        NumberBuf::from_f32(x).map_or(Item::Null, Item::Number)
    }
}

impl<T: Into<Item>> From<Option<T>> for Item {
    /// The value, or `null` for `None`.
    fn from(v: Option<T>) -> Item {
        v.map_or(Item::Null, Into::into)
    }
}

impl<T: Into<Item>> From<Vec<T>> for Item {
    fn from(v: Vec<T>) -> Item {
        Item::array(v)
    }
}

impl<T: Into<Item> + Clone> From<&[T]> for Item {
    fn from(v: &[T]) -> Item {
        Item::array(v.iter().cloned())
    }
}

impl<T: Into<Item>, const N: usize> From<[T; N]> for Item {
    fn from(v: [T; N]) -> Item {
        Item::array(v)
    }
}

impl<K: Into<String>, V: Into<Item>> From<BTreeMap<K, V>> for Item {
    fn from(m: BTreeMap<K, V>) -> Item {
        Item::Object(m.into_iter().map(|(k, v)| (k.into(), v.into())).collect())
    }
}

impl From<Value<'_>> for Item {
    fn from(v: Value<'_>) -> Item {
        v.to_item()
    }
}

impl<K: Into<String>> FromIterator<(K, Item)> for Item {
    /// An object of these members.
    fn from_iter<I: IntoIterator<Item = (K, Item)>>(members: I) -> Item {
        Item::object(members)
    }
}

impl FromIterator<Item> for Item {
    /// An array of these items.
    fn from_iter<I: IntoIterator<Item = Item>>(items: I) -> Item {
        Item::Array(items.into_iter().collect())
    }
}

impl Value<'_> {
    /// The value as an [`Item`], to keep or to change: numbers as
    /// written, members in order.
    ///
    /// ```
    /// use forgo_lib_json::{Document, Item};
    ///
    /// let doc = Document::parse(r#"{"tags": ["a", "b"], "n": 1.50}"#)?;
    /// let mut tags = doc.get("tags").unwrap().to_item();
    /// if let Item::Array(items) = &mut tags {
    ///     items.push("c".into());
    /// }
    /// assert_eq!(tags.to_string(), r#"["a","b","c"]"#);
    /// assert_eq!(doc.get("n").unwrap().to_item().to_string(), "1.50");
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    pub fn to_item(&self) -> Item {
        match *self {
            Value::Null => Item::Null,
            Value::Bool(b) => Item::Bool(b),
            Value::Number(n) => n.into(),
            Value::String(s) => Item::String(s.to_string()),
            Value::Array(a) => a.iter().map(|v| v.to_item()).collect(),
            Value::Object(o) => Item::Object(
                o.iter()
                    .map(|(k, v)| (k.to_string(), v.to_item()))
                    .collect(),
            ),
        }
    }
}

impl Document {
    /// The document's value as an [`Item`] (see [`Value::to_item`]).
    pub fn to_item(&self) -> Item {
        self.root().to_item()
    }
}

/// An owned JSON number: its text, which is always valid JSON. Made from
/// Rust numbers with `.into()` (or [`NumberBuf::from_f64`]), or from text
/// with [`NumberBuf::parse`]; read it through [`NumberBuf::as_number`].
///
/// ```
/// use forgo_lib_json::{Item, NumberBuf};
///
/// let big = NumberBuf::parse("123456789012345678901234567890")?;
/// assert_eq!(Item::from(big).to_string(), "123456789012345678901234567890");
/// assert_eq!(NumberBuf::from(42u8).as_str(), "42");
/// assert_eq!(NumberBuf::from_f64(0.1).unwrap().as_str(), "0.1");
/// assert!(NumberBuf::from_f64(f64::NAN).is_none());
/// assert!(NumberBuf::parse("1.").is_err());
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
#[derive(Clone)]
pub struct NumberBuf(String);

impl NumberBuf {
    /// A number from its JSON text.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Number`] when `text` isn't a JSON number.
    pub fn parse(text: &str) -> Result<NumberBuf> {
        if crate::parse::number_len(text.as_bytes()) == Some(text.len()) {
            Ok(NumberBuf(text.to_string()))
        } else {
            Err(Error::new(
                ErrorKind::Number,
                format!("`{text}` isn't a JSON number"),
            ))
        }
    }

    /// The number, written as briefly as reads back the same; `None` for
    /// NaN and the infinities.
    pub fn from_f64(x: f64) -> Option<NumberBuf> {
        // `{:?}` writes the shortest text that reads back the same, with
        // an exponent for very large and small numbers: JSON's syntax.
        x.is_finite().then(|| {
            let mut text = String::new();
            crate::write::float(x, &mut text);
            NumberBuf(text)
        })
    }

    /// The number, written as briefly as reads back the same as an
    /// `f32`; `None` for NaN and the infinities.
    pub fn from_f32(x: f32) -> Option<NumberBuf> {
        x.is_finite().then(|| NumberBuf(format!("{x:?}")))
    }

    /// The number's text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The number, to read as the type you need.
    pub fn as_number(&self) -> Number<'_> {
        Number::new(&self.0)
    }
}

impl PartialEq for NumberBuf {
    /// Equal values, as [`Number`]'s `==`.
    fn eq(&self, other: &NumberBuf) -> bool {
        self.as_number() == other.as_number()
    }
}

impl fmt::Debug for NumberBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Display for NumberBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for NumberBuf {
    type Err = Error;

    /// [`NumberBuf::parse`].
    fn from_str(text: &str) -> Result<NumberBuf> {
        NumberBuf::parse(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_write_as_json_numbers() {
        for (x, text) in [
            (1.0, "1.0"),
            (-0.0, "-0.0"),
            (0.1, "0.1"),
            (1e21, "1e21"),
            (1.5e-7, "1.5e-7"),
            (f64::MAX, "1.7976931348623157e308"),
            (5e-324, "5e-324"),
        ] {
            let n = NumberBuf::from_f64(x).unwrap();
            assert_eq!(n.as_str(), text);
            assert!(NumberBuf::parse(n.as_str()).is_ok(), "{text}");
            assert_eq!(n.as_number().as_f64(), x);
        }
        assert_eq!(NumberBuf::from_f32(0.1).unwrap().as_str(), "0.1");
        assert!(NumberBuf::from_f64(f64::INFINITY).is_none());
        assert_eq!(Item::from(f64::NAN), Item::Null);
    }

    #[test]
    fn equality_is_by_value_and_same_is_exact() {
        let a = Item::object([("x", Item::from(1)), ("y", Item::from("s"))]);
        let b = Item::object([
            ("y", Item::from("s")),
            ("x", Item::Number(NumberBuf::parse("1.0").unwrap())),
        ]);
        assert_eq!(a, b);
        assert!(!a.same(&b));
        assert!(a.same(&a.clone()));
        assert_ne!(a, Item::object([("x", Item::from(1))]));
        assert_eq!(a.get("y").and_then(Item::as_str), Some("s"));
    }
}

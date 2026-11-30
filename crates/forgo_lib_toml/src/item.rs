//! [`Item`]: an owned TOML value, for building documents in code, and the
//! encoder that writes them as TOML.

use crate::datetime::Datetime;
use crate::doc::{Document, Value};
use crate::error::{Error, ErrorKind};
use std::fmt::Write;

/// An owned TOML value.
///
/// Build one in code and [encode](Item::to_toml_string) it, or copy a
/// parsed value out of a [`Document`] with [`Value::to_item`].
///
/// ```
/// use forgo_lib_toml::Item;
///
/// let manifest = Item::table([
///     ("package", Item::table([
///         ("name", Item::from("demo")),
///         ("version", Item::from("0.1.0")),
///     ])),
///     ("dependencies", Item::table([
///         ("forgo_lib_toml", Item::table([("path", Item::from("../forgo_lib_toml"))])),
///     ])),
/// ]);
/// assert_eq!(manifest.to_toml_string().unwrap(), "\
/// [package]
/// name = \"demo\"
/// version = \"0.1.0\"
///
/// [dependencies]
///
/// [dependencies.forgo_lib_toml]
/// path = \"../forgo_lib_toml\"
/// ");
/// ```
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A string.
    String(String),
    /// A 64-bit integer.
    Integer(i64),
    /// A 64-bit float.
    Float(f64),
    /// `true` or `false`.
    Boolean(bool),
    /// A date and/or time.
    Datetime(Datetime),
    /// An array.
    Array(Vec<Item>),
    /// A table: keys and values, in order.
    Table(Vec<(String, Item)>),
}

impl Item {
    /// A table from key/value pairs; the values are items
    /// (`Item::from("1")`, or `"1".into()` where the type is known).
    ///
    /// ```
    /// use forgo_lib_toml::Item;
    ///
    /// let clap = Item::table([
    ///     ("version", "4".into()),
    ///     ("default-features", false.into()),
    ///     ("features", Item::from(vec!["derive"])),
    /// ]);
    /// assert_eq!(clap.to_string(), r#"{ version = "4", default-features = false, features = ["derive"] }"#);
    /// ```
    pub fn table<K: Into<String>>(entries: impl IntoIterator<Item = (K, Item)>) -> Item {
        Item::Table(entries.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    /// An array of items.
    pub fn array(items: impl IntoIterator<Item = Item>) -> Item {
        Item::Array(items.into_iter().collect())
    }

    /// Encode as a TOML document (this must be a table). The output uses
    /// TOML 1.0 syntax, so any TOML parser reads it.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Type`] when this isn't a table.
    pub fn to_toml_string(&self) -> Result<String, Error> {
        let Item::Table(entries) = self else {
            return Err(Error::new(
                ErrorKind::Type,
                format!(
                    "only a table can be a TOML document, not {}",
                    crate::typed::a(self.type_name())
                ),
            ));
        };
        let mut out = String::new();
        let mut path = Vec::new();
        table(&mut out, &mut path, entries, false);
        Ok(out)
    }
}

impl Item {
    /// The string, if this is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Item::String(s) => Some(s),
            _ => None,
        }
    }

    /// The integer, if this is one.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Item::Integer(i) => Some(*i),
            _ => None,
        }
    }

    /// The integer, if this is one and isn't negative.
    pub fn as_u64(&self) -> Option<u64> {
        self.as_i64().and_then(|i| u64::try_from(i).ok())
    }

    /// The float; an integer too, when it converts exactly.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Item::Float(f) => Some(*f),
            Item::Integer(i) => exact_f64(*i),
            _ => None,
        }
    }

    /// The boolean, if this is one.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Item::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    /// The date-time, if this is one.
    pub fn as_datetime(&self) -> Option<Datetime> {
        match self {
            Item::Datetime(d) => Some(*d),
            _ => None,
        }
    }

    /// The array's items, if this is one.
    pub fn as_array(&self) -> Option<&[Item]> {
        match self {
            Item::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The table's entries, if this is one.
    pub fn as_table(&self) -> Option<&[(String, Item)]> {
        match self {
            Item::Table(t) => Some(t),
            _ => None,
        }
    }

    /// The value of `key`, if this is a table that has it.
    pub fn get(&self, key: &str) -> Option<&Item> {
        self.as_table()?
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// The type, as TOML names it: `string`, `integer`, `float`,
    /// `boolean`, `datetime`, `array` or `table`.
    pub fn type_name(&self) -> &'static str {
        match self {
            Item::String(_) => "string",
            Item::Integer(_) => "integer",
            Item::Float(_) => "float",
            Item::Boolean(_) => "boolean",
            Item::Datetime(_) => "datetime",
            Item::Array(_) => "array",
            Item::Table(_) => "table",
        }
    }
}

/// `i` as a float, when the conversion is exact.
pub(crate) fn exact_f64(i: i64) -> Option<f64> {
    let f = i as f64;
    (f as i64 == i && f.abs() < 9_007_199_254_740_993.0).then_some(f)
}

impl std::str::FromStr for Item {
    type Err = Error;

    /// Reads a TOML value, as it would be written after `key = `:
    /// `"text"`, `42`, `true`, `[1, 2]`, `{ a = 1 }`.
    ///
    /// ```
    /// use forgo_lib_toml::Item;
    ///
    /// assert_eq!("[1, 2]".parse::<Item>()?, Item::array([Item::from(1), Item::from(2)]));
    /// assert!("text".parse::<Item>().is_err());
    /// # Ok::<(), forgo_lib_toml::Error>(())
    /// ```
    fn from_str(text: &str) -> Result<Item, Error> {
        let not_a_value = || {
            Error::new(
                crate::ErrorKind::Syntax,
                format!("`{text}` isn't a TOML value"),
            )
        };
        let doc = Document::parse(&format!("x = {text}")).map_err(|_| not_a_value())?;
        let root = doc.root();
        match (root.len(), root.get("x")) {
            (1, Some(v)) => Ok(v.to_item()),
            _ => Err(not_a_value()),
        }
    }
}

impl std::fmt::Display for Item {
    /// The value as TOML writes it inline: `"text"`, `1.5`,
    /// `[1, 2]`, `{ a = 1 }` (TOML 1.0 syntax).
    ///
    /// ```
    /// use forgo_lib_toml::Item;
    ///
    /// let item = Item::table([("tags", Item::array([Item::from("a"), Item::from("b\"c")]))]);
    /// assert_eq!(item.to_string(), r#"{ tags = ["a", "b\"c"] }"#);
    /// ```
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = String::new();
        inline(&mut out, self);
        f.write_str(&out)
    }
}

macro_rules! item_from {
    ($($t:ty => $v:ident),* $(,)?) => {$(
        impl From<$t> for Item {
            fn from(x: $t) -> Item {
                Item::$v(x.into())
            }
        }
    )*};
}

item_from!(
    &str => String,
    String => String,
    i64 => Integer,
    i32 => Integer,
    i16 => Integer,
    i8 => Integer,
    u32 => Integer,
    u16 => Integer,
    u8 => Integer,
    f64 => Float,
    f32 => Float,
    bool => Boolean,
    Datetime => Datetime,
);

impl From<&String> for Item {
    fn from(s: &String) -> Item {
        Item::String(s.clone())
    }
}

impl<T: Into<Item>> From<Vec<T>> for Item {
    /// An array.
    fn from(items: Vec<T>) -> Item {
        Item::Array(items.into_iter().map(Into::into).collect())
    }
}

impl From<Value<'_>> for Item {
    fn from(v: Value<'_>) -> Item {
        v.to_item()
    }
}

impl TryFrom<Item> for Document {
    type Error = Error;

    /// The table as a document: encoded as TOML, then parsed, so it can be
    /// read and edited like any other.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Type`] when the item isn't a table.
    fn try_from(item: Item) -> Result<Document, Error> {
        Document::parse(&item.to_toml_string()?)
    }
}

impl Value<'_> {
    /// An owned copy of the value.
    pub fn to_item(&self) -> Item {
        match self {
            Value::String(s) => Item::String((*s).to_string()),
            Value::Integer(i) => Item::Integer(*i),
            Value::Float(f) => Item::Float(*f),
            Value::Boolean(b) => Item::Boolean(*b),
            Value::Datetime(d) => Item::Datetime(*d),
            Value::Array(a) => Item::Array(a.iter().map(|v| v.to_item()).collect()),
            Value::Table(t) => Item::Table(
                t.iter()
                    .map(|(k, v)| (k.to_string(), v.to_item()))
                    .collect(),
            ),
        }
    }
}

impl Document {
    /// An owned copy of the whole document (its root table).
    pub fn to_item(&self) -> Item {
        Value::Table(self.root()).to_item()
    }
}

/// A key: bare when it can be, else a basic string.
pub(crate) fn key(out: &mut String, k: &str) {
    if !k.is_empty()
        && k.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        out.push_str(k);
    } else {
        string(out, k);
    }
}

/// A basic string with the escapes TOML 1.0 has.
pub(crate) fn string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn float(out: &mut String, f: f64) {
    if f.is_nan() {
        out.push_str(if f.is_sign_negative() { "-nan" } else { "nan" });
    } else if f.is_infinite() {
        out.push_str(if f < 0.0 { "-inf" } else { "inf" });
    } else {
        // `{:?}` is the shortest text that reads back exactly, and keeps
        // a `.0` or an exponent, so it stays a float.
        let _ = write!(out, "{f:?}");
    }
}

fn is_table(v: &Item) -> bool {
    matches!(v, Item::Table(_))
}

/// An array written as `[[key]]` headers: non-empty, all tables.
fn is_array_of_tables(v: &Item) -> bool {
    matches!(v, Item::Array(items) if !items.is_empty() && items.iter().all(is_table))
}

/// A value on one line (inline tables and arrays).
pub(crate) fn inline(out: &mut String, v: &Item) {
    match v {
        Item::String(s) => string(out, s),
        Item::Integer(i) => {
            let _ = write!(out, "{i}");
        }
        Item::Float(f) => float(out, *f),
        Item::Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
        Item::Datetime(d) => {
            let _ = write!(out, "{d}");
        }
        Item::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                inline(out, item);
            }
            out.push(']');
        }
        Item::Table(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{ ");
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                key(out, k);
                out.push_str(" = ");
                inline(out, v);
            }
            out.push_str(" }");
        }
    }
}

fn header(out: &mut String, path: &[&str], array: bool) {
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(if array { "[[" } else { "[" });
    for (i, k) in path.iter().enumerate() {
        if i > 0 {
            out.push('.');
        }
        key(out, k);
    }
    out.push_str(if array { "]]\n" } else { "]\n" });
}

/// A table's keys and values, then its sub-tables and arrays of tables
/// under headers.
fn table<'a>(
    out: &mut String,
    path: &mut Vec<&'a str>,
    entries: &'a [(String, Item)],
    _element: bool,
) {
    for (k, v) in entries {
        if is_table(v) || is_array_of_tables(v) {
            continue;
        }
        key(out, k);
        out.push_str(" = ");
        inline(out, v);
        out.push('\n');
    }
    // Sub-tables and arrays of tables, in their own order.
    for (k, v) in entries {
        match v {
            Item::Table(sub) => {
                path.push(k);
                header(out, path, false);
                table(out, path, sub, false);
                path.pop();
            }
            Item::Array(items) if is_array_of_tables(v) => {
                path.push(k);
                for item in items {
                    let Item::Table(sub) = item else {
                        unreachable!()
                    };
                    header(out, path, true);
                    table(out, path, sub, true);
                }
                path.pop();
            }
            _ => {}
        }
    }
}

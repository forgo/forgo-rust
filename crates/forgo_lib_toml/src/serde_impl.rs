//! serde: TOML into Rust types and back (the `serde` feature).
//!
//! Reading goes through a [`Document`]: [`from_str`] parses and
//! deserializes; [`from_document`] and [`from_value`] deserialize what is
//! already parsed, and can lend strings to the result. Writing builds an
//! [`Item`] ([`to_item`]) and encodes it ([`to_string`]).
//!
//! Date-times deserialize as their RFC 3339 text, so a `String` field (or
//! a generic value such as `serde_json::Value`) takes them as strings;
//! [`Datetime`] and [`Item`] take them typed. An error says where:
//! ``"`package.version`: invalid type: integer `1`, expected a string"``.

use crate::datetime::Datetime;
use crate::doc::{Array, ArrayIter, Document, Table, TableIter, Value};
use crate::error::{Error, ErrorKind, Result};
use crate::item::Item;
use crate::path::{Path, Seg};
use serde_core::de::{
    self, DeserializeOwned, DeserializeSeed, Deserializer, EnumAccess, MapAccess, SeqAccess,
    VariantAccess, Visitor,
};
use serde_core::ser::{self, Serialize, Serializer};
use serde_core::{Deserialize, forward_to_deserialize_any};
use std::fmt;

/// The newtype name under which [`Item`] asks for typed date-times.
const ITEM: &str = "$__forgo_lib_toml_item";
/// The newtype name under which [`Datetime`] serializes.
const DATETIME: &str = "$__forgo_lib_toml_datetime";
/// The key of the one-entry map a typed date-time is read as.
const DATETIME_KEY: &str = "$__forgo_lib_toml_datetime";

// ---------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------

/// Parse TOML text and deserialize it as `T`, a type that owns its data
/// (`String`, not `&str`). To borrow strings, parse a [`Document`] and
/// use [`from_document`].
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Manifest {
///     package: Package,
/// }
///
/// #[derive(Deserialize)]
/// struct Package {
///     name: String,
///     version: String,
///     #[serde(default)]
///     publish: bool,
/// }
///
/// let m: Manifest = forgo_lib_toml::from_str("[package]\nname = \"demo\"\nversion = \"0.1.0\"\n")?;
/// assert_eq!((m.package.name.as_str(), m.package.publish), ("demo", false));
/// # Ok::<(), forgo_lib_toml::Error>(())
/// ```
///
/// # Errors
///
/// A parse error, or the first value that doesn't fit `T`, with its path
/// ([`Error::path`]).
pub fn from_str<T: DeserializeOwned>(text: &str) -> Result<T> {
    let doc = Document::parse(text)?;
    from_document(&doc)
}

/// Parse bytes (UTF-8, as [`Document::from_slice`]) and deserialize them as
/// `T`.
///
/// # Errors
///
/// As [`from_str`].
pub fn from_slice<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let doc = Document::from_slice(bytes)?;
    from_document(&doc)
}

/// Deserialize a parsed document as `T`, which may borrow strings from it.
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Package<'a> {
///     name: &'a str,
/// }
///
/// let doc = forgo_lib_toml::Document::parse("name = \"demo\"\n")?;
/// let p: Package = forgo_lib_toml::from_document(&doc)?;
/// assert_eq!(p.name, "demo");
/// # Ok::<(), forgo_lib_toml::Error>(())
/// ```
///
/// # Errors
///
/// The first value that doesn't fit `T`, with its path, and the document's
/// file if it was read from one.
pub fn from_document<'de, T: Deserialize<'de>>(doc: &'de Document) -> Result<T> {
    from_value(Value::Table(doc.root()))
}

/// Deserialize one value of a document as `T`.
///
/// # Errors
///
/// The first value that doesn't fit `T`, with its path from `value`.
pub fn from_value<'de, T: Deserialize<'de>>(value: Value<'de>) -> Result<T> {
    T::deserialize(Deser::new(value)).map_err(|e| value.locate(e))
}

/// Serialize `value` as a TOML document (it must serialize as a table).
///
/// ```
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct Package {
///     name: &'static str,
///     version: &'static str,
///     keywords: Vec<&'static str>,
///     description: Option<&'static str>,
/// }
///
/// let p = Package { name: "demo", version: "0.1.0", keywords: vec!["toml"], description: None };
/// assert_eq!(
///     forgo_lib_toml::to_string(&p)?,
///     "name = \"demo\"\nversion = \"0.1.0\"\nkeywords = [\"toml\"]\n"
/// );
/// # Ok::<(), forgo_lib_toml::Error>(())
/// ```
///
/// # Errors
///
/// [`ErrorKind::Type`] when `value` isn't a table, or holds what TOML
/// can't (a `None` in a list, a unit, a map with keys that aren't
/// strings); [`ErrorKind::Number`] for an integer outside 64 bits; and any
/// error of `value`'s `Serialize` implementation.
pub fn to_string<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    to_item(value)?.to_toml_string()
}

/// Serialize `value` as an [`Item`].
///
/// # Errors
///
/// As [`to_string`], except that any value may be an item.
pub fn to_item<T: Serialize + ?Sized>(value: &T) -> Result<Item> {
    value
        .serialize(ItemSer)?
        .ok_or_else(|| Error::new(ErrorKind::Type, "TOML has no null value"))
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

impl ser::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Error::custom(msg)
    }
}

fn under(seg: Seg<'_>) -> impl FnOnce(Error) -> Error + '_ {
    move |e| e.within(&Path::from(vec![seg]))
}

// ---------------------------------------------------------------------
// Deserializing a document's values
// ---------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Deser<'de> {
    value: Value<'de>,
    /// Date-times as a typed one-entry map (for [`Item`]), else text.
    typed: bool,
}

impl<'de> Deser<'de> {
    fn new(value: Value<'de>) -> Self {
        Deser {
            value,
            typed: false,
        }
    }
}

impl<'de> Deserializer<'de> for Deser<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.value {
            Value::String(s) => visitor.visit_borrowed_str(s),
            Value::Integer(i) => visitor.visit_i64(i),
            Value::Float(f) => visitor.visit_f64(f),
            Value::Boolean(b) => visitor.visit_bool(b),
            Value::Datetime(d) if self.typed => visitor.visit_map(DatetimeMap {
                text: Some(d.to_string()),
            }),
            Value::Datetime(d) => visitor.visit_string(d.to_string()),
            Value::Array(a) => visitor.visit_seq(Seq {
                items: a.iter(),
                next: 0,
                typed: self.typed,
            }),
            Value::Table(t) => visitor.visit_map(Map {
                iter: t.iter(),
                pending: None,
                typed: self.typed,
            }),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        // TOML has no null: a value that is there is `Some`.
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        if name == ITEM {
            visitor.visit_newtype_struct(Deser {
                typed: true,
                ..self
            })
        } else {
            visitor.visit_newtype_struct(self)
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        match self.value {
            Value::String(s) => visitor.visit_enum(de::value::BorrowedStrDeserializer::new(s)),
            Value::Table(t) if t.len() == 1 => {
                let (variant, value) = t.iter().next().expect("one entry");
                visitor
                    .visit_enum(Enum {
                        variant,
                        value,
                        typed: self.typed,
                    })
                    .map_err(under(Seg::key(variant)))
            }
            other => Err(Error::new(
                ErrorKind::Type,
                format!(
                    "invalid type: {}, expected an enum (a string, or a table with one key)",
                    crate::typed::a(other.type_name())
                ),
            )),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct
        identifier ignored_any
    }
}

struct Seq<'de> {
    items: ArrayIter<'de>,
    next: usize,
    typed: bool,
}

impl<'de> SeqAccess<'de> for Seq<'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        let Some(value) = self.items.next() else {
            return Ok(None);
        };
        let i = self.next;
        self.next += 1;
        seed.deserialize(Deser {
            value,
            typed: self.typed,
        })
        .map(Some)
        .map_err(under(Seg::Index(i)))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

struct Map<'de> {
    iter: TableIter<'de>,
    pending: Option<(&'de str, Value<'de>)>,
    typed: bool,
}

impl<'de> MapAccess<'de> for Map<'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        let entry = self.iter.position();
        let Some((key, value)) = self.iter.next() else {
            return Ok(None);
        };
        self.pending = Some((key, value));
        // A key the type refuses (an unknown field) is an error about it,
        // where the key is.
        seed.deserialize(de::value::BorrowedStrDeserializer::new(key))
            .map(Some)
            .map_err(|e| {
                let e = under(Seg::key(key))(e);
                match self.iter.key_offset(entry) {
                    Some(at) => e.or_at(self.iter.source(), at),
                    None => e,
                }
            })
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let (key, value) = self
            .pending
            .take()
            .ok_or_else(|| Error::custom("a value asked for before its key"))?;
        seed.deserialize(Deser {
            value,
            typed: self.typed,
        })
        .map_err(under(Seg::key(key)))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

/// A date-time as `{ "$__forgo_lib_toml_datetime" = "1979-05-27" }`, for
/// [`Item`]'s deserializer.
struct DatetimeMap {
    text: Option<String>,
}

impl<'de> MapAccess<'de> for DatetimeMap {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        if self.text.is_none() {
            return Ok(None);
        }
        seed.deserialize(de::value::BorrowedStrDeserializer::new(DATETIME_KEY))
            .map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let text = self
            .text
            .take()
            .ok_or_else(|| Error::custom("no date-time"))?;
        seed.deserialize(de::value::StringDeserializer::new(text))
    }
}

struct Enum<'de> {
    variant: &'de str,
    value: Value<'de>,
    typed: bool,
}

impl<'de> EnumAccess<'de> for Enum<'de> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self)> {
        let v = seed.deserialize(de::value::BorrowedStrDeserializer::<Error>::new(
            self.variant,
        ))?;
        Ok((v, self))
    }
}

impl<'de> VariantAccess<'de> for Enum<'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        Err(Error::new(
            ErrorKind::Type,
            "expected a string for a variant without data, found a table",
        ))
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value> {
        seed.deserialize(Deser {
            value: self.value,
            typed: self.typed,
        })
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value> {
        Deser {
            value: self.value,
            typed: self.typed,
        }
        .deserialize_any(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        Deser {
            value: self.value,
            typed: self.typed,
        }
        .deserialize_any(visitor)
    }
}

// ---------------------------------------------------------------------
// Serialize for the crate's types
// ---------------------------------------------------------------------

impl Serialize for Value<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match *self {
            Value::String(v) => s.serialize_str(v),
            Value::Integer(i) => s.serialize_i64(i),
            Value::Float(f) => s.serialize_f64(f),
            Value::Boolean(b) => s.serialize_bool(b),
            Value::Datetime(d) => d.serialize(s),
            Value::Array(a) => a.serialize(s),
            Value::Table(t) => t.serialize(s),
        }
    }
}

impl Serialize for Array<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(self.iter())
    }
}

impl Serialize for Table<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_map(self.iter())
    }
}

impl Serialize for Document {
    /// As its root table.
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.root().serialize(s)
    }
}

impl Serialize for Datetime {
    /// As its RFC 3339 text (typed, for this crate's serializer).
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_newtype_struct(DATETIME, &self.to_string())
    }
}

impl Serialize for Item {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Item::String(v) => s.serialize_str(v),
            Item::Integer(i) => s.serialize_i64(*i),
            Item::Float(f) => s.serialize_f64(*f),
            Item::Boolean(b) => s.serialize_bool(*b),
            Item::Datetime(d) => d.serialize(s),
            Item::Array(a) => s.collect_seq(a),
            Item::Table(t) => s.collect_map(t.iter().map(|(k, v)| (k, v))),
        }
    }
}

// ---------------------------------------------------------------------
// Deserialize for the crate's types
// ---------------------------------------------------------------------

impl<'de> Deserialize<'de> for Datetime {
    /// From its RFC 3339 text.
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Datetime, D::Error> {
        d.deserialize_newtype_struct(DATETIME, DatetimeVisitor)
    }
}

struct DatetimeVisitor;

impl<'de> Visitor<'de> for DatetimeVisitor {
    type Value = Datetime;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a TOML date-time")
    }

    fn visit_str<E: de::Error>(self, s: &str) -> std::result::Result<Datetime, E> {
        s.parse().map_err(E::custom)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        d: D,
    ) -> std::result::Result<Datetime, D::Error> {
        d.deserialize_str(self)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Datetime, A::Error> {
        match map.next_key::<String>()? {
            Some(k) if k == DATETIME_KEY => {
                let text: String = map.next_value()?;
                text.parse().map_err(de::Error::custom)
            }
            _ => Err(de::Error::custom("expected a date-time")),
        }
    }
}

impl<'de> Deserialize<'de> for Item {
    /// From any self-describing format; date-times are typed when they come
    /// from a TOML document, and strings otherwise.
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Item, D::Error> {
        d.deserialize_newtype_struct(ITEM, ItemVisitor)
    }
}

struct ItemVisitor;

impl<'de> Visitor<'de> for ItemVisitor {
    type Value = Item;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a TOML value")
    }

    fn visit_bool<E: de::Error>(self, b: bool) -> std::result::Result<Item, E> {
        Ok(Item::Boolean(b))
    }

    fn visit_i64<E: de::Error>(self, i: i64) -> std::result::Result<Item, E> {
        Ok(Item::Integer(i))
    }

    fn visit_i128<E: de::Error>(self, i: i128) -> std::result::Result<Item, E> {
        i64::try_from(i)
            .map(Item::Integer)
            .map_err(|_| E::custom(format!("{i} is out of TOML's range for integers")))
    }

    fn visit_u64<E: de::Error>(self, u: u64) -> std::result::Result<Item, E> {
        self.visit_i128(i128::from(u))
    }

    fn visit_u128<E: de::Error>(self, u: u128) -> std::result::Result<Item, E> {
        i64::try_from(u)
            .map(Item::Integer)
            .map_err(|_| E::custom(format!("{u} is out of TOML's range for integers")))
    }

    fn visit_f64<E: de::Error>(self, f: f64) -> std::result::Result<Item, E> {
        Ok(Item::Float(f))
    }

    fn visit_str<E: de::Error>(self, s: &str) -> std::result::Result<Item, E> {
        Ok(Item::String(s.to_string()))
    }

    fn visit_string<E: de::Error>(self, s: String) -> std::result::Result<Item, E> {
        Ok(Item::String(s))
    }

    fn visit_none<E: de::Error>(self) -> std::result::Result<Item, E> {
        Err(E::custom("TOML has no null value"))
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Item, E> {
        Err(E::custom("TOML has no null value"))
    }

    fn visit_some<D: Deserializer<'de>>(self, d: D) -> std::result::Result<Item, D::Error> {
        Item::deserialize(d)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        d: D,
    ) -> std::result::Result<Item, D::Error> {
        d.deserialize_any(self)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Item, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(item) = seq.next_element::<Item>()? {
            items.push(item);
        }
        Ok(Item::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Item, A::Error> {
        let mut entries = Vec::with_capacity(map.size_hint().unwrap_or(0).min(4096));
        while let Some(key) = map.next_key::<String>()? {
            if entries.is_empty() && key == DATETIME_KEY {
                let text: String = map.next_value()?;
                return text.parse().map(Item::Datetime).map_err(de::Error::custom);
            }
            let value: Item = map.next_value()?;
            entries.push((key, value));
        }
        Ok(Item::Table(entries))
    }
}

// ---------------------------------------------------------------------
// Serializing into an Item
// ---------------------------------------------------------------------

/// Serializes into an [`Item`]; `None` stands for a value to leave out (a
/// `None` field of a table).
struct ItemSer;

fn integer(i: i128) -> Result<Option<Item>> {
    i64::try_from(i)
        .map(|i| Some(Item::Integer(i)))
        .map_err(|_| {
            Error::new(
                ErrorKind::Number,
                format!("{i} is out of TOML's range for integers (64 bits)"),
            )
        })
}

fn no_null() -> Error {
    Error::new(ErrorKind::Type, "TOML has no null value")
}

impl Serializer for ItemSer {
    type Ok = Option<Item>;
    type Error = Error;
    type SerializeSeq = SeqSer;
    type SerializeTuple = SeqSer;
    type SerializeTupleStruct = SeqSer;
    type SerializeTupleVariant = VariantSeqSer;
    type SerializeMap = MapSer;
    type SerializeStruct = MapSer;
    type SerializeStructVariant = VariantMapSer;

    fn serialize_bool(self, v: bool) -> Result<Option<Item>> {
        Ok(Some(Item::Boolean(v)))
    }
    fn serialize_i8(self, v: i8) -> Result<Option<Item>> {
        integer(v.into())
    }
    fn serialize_i16(self, v: i16) -> Result<Option<Item>> {
        integer(v.into())
    }
    fn serialize_i32(self, v: i32) -> Result<Option<Item>> {
        integer(v.into())
    }
    fn serialize_i64(self, v: i64) -> Result<Option<Item>> {
        integer(v.into())
    }
    fn serialize_i128(self, v: i128) -> Result<Option<Item>> {
        integer(v)
    }
    fn serialize_u8(self, v: u8) -> Result<Option<Item>> {
        integer(v.into())
    }
    fn serialize_u16(self, v: u16) -> Result<Option<Item>> {
        integer(v.into())
    }
    fn serialize_u32(self, v: u32) -> Result<Option<Item>> {
        integer(v.into())
    }
    fn serialize_u64(self, v: u64) -> Result<Option<Item>> {
        integer(v.into())
    }
    fn serialize_u128(self, v: u128) -> Result<Option<Item>> {
        i128::try_from(v)
            .map_err(|_| {
                Error::new(
                    ErrorKind::Number,
                    format!("{v} is out of TOML's range for integers (64 bits)"),
                )
            })
            .and_then(integer)
    }
    fn serialize_f32(self, v: f32) -> Result<Option<Item>> {
        Ok(Some(Item::Float(v.into())))
    }
    fn serialize_f64(self, v: f64) -> Result<Option<Item>> {
        Ok(Some(Item::Float(v)))
    }
    fn serialize_char(self, v: char) -> Result<Option<Item>> {
        Ok(Some(Item::String(v.to_string())))
    }
    fn serialize_str(self, v: &str) -> Result<Option<Item>> {
        Ok(Some(Item::String(v.to_string())))
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<Option<Item>> {
        Ok(Some(Item::Array(
            v.iter().map(|&b| Item::Integer(b.into())).collect(),
        )))
    }
    fn serialize_none(self) -> Result<Option<Item>> {
        Ok(None)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Option<Item>> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<Option<Item>> {
        Err(no_null())
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<Option<Item>> {
        Err(no_null())
    }
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<Option<Item>> {
        Ok(Some(Item::String(variant.to_string())))
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<Option<Item>> {
        let item = value.serialize(self)?;
        if name == DATETIME
            && let Some(Item::String(text)) = &item
        {
            return text.parse().map(|d| Some(Item::Datetime(d)));
        }
        Ok(item)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Option<Item>> {
        let inner = value.serialize(ItemSer)?.ok_or_else(no_null)?;
        Ok(Some(Item::Table(vec![(variant.to_string(), inner)])))
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<SeqSer> {
        Ok(SeqSer {
            items: Vec::with_capacity(len.unwrap_or(0).min(4096)),
        })
    }
    fn serialize_tuple(self, len: usize) -> Result<SeqSer> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_struct(self, _name: &'static str, len: usize) -> Result<SeqSer> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<VariantSeqSer> {
        Ok(VariantSeqSer {
            variant,
            seq: self.serialize_seq(Some(len))?,
        })
    }
    fn serialize_map(self, len: Option<usize>) -> Result<MapSer> {
        Ok(MapSer {
            entries: Vec::with_capacity(len.unwrap_or(0).min(4096)),
            key: None,
        })
    }
    fn serialize_struct(self, _name: &'static str, len: usize) -> Result<MapSer> {
        self.serialize_map(Some(len))
    }
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<VariantMapSer> {
        Ok(VariantMapSer {
            variant,
            map: self.serialize_map(Some(len))?,
        })
    }
}

struct SeqSer {
    items: Vec<Item>,
}

impl SeqSer {
    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        let i = self.items.len();
        let item = value
            .serialize(ItemSer)
            .and_then(|v| {
                v.ok_or_else(|| {
                    Error::new(
                        ErrorKind::Type,
                        "TOML has no null value: a list can't hold `None`",
                    )
                })
            })
            .map_err(under(Seg::Index(i)))?;
        self.items.push(item);
        Ok(())
    }
}

impl ser::SerializeSeq for SeqSer {
    type Ok = Option<Item>;
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        self.push(value)
    }
    fn end(self) -> Result<Option<Item>> {
        Ok(Some(Item::Array(self.items)))
    }
}

impl ser::SerializeTuple for SeqSer {
    type Ok = Option<Item>;
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        self.push(value)
    }
    fn end(self) -> Result<Option<Item>> {
        Ok(Some(Item::Array(self.items)))
    }
}

impl ser::SerializeTupleStruct for SeqSer {
    type Ok = Option<Item>;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        self.push(value)
    }
    fn end(self) -> Result<Option<Item>> {
        Ok(Some(Item::Array(self.items)))
    }
}

struct VariantSeqSer {
    variant: &'static str,
    seq: SeqSer,
}

impl ser::SerializeTupleVariant for VariantSeqSer {
    type Ok = Option<Item>;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        self.seq.push(value)
    }
    fn end(self) -> Result<Option<Item>> {
        Ok(Some(Item::Table(vec![(
            self.variant.to_string(),
            Item::Array(self.seq.items),
        )])))
    }
}

struct MapSer {
    entries: Vec<(String, Item)>,
    key: Option<String>,
}

impl MapSer {
    fn entry<T: Serialize + ?Sized>(&mut self, key: String, value: &T) -> Result<()> {
        let item = value
            .serialize(ItemSer)
            .map_err(under(Seg::key(key.as_str())))?;
        // A `None` value leaves the key out.
        if let Some(item) = item {
            self.entries.push((key, item));
        }
        Ok(())
    }
}

impl ser::SerializeMap for MapSer {
    type Ok = Option<Item>;
    type Error = Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        self.key = Some(key.serialize(KeySer)?);
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        let key = self
            .key
            .take()
            .ok_or_else(|| Error::custom("a value without its key"))?;
        self.entry(key, value)
    }
    fn end(self) -> Result<Option<Item>> {
        Ok(Some(Item::Table(self.entries)))
    }
}

impl ser::SerializeStruct for MapSer {
    type Ok = Option<Item>;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<()> {
        self.entry(key.to_string(), value)
    }
    fn end(self) -> Result<Option<Item>> {
        Ok(Some(Item::Table(self.entries)))
    }
}

struct VariantMapSer {
    variant: &'static str,
    map: MapSer,
}

impl ser::SerializeStructVariant for VariantMapSer {
    type Ok = Option<Item>;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<()> {
        self.map.entry(key.to_string(), value)
    }
    fn end(self) -> Result<Option<Item>> {
        Ok(Some(Item::Table(vec![(
            self.variant.to_string(),
            Item::Table(self.map.entries),
        )])))
    }
}

/// A map's key: a string, or a number or boolean written as one.
struct KeySer;

fn not_a_key() -> Error {
    Error::new(ErrorKind::Type, "a TOML key must be a string")
}

impl Serializer for KeySer {
    type Ok = String;
    type Error = Error;
    type SerializeSeq = ser::Impossible<String, Error>;
    type SerializeTuple = ser::Impossible<String, Error>;
    type SerializeTupleStruct = ser::Impossible<String, Error>;
    type SerializeTupleVariant = ser::Impossible<String, Error>;
    type SerializeMap = ser::Impossible<String, Error>;
    type SerializeStruct = ser::Impossible<String, Error>;
    type SerializeStructVariant = ser::Impossible<String, Error>;

    fn serialize_bool(self, v: bool) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_i8(self, v: i8) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_i16(self, v: i16) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_i32(self, v: i32) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_i64(self, v: i64) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_u8(self, v: u8) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_u16(self, v: u16) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_u32(self, v: u32) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_u64(self, v: u64) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_f32(self, _v: f32) -> Result<String> {
        Err(not_a_key())
    }
    fn serialize_f64(self, _v: f64) -> Result<String> {
        Err(not_a_key())
    }
    fn serialize_char(self, v: char) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_str(self, v: &str) -> Result<String> {
        Ok(v.to_string())
    }
    fn serialize_bytes(self, _v: &[u8]) -> Result<String> {
        Err(not_a_key())
    }
    fn serialize_none(self) -> Result<String> {
        Err(not_a_key())
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<String> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<String> {
        Err(not_a_key())
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<String> {
        Err(not_a_key())
    }
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<String> {
        Ok(variant.to_string())
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<String> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<String> {
        Err(not_a_key())
    }
    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq> {
        Err(not_a_key())
    }
    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple> {
        Err(not_a_key())
    }
    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct> {
        Err(not_a_key())
    }
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant> {
        Err(not_a_key())
    }
    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap> {
        Err(not_a_key())
    }
    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Self::SerializeStruct> {
        Err(not_a_key())
    }
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant> {
        Err(not_a_key())
    }
}

//! Serializing: Rust values into an [`Elem`] (then written by the
//! emitter), and `Serialize` for the crate's types.

use crate::ast::{Document, Elem, MapKey, Mapping, Node, Scalar};
use crate::error::{Error, ErrorKind, Result};
use crate::stream::Stream;
use crate::view::{Map, Seq, Value};
use serde_core::ser::{self, Serialize, SerializeMap, SerializeSeq, Serializer};

// ---------------------------------------------------------------------
// Rust values into an `Elem`
// ---------------------------------------------------------------------

pub(super) struct ElemSer;

/// A key: a string as a plain key, anything else as itself (so `1: x`
/// keeps an integer key).
fn key(e: Elem) -> MapKey {
    match e.node {
        Node::Scalar(Scalar::Str(s)) => MapKey::Str(s),
        _ => MapKey::from_elem(e),
    }
}

/// `{variant: value}`.
fn variant(name: &str, value: Elem) -> Elem {
    let mut m = Mapping::new();
    m.push(name, value);
    Elem::from(m)
}

impl Serializer for ElemSer {
    type Ok = Elem;
    type Error = Error;
    type SerializeSeq = SeqSer;
    type SerializeTuple = SeqSer;
    type SerializeTupleStruct = SeqSer;
    type SerializeTupleVariant = SeqSer;
    type SerializeMap = MapSer;
    type SerializeStruct = MapSer;
    type SerializeStructVariant = MapSer;

    fn serialize_bool(self, v: bool) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_i8(self, v: i8) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_i16(self, v: i16) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_i32(self, v: i32) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_i64(self, v: i64) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_i128(self, v: i128) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_u8(self, v: u8) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_u16(self, v: u16) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_u32(self, v: u32) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_u64(self, v: u64) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_u128(self, v: u128) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_f32(self, v: f32) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_f64(self, v: f64) -> Result<Elem> {
        Ok(Elem::from(v))
    }

    fn serialize_char(self, v: char) -> Result<Elem> {
        Ok(Elem::string(v.to_string()))
    }

    fn serialize_str(self, v: &str) -> Result<Elem> {
        Ok(Elem::string(v))
    }

    fn serialize_bytes(self, v: &[u8]) -> Result<Elem> {
        Ok(v.iter().copied().collect())
    }

    fn serialize_none(self) -> Result<Elem> {
        Ok(Elem::null())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Elem> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<Elem> {
        Ok(Elem::null())
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<Elem> {
        Ok(Elem::null())
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<Elem> {
        Ok(Elem::string(variant))
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<Elem> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        name: &'static str,
        value: &T,
    ) -> Result<Elem> {
        Ok(variant(name, value.serialize(ElemSer)?))
    }

    fn serialize_seq(self, len: Option<usize>) -> Result<SeqSer> {
        Ok(SeqSer {
            items: Vec::with_capacity(len.unwrap_or(0)),
            variant: None,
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
        name: &'static str,
        len: usize,
    ) -> Result<SeqSer> {
        Ok(SeqSer {
            items: Vec::with_capacity(len),
            variant: Some(name),
        })
    }

    fn serialize_map(self, len: Option<usize>) -> Result<MapSer> {
        Ok(MapSer {
            map: Mapping::with_capacity(len.unwrap_or(0)),
            key: None,
            variant: None,
        })
    }

    fn serialize_struct(self, _name: &'static str, len: usize) -> Result<MapSer> {
        self.serialize_map(Some(len))
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        name: &'static str,
        len: usize,
    ) -> Result<MapSer> {
        Ok(MapSer {
            map: Mapping::with_capacity(len),
            key: None,
            variant: Some(name),
        })
    }
}

pub(super) struct SeqSer {
    items: Vec<Elem>,
    variant: Option<&'static str>,
}

impl SeqSer {
    fn finish(self) -> Elem {
        let seq = Elem::from(self.items);
        match self.variant {
            Some(name) => variant(name, seq),
            None => seq,
        }
    }
}

impl ser::SerializeSeq for SeqSer {
    type Ok = Elem;
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        self.items.push(value.serialize(ElemSer)?);
        Ok(())
    }

    fn end(self) -> Result<Elem> {
        Ok(self.finish())
    }
}

impl ser::SerializeTuple for SeqSer {
    type Ok = Elem;
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Elem> {
        Ok(self.finish())
    }
}

impl ser::SerializeTupleStruct for SeqSer {
    type Ok = Elem;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Elem> {
        Ok(self.finish())
    }
}

impl ser::SerializeTupleVariant for SeqSer {
    type Ok = Elem;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Elem> {
        Ok(self.finish())
    }
}

pub(super) struct MapSer {
    map: Mapping,
    key: Option<MapKey>,
    variant: Option<&'static str>,
}

impl MapSer {
    fn finish(self) -> Elem {
        let map = Elem::from(self.map);
        match self.variant {
            Some(name) => variant(name, map),
            None => map,
        }
    }
}

impl ser::SerializeMap for MapSer {
    type Ok = Elem;
    type Error = Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, k: &T) -> Result<()> {
        self.key = Some(key(k.serialize(ElemSer)?));
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        let k = self.key.take().ok_or_else(|| {
            Error::new(ErrorKind::Custom, "a map value serialized before its key")
        })?;
        self.map.push(k, value.serialize(ElemSer)?);
        Ok(())
    }

    fn end(self) -> Result<Elem> {
        Ok(self.finish())
    }
}

impl ser::SerializeStruct for MapSer {
    type Ok = Elem;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        name: &'static str,
        value: &T,
    ) -> Result<()> {
        self.map.push(name, value.serialize(ElemSer)?);
        Ok(())
    }

    fn end(self) -> Result<Elem> {
        Ok(self.finish())
    }
}

impl ser::SerializeStructVariant for MapSer {
    type Ok = Elem;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        name: &'static str,
        value: &T,
    ) -> Result<()> {
        ser::SerializeStruct::serialize_field(self, name, value)
    }

    fn end(self) -> Result<Elem> {
        Ok(self.finish())
    }
}

// ---------------------------------------------------------------------
// Serialize for the crate's types
// ---------------------------------------------------------------------

/// A value already checked for alias expansion.
struct Checked<'a>(Value<'a>);

fn checked<S: Serializer>(v: Value<'_>) -> std::result::Result<Checked<'_>, S::Error> {
    if v.doc().may_alias() {
        crate::view::check_expansion(v).map_err(ser::Error::custom)?;
    }
    Ok(Checked(v))
}

impl Serialize for Checked<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let v = self.0;
        if let Some(m) = v.as_map() {
            let mut out = s.serialize_map(Some(m.len()))?;
            for (k, val) in m.iter() {
                match k {
                    MapKey::Str(text) => out.serialize_key(text)?,
                    MapKey::Complex(e) => out.serialize_key(&Checked(Value::new(v.doc(), e)))?,
                }
                out.serialize_value(&Checked(val))?;
            }
            return out.end();
        }
        if let Some(items) = v.as_seq() {
            let mut out = s.serialize_seq(Some(items.len()))?;
            for item in items.iter() {
                out.serialize_element(&Checked(item))?;
            }
            return out.end();
        }
        scalar(v.node(), s)
    }
}

fn scalar<S: Serializer>(node: &Node, s: S) -> std::result::Result<S::Ok, S::Error> {
    match node {
        Node::Scalar(Scalar::Null) => s.serialize_unit(),
        Node::Scalar(Scalar::Bool(b)) => s.serialize_bool(*b),
        Node::Scalar(Scalar::Str(t)) => s.serialize_str(t),
        Node::Scalar(Scalar::Num { text }) => {
            if crate::schema::is_int(text) {
                match crate::schema::int_value(text) {
                    Some(i) => match i64::try_from(i) {
                        Ok(i) => s.serialize_i64(i),
                        Err(_) => match u64::try_from(i) {
                            Ok(u) => s.serialize_u64(u),
                            Err(_) => s.serialize_i128(i),
                        },
                    },
                    None => match crate::schema::uint_value(text) {
                        Some(u) => s.serialize_u128(u),
                        None => {
                            s.serialize_f64(crate::schema::float_value(text).unwrap_or(f64::NAN))
                        }
                    },
                }
            } else {
                s.serialize_f64(crate::schema::float_value(text).unwrap_or(f64::NAN))
            }
        }
        Node::Alias(name) => Err(ser::Error::custom(format!(
            "the alias `*{name}` can only be serialized from its document (serialize the `Document` or a `Value`)"
        ))),
        Node::Map(_) | Node::Seq(_) => unreachable!("not a scalar"),
    }
}

impl Serialize for crate::text::Text {
    /// As a string.
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self)
    }
}

impl Serialize for Value<'_> {
    /// The value as YAML means it: aliases expanded, merge keys applied.
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        checked::<S>(*self)?.serialize(s)
    }
}

impl Serialize for Map<'_> {
    /// The mapping with its merge keys applied.
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut out = s.serialize_map(Some(self.len()))?;
        for (k, v) in self.iter() {
            match k {
                MapKey::Str(text) => out.serialize_key(text)?,
                MapKey::Complex(e) => out.serialize_key(&checked::<S>(Value::new(v.doc(), e))?)?,
            }
            out.serialize_value(&checked::<S>(v)?)?;
        }
        out.end()
    }
}

impl Serialize for Seq<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut out = s.serialize_seq(Some(self.len()))?;
        for v in self.iter() {
            out.serialize_element(&checked::<S>(v)?)?;
        }
        out.end()
    }
}

impl Serialize for Document {
    /// The document's data, as YAML means it ([`Document::root`]).
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.root().serialize(s)
    }
}

impl Serialize for Stream {
    /// The documents' data, as a sequence.
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut out = s.serialize_seq(Some(self.len()))?;
        for d in self.iter() {
            out.serialize_element(d)?;
        }
        out.end()
    }
}

impl Serialize for Elem {
    /// The element's data as written. An alias can't be serialized here
    /// (it names a node elsewhere in its document): serialize the
    /// [`Document`] or a [`Value`].
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.node.serialize(s)
    }
}

impl Serialize for Node {
    /// As [`Elem`]'s.
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Node::Map(m) => {
                let mut out = s.serialize_map(Some(m.len()))?;
                for (k, v) in m.iter() {
                    match k {
                        MapKey::Str(text) => out.serialize_key(text)?,
                        MapKey::Complex(e) => out.serialize_key(&**e)?,
                    }
                    out.serialize_value(v)?;
                }
                out.end()
            }
            Node::Seq(items) => {
                let mut out = s.serialize_seq(Some(items.len()))?;
                for item in items {
                    out.serialize_element(item)?;
                }
                out.end()
            }
            other => scalar(other, s),
        }
    }
}

//! `Deserialize` for the tree's own types: [`Elem`] and [`Node`] from any
//! serde data (JSON, say), to write as YAML, and [`Text`] from a string.

use crate::ast::{Elem, MapKey, Mapping, Node, Scalar};
use crate::text::Text;
use serde_core::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;

struct ElemVisitor;

impl<'de> Visitor<'de> for ElemVisitor {
    type Value = Elem;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any value")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Elem, E> {
        Ok(Elem::from(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Elem, E> {
        Ok(Elem::from(v))
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> Result<Elem, E> {
        Ok(Elem::from(v))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Elem, E> {
        Ok(Elem::from(v))
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> Result<Elem, E> {
        Ok(Elem::from(v))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Elem, E> {
        Ok(Elem::from(v))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Elem, E> {
        Ok(Elem::string(v))
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<Elem, E> {
        Ok(Elem::string(v))
    }

    fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Elem, E> {
        Ok(v.iter().copied().collect())
    }

    fn visit_none<E: de::Error>(self) -> Result<Elem, E> {
        Ok(Elem::null())
    }

    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Elem, D::Error> {
        Elem::deserialize(d)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Elem, E> {
        Ok(Elem::null())
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, d: D) -> Result<Elem, D::Error> {
        Elem::deserialize(d)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Elem, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(item) = seq.next_element::<Elem>()? {
            items.push(item);
        }
        Ok(Elem::from(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Elem, A::Error> {
        let mut out = Mapping::with_capacity(map.size_hint().unwrap_or(0).min(4096));
        while let Some((k, v)) = map.next_entry::<Elem, Elem>()? {
            let key = match k.node {
                Node::Scalar(Scalar::Str(s)) => MapKey::Str(s),
                _ => MapKey::from_elem(k),
            };
            out.push(key, v);
        }
        Ok(Elem::from(out))
    }
}

impl<'de> Deserialize<'de> for Elem {
    /// Any serde data as an element: strings, numbers (exact), booleans,
    /// nulls, sequences and mappings; no comments or styles.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Elem, D::Error> {
        d.deserialize_any(ElemVisitor)
    }
}

impl<'de> Deserialize<'de> for Node {
    /// As [`Elem`]'s.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Node, D::Error> {
        Elem::deserialize(d).map(Elem::into_node)
    }
}

struct TextVisitor;

impl Visitor<'_> for TextVisitor {
    type Value = Text;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a string")
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Text, E> {
        Ok(Text::from(v))
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<Text, E> {
        Ok(Text::from(v))
    }
}

impl<'de> Deserialize<'de> for Text {
    /// A string.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Text, D::Error> {
        d.deserialize_string(TextVisitor)
    }
}

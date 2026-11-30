//! Deserializing a parsed document's values, through the views (aliases
//! resolved, merge keys applied), for [`from_document`] and
//! [`from_value`]. Strings are lent from the document.
//!
//! [`from_document`]: super::from_document
//! [`from_value`]: super::from_value

use super::under;
use crate::ast::{MapKey, Node, Scalar, Style};
use crate::error::{Error, ErrorKind, Result};
use crate::path::Seg;
use crate::schema::{self, Kind};
use crate::syntax::ScalarStyle;
use crate::view::{MapIter, Seq, Value};
use serde_core::de::{
    self, DeserializeSeed, Deserializer, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor,
};
use serde_core::forward_to_deserialize_any;

pub(super) fn from_value<'de, T: de::Deserialize<'de>>(value: Value<'de>) -> Result<T> {
    if value.doc().may_alias() {
        crate::view::check_expansion(value)?;
    }
    T::deserialize(Deser {
        value,
        untag: false,
    })
}

#[derive(Clone, Copy)]
struct Deser<'de> {
    value: Value<'de>,
    /// The value's tag named an enum variant: read it as if it had none.
    untag: bool,
}

/// A local tag's name without `!` (`!Circle` → `Circle`), for enums.
fn local_tag(tag: Option<&str>) -> Option<&str> {
    tag?.strip_prefix('!')
        .filter(|n| !n.is_empty() && !n.starts_with(['!', '<']) && !n.contains('!'))
}

impl<'de> Deser<'de> {
    fn at(&self, e: Error) -> Error {
        let doc = self.value.doc();
        match (doc.origin.source.as_deref(), self.value.span()) {
            (Some(src), Some(r)) => e.or_at(src, r.start),
            _ => e,
        }
    }

    /// What a scalar is, as serde sees it.
    fn kind(&self) -> Option<(Kind, &'de str)> {
        let e = self.value.elem();
        let Node::Scalar(s) = &e.node else {
            return None;
        };
        // A tag that names a variant is dropped: the text is read as if
        // plain and untagged.
        if self.untag
            && let Scalar::Str(text) = s
            && matches!(e.meta.style, None | Some(Style::Plain))
        {
            return Some((schema::kind(text, ScalarStyle::Plain, None), text));
        }
        Some(match s {
            Scalar::Null => (Kind::Null, ""),
            Scalar::Bool(b) => (Kind::Bool(*b), crate::typed::text(e).unwrap_or("")),
            Scalar::Num { text } => (
                if schema::is_int(text) {
                    Kind::Int
                } else {
                    Kind::Float
                },
                text,
            ),
            Scalar::Str(text) => (Kind::Str, text),
        })
    }

    fn unexpected(&self) -> de::Unexpected<'de> {
        match self.kind() {
            Some((Kind::Null, _)) => de::Unexpected::Unit,
            Some((Kind::Bool(b), _)) => de::Unexpected::Bool(b),
            Some((Kind::Int, t)) => match schema::int_value(t) {
                Some(i) if i >= 0 => de::Unexpected::Unsigned(u64::try_from(i).unwrap_or(u64::MAX)),
                Some(i) => de::Unexpected::Signed(i64::try_from(i).unwrap_or(i64::MIN)),
                None => de::Unexpected::Other("an integer"),
            },
            Some((Kind::Float, t)) => {
                de::Unexpected::Float(schema::float_value(t).unwrap_or(f64::NAN))
            }
            Some((Kind::Str, t)) => de::Unexpected::Str(t),
            None => match self.value.node() {
                Node::Map(_) => de::Unexpected::Map,
                Node::Seq(_) => de::Unexpected::Seq,
                _ => de::Unexpected::Other("an alias without an anchor"),
            },
        }
    }
}

impl<'de> Deserializer<'de> for Deser<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        let r = match self.kind() {
            Some((Kind::Null, _)) => visitor.visit_unit(),
            Some((Kind::Bool(b), _)) => visitor.visit_bool(b),
            Some((Kind::Int, t)) => match schema::int_value(t) {
                Some(i) => match (i64::try_from(i), u64::try_from(i)) {
                    (Ok(i), _) => visitor.visit_i64(i),
                    (_, Ok(u)) => visitor.visit_u64(u),
                    _ => visitor.visit_i128(i),
                },
                None => match schema::uint_value(t) {
                    Some(u) => visitor.visit_u128(u),
                    None => visitor.visit_f64(schema::float_value(t).unwrap_or(f64::NAN)),
                },
            },
            Some((Kind::Float, t)) => visitor.visit_f64(schema::float_value(t).unwrap_or(f64::NAN)),
            Some((Kind::Str, t)) => visitor.visit_borrowed_str(t),
            None => {
                if let Some(m) = self.value.as_map() {
                    visitor.visit_map(MapDe {
                        iter: m.iter(),
                        pending: None,
                    })
                } else if let Some(s) = self.value.as_seq() {
                    visitor.visit_seq(SeqDe { seq: s, next: 0 })
                } else {
                    Err(Error::new(
                        ErrorKind::Alias,
                        "an alias that names no anchor can't be read",
                    ))
                }
            }
        };
        r.map_err(|e| self.at(e))
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.kind() {
            Some((Kind::Null, _)) => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        // Any scalar but a null reads as the text it was written as.
        match self.kind() {
            Some((Kind::Null, _)) | None => self.deserialize_any(visitor),
            Some((_, t)) => visitor.visit_borrowed_str(t).map_err(|e| self.at(e)),
        }
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_str(visitor)
    }

    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_str(visitor)
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_str(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_unit()
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        let elem = self.value.elem();
        if !self.untag
            && let Some(variant) = local_tag(elem.meta.tag())
        {
            return visitor
                .visit_enum(Tagged {
                    variant,
                    value: Deser {
                        value: self.value,
                        untag: true,
                    },
                })
                .map_err(|e| self.at(e));
        }
        let r = match (self.kind(), self.value.as_map()) {
            (Some((Kind::Str, t)), _) => {
                visitor.visit_enum(de::value::BorrowedStrDeserializer::new(t))
            }
            (_, Some(m)) if m.len() == 1 => {
                let (key, value) = m.iter().next().expect("one entry");
                let Some(variant) = key.as_str() else {
                    return Err(self.at(Error::new(
                        ErrorKind::Type,
                        "expected an enum, found a mapping whose key isn't a string",
                    )));
                };
                visitor
                    .visit_enum(OneKey {
                        variant,
                        value: Deser {
                            value,
                            untag: false,
                        },
                    })
                    .map_err(under(Seg::key(variant)))
            }
            _ => Err(de::Error::invalid_type(
                self.unexpected(),
                &"an enum: a string, a mapping with one key, or a `!Variant` tag",
            )),
        };
        r.map_err(|e| self.at(e))
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 bytes byte_buf
        unit unit_struct seq tuple tuple_struct map struct
    }
}

struct SeqDe<'de> {
    seq: Seq<'de>,
    next: usize,
}

impl<'de> SeqAccess<'de> for SeqDe<'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        let Some(value) = self.seq.get(self.next) else {
            return Ok(None);
        };
        let i = self.next;
        self.next += 1;
        seed.deserialize(Deser {
            value,
            untag: false,
        })
        .map(Some)
        .map_err(under(Seg::Index(i)))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.seq.len() - self.next)
    }
}

struct MapDe<'de> {
    iter: MapIter<'de>,
    pending: Option<(&'de MapKey, Value<'de>)>,
}

impl<'de> MapAccess<'de> for MapDe<'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        let Some((key, value)) = self.iter.next() else {
            return Ok(None);
        };
        self.pending = Some((key, value));
        let r = match key {
            MapKey::Str(s) => seed.deserialize(de::value::BorrowedStrDeserializer::new(s)),
            MapKey::Complex(e) => seed.deserialize(Deser {
                value: Value::new(value.doc(), e),
                untag: false,
            }),
        };
        // A key the type refuses (an unknown field) is an error about it,
        // where the key is (a plain key keeps no span: it's before its
        // value).
        r.map(Some).map_err(|e| {
            let Some(k) = key.as_str() else { return e };
            let e = under(Seg::key(k))(e);
            match (value.doc().source(), value.span()) {
                (Some(src), Some(v)) => {
                    let at = crate::ast::key_before(src, k, v.start).unwrap_or(v.start);
                    e.or_at(src, at)
                }
                _ => e,
            }
        })
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let (key, value) = self
            .pending
            .take()
            .ok_or_else(|| Error::custom("a value asked for before its key"))?;
        let r = seed.deserialize(Deser {
            value,
            untag: false,
        });
        match key.as_str() {
            Some(k) => r.map_err(under(Seg::key(k))),
            None => r,
        }
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

/// `{Variant: value}`.
struct OneKey<'de> {
    variant: &'de str,
    value: Deser<'de>,
}

impl<'de> EnumAccess<'de> for OneKey<'de> {
    type Error = Error;
    type Variant = Deser<'de>;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Deser<'de>)> {
        let v = seed.deserialize(de::value::BorrowedStrDeserializer::<Error>::new(
            self.variant,
        ))?;
        Ok((v, self.value))
    }
}

/// `!Variant value`.
struct Tagged<'de> {
    variant: &'de str,
    value: Deser<'de>,
}

impl<'de> EnumAccess<'de> for Tagged<'de> {
    type Error = Error;
    type Variant = Deser<'de>;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Deser<'de>)> {
        let v = seed.deserialize(de::value::BorrowedStrDeserializer::<Error>::new(
            self.variant,
        ))?;
        Ok((v, self.value))
    }
}

impl<'de> VariantAccess<'de> for Deser<'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        match self.kind() {
            Some((Kind::Null, _)) => Ok(()),
            Some((Kind::Str, "")) if self.untag => Ok(()),
            _ => Err(self.at(de::Error::invalid_type(
                self.unexpected(),
                &"a variant without data",
            ))),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value> {
        self.deserialize_any(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        self.deserialize_any(visitor)
    }
}

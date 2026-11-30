//! Deserializing straight from parse events, for [`from_str`]: no tree is
//! built. Unescaped scalars are lent from the text.
//!
//! - **Aliases.** An anchored node's events are recorded as they are read;
//!   an alias replays them. Replays count against
//!   [`ALIAS_EXPANSION`](crate::view::ALIAS_EXPANSION), and an alias inside
//!   the node it names (which never ends) is an error.
//! - **Merge keys.** A mapping with a `<<` key is buffered from there to
//!   its end; the merged mappings' entries are added, except keys the
//!   mapping has itself (or an earlier merged mapping gave), as the views
//!   do.
//!
//! [`from_str`]: super::from_str

use super::under;
use crate::error::{Error, ErrorKind, Result};
use crate::path::{Path, Seg};
use crate::schema::{self, Kind};
use crate::syntax::{Event, Events, ScalarStyle, Span, Tag};
use crate::view::ALIAS_EXPANSION;
use serde_core::de::{
    self, DeserializeSeed, Deserializer, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor,
};
use serde_core::forward_to_deserialize_any;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// How many merge keys deep a merge is followed, as in the views.
const MERGE_DEPTH: usize = 32;

/// A recorded event, or (inside a recording) the anchored node an alias
/// named when it was read.
#[derive(Clone)]
enum Rec<'de> {
    Ev(Event<'de>, Span),
    Alias(Rc<[Rec<'de>]>, Span),
}

impl<'de> Rec<'de> {
    fn opens(&self) -> bool {
        matches!(
            self,
            Rec::Ev(Event::MappingStart { .. } | Event::SequenceStart { .. }, _)
        )
    }

    fn closes(&self) -> bool {
        matches!(self, Rec::Ev(Event::MappingEnd | Event::SequenceEnd, _))
    }
}

/// Recorded events being replayed.
struct Frame<'de> {
    recs: Rc<[Rec<'de>]>,
    next: usize,
}

/// An anchored node being recorded.
struct Recording<'de> {
    name: Cow<'de, str>,
    recs: Vec<Rec<'de>>,
    open: usize,
}

/// The events of one text, with aliases replayed.
pub(super) struct Source<'de> {
    text: &'de str,
    events: Events<'de>,
    peeked: Option<(Event<'de>, Span)>,
    frames: Vec<Frame<'de>>,
    anchors: HashMap<Cow<'de, str>, Rc<[Rec<'de>]>>,
    recording: Vec<Recording<'de>>,
    /// Events replayed so far.
    expanded: u64,
    /// The text keys of the mappings being read, innermost last.
    keys: Vec<Cow<'de, str>>,
    /// Collections open in what is being deserialized.
    depth: usize,
    max_depth: usize,
    /// Where the last event served was.
    at: Span,
    /// The next node's tag named an enum variant (`!Variant`): read the
    /// node as if it had none.
    untag: bool,
}

impl<'de> Source<'de> {
    pub(super) fn new(text: &'de str, max_depth: usize) -> Source<'de> {
        Source {
            text,
            events: crate::syntax::events(text),
            peeked: None,
            frames: Vec::new(),
            anchors: HashMap::new(),
            recording: Vec::new(),
            expanded: 0,
            keys: Vec::new(),
            depth: 0,
            max_depth,
            at: Span::default(),
            untag: false,
        }
    }

    /// An error at the event at `span`, unless it says where it is.
    pub(super) fn locate(&self, e: Error, span: Span) -> Error {
        e.or_at(self.text, span.start.index)
    }

    fn count(&mut self) -> Result<()> {
        self.expanded += 1;
        if self.expanded > ALIAS_EXPANSION {
            return Err(Error::new(
                ErrorKind::Alias,
                format!("its aliases expand to more than {ALIAS_EXPANSION} nodes"),
            ));
        }
        Ok(())
    }

    /// The next live event, read from the parser if needed.
    fn live(&mut self) -> Result<&(Event<'de>, Span)> {
        if self.peeked.is_none() {
            let next = match self.events.next() {
                Some(r) => r?,
                None => {
                    return Err(Error::new(ErrorKind::Syntax, "the text ends early"));
                }
            };
            self.peeked = Some(next);
        }
        Ok(self.peeked.as_ref().expect("filled"))
    }

    /// The anchored node `name` names, for an alias at `span`.
    fn anchored(&self, name: &str, span: Span) -> Result<Rc<[Rec<'de>]>> {
        if self.recording.iter().any(|r| r.name == name) {
            return Err(self.locate(
                Error::new(
                    ErrorKind::Alias,
                    format!("alias `*{name}` is inside the node it names, which would never end"),
                ),
                span,
            ));
        }
        self.anchors.get(name).cloned().ok_or_else(|| {
            self.locate(
                Error::new(
                    ErrorKind::Alias,
                    format!("alias `*{name}` refers to an anchor that is not defined before it"),
                ),
                span,
            )
        })
    }

    /// Record a live event into the recordings, and start one for an
    /// anchored node.
    fn record(&mut self, rec: &Rec<'de>) {
        for r in &mut self.recording {
            r.recs.push(rec.clone());
            if rec.opens() {
                r.open += 1;
            } else if rec.closes() {
                r.open -= 1;
            }
        }
        let anchor = match rec {
            Rec::Ev(
                Event::MappingStart { anchor, .. }
                | Event::SequenceStart { anchor, .. }
                | Event::Scalar { anchor, .. },
                _,
            ) => anchor.clone(),
            _ => None,
        };
        if let Some(name) = anchor {
            self.recording.push(Recording {
                name,
                recs: vec![rec.clone()],
                open: usize::from(rec.opens()),
            });
        }
        while self.recording.last().is_some_and(|r| r.open == 0) {
            let r = self.recording.pop().expect("there");
            self.anchors.insert(r.name, r.recs.into());
        }
    }

    /// The next item, with an alias as itself (not replayed).
    fn next_rec(&mut self) -> Result<Rec<'de>> {
        while let Some(f) = self.frames.last_mut() {
            if f.next == f.recs.len() {
                self.frames.pop();
                continue;
            }
            let rec = f.recs[f.next].clone();
            f.next += 1;
            self.count()?;
            let (Rec::Ev(_, span) | Rec::Alias(_, span)) = &rec;
            self.at = *span;
            return Ok(rec);
        }
        self.live()?;
        let alias = match self.peeked.as_ref().expect("filled") {
            (Event::Alias { name }, span) => Some(self.anchored(name, *span)?),
            _ => None,
        };
        // Taken only once known good: an error leaves the event in place.
        let (ev, span) = self.peeked.take().expect("filled");
        self.at = span;
        let rec = match alias {
            Some(recs) => Rec::Alias(recs, span),
            None => Rec::Ev(ev, span),
        };
        self.record(&rec);
        Ok(rec)
    }

    /// Make the next event one to serve: an alias up next starts its replay.
    fn fill(&mut self) -> Result<()> {
        loop {
            if let Some(f) = self.frames.last_mut() {
                match f.recs.get(f.next) {
                    None => {
                        self.frames.pop();
                    }
                    Some(Rec::Alias(recs, _)) => {
                        let recs = recs.clone();
                        f.next += 1;
                        self.count()?;
                        self.frames.push(Frame { recs, next: 0 });
                    }
                    Some(Rec::Ev(..)) => return Ok(()),
                }
                continue;
            }
            if matches!(self.live()?.0, Event::Alias { .. }) {
                let Rec::Alias(recs, _) = self.next_rec()? else {
                    unreachable!("an alias")
                };
                self.frames.push(Frame { recs, next: 0 });
                continue;
            }
            return Ok(());
        }
    }

    /// The next event (aliases replayed), without taking it.
    fn peek(&mut self) -> Result<(&Event<'de>, Span)> {
        self.fill()?;
        Ok(match self.frames.last() {
            Some(f) => match &f.recs[f.next] {
                Rec::Ev(ev, span) => (ev, *span),
                Rec::Alias(..) => unreachable!("filled"),
            },
            None => {
                let (ev, span) = self.peeked.as_ref().expect("filled");
                (ev, *span)
            }
        })
    }

    /// The next event, aliases replayed.
    fn next(&mut self) -> Result<(Event<'de>, Span)> {
        self.fill()?;
        match self.next_rec()? {
            Rec::Ev(mut ev, span) => {
                if std::mem::take(&mut self.untag)
                    && let Event::Scalar { tag, .. }
                    | Event::MappingStart { tag, .. }
                    | Event::SequenceStart { tag, .. } = &mut ev
                {
                    *tag = None;
                }
                Ok((ev, span))
            }
            Rec::Alias(..) => unreachable!("filled"),
        }
    }

    /// What the next scalar resolves to (`None` for anything else),
    /// without taking it.
    fn peek_kind(&mut self) -> Result<Option<Kind>> {
        let untag = self.untag;
        Ok(match self.peek()?.0 {
            Event::Scalar {
                value, tag, style, ..
            } => Some(schema::kind(
                value,
                *style,
                if untag { None } else { tag_of(tag) },
            )),
            _ => None,
        })
    }

    /// The next node's items, aliases as themselves.
    fn capture(&mut self) -> Result<Rc<[Rec<'de>]>> {
        let mut out = Vec::new();
        let mut open = 0usize;
        loop {
            let rec = self.next_rec()?;
            if rec.opens() {
                open += 1;
            } else if rec.closes() {
                open -= 1;
            }
            out.push(rec);
            if open == 0 {
                return Ok(out.into());
            }
        }
    }

    /// Skip the next node without replaying its aliases.
    fn skip(&mut self) -> Result<()> {
        let mut open = 0usize;
        loop {
            let rec = self.next_rec()?;
            if rec.opens() {
                open += 1;
            } else if rec.closes() {
                open -= 1;
            }
            if open == 0 {
                return Ok(());
            }
        }
    }

    fn enter(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > self.max_depth {
            return Err(self.locate(
                Error::new(
                    ErrorKind::Depth,
                    format!(
                        "collections are nested more than {} levels deep",
                        self.max_depth
                    ),
                ),
                self.at,
            ));
        }
        Ok(())
    }

    /// The start of a document: `Ok(false)` for a stream without one.
    pub(super) fn begin(&mut self) -> Result<bool> {
        if matches!(self.live()?.0, Event::StreamStart) {
            self.peeked = None;
        }
        match self.live()?.0 {
            Event::DocumentStart { .. } => {
                self.peeked = None;
                // Anchors belong to their document.
                self.anchors.clear();
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Whether the document just begun has no content (an empty document,
    /// or one of only comments): if so, it is skipped, through its end.
    pub(super) fn skip_if_empty(&mut self) -> Result<bool> {
        let empty = matches!(
            self.peek()?.0,
            Event::Scalar { value, style: ScalarStyle::Plain, anchor: None, tag: None, .. }
                if value.is_empty()
        );
        if empty {
            self.next()?;
            self.end_document()?;
        }
        Ok(empty)
    }

    /// The end of a document, before another one or the end of the stream.
    pub(super) fn end_document(&mut self) -> Result<()> {
        let (ev, span) = self.live()?;
        let span = *span;
        if matches!(ev, Event::DocumentEnd { .. }) {
            self.peeked = None;
            return Ok(());
        }
        Err(self.locate(
            Error::new(ErrorKind::Syntax, "expected the end of the document"),
            span,
        ))
    }

    /// The end of the document, and of the stream: a second document is
    /// an error.
    pub(super) fn end(&mut self) -> Result<()> {
        if matches!(self.live()?.0, Event::DocumentEnd { .. }) {
            self.peeked = None;
        }
        let (ev, span) = self.live()?;
        let (ends, another, span) = (
            matches!(ev, Event::StreamEnd),
            matches!(ev, Event::DocumentStart { .. }),
            *span,
        );
        if ends {
            return Ok(());
        }
        let err = if another {
            Error::new(
                ErrorKind::MultipleDocuments,
                "the text holds more than one document: read them all with `from_str_all`",
            )
        } else {
            Error::new(ErrorKind::Syntax, "expected the end of the document")
        };
        Err(self.locate(err, span))
    }

    /// Where the next value starts.
    pub(super) fn here(&mut self) -> Span {
        self.peek().map(|(_, s)| s).unwrap_or(self.at)
    }
}

fn tag_of<'a>(tag: &'a Option<Tag<'_>>) -> Option<&'a str> {
    tag.as_ref().map(|t| t.resolved.as_ref())
}

fn is_merge_key(ev: &Event<'_>) -> bool {
    match ev {
        Event::Scalar {
            value, tag, style, ..
        } => {
            value == "<<"
                && match tag_of(tag) {
                    None => *style == ScalarStyle::Plain,
                    Some(t) => t == "tag:yaml.org,2002:merge",
                }
        }
        _ => false,
    }
}

/// A local tag's name without `!` (`!Circle` → `Circle`), for enums.
fn local_tag<'a>(tag: &'a Option<Tag<'_>>) -> Option<&'a str> {
    let t = tag_of(tag)?;
    t.strip_prefix('!').filter(|n| !n.is_empty())
}

fn unexpected<'a>(ev: &'a Event<'_>) -> de::Unexpected<'a> {
    match ev {
        Event::Scalar {
            value, tag, style, ..
        } => match schema::kind(value, *style, tag_of(tag)) {
            Kind::Null => de::Unexpected::Unit,
            Kind::Bool(b) => de::Unexpected::Bool(b),
            Kind::Int => match schema::int_value(value) {
                Some(i) if i >= 0 => de::Unexpected::Unsigned(u64::try_from(i).unwrap_or(u64::MAX)),
                Some(i) => de::Unexpected::Signed(i64::try_from(i).unwrap_or(i64::MIN)),
                None => de::Unexpected::Other("an integer"),
            },
            Kind::Float => de::Unexpected::Float(schema::float_value(value).unwrap_or(f64::NAN)),
            Kind::Str => de::Unexpected::Str(value),
        },
        Event::SequenceStart { .. } => de::Unexpected::Seq,
        Event::MappingStart { .. } => de::Unexpected::Map,
        _ => de::Unexpected::Other("the end of a collection"),
    }
}

/// A scalar's text as serde gets it: lent from the text when it can be.
fn visit_text<'de, V: Visitor<'de>>(value: Cow<'de, str>, visitor: V) -> Result<V::Value> {
    match value {
        Cow::Borrowed(s) => visitor.visit_borrowed_str(s),
        Cow::Owned(s) => visitor.visit_string(s),
    }
}

fn visit_scalar<'de, V: Visitor<'de>>(
    value: Cow<'de, str>,
    style: ScalarStyle,
    tag: &Option<Tag<'_>>,
    visitor: V,
) -> Result<V::Value> {
    match schema::kind(&value, style, tag_of(tag)) {
        Kind::Null => visitor.visit_unit(),
        Kind::Bool(b) => visitor.visit_bool(b),
        Kind::Int => match schema::int_value(&value) {
            Some(i) => match (i64::try_from(i), u64::try_from(i)) {
                (Ok(i), _) => visitor.visit_i64(i),
                (_, Ok(u)) => visitor.visit_u64(u),
                _ => visitor.visit_i128(i),
            },
            None => match schema::uint_value(&value) {
                Some(u) => visitor.visit_u128(u),
                None => visitor.visit_f64(schema::float_value(&value).unwrap_or(f64::NAN)),
            },
        },
        Kind::Float => visitor.visit_f64(schema::float_value(&value).unwrap_or(f64::NAN)),
        Kind::Str => visit_text(value, visitor),
    }
}

impl<'de> Source<'de> {
    fn collection<V: Visitor<'de>>(
        &mut self,
        ev: Event<'de>,
        span: Span,
        visitor: V,
    ) -> Result<V::Value> {
        self.enter()?;
        let r = match ev {
            Event::SequenceStart { .. } => {
                let mut seq = SeqDe {
                    src: self,
                    index: 0,
                };
                let v = visitor.visit_seq(&mut seq)?;
                seq.finish().map(|()| v)
            }
            Event::MappingStart { .. } => {
                let base = self.keys.len();
                let mut map = MapDe {
                    src: self,
                    base,
                    key: None,
                    value: None,
                    buffered: None,
                };
                let v = visitor.visit_map(&mut map);
                let end = v.and_then(|v| map.finish().map(|()| v));
                self.keys.truncate(base);
                end
            }
            _ => unreachable!("a collection"),
        };
        self.depth -= 1;
        r.map_err(|e| self.locate(e, span))
    }
}

impl<'de> Deserializer<'de> for &mut Source<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        let (ev, span) = self.next()?;
        match ev {
            Event::Scalar {
                value, tag, style, ..
            } => visit_scalar(value, style, &tag, visitor).map_err(|e| self.locate(e, span)),
            Event::SequenceStart { .. } | Event::MappingStart { .. } => {
                self.collection(ev, span, visitor)
            }
            _ => Err(self.locate(Error::new(ErrorKind::Syntax, "expected a value"), span)),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.peek_kind()? == Some(Kind::Null) {
            self.next()?;
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        // Any scalar but a null reads as the text it was written as.
        let kind = self.peek_kind()?;
        if kind.is_none() || kind == Some(Kind::Null) {
            return self.deserialize_any(visitor);
        }
        let (Event::Scalar { value, .. }, span) = self.next()? else {
            unreachable!("a scalar")
        };
        visit_text(value, visitor).map_err(|e| self.locate(e, span))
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
        self.skip()?;
        visitor.visit_unit()
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        let (ev, span) = self.peek()?;
        // `!Variant value`: the tag names the variant.
        let tagged = match ev {
            Event::Scalar { tag, .. }
            | Event::MappingStart { tag, .. }
            | Event::SequenceStart { tag, .. } => local_tag(tag).map(str::to_string),
            _ => None,
        };
        if let Some(variant) = tagged {
            return visitor
                .visit_enum(Tagged { src: self, variant })
                .map_err(|e| self.locate(e, span));
        }
        match ev {
            Event::Scalar { .. } => {
                let (Event::Scalar { value, .. }, _) = self.next()? else {
                    unreachable!("a scalar")
                };
                let value: Cow<'de, str> = value;
                let r = match value {
                    Cow::Borrowed(s) => {
                        visitor.visit_enum(de::value::BorrowedStrDeserializer::new(s))
                    }
                    Cow::Owned(s) => {
                        visitor.visit_enum(de::value::StringDeserializer::<Error>::new(s))
                    }
                };
                r.map_err(|e: Error| self.locate(e, span))
            }
            Event::MappingStart { .. } => {
                self.next()?;
                self.enter()?;
                let r = visitor.visit_enum(OneKey {
                    src: self,
                    key: None,
                });
                let r = r.and_then(|v| match self.next()? {
                    (Event::MappingEnd, _) => Ok(v),
                    _ => Err(de::Error::invalid_type(
                        de::Unexpected::Map,
                        &"an enum: a string, a mapping with one key, or a `!Variant` tag",
                    )),
                });
                self.depth -= 1;
                r.map_err(|e| self.locate(e, span))
            }
            other => {
                let err: Error = de::Error::invalid_type(
                    unexpected(other),
                    &"an enum: a string, a mapping with one key, or a `!Variant` tag",
                );
                Err(self.locate(err, span))
            }
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 bytes byte_buf
        unit unit_struct seq tuple tuple_struct map struct
    }
}

// ---------------------------------------------------------------------
// Sequences
// ---------------------------------------------------------------------

struct SeqDe<'s, 'de> {
    src: &'s mut Source<'de>,
    index: usize,
}

impl<'de> SeqDe<'_, 'de> {
    /// After the visitor: the sequence must end.
    fn finish(&mut self) -> Result<()> {
        match self.src.peek()? {
            (Event::SequenceEnd, _) => {
                self.src.next()?;
                Ok(())
            }
            (_, span) => {
                let mut more = 0;
                while !matches!(self.src.peek()?.0, Event::SequenceEnd) {
                    self.src.skip()?;
                    more += 1;
                }
                self.src.next()?;
                Err(self.src.locate(
                    de::Error::invalid_length(self.index + more, &"fewer items"),
                    span,
                ))
            }
        }
    }
}

impl<'de> SeqAccess<'de> for &mut SeqDe<'_, 'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        let (ev, span) = self.src.peek().map_err(under(Seg::Index(self.index)))?;
        if matches!(ev, Event::SequenceEnd) {
            return Ok(None);
        }
        let i = self.index;
        self.index += 1;
        seed.deserialize(&mut *self.src)
            .map(Some)
            .map_err(|e| self.src.locate(e, span))
            .map_err(under(Seg::Index(i)))
    }
}

// ---------------------------------------------------------------------
// Mappings
// ---------------------------------------------------------------------

/// A mapping entry's key and value, recorded.
type Entry<'de> = (Rc<[Rec<'de>]>, Rc<[Rec<'de>]>);

struct MapDe<'s, 'de> {
    src: &'s mut Source<'de>,
    /// Where this mapping's keys start in `src.keys`.
    base: usize,
    /// The current key's text, for error paths.
    key: Option<Cow<'de, str>>,
    /// The current entry's recorded value, when buffered.
    value: Option<Rc<[Rec<'de>]>>,
    /// After a merge key: the entries left to give.
    buffered: Option<std::vec::IntoIter<Entry<'de>>>,
}

/// A recorded node's text, if it's a scalar (through an alias).
fn rec_text<'de>(recs: &[Rec<'de>]) -> Option<Cow<'de, str>> {
    match recs {
        [Rec::Ev(Event::Scalar { value, .. }, _)] => Some(value.clone()),
        [Rec::Alias(inner, _)] => rec_text(inner),
        _ => None,
    }
}

/// The node `recs` stands for, through aliases.
fn deref<'de>(recs: &Rc<[Rec<'de>]>) -> Rc<[Rec<'de>]> {
    match &recs[..] {
        [Rec::Alias(inner, _)] => deref(inner),
        _ => recs.clone(),
    }
}

/// The end (exclusive) of the node starting at `recs[i]`.
fn node_end(recs: &[Rec<'_>], i: usize) -> usize {
    let mut open = 0usize;
    for (j, r) in recs.iter().enumerate().skip(i) {
        if r.opens() {
            open += 1;
        } else if r.closes() {
            open -= 1;
        }
        if open == 0 {
            return j + 1;
        }
    }
    recs.len()
}

/// The mappings a merge key's value names: a mapping, or a sequence of
/// them (each may be an alias). `None` for anything else, which makes `<<`
/// an ordinary key.
fn merge_sources<'de>(value: &Rc<[Rec<'de>]>) -> Option<Vec<Rc<[Rec<'de>]>>> {
    let value = deref(value);
    match value.first()? {
        Rec::Ev(Event::MappingStart { .. }, _) => Some(vec![value]),
        Rec::Ev(Event::SequenceStart { .. }, _) => {
            let mut maps = Vec::new();
            let mut i = 1;
            while i < value.len() && !value[i].closes() {
                let end = node_end(&value, i);
                let item = deref(&value[i..end].into());
                if !matches!(item.first(), Some(Rec::Ev(Event::MappingStart { .. }, _))) {
                    return None;
                }
                maps.push(item);
                i = end;
            }
            Some(maps)
        }
        _ => None,
    }
}

/// The entries of the recorded mapping `recs`, its own merges applied.
/// `done` holds the mappings already merged (by address): merging one
/// again adds nothing.
fn entries_of<'de>(
    recs: &Rc<[Rec<'de>]>,
    depth: usize,
    done: &mut HashSet<usize>,
) -> Vec<Entry<'de>> {
    let mut own: Vec<Entry<'de>> = Vec::new();
    let mut merge: Option<(usize, Vec<Rc<[Rec<'de>]>>)> = None;
    let mut i = 1;
    while i < recs.len() && !recs[i].closes() {
        let k_end = node_end(recs, i);
        let v_end = node_end(recs, k_end);
        let key: Rc<[Rec<'de>]> = recs[i..k_end].into();
        let value: Rc<[Rec<'de>]> = recs[k_end..v_end].into();
        let is_merge = matches!(&key[..], [Rec::Ev(ev, _)] if is_merge_key(ev));
        match merge_sources(&value).filter(|_| is_merge) {
            Some(maps) => merge = Some((own.len(), maps)),
            None => own.push((key, value)),
        }
        i = v_end;
    }
    let Some((at, maps)) = merge else {
        return own;
    };
    let mut taken: HashSet<Cow<'de, str>> = own.iter().filter_map(|(k, _)| rec_text(k)).collect();
    let mut merged = Vec::new();
    if depth < MERGE_DEPTH {
        for m in maps {
            if !done.insert(Rc::as_ptr(&m).cast::<()>().addr()) {
                continue;
            }
            for (k, v) in entries_of(&m, depth + 1, done) {
                if let Some(t) = rec_text(&k)
                    && !taken.insert(t)
                {
                    continue;
                }
                merged.push((k, v));
            }
        }
    }
    let rest = own.split_off(at);
    own.extend(merged);
    own.extend(rest);
    own
}

impl<'de> MapDe<'_, 'de> {
    /// A key the type refuses (an unknown field) is an error about it: the
    /// path has the key (allocated only for an error).
    fn about_key<T>(&self, r: Result<T>) -> Result<T> {
        match &self.key {
            Some(k) => r.map_err(|e| e.within(&Path::from(vec![Seg::key(k.as_ref())]))),
            None => r,
        }
    }

    /// A merge key is next: buffer the rest of the mapping, then give the
    /// merged entries (where the merge key is) and the rest.
    fn merge(&mut self) -> Result<()> {
        let key = self.src.capture()?;
        let value = self.src.capture()?;
        let mut rest: Vec<Entry<'de>> = Vec::new();
        while !matches!(self.src.peek()?.0, Event::MappingEnd) {
            let k = self.src.capture()?;
            let v = self.src.capture()?;
            rest.push((k, v));
        }
        self.src.next()?;
        let mut entries = Vec::new();
        match merge_sources(&value) {
            None => entries.push((key, value)),
            Some(maps) => {
                let mut taken: HashSet<Cow<'de, str>> = self.src.keys[self.base..]
                    .iter()
                    .cloned()
                    .chain(rest.iter().filter_map(|(k, _)| rec_text(k)))
                    .collect();
                let mut done = HashSet::new();
                for m in maps {
                    if !done.insert(Rc::as_ptr(&m).cast::<()>().addr()) {
                        continue;
                    }
                    for (k, v) in entries_of(&m, 1, &mut done) {
                        if let Some(t) = rec_text(&k)
                            && !taken.insert(t)
                        {
                            continue;
                        }
                        entries.push((k, v));
                    }
                }
            }
        }
        entries.extend(rest);
        self.buffered = Some(entries.into_iter());
        Ok(())
    }

    /// After the visitor: the mapping must end.
    fn finish(&mut self) -> Result<()> {
        if let Some(rest) = &mut self.buffered {
            if rest.len() == 0 {
                return Ok(());
            }
        } else {
            match self.src.peek()? {
                (Event::MappingEnd, _) => {
                    self.src.next()?;
                    return Ok(());
                }
                (
                    Event::Scalar { .. } | Event::MappingStart { .. } | Event::SequenceStart { .. },
                    _,
                ) => {}
                (_, span) => {
                    return Err(self
                        .src
                        .locate(Error::new(ErrorKind::Syntax, "expected a key"), span));
                }
            }
        }
        let span = self.src.here();
        Err(self.src.locate(
            Error::new(
                ErrorKind::Type,
                "the mapping has more entries than were read",
            ),
            span,
        ))
    }
}

impl<'de> MapAccess<'de> for &mut MapDe<'_, 'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        if let Some(rest) = &mut self.buffered {
            let Some((k, v)) = rest.next() else {
                return Ok(None);
            };
            self.key = rec_text(&k);
            self.value = Some(v);
            self.src.frames.push(Frame { recs: k, next: 0 });
            let r = seed.deserialize(&mut *self.src).map(Some);
            return self.about_key(r);
        }
        let (ev, _) = self.src.peek()?;
        if matches!(ev, Event::MappingEnd) {
            return Ok(None);
        }
        if is_merge_key(ev) {
            self.merge()?;
            return self.next_key_seed(seed);
        }
        self.key = match ev {
            Event::Scalar { value, .. } => Some(value.clone()),
            _ => None,
        };
        if let Some(k) = &self.key {
            self.src.keys.push(k.clone());
        }
        let r = seed.deserialize(&mut *self.src).map(Some);
        self.about_key(r)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        if let Some(v) = self.value.take() {
            self.src.frames.push(Frame { recs: v, next: 0 });
        }
        let span = self.src.here();
        let r = seed
            .deserialize(&mut *self.src)
            .map_err(|e| self.src.locate(e, span));
        // The key's path only if there is an error (it allocates).
        match &self.key {
            Some(k) => r.map_err(|e| e.within(&Path::from(vec![Seg::key(k.as_ref())]))),
            None => r,
        }
    }
}

// ---------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------

/// `{Variant: value}`.
struct OneKey<'s, 'de> {
    src: &'s mut Source<'de>,
    key: Option<String>,
}

impl<'de> EnumAccess<'de> for OneKey<'_, 'de> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(mut self, seed: V) -> Result<(V::Value, Self)> {
        if let (Event::Scalar { value, .. }, _) = self.src.peek()? {
            self.key = Some(value.to_string());
        }
        let v = seed.deserialize(&mut *self.src)?;
        Ok((v, self))
    }
}

impl<'de> OneKey<'_, 'de> {
    fn under<T>(&self, r: Result<T>) -> Result<T> {
        match &self.key {
            Some(k) => r.map_err(|e| e.within(&Path::from(vec![Seg::key(k.as_str())]))),
            None => r,
        }
    }
}

impl<'de> VariantAccess<'de> for OneKey<'_, 'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        let r = de::Deserialize::deserialize(&mut *self.src);
        self.under(r)
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value> {
        let r = seed.deserialize(&mut *self.src);
        self.under(r)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value> {
        let r = self.src.deserialize_any(visitor);
        self.under(r)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        let r = self.src.deserialize_any(visitor);
        self.under(r)
    }
}

/// `!Variant value`.
struct Tagged<'s, 'de> {
    src: &'s mut Source<'de>,
    variant: String,
}

impl<'de> EnumAccess<'de> for Tagged<'_, 'de> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self)> {
        let v = seed.deserialize(de::value::StrDeserializer::<Error>::new(&self.variant))?;
        Ok((v, self))
    }
}

impl<'de> VariantAccess<'de> for Tagged<'_, 'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        // `!Variant` alone, or with an empty value.
        self.src.untag = true;
        match self.src.next()? {
            (Event::Scalar { value, .. }, _) if value.is_empty() => Ok(()),
            (ev, span) => Err(self.src.locate(
                de::Error::invalid_type(unexpected(&ev), &"a variant without data"),
                span,
            )),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value> {
        self.src.untag = true;
        seed.deserialize(&mut *self.src)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value> {
        self.src.untag = true;
        self.src.deserialize_any(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        self.src.untag = true;
        self.src.deserialize_any(visitor)
    }
}

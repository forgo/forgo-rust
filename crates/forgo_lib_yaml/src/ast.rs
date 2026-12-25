use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use crate::emitter::Emitter;
use crate::error::{Error, ErrorKind};
pub use crate::syntax::{BlockHeader, Chomping};
use crate::text::Text;

/// A scalar value. Plain scalars are typed by the YAML 1.2 core schema;
/// quoted and block scalars are always strings, and tags such as `!!str`
/// override.
#[derive(Clone, Debug, PartialEq)]
pub enum Scalar {
    /// A string.
    Str(Text),
    /// `true` or `false`, in any core-schema spelling (`True`, `FALSE`).
    Bool(bool),
    /// An integer or float, kept as written (`0x1F`, `1e3`, `.inf`).
    Num {
        /// The number as written.
        text: Text,
    },
    /// `null`, `~`, an empty value, or another core-schema spelling.
    Null,
}

impl Scalar {
    // ========================================================================
    // Type Guards
    // ========================================================================

    /// Is this a string?
    #[inline]
    pub fn is_str(&self) -> bool {
        matches!(self, Scalar::Str(_))
    }

    /// Is this a boolean?
    #[inline]
    pub fn is_bool(&self) -> bool {
        matches!(self, Scalar::Bool(_))
    }

    /// Is this a number?
    #[inline]
    pub fn is_num(&self) -> bool {
        matches!(self, Scalar::Num { .. })
    }

    /// Is this null?
    #[inline]
    pub fn is_null(&self) -> bool {
        matches!(self, Scalar::Null)
    }

    // ========================================================================
    // Type Conversions
    // ========================================================================

    /// The string, if this is one.
    #[inline]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Scalar::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The boolean, if this is one.
    #[inline]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Scalar::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The value as a signed integer (decimal, `0o` octal or `0x` hex).
    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Scalar::Num { text } => crate::schema::int_value(text)?.try_into().ok(),
            _ => None,
        }
    }

    /// The value as a float, including integers and `.inf`/`.nan`.
    #[inline]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Scalar::Num { text } => crate::schema::float_value(text),
            _ => None,
        }
    }

    /// The value as an unsigned integer (decimal, `0o` octal or `0x` hex).
    #[inline]
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Scalar::Num { text } => crate::schema::int_value(text)?.try_into().ok(),
            _ => None,
        }
    }

    /// A number's text as written.
    #[inline]
    pub fn num_text(&self) -> Option<&str> {
        match self {
            Scalar::Num { text } => Some(text),
            _ => None,
        }
    }
}

impl fmt::Display for Scalar {
    /// The value as text: a string itself, `true` or `false`, a number as
    /// written, or `null`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Scalar::Str(s) => f.write_str(s),
            Scalar::Bool(b) => write!(f, "{b}"),
            Scalar::Num { text } => f.write_str(text),
            Scalar::Null => f.write_str("null"),
        }
    }
}

/// How a node is written. Parsed nodes record theirs; the emitter honors
/// a style when the value allows it (see [`Meta::style`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    /// A plain scalar.
    Plain,
    /// `'single quoted'`
    SingleQuoted,
    /// `"double quoted"`
    DoubleQuoted,
    /// A `|` block scalar and its header indicators.
    Literal(BlockHeader),
    /// A `>` block scalar and its header indicators.
    Folded(BlockHeader),
    /// A block collection (indented entries, `- ` items).
    Block,
    /// A flow collection (`[a, b]`, `{a: 1}`).
    Flow,
}

/// The byte range a parsed node had in its source, if it has one (eight
/// bytes: `start` is `NO_SPAN` for none).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceSpan {
    start: u32,
    end: u32,
}

/// The `start` of a node without a span.
const NO_SPAN: u32 = u32::MAX;

impl Default for SourceSpan {
    #[inline]
    fn default() -> Self {
        SourceSpan::NONE
    }
}

impl fmt::Debug for SourceSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SourceSpan").field(&self.range()).finish()
    }
}

impl SourceSpan {
    const NONE: SourceSpan = SourceSpan {
        start: NO_SPAN,
        end: NO_SPAN,
    };

    /// `start..end`, or none past 4 GiB.
    #[inline]
    fn new(start: Option<u32>, end: Option<u32>) -> Self {
        match (start, end) {
            (Some(start), Some(end)) if start != NO_SPAN => SourceSpan { start, end },
            _ => SourceSpan::NONE,
        }
    }

    #[inline]
    pub(crate) fn from_span(span: crate::syntax::Span) -> Self {
        SourceSpan::new(
            u32::try_from(span.start.index).ok(),
            u32::try_from(span.end.index).ok(),
        )
    }

    #[inline]
    pub(crate) fn set_end(&mut self, end: usize) {
        if self.start != NO_SPAN
            && let Ok(end) = u32::try_from(end)
        {
            self.end = end;
        }
    }

    /// The same span `by` bytes later (for a piece of a stream parsed on
    /// its own); none past 4 GiB.
    pub(crate) fn shift(&mut self, by: u32) {
        if self.start != NO_SPAN {
            *self = SourceSpan::new(self.start.checked_add(by), self.end.checked_add(by));
        }
    }

    /// The same span `by` bytes earlier (from the start of a document's own
    /// text instead of its stream's).
    pub(crate) fn shift_back(&mut self, by: u32) {
        if self.start != NO_SPAN {
            *self = SourceSpan::new(self.start.checked_sub(by), self.end.checked_sub(by));
        }
    }

    /// The node's byte range in the source, if it was parsed.
    #[inline]
    pub(crate) fn range(&self) -> Option<std::ops::Range<usize>> {
        (self.start != NO_SPAN).then_some(self.start as usize..self.end as usize)
    }
}

/// Where a parsed document came from: the source text, the document's
/// byte range in it, and its document-level fields as parsed. Writing a
/// document back copies the source text of everything that didn't change
/// (see `preserve`). Ignored by `==`.
#[derive(Clone, Default)]
pub(crate) struct Origin {
    /// The whole source stream (shared by its documents).
    pub(crate) source: Option<Arc<str>>,
    /// This document's byte range in `source`.
    pub(crate) range: (usize, usize),
    /// A mutable borrow of the tree was handed out, so it may differ from
    /// the source.
    pub(crate) touched: bool,
    /// The document as parsed, kept when the tree is first handed out to
    /// change (its spans from the start of the document's own text), so
    /// writing it back needn't parse the source again.
    pub(crate) original: Option<Box<Document>>,
    pub(crate) yaml_version: Option<(u8, u8)>,
    pub(crate) tag_handles: Vec<(String, String)>,
    pub(crate) explicit_start: bool,
    pub(crate) explicit_end: bool,
}

impl PartialEq for Origin {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl fmt::Debug for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.source {
            Some(_) => write!(f, "Origin({}..{})", self.range.0, self.range.1),
            None => f.write_str("Origin(None)"),
        }
    }
}

/// A node's presentation: its comments, anchor, tag and style.
///
/// Parsed nodes record theirs, and writing keeps them; nodes built in code
/// start with none, and the emitter chooses. Two `Meta`s are equal when
/// they present a node the same way: where the node was in its source
/// doesn't count.
#[derive(Clone, Debug, Default)]
pub struct Meta {
    pub(crate) style: Option<Style>,
    /// How a plain null or boolean was spelled, if not `null`, `true` or
    /// `false`.
    pub(crate) spelling: Option<Spelling>,
    pub(crate) span: SourceSpan,
    /// What most nodes don't have, kept apart so the common node stays
    /// small: comments, anchor and tag.
    pub(crate) rare: Option<Box<Rare>>,
}

/// The parts of a [`Meta`] that most nodes don't have.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rare {
    pub(crate) leading_comments: Vec<String>,
    pub(crate) trailing_comment: Option<String>,
    pub(crate) anchor: Option<String>,
    pub(crate) tag: Option<String>,
}

/// A core-schema spelling of a null or a boolean: what a plain scalar can
/// be written as and still read as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spelling {
    /// Nothing: `key:`.
    Empty,
    /// `~`
    Tilde,
    /// `null`
    Null,
    /// `Null`
    NullTitle,
    /// `NULL`
    NullUpper,
    /// `true`
    True,
    /// `True`
    TrueTitle,
    /// `TRUE`
    TrueUpper,
    /// `false`
    False,
    /// `False`
    FalseTitle,
    /// `FALSE`
    FalseUpper,
}

impl Spelling {
    /// The spelling of `text`, if it is one.
    pub(crate) fn of(text: &str) -> Option<Spelling> {
        Some(match text {
            "" => Spelling::Empty,
            "~" => Spelling::Tilde,
            "null" => Spelling::Null,
            "Null" => Spelling::NullTitle,
            "NULL" => Spelling::NullUpper,
            "true" => Spelling::True,
            "True" => Spelling::TrueTitle,
            "TRUE" => Spelling::TrueUpper,
            "false" => Spelling::False,
            "False" => Spelling::FalseTitle,
            "FALSE" => Spelling::FalseUpper,
            _ => return None,
        })
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Spelling::Empty => "",
            Spelling::Tilde => "~",
            Spelling::Null => "null",
            Spelling::NullTitle => "Null",
            Spelling::NullUpper => "NULL",
            Spelling::True => "true",
            Spelling::TrueTitle => "True",
            Spelling::TrueUpper => "TRUE",
            Spelling::False => "false",
            Spelling::FalseTitle => "False",
            Spelling::FalseUpper => "FALSE",
        }
    }
}

impl PartialEq for Meta {
    fn eq(&self, other: &Meta) -> bool {
        self.style == other.style
            && self.leading_comments() == other.leading_comments()
            && self.trailing_comment() == other.trailing_comment()
            && self.anchor() == other.anchor()
            && self.tag() == other.tag()
            && self.spelling == other.spelling
    }
}

impl Meta {
    /// The rare parts, made if needed.
    #[inline]
    pub(crate) fn rare_mut(&mut self) -> &mut Rare {
        self.rare.get_or_insert_with(Box::default)
    }

    /// The comments above, taken out.
    #[inline]
    pub(crate) fn take_leading(&mut self) -> Vec<String> {
        self.rare
            .as_mut()
            .map(|r| std::mem::take(&mut r.leading_comments))
            .unwrap_or_default()
    }

    /// The comment on the node's line, taken out.
    #[inline]
    pub(crate) fn take_trailing(&mut self) -> Option<String> {
        self.rare.as_mut().and_then(|r| r.trailing_comment.take())
    }

    /// The anchor, taken out.
    #[inline]
    pub(crate) fn take_anchor(&mut self) -> Option<String> {
        self.rare.as_mut().and_then(|r| r.anchor.take())
    }

    /// Add comments above (none: nothing changes).
    #[inline]
    pub(crate) fn add_leading(&mut self, comments: &mut Vec<String>) {
        if !comments.is_empty() {
            self.rare_mut().leading_comments.append(comments);
        }
    }
}

impl Meta {
    /// The full-line comments above the node (or above its mapping entry),
    /// one per line, without `#` and trimmed.
    #[inline]
    pub fn leading_comments(&self) -> &[String] {
        self.rare.as_ref().map_or(&[], |r| &r.leading_comments)
    }

    /// Set the comments above the node, one per line (without `#`).
    #[inline]
    pub fn set_leading_comments(&mut self, comments: Vec<String>) {
        if !comments.is_empty() || self.rare.is_some() {
            self.rare_mut().leading_comments = comments;
        }
    }

    /// The comment at the end of the node's line, without `#` and trimmed.
    #[inline]
    pub fn trailing_comment(&self) -> Option<&str> {
        self.rare.as_ref()?.trailing_comment.as_deref()
    }

    /// Set (or, with `None`, remove) the comment at the end of the node's
    /// line (without `#`).
    #[inline]
    pub fn set_trailing_comment(&mut self, comment: Option<String>) {
        if comment.is_some() || self.rare.is_some() {
            self.rare_mut().trailing_comment = comment;
        }
    }

    /// The anchor's name, without `&`.
    #[inline]
    pub fn anchor(&self) -> Option<&str> {
        self.rare.as_ref()?.anchor.as_deref()
    }

    /// Set (or remove) the anchor (without `&`).
    #[inline]
    pub fn set_anchor(&mut self, anchor: Option<String>) {
        if anchor.is_some() || self.rare.is_some() {
            self.rare_mut().anchor = anchor;
        }
    }

    /// The tag as written: `!local`, `!!str`, `!e!suffix` or `!<uri>`.
    #[inline]
    pub fn tag(&self) -> Option<&str> {
        self.rare.as_ref()?.tag.as_deref()
    }

    /// Set (or remove) the tag, written as it should appear (`!!str`).
    #[inline]
    pub fn set_tag(&mut self, tag: Option<String>) {
        if tag.is_some() || self.rare.is_some() {
            self.rare_mut().tag = tag;
        }
    }

    /// How the node was written; `None` lets the emitter choose. The
    /// emitter uses a style when the value allows it (a string with a line
    /// break can't be plain, say).
    #[inline]
    pub fn style(&self) -> Option<Style> {
        self.style
    }

    /// Set (or clear) the style.
    #[inline]
    pub fn set_style(&mut self, style: Option<Style>) {
        self.style = style;
    }

    /// How a plain null or boolean was spelled (`~`, `Null`, `True`, or
    /// empty), when not `null`, `true` or `false`; writing keeps it.
    #[inline]
    pub fn spelling(&self) -> Option<&str> {
        self.spelling.map(Spelling::as_str)
    }

    /// Set (or clear) a null's or boolean's spelling: one of the core
    /// schema's (`~`, `Null`, `NULL`, empty; `True`, `FALSE`...), and
    /// written only where it reads back as the same value (`~` for a null,
    /// `True` for `true`). Any other text clears it.
    #[inline]
    pub fn set_spelling(&mut self, spelling: Option<&str>) {
        self.spelling = spelling.and_then(Spelling::of);
    }

    /// Single- or double-quoted.
    #[inline]
    pub fn is_quoted(&self) -> bool {
        matches!(self.style, Some(Style::SingleQuoted | Style::DoubleQuoted))
    }

    /// A literal or folded block scalar, or a block collection.
    #[inline]
    pub fn is_block(&self) -> bool {
        matches!(
            self.style,
            Some(Style::Literal(_) | Style::Folded(_) | Style::Block)
        )
    }

    /// A flow collection.
    #[inline]
    pub fn is_flow(&self) -> bool {
        self.style == Some(Style::Flow)
    }
}

/// A node with its presentation: the value ([`Node`]) and its comments,
/// anchor, tag and style ([`Meta`]).
///
/// Build one from a value (`Elem::from(3)`, `"text".into()`) or with the
/// constructors, and add presentation with the `with_*` methods:
///
/// ```
/// use forgo_lib_yaml::{Document, Elem};
///
/// let mut doc = Document::parse("name: web\n")?;
/// doc.set("replicas", Elem::from(3).with_trailing_comment("scaled by CI"))?;
/// assert_eq!(doc.to_string(), "name: web\nreplicas: 3 # scaled by CI\n");
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Elem {
    pub(crate) node: Node,
    pub(crate) meta: Meta,
}

impl Elem {
    /// An element with no comments, properties or style.
    #[inline]
    pub fn new(node: Node) -> Elem {
        Elem {
            node,
            meta: Meta::default(),
        }
    }

    /// An empty mapping.
    #[inline]
    pub fn map() -> Elem {
        Elem::new(Node::map())
    }

    /// An empty sequence.
    #[inline]
    pub fn seq() -> Elem {
        Elem::new(Node::seq())
    }

    /// A string. The emitter quotes it only when it has to.
    #[inline]
    pub fn string(s: impl Into<Text>) -> Elem {
        Elem::new(Node::string(s))
    }

    /// An integer ([`Node::int`]).
    #[inline]
    pub fn int(i: impl Into<i128>) -> Elem {
        Elem::new(Node::int(i))
    }

    /// A float ([`Node::float`]).
    #[inline]
    pub fn float(f: f64) -> Elem {
        Elem::new(Node::float(f))
    }

    /// A boolean.
    #[inline]
    pub fn boolean(b: bool) -> Elem {
        Elem::new(Node::boolean(b))
    }

    /// A null.
    #[inline]
    pub fn null() -> Elem {
        Elem::new(Node::null())
    }

    /// With a comment at the end of its line (without `#`).
    #[inline]
    pub fn with_trailing_comment(mut self, comment: impl Into<String>) -> Elem {
        self.meta.rare_mut().trailing_comment = Some(comment.into());
        self
    }

    /// With one more full-line comment above it (without `#`).
    #[inline]
    pub fn with_leading_comment(mut self, comment: impl Into<String>) -> Elem {
        self.meta.rare_mut().leading_comments.push(comment.into());
        self
    }

    /// With an anchor (`&name`), for aliases to refer to.
    #[inline]
    pub fn with_anchor(mut self, anchor: impl Into<String>) -> Elem {
        self.meta.rare_mut().anchor = Some(anchor.into());
        self
    }

    /// With a tag, written as it should appear (`!!str`, `!local`).
    #[inline]
    pub fn with_tag(mut self, tag: impl Into<String>) -> Elem {
        self.meta.rare_mut().tag = Some(tag.into());
        self
    }

    /// With a style, used when the value allows it.
    #[inline]
    pub fn with_style(mut self, style: Style) -> Elem {
        self.meta.style = Some(style);
        self
    }

    /// Written in block style: a literal block scalar for a string, block
    /// layout for a collection.
    #[inline]
    pub fn prefer_block(self) -> Elem {
        let style = match self.node {
            Node::Map(_) | Node::Seq(_) => Style::Block,
            _ => Style::Literal(BlockHeader::default()),
        };
        self.with_style(style)
    }

    /// Written in flow style: `[a, b]`, `{a: 1}`.
    #[inline]
    pub fn prefer_flow(self) -> Elem {
        self.with_style(Style::Flow)
    }

    /// A string written double-quoted.
    #[inline]
    pub fn prefer_quoted(self) -> Elem {
        self.with_style(Style::DoubleQuoted)
    }

    /// The value.
    #[inline]
    pub fn node(&self) -> &Node {
        &self.node
    }

    /// The value, to change in place (the element keeps its comments and
    /// properties).
    #[inline]
    pub fn node_mut(&mut self) -> &mut Node {
        &mut self.node
    }

    /// The value, taken out of the element.
    #[inline]
    pub fn into_node(self) -> Node {
        self.node
    }

    /// Comments, anchor, tag and style.
    #[inline]
    pub fn meta(&self) -> &Meta {
        &self.meta
    }

    /// Comments, anchor, tag and style, to change.
    #[inline]
    pub fn meta_mut(&mut self) -> &mut Meta {
        &mut self.meta
    }

    /// Where the element was in the text it was parsed from, as a byte
    /// range; `None` for elements built in code.
    #[inline]
    pub fn span(&self) -> Option<std::ops::Range<usize>> {
        self.meta.span.range()
    }

    /// Replace the value with `value`, keeping what belongs to this place
    /// in the document: the comments, the anchor (aliases still refer to
    /// it), a string's quoting and a collection's flow or block style.
    /// `value`'s own comments and properties win where it has them. This is
    /// how [`Document::set`] replaces a value.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let mut doc = Document::parse("image: 'app:1.0'  # pinned\n")?;
    /// doc.get_mut("image").unwrap().set("app:1.1");
    /// assert_eq!(doc.to_string(), "image: 'app:1.1'  # pinned\n");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn set(&mut self, value: impl Into<Elem>) {
        let mut new = value.into();
        let old = &mut self.meta;
        if new.meta.leading_comments().is_empty() {
            new.meta.set_leading_comments(old.take_leading());
        }
        if new.meta.trailing_comment().is_none() {
            new.meta.set_trailing_comment(old.take_trailing());
        }
        if new.meta.anchor().is_none() {
            new.meta.set_anchor(old.take_anchor());
        }
        if new.meta.style.is_none() {
            let keep = match (&self.node, &new.node) {
                (Node::Scalar(Scalar::Str(_)), Node::Scalar(Scalar::Str(_))) => old.is_quoted(),
                (Node::Map(_), Node::Map(_)) | (Node::Seq(_), Node::Seq(_)) => true,
                _ => false,
            };
            if keep {
                new.meta.style = old.style;
            }
        }
        *self = new;
    }

    /// The string, if this is one ([`Node::as_str`]).
    #[inline]
    pub fn as_str(&self) -> Option<&str> {
        self.node.as_str()
    }

    /// The boolean, if this is one.
    #[inline]
    pub fn as_bool(&self) -> Option<bool> {
        self.node.as_bool()
    }

    /// The integer, if this is one that fits an `i64`.
    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        self.node.as_i64()
    }

    /// The integer, if this is one that fits a `u64`.
    #[inline]
    pub fn as_u64(&self) -> Option<u64> {
        self.node.as_u64()
    }

    /// The number as a float: a float, or an integer.
    #[inline]
    pub fn as_f64(&self) -> Option<f64> {
        self.node.as_f64()
    }

    /// The mapping, if this is one.
    #[inline]
    pub fn as_map(&self) -> Option<&Mapping> {
        self.node.as_map()
    }

    /// The mapping, to change, if this is one.
    #[inline]
    pub fn as_map_mut(&mut self) -> Option<&mut Mapping> {
        self.node.as_map_mut()
    }

    /// The sequence's items, if this is one.
    #[inline]
    pub fn as_seq(&self) -> Option<&[Elem]> {
        self.node.as_seq()
    }

    /// The sequence's items, to change, if this is one.
    #[inline]
    pub fn as_seq_mut(&mut self) -> Option<&mut Vec<Elem>> {
        self.node.as_seq_mut()
    }

    /// The type, as [`Node::type_name`] names it.
    #[inline]
    pub fn type_name(&self) -> &'static str {
        self.node.type_name()
    }
}

impl From<Node> for Elem {
    fn from(node: Node) -> Elem {
        Elem::new(node)
    }
}

impl From<Scalar> for Elem {
    fn from(scalar: Scalar) -> Elem {
        Elem::new(Node::Scalar(scalar))
    }
}

impl From<Mapping> for Elem {
    fn from(map: Mapping) -> Elem {
        Elem::new(Node::Map(map))
    }
}

impl<T: Into<Elem>> From<Vec<T>> for Elem {
    /// A sequence of the items: `doc.set("args", vec!["--port", "80"])`.
    fn from(items: Vec<T>) -> Elem {
        Elem::new(Node::Seq(items.into_iter().map(Into::into).collect()))
    }
}

impl From<&str> for Elem {
    fn from(s: &str) -> Elem {
        Elem::string(s)
    }
}

impl From<String> for Elem {
    fn from(s: String) -> Elem {
        Elem::string(s)
    }
}

impl From<&String> for Elem {
    fn from(s: &String) -> Elem {
        Elem::string(s.as_str())
    }
}

impl From<std::borrow::Cow<'_, str>> for Elem {
    fn from(s: std::borrow::Cow<'_, str>) -> Elem {
        Elem::string(s)
    }
}

impl From<Text> for Elem {
    fn from(s: Text) -> Elem {
        Elem::string(s)
    }
}

impl From<bool> for Elem {
    fn from(b: bool) -> Elem {
        Elem::boolean(b)
    }
}

macro_rules! from_int {
    ($($t:ty),*) => {$(
        impl From<$t> for Elem {
            fn from(i: $t) -> Elem {
                Elem::int(i)
            }
        }
    )*};
}

from_int!(i8, i16, i32, i64, i128, u8, u16, u32, u64);

impl From<isize> for Elem {
    fn from(i: isize) -> Elem {
        Elem::new(Node::Scalar(Scalar::Num {
            text: int_text(i as i128).into(),
        }))
    }
}

impl From<usize> for Elem {
    fn from(i: usize) -> Elem {
        Elem::new(Node::Scalar(Scalar::Num {
            text: int_text(i as i128).into(),
        }))
    }
}

impl From<u128> for Elem {
    fn from(i: u128) -> Elem {
        let mut text = String::new();
        forgo_lib_num::write_u128(i, &mut text);
        Elem::new(Node::Scalar(Scalar::Num { text: text.into() }))
    }
}

impl From<f64> for Elem {
    fn from(f: f64) -> Elem {
        Elem::float(f)
    }
}

impl From<f32> for Elem {
    /// The float, as the shortest text that reads back as this `f32`.
    fn from(f: f32) -> Elem {
        Elem::new(Node::Scalar(Scalar::Num {
            text: float_text(f, f.is_nan(), f.is_infinite()).into(),
        }))
    }
}

impl<T: Into<Elem>> From<Option<T>> for Elem {
    /// The value, or a null for `None`.
    fn from(value: Option<T>) -> Elem {
        value.map_or_else(Elem::null, Into::into)
    }
}

impl<T: Into<Elem>> FromIterator<T> for Elem {
    /// A sequence of the items.
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Elem {
        Elem::new(Node::Seq(iter.into_iter().map(Into::into).collect()))
    }
}

/// `i` in decimal.
fn int_text(i: i128) -> String {
    let mut text = String::new();
    forgo_lib_num::write_i128(i, &mut text);
    text
}

/// [`float_text`] for an `f64`, without the formatting machinery.
fn f64_text(f: f64) -> String {
    if !f.is_finite() {
        return float_text(f, f.is_nan(), f.is_infinite());
    }
    let mut text = String::new();
    forgo_lib_num::write_f64(f, &mut text);
    text
}

/// The shortest text that reads back as the float `f` (as written by
/// `Debug`, which round-trips), in the core schema's spelling: `.inf`,
/// `-.inf`, `.nan`, and a `.0` or exponent so it can't read as an integer.
fn float_text<F: fmt::Debug>(f: F, nan: bool, infinite: bool) -> String {
    let text = format!("{f:?}");
    if nan {
        return ".nan".into();
    }
    if infinite {
        return if text.starts_with('-') {
            "-.inf".into()
        } else {
            ".inf".into()
        };
    }
    text
}

/// A mapping: its entries, in order. Keys may repeat (YAML forbids it, but
/// parsing keeps them, see [`Document::check_unique_keys`]); looking a key
/// up finds its last entry.
///
/// A `Mapping` is a slice of `(key, value)` entries (it dereferences to
/// one), with methods to look keys up and to add and remove entries.
///
/// ```
/// use forgo_lib_yaml::{Document, Elem, Mapping};
///
/// let mut labels = Mapping::new();
/// labels.set("app", "web");
/// labels.set("tier", "backend");
/// let mut doc = Document::parse("kind: Service\n")?;
/// doc.set("metadata.labels", labels)?;
/// assert_eq!(doc.to_string(), "kind: Service\nmetadata:\n  labels:\n    app: web\n    tier: backend\n");
///
/// let labels = doc.get("metadata.labels").and_then(|v| v.as_map()).unwrap();
/// assert_eq!(labels.get("app").and_then(|v| v.as_str()), Some("web"));
/// assert_eq!(labels.keys().map(|k| k.to_string()).collect::<Vec<_>>(), ["app", "tier"]);
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mapping {
    entries: Vec<(MapKey, Elem)>,
}

impl Mapping {
    /// An empty mapping.
    #[inline]
    pub fn new() -> Mapping {
        Mapping::default()
    }

    /// An empty mapping with room for `capacity` entries.
    #[inline]
    pub fn with_capacity(capacity: usize) -> Mapping {
        Mapping {
            entries: Vec::with_capacity(capacity),
        }
    }

    fn position(&self, key: &str) -> Option<usize> {
        self.entries.iter().rposition(|(k, _)| k.matches_text(key))
    }

    /// The value of `key`: the last entry with a string key equal to it,
    /// or a scalar key written as it (`200`, `true`).
    #[inline]
    pub fn get(&self, key: &str) -> Option<&Elem> {
        self.position(key).map(|i| &self.entries[i].1)
    }

    /// The value of `key`, to change.
    #[inline]
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Elem> {
        self.position(key).map(|i| &mut self.entries[i].1)
    }

    /// Whether `key` has an entry.
    #[inline]
    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    /// Set `key` to `value`: an existing entry gets the new value as
    /// [`Elem::set`] gives it (keeping its comments); otherwise the entry
    /// is added at the end.
    #[inline]
    pub fn set(&mut self, key: &str, value: impl Into<Elem>) {
        match self.position(key) {
            Some(i) => self.entries[i].1.set(value),
            None => self.entries.push((MapKey::new(key), value.into())),
        }
    }

    /// Add an entry at the end if `key` has none; returns whether it did.
    #[inline]
    pub fn insert(&mut self, key: &str, value: impl Into<Elem>) -> bool {
        if self.contains_key(key) {
            return false;
        }
        self.entries.push((MapKey::new(key), value.into()));
        true
    }

    /// Add an entry at the end, even if its key is already there.
    #[inline]
    pub fn push(&mut self, key: impl Into<MapKey>, value: impl Into<Elem>) {
        self.entries.push((key.into(), value.into()));
    }

    /// Add an entry at `index`, moving the entries after it.
    ///
    /// # Panics
    ///
    /// When `index` is past the end.
    #[inline]
    pub fn insert_at(&mut self, index: usize, key: impl Into<MapKey>, value: impl Into<Elem>) {
        self.entries.insert(index, (key.into(), value.into()));
    }

    /// Remove `key`'s entry (the last, if it repeats) and return its value.
    #[inline]
    pub fn remove(&mut self, key: &str) -> Option<Elem> {
        self.position(key).map(|i| self.entries.remove(i).1)
    }

    /// Remove the entry at `index` and return it.
    ///
    /// # Panics
    ///
    /// When `index` is out of bounds.
    #[inline]
    pub fn remove_at(&mut self, index: usize) -> (MapKey, Elem) {
        self.entries.remove(index)
    }

    /// Keep only the entries for which `keep` returns `true`.
    #[inline]
    pub fn retain(&mut self, mut keep: impl FnMut(&MapKey, &mut Elem) -> bool) {
        self.entries.retain_mut(|(k, v)| keep(k, v));
    }

    /// Remove every entry.
    #[inline]
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// The keys, in order.
    #[inline]
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &MapKey> + ExactSizeIterator {
        self.entries.iter().map(|(k, _)| k)
    }

    /// The values, in order.
    #[inline]
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Elem> + ExactSizeIterator {
        self.entries.iter().map(|(_, v)| v)
    }

    /// The values, in order, to change.
    #[inline]
    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Elem> + ExactSizeIterator {
        self.entries.iter_mut().map(|(_, v)| v)
    }

    /// The entries, taken out of the mapping.
    #[inline]
    pub fn into_entries(self) -> Vec<(MapKey, Elem)> {
        self.entries
    }
}

impl std::ops::Deref for Mapping {
    type Target = [(MapKey, Elem)];

    fn deref(&self) -> &[(MapKey, Elem)] {
        &self.entries
    }
}

impl std::ops::DerefMut for Mapping {
    fn deref_mut(&mut self) -> &mut [(MapKey, Elem)] {
        &mut self.entries
    }
}

impl From<Vec<(MapKey, Elem)>> for Mapping {
    fn from(entries: Vec<(MapKey, Elem)>) -> Mapping {
        Mapping { entries }
    }
}

impl<K: Into<MapKey>, V: Into<Elem>> FromIterator<(K, V)> for Mapping {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Mapping {
        Mapping {
            entries: iter
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        }
    }
}

impl<K: Into<MapKey>, V: Into<Elem>> Extend<(K, V)> for Mapping {
    /// Add the entries at the end (as [`Mapping::push`] does).
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        self.entries
            .extend(iter.into_iter().map(|(k, v)| (k.into(), v.into())));
    }
}

impl IntoIterator for Mapping {
    type Item = (MapKey, Elem);
    type IntoIter = std::vec::IntoIter<(MapKey, Elem)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl<'a> IntoIterator for &'a Mapping {
    type Item = &'a (MapKey, Elem);
    type IntoIter = std::slice::Iter<'a, (MapKey, Elem)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter()
    }
}

impl<'a> IntoIterator for &'a mut Mapping {
    type Item = &'a mut (MapKey, Elem);
    type IntoIter = std::slice::IterMut<'a, (MapKey, Elem)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter_mut()
    }
}

/// A mapping key.
#[derive(Clone, Debug, PartialEq)]
pub enum MapKey {
    /// A plain string key without properties (most keys).
    Str(Text),
    /// Any other key: quoted or typed (`"a"`, `200`, `true`, `~`), with
    /// an anchor or tag, an alias, or a collection.
    Complex(Box<Elem>),
}

impl MapKey {
    /// A plain string key.
    #[inline]
    pub fn new(s: impl Into<Text>) -> Self {
        MapKey::Str(s.into())
    }

    /// A key from any element.
    #[inline]
    pub fn from_elem(elem: Elem) -> Self {
        MapKey::Complex(Box::new(elem))
    }

    /// The key's text: a string key, or a scalar key without a string
    /// type (`200`, `true`) as written. `None` for null, alias and
    /// collection keys.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            MapKey::Str(s) => Some(s),
            MapKey::Complex(e) => match &e.node {
                Node::Scalar(Scalar::Str(s)) => Some(s),
                Node::Scalar(Scalar::Num { text }) => Some(text),
                Node::Scalar(Scalar::Bool(true)) => Some("true"),
                Node::Scalar(Scalar::Bool(false)) => Some("false"),
                _ => None,
            },
        }
    }

    /// The element of a `Complex` key.
    #[inline]
    pub fn as_elem(&self) -> Option<&Elem> {
        match self {
            MapKey::Str(_) => None,
            MapKey::Complex(e) => Some(e),
        }
    }

    /// Is this a `Str` key?
    #[inline]
    pub fn is_str(&self) -> bool {
        matches!(self, MapKey::Str(_))
    }

    /// Is this a `Complex` key?
    #[inline]
    pub fn is_complex(&self) -> bool {
        matches!(self, MapKey::Complex(_))
    }
}

impl MapKey {
    /// Does this key match `text`? String and scalar keys compare by their
    /// text; a null key matches any null spelling (`null`, `~`, ...).
    #[inline]
    pub(crate) fn matches_text(&self, text: &str) -> bool {
        if self.as_str() == Some(text) {
            return true;
        }
        matches!(self, MapKey::Complex(e) if matches!(e.node, Node::Scalar(Scalar::Null)))
            && crate::schema::is_null(text)
    }

    /// The key's value as a string, for uniqueness checks (YAML 1.2.2
    /// §3.2.1.1): equal for keys with equal values (`a` and `"a"`, `1` and
    /// `0x1`). Aliases stand for the node they name in `anchors`.
    #[inline]
    pub(crate) fn canonical(&self, anchors: &Anchors<'_>) -> String {
        match self {
            MapKey::Str(s) => format!("s:{s}"),
            MapKey::Complex(e) => canonical_elem(e, anchors, &mut Vec::new()),
        }
    }
}

/// Anchored nodes by name: the latest definition so far in document order.
pub(crate) type Anchors<'a> = std::collections::HashMap<&'a str, &'a Elem>;

fn canonical_elem<'a>(e: &'a Elem, anchors: &Anchors<'a>, resolving: &mut Vec<&'a str>) -> String {
    match &e.node {
        Node::Scalar(Scalar::Str(s)) => format!("s:{s}"),
        Node::Scalar(Scalar::Bool(b)) => format!("b:{b}"),
        Node::Scalar(Scalar::Null) => "n".into(),
        Node::Scalar(Scalar::Num { text }) => match crate::schema::int_value(text) {
            Some(i) if crate::schema::is_int(text) => format!("i:{i}"),
            _ => format!(
                "f:{}",
                crate::schema::float_value(text)
                    .map_or_else(|| text.to_string(), |f| format!("{f:?}"))
            ),
        },
        Node::Alias(a) => match anchors.get(a.as_str()) {
            // A node can't contain an alias to itself as a value.
            Some(target) if !resolving.contains(&a.as_str()) => {
                resolving.push(a);
                let s = canonical_elem(target, anchors, resolving);
                resolving.pop();
                s
            }
            _ => format!("*{a}"),
        },
        Node::Seq(items) => {
            let parts: Vec<String> = items
                .iter()
                .map(|i| canonical_elem(i, anchors, resolving))
                .collect();
            format!("[{}]", parts.join(","))
        }
        Node::Map(entries) => {
            let mut parts: Vec<String> = entries
                .iter()
                .map(|(k, v)| {
                    let k = match k {
                        MapKey::Str(s) => format!("s:{s}"),
                        MapKey::Complex(ke) => canonical_elem(ke, anchors, resolving),
                    };
                    format!("{k}={}", canonical_elem(v, anchors, resolving))
                })
                .collect();
            parts.sort();
            format!("{{{}}}", parts.join(","))
        }
    }
}

// Compare a key with text: string keys and scalar keys by their text.
impl PartialEq<str> for MapKey {
    fn eq(&self, other: &str) -> bool {
        self.matches_text(other)
    }
}

impl PartialEq<String> for MapKey {
    fn eq(&self, other: &String) -> bool {
        self.matches_text(other)
    }
}

impl PartialEq<&str> for MapKey {
    fn eq(&self, other: &&str) -> bool {
        self.matches_text(other)
    }
}

// Display for MapKey
impl fmt::Display for MapKey {
    /// A scalar key's text (`name`, `200`, `true`); other keys as flow
    /// YAML (`[a, b]`, `*alias`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MapKey::Str(s) => f.write_str(s),
            MapKey::Complex(elem) => match &elem.node {
                Node::Scalar(s) => write!(f, "{s}"),
                _ => write!(f, "{elem}"),
            },
        }
    }
}

impl From<Text> for MapKey {
    fn from(s: Text) -> Self {
        MapKey::Str(s)
    }
}

impl From<String> for MapKey {
    fn from(s: String) -> Self {
        MapKey::Str(s.into())
    }
}

impl From<&str> for MapKey {
    fn from(s: &str) -> Self {
        MapKey::Str(s.into())
    }
}

/// A YAML value: a mapping, sequence, scalar or alias.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// A mapping, entries in source order.
    Map(Mapping),
    /// A sequence.
    Seq(Vec<Elem>),
    /// A scalar.
    Scalar(Scalar),
    /// An alias (`*name`) to the node anchored `&name` before it.
    Alias(Text),
}
impl Node {
    /// The type: `mapping`, `sequence`, `string`, `integer`, `float`,
    /// `boolean`, `null` or `alias` (a number is an integer when the core
    /// schema reads it as one).
    pub fn type_name(&self) -> &'static str {
        match self {
            Node::Map(_) => "mapping",
            Node::Seq(_) => "sequence",
            Node::Scalar(Scalar::Str(_)) => "string",
            Node::Scalar(Scalar::Bool(_)) => "boolean",
            Node::Scalar(Scalar::Null) => "null",
            Node::Scalar(Scalar::Num { text }) => {
                if crate::schema::is_int(text) {
                    "integer"
                } else {
                    "float"
                }
            }
            Node::Alias(_) => "alias",
        }
    }

    // ========================================================================
    // Type Guards
    // ========================================================================

    /// Is this a mapping?
    #[inline]
    pub fn is_map(&self) -> bool {
        matches!(self, Node::Map(_))
    }

    /// Is this a sequence?
    #[inline]
    pub fn is_seq(&self) -> bool {
        matches!(self, Node::Seq(_))
    }

    /// Is this a scalar?
    #[inline]
    pub fn is_scalar(&self) -> bool {
        matches!(self, Node::Scalar(_))
    }

    /// Is this an alias?
    #[inline]
    pub fn is_alias(&self) -> bool {
        matches!(self, Node::Alias(_))
    }

    /// Is this a null scalar?
    #[inline]
    pub fn is_null(&self) -> bool {
        matches!(self, Node::Scalar(Scalar::Null))
    }

    // ========================================================================
    // Type Conversions (Safe Downcasts)
    // ========================================================================

    /// The mapping, if this is one.
    #[inline]
    pub fn as_map(&self) -> Option<&Mapping> {
        match self {
            Node::Map(m) => Some(m),
            _ => None,
        }
    }

    /// The mapping, to change, if this is one.
    #[inline]
    pub fn as_map_mut(&mut self) -> Option<&mut Mapping> {
        match self {
            Node::Map(m) => Some(m),
            _ => None,
        }
    }

    /// The sequence's items, if this is one.
    #[inline]
    pub fn as_seq(&self) -> Option<&[Elem]> {
        match self {
            Node::Seq(v) => Some(v),
            _ => None,
        }
    }

    /// The sequence's items, to change, if this is one.
    #[inline]
    pub fn as_seq_mut(&mut self) -> Option<&mut Vec<Elem>> {
        match self {
            Node::Seq(v) => Some(v),
            _ => None,
        }
    }

    /// The scalar, if this is one.
    #[inline]
    pub fn as_scalar(&self) -> Option<&Scalar> {
        match self {
            Node::Scalar(s) => Some(s),
            _ => None,
        }
    }

    /// The scalar, mutably, if this is one.
    #[inline]
    pub fn as_scalar_mut(&mut self) -> Option<&mut Scalar> {
        match self {
            Node::Scalar(s) => Some(s),
            _ => None,
        }
    }

    // ========================================================================
    // Scalar Convenience Methods (delegate to Scalar)
    // ========================================================================

    /// The string, if this is a string scalar.
    #[inline]
    pub fn as_str(&self) -> Option<&str> {
        self.as_scalar().and_then(|s| s.as_str())
    }

    /// The boolean, if this is a boolean scalar.
    #[inline]
    pub fn as_bool(&self) -> Option<bool> {
        self.as_scalar().and_then(|s| s.as_bool())
    }

    /// The integer, if this is one that fits an `i64` (written in decimal,
    /// `0o` octal or `0x` hex).
    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        self.as_scalar().and_then(|s| s.as_i64())
    }

    /// The integer, if this is one that fits a `u64`.
    #[inline]
    pub fn as_u64(&self) -> Option<u64> {
        self.as_scalar().and_then(|s| s.as_u64())
    }

    /// The number as a float: a float (including `.inf` and `.nan`), or an
    /// integer.
    #[inline]
    pub fn as_f64(&self) -> Option<f64> {
        self.as_scalar().and_then(|s| s.as_f64())
    }

    // ========================================================================
    // Node Constructors
    // ========================================================================

    /// An empty mapping.
    #[inline]
    pub fn map() -> Self {
        Node::Map(Mapping::new())
    }

    /// An empty sequence.
    #[inline]
    pub fn seq() -> Self {
        Node::Seq(vec![])
    }

    /// A string.
    #[inline]
    pub fn string(s: impl Into<Text>) -> Self {
        Node::Scalar(Scalar::Str(s.into()))
    }

    /// An integer, written in decimal.
    #[inline]
    pub fn int(i: impl Into<i128>) -> Self {
        Node::Scalar(Scalar::Num {
            text: int_text(i.into()).into(),
        })
    }

    /// A float, written as the shortest text that reads back as the same
    /// float, and as a float rather than an integer: `1.0`, `-0.0`,
    /// `1e-310`, `.inf`, `-.inf`, `.nan`.
    ///
    /// ```
    /// use forgo_lib_yaml::Node;
    ///
    /// assert_eq!(Node::float(1.0).to_string(), "1.0");
    /// assert_eq!(Node::float(f64::NEG_INFINITY).to_string(), "-.inf");
    /// assert_eq!(Node::float(0.1).as_f64(), Some(0.1));
    /// assert_eq!(Node::float(1.0).type_name(), "float");
    /// ```
    #[inline]
    pub fn float(f: f64) -> Self {
        Node::Scalar(Scalar::Num {
            text: f64_text(f).into(),
        })
    }

    /// A boolean.
    #[inline]
    pub fn boolean(b: bool) -> Self {
        Node::Scalar(Scalar::Bool(b))
    }

    /// A null.
    #[inline]
    pub fn null() -> Self {
        Node::Scalar(Scalar::Null)
    }
}

/// A YAML document: the root node, the comments after it, directives and
/// markers. A parsed document also keeps its source text, so writing it
/// (its `Display`, `to_string`) gives it back unchanged except where it
/// was edited.
///
/// Documents compare equal (`==`) when their trees (values, comments,
/// styles) and document fields are equal; where they came from, and how
/// their source broke lines, doesn't matter.
///
/// ```
/// use forgo_lib_yaml::Document;
///
/// let mut doc = Document::parse("replicas: 2   # scaled by CI\n")?;
/// assert_eq!(doc.get_as::<u32>("replicas")?, 2);
/// doc.set("replicas", 3)?;
/// assert_eq!(doc.to_string(), "replicas: 3   # scaled by CI\n");
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
///
/// # Wildcards
///
/// A path with `*` reads every match ([`Document::select`]). An edit with
/// one changes every match or, if one fails, none: the document is left
/// as it was. The steps up to the last `*` select what is there; the steps
/// after it may lead to new values, as they may in a path without
/// wildcards. So `doc.set("jobs.*.permissions.contents", "read")` sets the
/// key in every job, adding it where it's missing, and
/// `doc.remove("jobs.*.steps[0]")` removes the first step of every job
/// that has one.
#[derive(Clone, Debug)]
pub struct Document {
    pub(crate) root: Elem,
    // True if the original input began with at least one blank line (CR, LF, or CRLF).
    pub(crate) had_leading_blank: bool,
    pub(crate) saw_carriage_return: bool,

    /// The `%YAML` directive: `(1, 2)` for `%YAML 1.2`.
    pub(crate) yaml_version: Option<(u8, u8)>,
    /// `%TAG` directives as (handle, prefix): `("!e!", "tag:example.com,2000:")`.
    pub(crate) tag_handles: Vec<(String, String)>,
    /// The document starts with `---`.
    pub(crate) explicit_start: bool,
    /// The document ends with `...`.
    pub(crate) explicit_end: bool,
    /// Comments after the document's last node.
    pub(crate) footer_comments: Vec<String>,
    /// The source stream had no document at all (only comments or nothing).
    pub(crate) no_content: bool,
    /// The source text, for format-preserving output (ignored by `==`).
    pub(crate) origin: Origin,
    /// The file it was read from ([`Document::read`]), for errors (ignored
    /// by `==`).
    pub(crate) file: Option<Arc<Path>>,
    /// Where its aliases point, once a read needed it (ignored by `==`).
    pub(crate) anchors: crate::view::Anchors,
    /// It may hold an alias: false only for a parsed document without any.
    pub(crate) may_alias: bool,
}

impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        self.root == other.root
            && self.footer_comments == other.footer_comments
            && self.yaml_version == other.yaml_version
            && self.tag_handles == other.tag_handles
            && self.explicit_start == other.explicit_start
            && self.explicit_end == other.explicit_end
            && self.is_placeholder() == other.is_placeholder()
    }
}

impl Document {
    /// The `%YAML` directive, if any.
    #[inline]
    pub fn yaml_version(&self) -> Option<(u8, u8)> {
        self.yaml_version
    }
    /// The `%TAG` directives, as (handle, prefix).
    #[inline]
    pub fn tag_handles(&self) -> &[(String, String)] {
        &self.tag_handles
    }
    /// The document starts with `---`.
    #[inline]
    pub fn explicit_start(&self) -> bool {
        self.explicit_start
    }
    /// The document ends with `...`.
    #[inline]
    pub fn explicit_end(&self) -> bool {
        self.explicit_end
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_parts(
        root: Elem,
        had_leading_blank: bool,
        saw_carriage_return: bool,
        yaml_version: Option<(u8, u8)>,
        tag_handles: Vec<(String, String)>,
        explicit_start: bool,
        explicit_end: bool,
        footer_comments: Vec<String>,
        source: Option<(Arc<str>, (usize, usize))>,
    ) -> Self {
        let origin = match source {
            Some((source, range)) => Origin {
                source: Some(source),
                range,
                touched: false,
                original: None,
                yaml_version,
                tag_handles: tag_handles.clone(),
                explicit_start,
                explicit_end,
            },
            None => Origin::default(),
        };
        Document {
            root,
            had_leading_blank,
            saw_carriage_return,
            yaml_version,
            tag_handles,
            explicit_start,
            explicit_end,
            footer_comments,
            no_content: false,
            origin,
            file: None,
            anchors: crate::view::Anchors::default(),
            may_alias: true,
        }
    }

    /// A document for a stream that holds no document, keeping its comments.
    pub(crate) fn empty_with_comments(
        comments: Vec<String>,
        saw_carriage_return: bool,
        source: Option<(Arc<str>, (usize, usize))>,
    ) -> Self {
        let mut d = Document::from_parts(
            Elem::new(Node::Scalar(Scalar::Null)),
            false,
            saw_carriage_return,
            None,
            Vec::new(),
            false,
            false,
            comments,
            source,
        );
        d.no_content = true;
        d.may_alias = false;
        d
    }

    /// A document with `root` and no directives or markers, for building
    /// YAML in code.
    ///
    /// ```
    /// use forgo_lib_yaml::{Document, Elem, Mapping};
    ///
    /// let mut root = Mapping::new();
    /// root.set("name", "demo");
    /// root.set("ports", Elem::from_iter([80, 443]));
    /// assert_eq!(Document::new(root).to_string(), "name: demo\nports:\n  - 80\n  - 443\n");
    /// ```
    pub fn new(root: impl Into<Elem>) -> Self {
        Document::from_parts(
            root.into(),
            false,
            false,
            None,
            Vec::new(),
            false,
            false,
            Vec::new(),
            None,
        )
    }

    /// This document stands in for a stream that has no documents, only
    /// comments (or nothing): it keeps those comments, as footer comments,
    /// so writing it back preserves them. Its root is null. It stops
    /// being a placeholder once its root is set.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("# nothing here yet\n")?;
    /// assert!(doc.is_placeholder());
    /// assert_eq!(doc.to_string(), "# nothing here yet\n");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    #[inline]
    pub fn is_placeholder(&self) -> bool {
        self.no_content && self.root == Elem::new(Node::Scalar(Scalar::Null))
    }

    /// Forget the source layout: from now on writing the document gives the
    /// whole document in the standard layout (two-space indentation,
    /// single spaces, no blank lines) instead of keeping the source text
    /// of unchanged parts. Comments, styles and markers are still kept.
    #[inline]
    pub fn reformat(&mut self) {
        self.origin = Origin::default();
    }

    /// Comments after the document's last node.
    #[inline]
    pub fn footer_comments(&self) -> &[String] {
        &self.footer_comments
    }

    /// Parse one YAML document. Text with only comments (or nothing) gives
    /// a [placeholder](Document::is_placeholder) that keeps its comments.
    ///
    /// ```
    /// use forgo_lib_yaml::{Document, ErrorKind};
    ///
    /// let doc = Document::parse("name: demo\nreplicas: 3\n")?;
    /// assert_eq!(doc.get_as::<u32>("replicas")?, 3);
    ///
    /// let err = Document::parse("a: 1\n---\nb: 2\n").unwrap_err();
    /// assert_eq!(err.kind(), ErrorKind::MultipleDocuments);
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Syntax`] when the text isn't valid YAML (with its line and
    /// column), [`ErrorKind::Depth`] when collections nest deeper than the
    /// limit, and [`ErrorKind::MultipleDocuments`] when the text holds more
    /// than one document: read those as a [`Stream`](crate::Stream).
    #[inline]
    pub fn parse(text: &str) -> Result<Self, Error> {
        crate::compose::compose_one(text, &crate::ParseOptions::default())
    }

    /// [`Document::parse`] with options (the nesting limit).
    ///
    /// # Errors
    ///
    /// As [`Document::parse`].
    #[inline]
    pub fn parse_with(text: &str, options: &crate::ParseOptions) -> Result<Self, Error> {
        crate::compose::compose_one(text, options)
    }

    #[inline]
    pub(crate) fn depth(&self) -> usize {
        tree_depth(&self.root)
    }

    /// The emitter recurses over the tree: a tree deeper than the default
    /// parse limit (built in code) is refused where its layout must be
    /// kept, and written without recursion otherwise.
    pub(crate) fn check_emit_depth(&self) -> Result<(), Error> {
        if self.depth() > EMIT_DEPTH {
            return Err(Error::new(
                ErrorKind::Depth,
                format!("collections are nested more than {EMIT_DEPTH} levels deep"),
            ));
        }
        Ok(())
    }

    /// Decode bytes (UTF-8, UTF-16 or UTF-32, detected per YAML 1.2.2
    /// §5.2, with or without a byte order mark) and parse one document.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Encoding`] for bytes in none of those encodings, and as
    /// [`Document::parse`].
    #[inline]
    pub fn from_slice(bytes: &[u8]) -> Result<Self, Error> {
        Self::from_slice_with(bytes, &crate::ParseOptions::default())
    }

    /// [`Document::from_slice`] with options.
    ///
    /// # Errors
    ///
    /// As [`Document::from_slice`].
    #[inline]
    pub fn from_slice_with(bytes: &[u8], options: &crate::ParseOptions) -> Result<Self, Error> {
        let text = crate::syntax::input::decode(bytes)?;
        Self::parse_with(&text, options)
    }

    /// Read and parse a file holding one document. The document remembers
    /// the file: every error it returns later names it ([`Error::file`]).
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Io`] when the file can't be read (with the I/O error as
    /// its source), and as [`Document::from_slice`]; with the file.
    #[inline]
    pub fn read(path: impl AsRef<Path>) -> Result<Self, Error> {
        Self::read_with(path, &crate::ParseOptions::default())
    }

    /// [`Document::read`] with options.
    ///
    /// # Errors
    ///
    /// As [`Document::read`].
    #[inline]
    pub fn read_with(path: impl AsRef<Path>, options: &crate::ParseOptions) -> Result<Self, Error> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|e| Error::from(e).with_file(path))?;
        let mut doc = Self::from_slice_with(&bytes, options).map_err(|e| e.with_file(path))?;
        doc.file = Some(Arc::from(path));
        Ok(doc)
    }

    /// The file the document was read from ([`Document::read`]).
    #[inline]
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// The text the document was parsed from, which spans
    /// ([`Value::span`](crate::Value::span), [`Elem::span`]) and error
    /// offsets index: for a document of a [`Stream`](crate::Stream), the
    /// whole stream's. `None` for a document built in code. Edits don't
    /// change it; `to_string` writes the edited document.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let doc = Document::parse("name: web\nreplicas: 3\n")?;
    /// let span = doc.get("replicas").unwrap().span().unwrap();
    /// assert_eq!(&doc.source().unwrap()[span], "3");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    #[inline]
    pub fn source(&self) -> Option<&str> {
        self.origin.source.as_deref()
    }

    /// An error from this document (from an edit): with where the element
    /// at its path is written, as written (an alias where the alias is),
    /// and the document's file.
    pub(crate) fn tag(&self, e: Error) -> Error {
        let src = self.origin.source.as_deref();
        let offset = match (e.offset(), e.path(), src) {
            (None, Some(path), Some(_)) if !path.has_wildcard() => self
                .lookup_raw(path)
                .ok()
                .flatten()
                .and_then(Elem::span)
                .map(|r| r.start),
            _ => None,
        };
        let e = match (offset, src) {
            (Some(offset), Some(src)) => e.or_at(src, offset),
            _ => e,
        };
        self.tag_file(e)
    }

    /// `e` with the document's file, if it has one.
    pub(crate) fn tag_file(&self, e: Error) -> Error {
        match &self.file {
            Some(f) if e.file().is_none() => e.with_file(f.to_path_buf()),
            _ => e,
        }
    }

    /// The document as YAML: see its `Display`.
    pub(crate) fn text(&self) -> String {
        if let Some(src) = crate::preserve::untouched(self) {
            return src.to_string();
        }
        if self.depth() > EMIT_DEPTH {
            return flow_text(&self.root);
        }
        if let Some(text) = crate::preserve::doc_text(self) {
            return text;
        }
        self.render()
    }

    /// The document as YAML, for tools that must never rewrite a whole file:
    /// a parsed document comes back as its source text with only the edited
    /// parts changed, or the call fails instead of rendering everything. A
    /// document built in code is rendered.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Unsupported`] when the edits can't keep the source
    /// layout, and [`ErrorKind::Depth`] for a tree too deep to write.
    ///
    /// ```
    /// use forgo_lib_yaml::Document;
    ///
    /// let mut doc = Document::parse("a: 1   # one\nb: [x, y]\n")?;
    /// doc.set("a", 2)?;
    /// assert_eq!(doc.to_string_preserving()?, "a: 2   # one\nb: [x, y]\n");
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    pub fn to_string_preserving(&self) -> Result<String, Error> {
        if let Some(src) = crate::preserve::untouched(self) {
            return Ok(src.to_string());
        }
        self.check_emit_depth()?;
        if self.origin.source.is_none() {
            return Ok(self.render());
        }
        crate::preserve::doc_text(self).ok_or_else(|| {
            Error::new(
                ErrorKind::Unsupported,
                "the document can't keep its source layout after this edit",
            )
        })
    }

    /// The document in the emitter's layout, ignoring its source text.
    pub(crate) fn render(&self) -> String {
        let mut out = String::new();
        // If the first thing we'll emit is a comment, don't add the preserved
        // leading blank line: the comment should come first.
        let begins_with_comment = !self.root.meta.leading_comments().is_empty()
            || match &self.root.node {
                crate::ast::Node::Map(entries) => entries
                    .first()
                    .is_some_and(|(_, v)| !v.meta.leading_comments().is_empty()),
                crate::ast::Node::Seq(items) => items
                    .first()
                    .is_some_and(|e| !e.meta.leading_comments().is_empty()),
                _ => false,
            };
        if self.had_leading_blank && !begins_with_comment && !self.is_placeholder() {
            out.push('\n');
        }
        self.emit_one_into(&mut out, false);
        self.line_breaks(out)
    }

    /// CR line breaks in the source become CRLF in the output.
    fn line_breaks(&self, out: String) -> String {
        if self.saw_carriage_return {
            out.replace('\n', "\r\n")
        } else {
            out
        }
    }

    fn emit_directives(&self, out: &mut String) {
        use std::fmt::Write;
        if let Some((maj, min)) = self.yaml_version {
            let _ = writeln!(out, "%YAML {maj}.{min}");
        }
        for (handle, prefix) in &self.tag_handles {
            let _ = writeln!(out, "%TAG {handle} {prefix}");
        }
    }

    fn emit_body_with(&self, out: &mut String, header_written: bool) {
        // A document that had only comments, and now has content: the
        // comments were above where the content goes.
        let header = self.no_content && !self.is_placeholder();
        if header {
            for c in &self.footer_comments {
                push_comment_line(c, out);
            }
        }
        if !self.is_placeholder() {
            Emitter::default().emit_root(
                &self.root,
                !header && !self.footer_comments.is_empty(),
                header_written,
                out,
            );
            if header_written && !out.ends_with('\n') {
                out.push('\n');
            }
        }
        if !header && !self.footer_on_end_line() {
            for c in &self.footer_comments {
                push_comment_line(c, out);
            }
        }
    }

    /// An empty root takes every comment above `...` as its own, so footer
    /// comments go on the `...` line (the first) and after it.
    fn footer_on_end_line(&self) -> bool {
        self.explicit_end
            && !self.footer_comments.is_empty()
            && !self.is_placeholder()
            && self.root.meta.anchor().is_none()
            && self.root.meta.tag().is_none()
            && matches!(&self.root.node, Node::Scalar(sc)
                if crate::emitter_helpers::scalar_repr(sc, &self.root.meta, crate::emitter_helpers::ROOT_CTX)
                    == crate::emitter_helpers::Repr::Empty)
    }

    /// Write `...` (with the footer comments when they follow it).
    fn emit_end(&self, out: &mut String) {
        out.push_str("...");
        if self.footer_on_end_line() {
            let (first, rest) = self.footer_comments.split_first().expect("footer comments");
            out.push_str(" #");
            if !first.is_empty() {
                out.push(' ');
                out.push_str(first);
            }
            out.push('\n');
            for c in rest {
                push_comment_line(c, out);
            }
        } else {
            out.push('\n');
        }
    }

    /// A stream in the emitter's layout, ignoring source text.
    pub(crate) fn render_stream(docs: &[Self]) -> String {
        let mut out = String::new();
        if let Some(first) = docs.first()
            && first.had_leading_blank
            && !first.is_placeholder()
        {
            out.push('\n');
        }
        for (i, d) in docs.iter().enumerate() {
            if i > 0 && !out.ends_with('\n') {
                out.push('\n');
            }
            // A document must start with `---` unless the previous one
            // ended with `...` (or it is the first).
            let needs_start = i > 0 && !docs[i - 1].explicit_end;
            if d.depth() > EMIT_DEPTH {
                if needs_start && !out.ends_with('\n') {
                    out.push('\n');
                }
                if needs_start {
                    out.push_str("---\n");
                }
                out.push_str(&flow_text(&d.root));
            } else {
                d.emit_one_into(&mut out, needs_start);
            }
        }
        match docs.first() {
            Some(d) => d.line_breaks(out),
            None => out,
        }
    }

    fn emit_one_into(&self, out: &mut String, needs_start: bool) {
        // Directives must precede `---`; after another document they also
        // need that document to end with `...`.
        let has_directives = self.yaml_version.is_some() || !self.tag_handles.is_empty();
        if has_directives && needs_start && !out.ends_with("...\n") {
            out.push_str("...\n");
        }
        self.emit_directives(out);
        let header_written = false;
        if self.explicit_start || has_directives || needs_start {
            out.push_str("---");
            // A block root's properties and trailing comment (or an empty
            // root's trailing comment) go on the `---` line.
            if !self.is_placeholder()
                && let Some(h) = crate::emitter::root_header(&self.root)
            {
                out.push(' ');
                out.push_str(&h);
                out.push('\n');
                self.emit_body_with(out, true);
                if self.explicit_end {
                    self.emit_end(out);
                }
                return;
            }
            // Keep a scalar or flow root on the `---` line, as written.
            let inline = !self.is_placeholder()
                && self.root.meta.leading_comments().is_empty()
                && match &self.root.node {
                    Node::Scalar(_) | Node::Alias(_) => true,
                    Node::Map(m) => m.is_empty() || self.root.meta.is_flow(),
                    Node::Seq(s) => s.is_empty() || self.root.meta.is_flow(),
                };
            if inline {
                out.push(' ');
            } else {
                out.push('\n');
            }
        }
        self.emit_body_with(out, header_written);
        if self.explicit_end {
            self.emit_end(out);
        }
    }

    /// Check that no mapping has two equal keys (YAML 1.2.2 §3.2.1.1).
    /// Keys compare by value: `a` and `"a"`, `1` and `0x1`, and an alias
    /// and the node it names are duplicates. Parsing keeps duplicates
    /// (lookups use the last one); call this to enforce the spec's rule.
    pub fn check_unique_keys(&self) -> Result<(), Error> {
        struct Walk<'a> {
            anchors: Anchors<'a>,
            path: crate::Path<'static>,
            source: Option<&'a str>,
        }
        impl<'a> Walk<'a> {
            /// Where key `k` (with value `v`) is written: a plain key keeps
            /// no span, so look for it before its value.
            fn key_at(&self, k: &MapKey, v: &Elem) -> Option<usize> {
                match k {
                    MapKey::Complex(ke) => ke.meta.span.range().map(|r| r.start),
                    MapKey::Str(name) => v.meta.span.range().map(|r| {
                        self.source
                            .and_then(|src| key_before(src, name, r.start))
                            .unwrap_or(r.start)
                    }),
                }
            }

            fn node(&mut self, e: &'a Elem) -> Result<(), Error> {
                if let Some(a) = e.meta.anchor() {
                    self.anchors.insert(a, e);
                }
                match &e.node {
                    Node::Map(entries) => {
                        // Each key's canonical form, and its first entry.
                        let mut seen = std::collections::HashMap::new();
                        for (i, (k, v)) in entries.iter().enumerate() {
                            if let MapKey::Complex(ke) = k {
                                self.node(ke)?;
                            }
                            let canonical = k.canonical(&self.anchors);
                            if let Some(&first) = seen.get(&canonical) {
                                let (fk, fv) = &entries[first];
                                let on = match (self.source, self.key_at(fk, fv)) {
                                    (Some(src), Some(at)) => format!(
                                        " (first on line {})",
                                        1 + src.as_bytes()[..at]
                                            .iter()
                                            .filter(|&&b| b == b'\n')
                                            .count()
                                    ),
                                    _ => String::new(),
                                };
                                let mut path = self.path.clone();
                                path.push(crate::Seg::key(k.to_string()));
                                let mut err = Error::at_path(
                                    ErrorKind::Duplicate,
                                    &path,
                                    format!("this key is defined twice{on}"),
                                );
                                if let (Some(src), Some(at)) = (self.source, self.key_at(k, v)) {
                                    err = err.at_offset_of(src, at);
                                }
                                return Err(err);
                            }
                            seen.insert(canonical, i);
                            self.path.push(crate::Seg::key(k.to_string()));
                            self.node(v)?;
                            self.path.pop();
                        }
                    }
                    Node::Seq(items) => {
                        for (i, it) in items.iter().enumerate() {
                            self.path.push(crate::Seg::Index(i));
                            self.node(it)?;
                            self.path.pop();
                        }
                    }
                    _ => {}
                }
                Ok(())
            }
        }
        Walk {
            anchors: Anchors::new(),
            path: crate::Path::root(),
            source: self.origin.source.as_deref(),
        }
        .node(&self.root)
        .map_err(|e| self.tag(e))
    }

    /// The root element as written, to change in place (as
    /// [`Document::get_mut`] hands out elements). [`Document::root`] reads
    /// it.
    #[inline]
    pub fn root_mut(&mut self) -> &mut Elem {
        if !self.origin.touched {
            self.keep_original();
            self.origin.touched = true;
        }
        // The tree may change: aliases may move, and new ones appear.
        self.anchors = crate::view::Anchors::default();
        self.may_alias = true;
        &mut self.root
    }

    /// Keep the document as parsed, for writing it back after edits: its
    /// tree and document-level fields, with spans from the start of its
    /// own text (as parsing that text alone gives them).
    #[cold]
    #[inline(never)]
    fn keep_original(&mut self) {
        if self.origin.source.is_none() || self.origin.original.is_some() {
            return;
        }
        let Ok(base) = u32::try_from(self.origin.range.0) else {
            return;
        };
        let mut original = Document {
            root: self.root.clone(),
            had_leading_blank: self.had_leading_blank,
            saw_carriage_return: self.saw_carriage_return,
            yaml_version: self.yaml_version,
            tag_handles: self.tag_handles.clone(),
            explicit_start: self.explicit_start,
            explicit_end: self.explicit_end,
            footer_comments: self.footer_comments.clone(),
            no_content: self.no_content,
            origin: Origin::default(),
            file: None,
            anchors: crate::view::Anchors::default(),
            may_alias: self.may_alias,
        };
        if base > 0 {
            let mut work: Vec<&mut Elem> = vec![&mut original.root];
            while let Some(e) = work.pop() {
                e.meta.span.shift_back(base);
                match &mut e.node {
                    Node::Seq(items) => work.extend(items.iter_mut()),
                    Node::Map(entries) => {
                        for (k, v) in entries.iter_mut() {
                            if let MapKey::Complex(ke) = k {
                                work.push(ke);
                            }
                            work.push(v);
                        }
                    }
                    _ => {}
                }
            }
        }
        self.origin.original = Some(Box::new(original));
    }
}

/// Where the plain key `key` of a value starting at `value` is: the
/// nearest `key:` before it, on its line or the two lines above, that
/// starts a line's content or follows a flow indicator.
pub(crate) fn key_before(src: &str, key: &str, value: usize) -> Option<usize> {
    let mut from = src[..value].rfind('\n').map_or(0, |i| i + 1);
    for _ in 0..2 {
        from = src[..from.saturating_sub(1)]
            .rfind('\n')
            .map_or(0, |i| i + 1);
    }
    let window = &src[from..value];
    window
        .rmatch_indices(key)
        .map(|(i, _)| from + i)
        .find(|&at| {
            let after = src[at + key.len()..].trim_start_matches([' ', '\t']);
            let line = src[..at].rfind('\n').map_or(0, |i| i + 1);
            let before = src[line..at].trim_end_matches([' ', '\t']);
            after.starts_with(':')
                && (before.is_empty() || before.ends_with(['-', '?', '{', ',', '[']))
        })
}

/// `# text` on its own line.
fn push_comment_line(c: &str, out: &mut String) {
    out.push('#');
    if !c.is_empty() {
        out.push(' ');
        out.push_str(c);
    }
    out.push('\n');
}

impl std::str::FromStr for Document {
    type Err = Error;

    /// [`Document::parse`].
    fn from_str(input: &str) -> Result<Self, Error> {
        Document::parse(input)
    }
}

/// Trees deeper than this are written without recursion.
pub(crate) const EMIT_DEPTH: usize = 512;

/// Nesting depth of a tree (collections), computed without recursion.
pub(crate) fn tree_depth(root: &Elem) -> usize {
    let collection = |e: &Elem| matches!(e.node, Node::Seq(_) | Node::Map(_));
    let mut max = 0;
    let mut stack = vec![(root, 0usize)];
    while let Some((e, d)) = stack.pop() {
        // Only collections go on the stack: scalars add no depth.
        match &e.node {
            Node::Seq(items) => {
                max = max.max(d + 1);
                stack.extend(items.iter().filter(|i| collection(i)).map(|i| (i, d + 1)));
            }
            Node::Map(entries) => {
                max = max.max(d + 1);
                for (k, v) in entries {
                    if collection(v) {
                        stack.push((v, d + 1));
                    }
                    if let MapKey::Complex(ke) = k
                        && collection(ke)
                    {
                        stack.push((ke, d + 1));
                    }
                }
            }
            _ => {}
        }
    }
    max
}

impl fmt::Display for Elem {
    /// The element as YAML in flow style: on one line unless comments
    /// inside need more (`{name: web, ports: [80, 443]}`), with its anchor
    /// and tag; strings are quoted only when they must be (`"true"`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&crate::emitter::value_text(self))
    }
}

impl fmt::Display for Node {
    /// The value as YAML in flow style, as [`Elem`]'s `Display` writes it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&Elem::new(self.clone()), f)
    }
}

impl fmt::Display for Document {
    /// The document as YAML. A parsed document keeps its source text:
    /// untouched, it is written back byte for byte, and after edits only
    /// the changed entries are rewritten ([`Document::reformat`] rewrites
    /// everything; [`Document::to_string_preserving`] fails rather than
    /// rewrite more than the edits). Documents built in code, and parts
    /// that changed, use the emitter's layout: directives, `---` and `...`
    /// when the document has them, and CRLF line breaks when the source
    /// used them.
    ///
    /// A tree nested deeper than 512 collections (only code builds one:
    /// parsing stops at
    /// [`ParseOptions::with_max_depth`](crate::ParseOptions::with_max_depth))
    /// is written on one line in flow style, without its comments.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text())
    }
}

/// `root` in flow style, without recursion: for trees too deep for the
/// emitter. Strings are double-quoted; comments and styles are left out.
pub(crate) fn flow_text(root: &Elem) -> String {
    enum Work<'a> {
        Elem(&'a Elem),
        Key(&'a MapKey),
        Text(&'static str),
    }
    fn quoted(out: &mut String, s: &str) {
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '\r' => out.push_str("\\r"),
                c if (c as u32) < 0x20 || c == '\u{7f}' => {
                    out.push_str(&format!("\\x{:02X}", c as u32));
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }
    let mut out = String::new();
    let mut work = vec![Work::Elem(root)];
    while let Some(w) = work.pop() {
        match w {
            Work::Text(t) => out.push_str(t),
            Work::Key(MapKey::Str(k)) => quoted(&mut out, k),
            Work::Key(MapKey::Complex(e)) => work.push(Work::Elem(e)),
            Work::Elem(e) => {
                if let Some(tag) = e.meta.tag() {
                    out.push_str(tag);
                    out.push(' ');
                }
                if let Some(anchor) = e.meta.anchor() {
                    out.push('&');
                    out.push_str(anchor);
                    out.push(' ');
                }
                match &e.node {
                    Node::Scalar(Scalar::Str(s)) => quoted(&mut out, s),
                    Node::Scalar(Scalar::Num { text }) => out.push_str(text),
                    Node::Scalar(Scalar::Bool(b)) => {
                        out.push_str(if *b { "true" } else { "false" })
                    }
                    Node::Scalar(Scalar::Null) => out.push_str("null"),
                    Node::Alias(a) => {
                        out.push('*');
                        out.push_str(a);
                    }
                    Node::Seq(items) => {
                        out.push('[');
                        work.push(Work::Text("]"));
                        for (i, item) in items.iter().enumerate().rev() {
                            work.push(Work::Elem(item));
                            if i > 0 {
                                work.push(Work::Text(", "));
                            }
                        }
                    }
                    Node::Map(entries) => {
                        out.push('{');
                        work.push(Work::Text("}"));
                        for (i, (k, v)) in entries.iter().enumerate().rev() {
                            work.push(Work::Elem(v));
                            work.push(Work::Text(": "));
                            work.push(Work::Key(k));
                            if i > 0 {
                                work.push(Work::Text(", "));
                            }
                        }
                    }
                }
            }
        }
    }
    out.push('\n');
    out
}

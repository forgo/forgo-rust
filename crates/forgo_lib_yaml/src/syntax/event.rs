//! Parser events, positions and scalar styles.

use std::borrow::Cow;

/// A position in the input. Lines and columns count from zero here, as
/// offsets do; [`Error::line`](crate::Error::line) and
/// [`Error::column`](crate::Error::column) count from one, as editors do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mark {
    /// Byte offset into the input.
    pub index: usize,
    /// Zero-based line number.
    pub line: usize,
    /// Zero-based column, counted in characters.
    pub col: usize,
}

/// A half-open source range `start..end`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    /// The first character.
    pub start: Mark,
    /// Just past the last character.
    pub end: Mark,
}

impl Span {
    /// The range `start..end`.
    pub fn new(start: Mark, end: Mark) -> Self {
        Span { start, end }
    }
}

/// How a scalar was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScalarStyle {
    /// Unquoted.
    Plain,
    /// `'single quoted'`
    SingleQuoted,
    /// `"double quoted"`
    DoubleQuoted,
    /// A `|` block scalar.
    Literal,
    /// A `>` block scalar.
    Folded,
}

/// The chomping indicator of a block scalar header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Chomping {
    /// `-`: drop the final line break and trailing empty lines.
    Strip,
    /// No indicator: keep the final line break only.
    #[default]
    Clip,
    /// `+`: keep the final line break and trailing empty lines.
    Keep,
}

/// The indicators written in a literal or folded block scalar header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlockHeader {
    /// The chomping indicator.
    pub chomping: Chomping,
    /// The explicit indentation indicator (1-9), if written.
    pub indent: Option<u8>,
}

/// A node tag as written in the source, plus its resolved form.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tag<'a> {
    /// `!`, `!!` or `!name!`; empty for a verbatim tag `!<…>`.
    pub handle: Cow<'a, str>,
    /// The suffix as written (percent-escapes kept). For a verbatim tag,
    /// the text between `<` and `>`. Empty for the non-specific tag `!`.
    pub suffix: Cow<'a, str>,
    /// The tag after handle resolution and percent-decoding, such as
    /// `tag:yaml.org,2002:str`. The non-specific tag resolves to `!`.
    pub resolved: Cow<'a, str>,
}

impl Tag<'_> {
    /// Is this the non-specific tag `!`?
    pub fn is_non_specific(&self) -> bool {
        self.resolved == "!"
    }

    /// Detach the tag from the input it borrows from.
    pub fn into_owned(self) -> Tag<'static> {
        Tag {
            handle: Cow::Owned(self.handle.into_owned()),
            suffix: Cow::Owned(self.suffix.into_owned()),
            resolved: Cow::Owned(self.resolved.into_owned()),
        }
    }
}

/// One parse event. Values borrow from the input where possible.
#[derive(Clone, Debug, PartialEq)]
pub enum Event<'a> {
    /// The start of the stream (always first).
    StreamStart,
    /// The end of the stream (always last).
    StreamEnd,
    /// The start of a document.
    DocumentStart {
        /// The document began with `---`.
        explicit: bool,
        /// The `%YAML` directive, if any.
        version: Option<(u32, u32)>,
        /// `%TAG` directives declared for this document, as (handle, prefix).
        tags: Vec<(Cow<'a, str>, Cow<'a, str>)>,
    },
    /// The end of a document.
    DocumentEnd {
        /// The document ended with `...`.
        explicit: bool,
    },
    /// The start of a sequence; its items follow, then `SequenceEnd`.
    SequenceStart {
        /// The anchor name (without `&`), if any.
        anchor: Option<Cow<'a, str>>,
        /// The tag, if any.
        tag: Option<Tag<'a>>,
        /// Written in flow style (`[a, b]`).
        flow: bool,
    },
    /// The end of a sequence.
    SequenceEnd,
    /// The start of a mapping; keys and values alternate, then
    /// `MappingEnd`.
    MappingStart {
        /// The anchor name (without `&`), if any.
        anchor: Option<Cow<'a, str>>,
        /// The tag, if any.
        tag: Option<Tag<'a>>,
        /// Written in flow style (`{a: 1}`).
        flow: bool,
    },
    /// The end of a mapping.
    MappingEnd,
    /// A scalar.
    Scalar {
        /// The anchor name (without `&`), if any.
        anchor: Option<Cow<'a, str>>,
        /// The tag, if any.
        tag: Option<Tag<'a>>,
        /// The value, after escapes, folding and chomping.
        value: Cow<'a, str>,
        /// How it was written.
        style: ScalarStyle,
        /// Header indicators of a literal or folded scalar.
        block: Option<BlockHeader>,
    },
    /// An alias (`*name`).
    Alias {
        /// The anchor name (without `*`).
        name: Cow<'a, str>,
    },
}

fn own(c: Cow<'_, str>) -> Cow<'static, str> {
    Cow::Owned(c.into_owned())
}

impl Event<'_> {
    /// Detach the event from the input it borrows from.
    pub fn into_owned(self) -> Event<'static> {
        match self {
            Event::StreamStart => Event::StreamStart,
            Event::StreamEnd => Event::StreamEnd,
            Event::DocumentStart {
                explicit,
                version,
                tags,
            } => Event::DocumentStart {
                explicit,
                version,
                tags: tags.into_iter().map(|(h, p)| (own(h), own(p))).collect(),
            },
            Event::DocumentEnd { explicit } => Event::DocumentEnd { explicit },
            Event::SequenceStart { anchor, tag, flow } => Event::SequenceStart {
                anchor: anchor.map(own),
                tag: tag.map(Tag::into_owned),
                flow,
            },
            Event::SequenceEnd => Event::SequenceEnd,
            Event::MappingStart { anchor, tag, flow } => Event::MappingStart {
                anchor: anchor.map(own),
                tag: tag.map(Tag::into_owned),
                flow,
            },
            Event::MappingEnd => Event::MappingEnd,
            Event::Scalar {
                anchor,
                tag,
                value,
                style,
                block,
            } => Event::Scalar {
                anchor: anchor.map(own),
                tag: tag.map(Tag::into_owned),
                value: own(value),
                style,
                block,
            },
            Event::Alias { name } => Event::Alias { name: own(name) },
        }
    }
}

impl std::fmt::Display for Event<'_> {
    /// The event in the yaml-test-suite notation (a `test.event` line, as
    /// libyaml's `run-parser-test-suite` prints it): `+MAP {}`,
    /// `=VAL &a <tag:yaml.org,2002:str> :x`, `=ALI *a`.
    ///
    /// ```
    /// use forgo_lib_yaml::syntax::events;
    ///
    /// let lines: Vec<String> = events("a: [1, 'two']\n")
    ///     .map(|r| r.map(|(event, _)| event.to_string()))
    ///     .collect::<Result<_, _>>()?;
    /// assert_eq!(lines, [
    ///     "+STR", "+DOC", "+MAP", "=VAL :a", "+SEQ []", "=VAL :1", "=VAL 'two", "-SEQ", "-MAP", "-DOC", "-STR",
    /// ]);
    /// # Ok::<(), forgo_lib_yaml::Error>(())
    /// ```
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fn props(
            f: &mut std::fmt::Formatter<'_>,
            anchor: &Option<std::borrow::Cow<'_, str>>,
            tag: &Option<Tag<'_>>,
        ) -> std::fmt::Result {
            if let Some(a) = anchor {
                write!(f, " &{a}")?;
            }
            if let Some(t) = tag {
                write!(f, " <{}>", t.resolved)?;
            }
            Ok(())
        }
        match self {
            Event::StreamStart => f.write_str("+STR"),
            Event::StreamEnd => f.write_str("-STR"),
            Event::DocumentStart { explicit, .. } => {
                f.write_str(if *explicit { "+DOC ---" } else { "+DOC" })
            }
            Event::DocumentEnd { explicit } => {
                f.write_str(if *explicit { "-DOC ..." } else { "-DOC" })
            }
            Event::MappingStart { anchor, tag, flow } => {
                f.write_str(if *flow { "+MAP {}" } else { "+MAP" })?;
                props(f, anchor, tag)
            }
            Event::MappingEnd => f.write_str("-MAP"),
            Event::SequenceStart { anchor, tag, flow } => {
                f.write_str(if *flow { "+SEQ []" } else { "+SEQ" })?;
                props(f, anchor, tag)
            }
            Event::SequenceEnd => f.write_str("-SEQ"),
            Event::Scalar {
                anchor,
                tag,
                value,
                style,
                ..
            } => {
                f.write_str("=VAL")?;
                props(f, anchor, tag)?;
                f.write_str(match style {
                    ScalarStyle::Plain => " :",
                    ScalarStyle::SingleQuoted => " '",
                    ScalarStyle::DoubleQuoted => " \"",
                    ScalarStyle::Literal => " |",
                    ScalarStyle::Folded => " >",
                })?;
                let mut from = 0;
                for (i, c) in value.char_indices() {
                    let escaped = match c {
                        '\\' => "\\\\",
                        '\0' => "\\0",
                        '\u{8}' => "\\b",
                        '\n' => "\\n",
                        '\r' => "\\r",
                        '\t' => "\\t",
                        _ => continue,
                    };
                    f.write_str(&value[from..i])?;
                    f.write_str(escaped)?;
                    from = i + c.len_utf8();
                }
                f.write_str(&value[from..])
            }
            Event::Alias { name } => write!(f, "=ALI *{name}"),
        }
    }
}

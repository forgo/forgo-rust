//! The parsed document: an arena of blocks, read through [`Block`] views.

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;

/// No block or inline (the end of a list of siblings, or no parent).
pub(crate) const NONE: u32 = u32::MAX;

/// Text: a range of the document's text, or (with [`Text::SIDE`] in its
/// end) of its side buffer, where decoded text goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Text {
    pub(crate) start: u32,
    pub(crate) end: u32,
}

impl Text {
    const SIDE: u32 = 1 << 31;

    pub(crate) fn source(start: u32, end: u32) -> Text {
        Text { start, end }
    }

    pub(crate) fn side(start: u32, end: u32) -> Text {
        Text {
            start,
            end: end | Text::SIDE,
        }
    }

    pub(crate) fn is_side(self) -> bool {
        self.end & Text::SIDE != 0
    }

    pub(crate) fn len(self) -> u32 {
        (self.end & !Text::SIDE) - self.start
    }

    /// Whether `next` continues this text in the document's text.
    pub(crate) fn follows_into(self, next: Text) -> bool {
        !self.is_side() && !next.is_side() && self.end == next.start
    }

    pub(crate) fn join(self, next: Text) -> Text {
        Text {
            start: self.start,
            end: next.end,
        }
    }
}

/// An inline, as the document stores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IKind {
    /// A paragraph's or heading's inlines are its children.
    Root,
    Text(Text),
    SoftBreak,
    HardBreak,
    Code(Text),
    Html(Text),
    Emphasis,
    Strong,
    Strikethrough,
    /// A link or image: [`Document::links`].
    Link(u32),
    Image(u32),
    /// A footnote reference: the definition (a block), and which of its
    /// references this is (from 1).
    FootnoteRef {
        definition: u32,
        index: u32,
    },
}

/// An inline in the arena.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InlineData {
    pub(crate) kind: IKind,
    pub(crate) parent: u32,
    pub(crate) first: u32,
    pub(crate) last: u32,
    pub(crate) prev: u32,
    pub(crate) next: u32,
    /// Where it is written in the document's text.
    pub(crate) start: u32,
    pub(crate) end: u32,
}

/// A link's or image's destination and title.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LinkData {
    pub(crate) destination: Text,
    /// Empty when it has none.
    pub(crate) title: Text,
    pub(crate) kind: LinkKind,
}

/// A line of a leaf block's content: a range of the text, after `spaces`
/// spaces that a tab only partly taken by the block's indentation leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) spaces: u8,
}

/// A list's or list item's marker and layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ListData {
    pub(crate) ordered: bool,
    /// `-`, `+` or `*`; or `.` or `)` after an ordered number.
    pub(crate) char: u8,
    pub(crate) start: u32,
    /// Columns from the item's start to its content.
    pub(crate) padding: u32,
    /// Columns before the marker.
    pub(crate) marker_offset: u32,
    pub(crate) tight: bool,
    /// A task list item's checkbox: 0 none, 1 unchecked, 2 checked.
    pub(crate) task: u8,
}

/// A footnote definition's label, and its number in the order of first
/// references (0 when nothing refers to it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FootnoteData {
    /// As written, in [`Document::side`].
    pub(crate) label: (u32, u32),
    pub(crate) number: u32,
    /// How many references it has.
    pub(crate) refs: u32,
}

/// A code block's kind and fence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CodeData {
    pub(crate) fenced: bool,
    pub(crate) fence_char: u8,
    pub(crate) fence_len: u32,
    /// Columns of indentation before the opening fence.
    pub(crate) fence_offset: u32,
    /// The info string, decoded, in [`Document::side`].
    pub(crate) info: (u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Document,
    BlockQuote,
    List(ListData),
    Item(ListData),
    Paragraph,
    Heading {
        level: u8,
        setext: bool,
    },
    ThematicBreak,
    CodeBlock(CodeData),
    /// An HTML block of start condition 1 to 7.
    HtmlBlock(u8),
    /// A table: its columns' alignments, a range of
    /// [`Document::aligns`].
    Table {
        aligns: (u32, u32),
    },
    TableRow {
        header: bool,
    },
    /// A cell, in column `column` of its table.
    TableCell {
        column: u32,
    },
    FootnoteDefinition(FootnoteData),
    /// Front matter: its text, a range of the document's.
    FrontMatter {
        format: crate::FrontMatterFormat,
        text: (u32, u32),
    },
}

/// Still open, taking lines.
pub(crate) const OPEN: u8 = 1;
/// Its last line was blank (for loose and tight lists).
pub(crate) const LAST_LINE_BLANK: u8 = 2;

/// A block in the arena.
#[derive(Clone, Debug)]
pub(crate) struct BlockData {
    pub(crate) kind: Kind,
    pub(crate) parent: u32,
    pub(crate) first: u32,
    pub(crate) last: u32,
    pub(crate) prev: u32,
    pub(crate) next: u32,
    /// Where it is written: from its first character to the end of its
    /// last line (without the line ending).
    pub(crate) start: u32,
    pub(crate) end: u32,
    /// The line number it starts on (from 1).
    pub(crate) start_line: u32,
    /// Its content lines, a range of [`Document::lines`] (leaf blocks).
    pub(crate) lines: (u32, u32),
    /// A paragraph's or heading's inlines: their root, in
    /// [`Document::inlines`].
    pub(crate) inline_root: u32,
    pub(crate) flags: u8,
}

/// A link reference definition, as the document keeps it.
#[derive(Clone, Debug)]
pub(crate) struct DefinitionData {
    /// The label as written (between its brackets), in
    /// [`Document::side`]: it may run over lines of a block quote, whose
    /// `>`s aren't part of it.
    pub(crate) label: (u32, u32),
    /// The destination and title, decoded, in [`Document::side`].
    pub(crate) destination: (u32, u32),
    pub(crate) title: Option<(u32, u32)>,
}

/// A parsed Markdown document: its text and its blocks.
///
/// Every text is a Markdown document, so parsing doesn't fail.
///
/// ```
/// use forgo_lib_markdown::{BlockKind, Document};
///
/// let doc = Document::parse("# Title\n\n- one\n- two\n");
/// let kinds: Vec<BlockKind> = doc.root().children().map(|b| b.kind()).collect();
/// assert!(matches!(kinds[0], BlockKind::Heading { level: 1, .. }));
/// assert!(matches!(kinds[1], BlockKind::List(list) if list.is_tight()));
/// # assert_eq!(kinds.len(), 2);
/// ```
#[derive(Clone)]
pub struct Document {
    pub(crate) src: String,
    pub(crate) blocks: Vec<BlockData>,
    pub(crate) lines: Vec<Line>,
    /// Decoded text: info strings, destinations, titles.
    pub(crate) side: String,
    pub(crate) definitions: Vec<DefinitionData>,
    /// Normalized label to the first definition of it.
    pub(crate) labels: crate::refs::Labels,
    pub(crate) inlines: Vec<InlineData>,
    pub(crate) links: Vec<LinkData>,
    pub(crate) options: crate::ParseOptions,
    /// Table columns' alignments (0 none, 1 left, 2 center, 3 right).
    pub(crate) aligns: Vec<u8>,
}

impl Document {
    /// The text it was parsed from.
    pub fn text(&self) -> &str {
        &self.src
    }

    /// The document itself, the root of its blocks.
    pub fn root(&self) -> Block<'_> {
        Block { doc: self, id: 0 }
    }

    /// The link reference definition of `label` (matched as CommonMark
    /// matches labels: case and runs of whitespace don't matter); the
    /// first one, if the label is defined twice.
    ///
    /// ```
    /// use forgo_lib_markdown::Document;
    ///
    /// let doc = Document::parse("[Docs]: https://example.com \"The docs\"\n");
    /// let docs = doc.definition("docs").unwrap();
    /// assert_eq!(docs.destination(), "https://example.com");
    /// assert_eq!(docs.title(), Some("The docs"));
    /// ```
    pub fn definition(&self, label: &str) -> Option<Definition<'_>> {
        let id = self
            .labels
            .get(&crate::refs::normalize_label(label), &self.side)?;
        Some(Definition { doc: self, id })
    }

    /// Every link reference definition, in the order written (a label
    /// defined twice included; links use the first).
    pub fn definitions(&self) -> impl ExactSizeIterator<Item = Definition<'_>> + '_ {
        (0..self.definitions.len() as u32).map(|id| Definition { doc: self, id })
    }

    pub(crate) fn side_text(&self, (start, end): (u32, u32)) -> &str {
        &self.side[start as usize..end as usize]
    }

    /// The text of `t`.
    pub(crate) fn text_of(&self, t: Text) -> &str {
        let range = t.start as usize..(t.end & !Text::SIDE) as usize;
        if t.is_side() {
            &self.side[range]
        } else {
            &self.src[range]
        }
    }

    pub(crate) fn inline(&self, id: u32) -> &InlineData {
        &self.inlines[id as usize]
    }

    pub(crate) fn block(&self, id: u32) -> &BlockData {
        &self.blocks[id as usize]
    }

    /// The content lines of block `id`.
    pub(crate) fn lines_of(&self, id: u32) -> &[Line] {
        let (a, b) = self.block(id).lines;
        &self.lines[a as usize..b as usize]
    }

    /// The text of line `line`, with its leading spaces.
    pub(crate) fn line_text(&self, line: Line) -> (usize, &str) {
        (
            usize::from(line.spaces),
            &self.src[line.start as usize..line.end as usize],
        )
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.root(), f)
    }
}

/// A block of a [`Document`]: a container (block quote, list, list item)
/// or a leaf (paragraph, heading, code block, HTML block, thematic break).
#[derive(Clone, Copy)]
pub struct Block<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) id: u32,
}

impl<'a> Block<'a> {
    /// What kind of block it is.
    pub fn kind(&self) -> BlockKind<'a> {
        match self.doc.block(self.id).kind {
            Kind::Document => BlockKind::Document,
            Kind::BlockQuote => BlockKind::BlockQuote,
            Kind::List(data) => BlockKind::List(List(data)),
            Kind::Item(data) => BlockKind::Item(List(data)),
            Kind::Paragraph => BlockKind::Paragraph,
            Kind::Heading { level, setext } => BlockKind::Heading { level, setext },
            Kind::ThematicBreak => BlockKind::ThematicBreak,
            Kind::CodeBlock(code) => BlockKind::CodeBlock {
                fenced: code.fenced,
                info: self.doc.side_text(code.info),
            },
            Kind::HtmlBlock(_) => BlockKind::HtmlBlock,
            Kind::Table { aligns } => BlockKind::Table {
                columns: (aligns.1 - aligns.0) as usize,
            },
            Kind::TableRow { header } => BlockKind::TableRow { header },
            Kind::TableCell { column } => {
                let row = self.doc.block(self.id).parent;
                let table = self.doc.block(row).parent;
                let align = match self.doc.block(table).kind {
                    Kind::Table { aligns } => self.doc.aligns[(aligns.0 + column) as usize],
                    _ => 0,
                };
                BlockKind::TableCell {
                    align: match align {
                        1 => Align::Left,
                        2 => Align::Center,
                        3 => Align::Right,
                        _ => Align::None,
                    },
                }
            }
            Kind::FootnoteDefinition(f) => BlockKind::FootnoteDefinition {
                label: self.doc.side_text(f.label),
            },
            Kind::FrontMatter { format, .. } => BlockKind::FrontMatter { format },
        }
    }

    /// The blocks it contains, in order.
    pub fn children(&self) -> Children<'a> {
        Children {
            doc: self.doc,
            next: self.doc.block(self.id).first,
        }
    }

    /// The block it is in (`None` for the document).
    pub fn parent(&self) -> Option<Block<'a>> {
        let parent = self.doc.block(self.id).parent;
        (parent != NONE).then_some(Block {
            doc: self.doc,
            id: parent,
        })
    }

    /// Where it is written in the document's text: from its first
    /// character to the end of its last line (a byte range).
    pub fn span(&self) -> Range<usize> {
        let b = self.doc.block(self.id);
        b.start as usize..b.end as usize
    }

    /// The line it starts on (from 1).
    pub fn line(&self) -> usize {
        self.doc.block(self.id).start_line as usize
    }

    /// A paragraph's or heading's inline content: text, emphasis, links,
    /// code and the rest, in order. Empty for other blocks.
    ///
    /// ```
    /// use forgo_lib_markdown::{Document, InlineKind};
    ///
    /// let doc = Document::parse("Some *emphasis* and `code`.\n");
    /// let paragraph = doc.root().children().next().unwrap();
    /// let kinds: Vec<InlineKind> = paragraph.inlines().map(|i| i.kind()).collect();
    /// assert_eq!(kinds[0], InlineKind::Text("Some "));
    /// assert_eq!(kinds[1], InlineKind::Emphasis);
    /// assert_eq!(kinds[3], InlineKind::Code("code"));
    /// ```
    pub fn inlines(&self) -> Inlines<'a> {
        let root = self.doc.block(self.id).inline_root;
        Inlines {
            doc: self.doc,
            next: if root == NONE {
                NONE
            } else {
                self.doc.inline(root).first
            },
        }
    }

    /// A leaf block's content: a code or HTML block's text, line by line
    /// as it reads (each line ending in `\n`); a paragraph's or heading's
    /// lines, joined by `\n`, as Markdown before inline parsing; front
    /// matter's text. Empty for containers and thematic breaks.
    pub fn content(&self) -> Cow<'a, str> {
        let doc = self.doc;
        let literal = match doc.block(self.id).kind {
            Kind::CodeBlock(_) | Kind::HtmlBlock(_) => true,
            Kind::FrontMatter { text, .. } => {
                return Cow::Borrowed(&doc.src[text.0 as usize..text.1 as usize]);
            }
            _ => false,
        };
        let lines = doc.lines_of(self.id);
        if let Some(text) = doc.contiguous(lines, literal) {
            return Cow::Borrowed(text);
        }
        let mut out = String::new();
        for (i, &line) in lines.iter().enumerate() {
            if i > 0 && !literal {
                out.push('\n');
            }
            let (spaces, text) = doc.line_text(line);
            out.extend(std::iter::repeat_n(' ', spaces));
            out.push_str(text);
            if literal {
                out.push('\n');
            }
        }
        Cow::Owned(out)
    }

    /// A paragraph's, heading's or table cell's inline content as plain
    /// text, as a browser shows its HTML: text and code as they read,
    /// with links' and emphasis's text; line endings as `\n`; footnote
    /// references as their numbers; images and raw HTML left out. Empty
    /// for other blocks.
    ///
    /// ```
    /// use forgo_lib_markdown::Document;
    ///
    /// let doc = Document::parse("# A *very* [`fine`](/x) ![logo](l.png) <b>title</b>\n");
    /// let heading = doc.root().children().next().unwrap();
    /// assert_eq!(heading.plain_text(), "A very fine  title");
    /// ```
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        self.doc.plain_text(self.id, &mut out);
        out
    }
}

impl Document {
    /// `lines` as one slice of the text, when they are written that way:
    /// each (with no spaces from a tab before it) followed by `\n` and the
    /// next; and, for `literal` text, the last by `\n` too.
    pub(crate) fn contiguous(&self, lines: &[Line], literal: bool) -> Option<&str> {
        let (first, last) = (lines.first()?, lines.last()?);
        let b = self.src.as_bytes();
        let joined = lines.windows(2).all(|w| {
            w[1].start == w[0].end + 1 && b[w[0].end as usize] == b'\n' && w[1].spaces == 0
        });
        let end = last.end as usize + usize::from(literal);
        (joined && first.spaces == 0 && (!literal || b.get(last.end as usize) == Some(&b'\n')))
            .then(|| &self.src[first.start as usize..end])
    }

    /// Block `block`'s inlines as plain text, onto `out`
    /// ([`Block::plain_text`]).
    pub(crate) fn plain_text(&self, block: u32, out: &mut String) {
        let root = self.block(block).inline_root;
        if root == NONE {
            return;
        }
        let mut id = self.inline(root).first;
        while id != NONE {
            let node = self.inline(id);
            let inside = match node.kind {
                IKind::Text(t) | IKind::Code(t) => {
                    out.push_str(self.text_of(t));
                    false
                }
                IKind::SoftBreak | IKind::HardBreak => {
                    out.push('\n');
                    false
                }
                IKind::FootnoteRef { definition, .. } => {
                    if let Kind::FootnoteDefinition(f) = self.block(definition).kind {
                        out.push_str(&f.number.to_string());
                    }
                    false
                }
                IKind::Root | IKind::Html(_) | IKind::Image(_) => false,
                IKind::Emphasis | IKind::Strong | IKind::Strikethrough | IKind::Link(_) => true,
            };
            if inside && node.first != NONE {
                id = node.first;
                continue;
            }
            // The next inline: a sibling, or one of an ancestor's.
            loop {
                let node = self.inline(id);
                if node.next != NONE {
                    id = node.next;
                    break;
                }
                id = node.parent;
                if id == root {
                    id = NONE;
                    break;
                }
            }
        }
    }
}

impl PartialEq for Block<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.doc, other.doc) && self.id == other.id
    }
}

impl fmt::Debug for Block<'_> {
    /// The block and what it holds, as an outline: a block per line,
    /// indented by depth, leaves with their content. Written without
    /// recursion, so deep documents don't use stack.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // (block, depth), the next to write last.
        let mut todo = vec![(*self, 0usize)];
        let mut first = true;
        while let Some((block, depth)) = todo.pop() {
            if !first {
                f.write_str("\n")?;
            }
            first = false;
            write!(f, "{:width$}{:?}", "", block.kind(), width = depth * 2)?;
            let children: Vec<Block<'_>> = block.children().collect();
            if children.is_empty() {
                let content = block.content();
                if !content.is_empty() {
                    write!(f, " {content:?}")?;
                }
            }
            todo.extend(children.into_iter().rev().map(|c| (c, depth + 1)));
        }
        Ok(())
    }
}

/// The blocks in a block, in order.
#[derive(Clone)]
pub struct Children<'a> {
    doc: &'a Document,
    next: u32,
}

impl<'a> Iterator for Children<'a> {
    type Item = Block<'a>;

    fn next(&mut self) -> Option<Block<'a>> {
        if self.next == NONE {
            return None;
        }
        let id = self.next;
        self.next = self.doc.block(id).next;
        Some(Block { doc: self.doc, id })
    }
}

/// What a [`Block`] is.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind<'a> {
    /// The document: every other block is in it.
    Document,
    /// `>` before each line.
    BlockQuote,
    /// A list: its items, of one kind of marker.
    List(List),
    /// A list item (the marker of its list).
    Item(List),
    /// Text: lines of inline content.
    Paragraph,
    /// `#` to `######` before it (ATX), or `=` or `-` under it (setext).
    Heading {
        /// 1 to 6.
        level: u8,
        /// Underlined (setext), rather than `#` (ATX).
        setext: bool,
    },
    /// `***`, `---` or `___`.
    ThematicBreak,
    /// Code, indented by four spaces or between fences.
    CodeBlock {
        /// Between fences (`` ``` `` or `~~~`), rather than indented.
        fenced: bool,
        /// The info string after the opening fence (escapes decoded;
        /// empty when there is none). Its first word is usually the
        /// language.
        info: &'a str,
    },
    /// HTML, kept as written.
    HtmlBlock,
    /// A table (GFM): its rows, the header first.
    Table {
        /// How many columns (its header's cells).
        columns: usize,
    },
    /// A row of a table: its cells, one per column.
    TableRow {
        /// The header row.
        header: bool,
    },
    /// A table cell: its inlines are its content.
    TableCell {
        /// Its column's alignment.
        align: Align,
    },
    /// A footnote definition (GFM): `[^label]:` and its blocks.
    FootnoteDefinition {
        /// The label, as written.
        label: &'a str,
    },
    /// Front matter, the document's first block: see
    /// [`Document::front_matter`].
    FrontMatter {
        /// YAML or TOML.
        format: crate::FrontMatterFormat,
    },
}

/// A table column's alignment, from its delimiter row.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    /// `---`
    None,
    /// `:--`
    Left,
    /// `:-:`
    Center,
    /// `--:`
    Right,
}

/// A list's (or list item's) marker and spacing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct List(ListData);

impl List {
    /// Numbered (`1.` or `1)`), rather than bulleted.
    pub fn is_ordered(&self) -> bool {
        self.0.ordered
    }

    /// The marker: `-`, `+` or `*` for a bullet list; `.` or `)` after
    /// the numbers of an ordered one.
    pub fn marker(&self) -> char {
        char::from(self.0.char)
    }

    /// The number of an ordered list's first item (0 for bullets).
    pub fn start(&self) -> u32 {
        self.0.start
    }

    /// Tight: no blank line between its items or the blocks in them (its
    /// paragraphs are written without `<p>`). For a list item, its list's.
    pub fn is_tight(&self) -> bool {
        self.0.tight
    }

    /// A task list item's checkbox (GFM): `Some(checked)`.
    pub fn task(&self) -> Option<bool> {
        match self.0.task {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        }
    }
}

impl fmt::Debug for List {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = f.debug_struct("List");
        if self.0.ordered {
            s.field("start", &self.0.start);
        }
        s.field("marker", &self.marker())
            .field("tight", &self.0.tight)
            .finish()
    }
}

/// A link reference definition (`[label]: destination "title"`).
#[derive(Clone, Copy)]
pub struct Definition<'a> {
    doc: &'a Document,
    id: u32,
}

impl<'a> Definition<'a> {
    fn data(&self) -> &'a DefinitionData {
        &self.doc.definitions[self.id as usize]
    }

    /// The label, as written between its brackets (lines joined by
    /// `\n`).
    pub fn label(&self) -> &'a str {
        self.doc.side_text(self.data().label)
    }

    /// The destination (escapes decoded).
    pub fn destination(&self) -> &'a str {
        self.doc.side_text(self.data().destination)
    }

    /// The title, if it has one (escapes decoded).
    pub fn title(&self) -> Option<&'a str> {
        self.data().title.map(|t| self.doc.side_text(t))
    }
}

impl fmt::Debug for Definition<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Definition")
            .field("label", &self.label())
            .field("destination", &self.destination())
            .field("title", &self.title())
            .finish()
    }
}

/// An inline: text, a line break, code, raw HTML, emphasis, a link or an
/// image, in a paragraph or heading.
#[derive(Clone, Copy)]
pub struct Inline<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) id: u32,
}

impl<'a> Inline<'a> {
    /// What kind of inline it is.
    pub fn kind(&self) -> InlineKind<'a> {
        let doc = self.doc;
        match doc.inline(self.id).kind {
            IKind::Root => unreachable!("roots aren't inlines"),
            IKind::Text(t) => InlineKind::Text(doc.text_of(t)),
            IKind::SoftBreak => InlineKind::SoftBreak,
            IKind::HardBreak => InlineKind::HardBreak,
            IKind::Code(t) => InlineKind::Code(doc.text_of(t)),
            IKind::Html(t) => InlineKind::Html(doc.text_of(t)),
            IKind::Emphasis => InlineKind::Emphasis,
            IKind::Strong => InlineKind::Strong,
            IKind::Strikethrough => InlineKind::Strikethrough,
            IKind::Link(l) => InlineKind::Link(Link::new(doc, l)),
            IKind::Image(l) => InlineKind::Image(Link::new(doc, l)),
            IKind::FootnoteRef { definition, .. } => match doc.block(definition).kind {
                Kind::FootnoteDefinition(f) => InlineKind::FootnoteReference {
                    label: doc.side_text(f.label),
                    number: f.number,
                },
                _ => unreachable!("references are to definitions"),
            },
        }
    }

    /// The inlines it contains (emphasis, a link's text, an image's
    /// description).
    pub fn children(&self) -> Inlines<'a> {
        Inlines {
            doc: self.doc,
            next: self.doc.inline(self.id).first,
        }
    }

    /// The inline it is in (`None` at the top of its block).
    pub fn parent(&self) -> Option<Inline<'a>> {
        let parent = self.doc.inline(self.id).parent;
        (self.doc.inline(parent).kind != IKind::Root).then_some(Inline {
            doc: self.doc,
            id: parent,
        })
    }

    /// Where it is written in the document's text (a byte range: an
    /// escaped character's with its backslash, a link's with its brackets
    /// and destination).
    pub fn span(&self) -> Range<usize> {
        let i = self.doc.inline(self.id);
        i.start as usize..i.end as usize
    }
}

impl PartialEq for Inline<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.doc, other.doc) && self.id == other.id
    }
}

impl fmt::Debug for Inline<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.kind(), f)
    }
}

/// Inlines in a block or inline, in order.
#[derive(Clone)]
pub struct Inlines<'a> {
    doc: &'a Document,
    next: u32,
}

impl<'a> Iterator for Inlines<'a> {
    type Item = Inline<'a>;

    fn next(&mut self) -> Option<Inline<'a>> {
        if self.next == NONE {
            return None;
        }
        let id = self.next;
        self.next = self.doc.inline(id).next;
        Some(Inline { doc: self.doc, id })
    }
}

/// What an [`Inline`] is.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineKind<'a> {
    /// Text, its escapes and character references decoded.
    Text(&'a str),
    /// A line ending: a space or a line break, as the reader likes.
    SoftBreak,
    /// A line break: two spaces or a backslash before a line ending.
    HardBreak,
    /// A code span's code (line endings as spaces, one space trimmed from
    /// each end when both have one).
    Code(&'a str),
    /// Raw HTML, as written.
    Html(&'a str),
    /// `*` or `_` around it.
    Emphasis,
    /// `**` or `__` around it.
    Strong,
    /// `~~` or `~` around it (GFM).
    Strikethrough,
    /// A footnote reference (GFM): `[^label]`, to a definition.
    FootnoteReference {
        /// Its definition's label, as written there.
        label: &'a str,
        /// The note's number: notes are numbered in the order they are
        /// first referred to.
        number: u32,
    },
    /// A link; its text is its children.
    Link(Link<'a>),
    /// An image; its description is its children.
    Image(Link<'a>),
}

/// A link's (or image's) destination and title.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Link<'a> {
    destination: &'a str,
    title: &'a str,
    kind: LinkKind,
}

impl<'a> Link<'a> {
    fn new(doc: &'a Document, id: u32) -> Link<'a> {
        let l = doc.links[id as usize];
        Link {
            destination: doc.text_of(l.destination),
            title: doc.text_of(l.title),
            kind: l.kind,
        }
    }

    /// Where it points (escapes and character references decoded; an
    /// email autolink's with `mailto:`).
    pub fn destination(&self) -> &'a str {
        self.destination
    }

    /// Its title, if it has one.
    pub fn title(&self) -> Option<&'a str> {
        (!self.title.is_empty()).then_some(self.title)
    }

    /// How it is written.
    pub fn kind(&self) -> LinkKind {
        self.kind
    }
}

impl fmt::Debug for Link<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = f.debug_struct("Link");
        s.field("destination", &self.destination);
        if let Some(title) = self.title() {
            s.field("title", &title);
        }
        s.field("kind", &self.kind).finish()
    }
}

/// How a link is written.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkKind {
    /// `[text](destination "title")`.
    Inline,
    /// `[text][label]`, to a definition.
    Reference,
    /// `[label][]`.
    Collapsed,
    /// `[label]`.
    Shortcut,
    /// `<https://example.com>`.
    Autolink,
    /// `<someone@example.com>`.
    Email,
}

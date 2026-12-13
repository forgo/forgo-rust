//! The parsed document: an arena of blocks, read through [`Block`] views.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;

/// No block (the end of a list of siblings, or no parent).
pub(crate) const NONE: u32 = u32::MAX;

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
    pub(crate) labels: HashMap<String, u32>,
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
        let id = *self.labels.get(&crate::refs::normalize_label(label))?;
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

    /// A leaf block's content: a code or HTML block's text, line by line
    /// as it reads (each line ending in `\n`); a paragraph's or heading's
    /// lines, joined by `\n`, as Markdown before inline parsing. Empty for
    /// containers and thematic breaks.
    pub fn content(&self) -> Cow<'a, str> {
        let lines = self.doc.lines_of(self.id);
        let literal = matches!(
            self.doc.block(self.id).kind,
            Kind::CodeBlock(_) | Kind::HtmlBlock(_)
        );
        if let [line] = lines
            && line.spaces == 0
            && !literal
        {
            return Cow::Borrowed(self.doc.line_text(*line).1);
        }
        let mut out = String::new();
        for (i, &line) in lines.iter().enumerate() {
            if i > 0 && !literal {
                out.push('\n');
            }
            let (spaces, text) = self.doc.line_text(line);
            out.extend(std::iter::repeat_n(' ', spaces));
            out.push_str(text);
            if literal {
                out.push('\n');
            }
        }
        Cow::Owned(out)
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

//! The block parser: CommonMark's line-by-line algorithm, as the
//! reference implementation (cmark) arranges it. Each line first continues
//! the open blocks it can (a block quote's `>`, a list item's indentation,
//! ...), then opens new ones, then adds what remains to the innermost
//! block, or lazily to an open paragraph. Blocks it doesn't continue are
//! closed. No recursion: nesting costs heap, not stack.

use std::collections::HashMap;

use crate::ParseOptions;
use crate::doc::{
    BlockData, CodeData, DefinitionData, Document, FootnoteData, Kind, LAST_LINE_BLANK, Line,
    ListData, NONE, OPEN,
};
use crate::escape;
use crate::front_matter;
use crate::refs;
use crate::room::{room, room_text};
use crate::scan::{self, at, is_space_or_tab};
use crate::swar;

const TAB_STOP: usize = 4;
const CODE_INDENT: usize = 4;

/// Parse `text` into its blocks.
pub(crate) fn parse(text: &str, options: &ParseOptions) -> Document {
    let mut p = Parser::new(text, *options);
    let b = text.as_bytes();
    let mut i = if text.starts_with('\u{feff}') { 3 } else { 0 };
    if options.front_matter
        && let Some(found) = front_matter::scan(text, i)
    {
        p.front_matter(i, &found);
        i = found.next;
    }
    while i < b.len() {
        let end = line_end(b, i);
        p.process_line(i, end);
        i = match b.get(end) {
            Some(b'\r') if b.get(end + 1) == Some(&b'\n') => end + 2,
            Some(_) => end + 1,
            None => end,
        };
    }
    p.finish()
}

/// Bytes that may start a block (after up to three spaces): a block
/// quote, heading, fence, HTML block, setext underline, thematic break,
/// list marker, table delimiter row or footnote definition.
const BLOCK_START: [bool; 256] = {
    let mut t = [false; 256];
    let starts = b">#`~<=-_*+|:[0123456789";
    let mut i = 0;
    while i < starts.len() {
        t[starts[i] as usize] = true;
        i += 1;
    }
    t
};

/// Whether `line` has `]:`, as a definition's label ends. Eight bytes at
/// a time to each `]`.
fn has_label_end(line: &[u8]) -> bool {
    let mut i = 0;
    loop {
        while let Some(x) = swar::word(line, i) {
            let m = swar::eq(x, b']');
            if m != 0 {
                i += swar::first(m);
                break;
            }
            i += 8;
        }
        while i < line.len() && line[i] != b']' {
            i += 1;
        }
        if i >= line.len() {
            return false;
        }
        if line.get(i + 1) == Some(&b':') {
            return true;
        }
        i += 1;
    }
}

/// Where the line at `i` ends: its `\n` or `\r`, or the end of `b`.
/// Eight bytes at a time.
fn line_end(b: &[u8], mut i: usize) -> usize {
    while let Some(x) = swar::word(b, i) {
        let m = swar::eq(x, b'\n') | swar::eq(x, b'\r');
        if m != 0 {
            return i + swar::first(m);
        }
        i += 8;
    }
    b[i..]
        .iter()
        .position(|&c| c == b'\n' || c == b'\r')
        .map_or(b.len(), |n| i + n)
}

struct Parser<'s> {
    src: &'s str,
    b: &'s [u8],
    options: ParseOptions,
    /// Table columns' alignments.
    aligns: Vec<u8>,
    blocks: Vec<BlockData>,
    lines: Vec<Line>,
    side: String,
    definitions: Vec<DefinitionData>,
    labels: refs::Labels,
    /// The line being parsed: a range of the text, and its number.
    line_start: usize,
    line_end: usize,
    line_number: u32,
    /// Where the previous line ends: blocks closed by this line end there.
    prev_line_end: usize,
    /// How far the line is parsed, in bytes and in columns (tabs to the
    /// next multiple of four).
    offset: usize,
    column: usize,
    first_nonspace: usize,
    first_nonspace_column: usize,
    /// Columns from `offset` to `first_nonspace`.
    indent: usize,
    /// Nothing but spaces and tabs from `offset`.
    blank: bool,
    /// `offset` is at a tab only some of whose columns are taken.
    partially_consumed_tab: bool,
    /// This line opened a fenced code block: the rest of it is the info
    /// string, not code.
    fence_opened: bool,
    /// No thematic break starts in this line before here (a scan for one
    /// failed here): one line of many list markers stays linear.
    thematic_break_kill: usize,
    /// The innermost open block.
    current: u32,
    /// Working space: a paragraph's lines joined, where each starts, and a
    /// normalized label.
    scratch: String,
    starts: Vec<usize>,
    key: String,
    /// A table row's cells.
    cells: Vec<(usize, usize)>,
}

impl<'s> Parser<'s> {
    fn new(src: &'s str, options: ParseOptions) -> Parser<'s> {
        Parser {
            src,
            b: src.as_bytes(),
            options,
            aligns: Vec::new(),
            // Starting sizes that typical text fills (they grow by
            // progress from there): small documents, denser, get room
            // for more of each, so they grow once or not at all.
            blocks: {
                let mut v = Vec::with_capacity((src.len() / 40).min(src.len() / 128 + 64) + 4);
                v.push(BlockData {
                    kind: Kind::Document,
                    parent: NONE,
                    first: NONE,
                    last: NONE,
                    prev: NONE,
                    next: NONE,
                    start: 0,
                    end: NONE,
                    start_line: 1,
                    lines: (0, 0),
                    inline_root: NONE,
                    flags: OPEN,
                });
                v
            },
            lines: Vec::with_capacity((src.len() / 32).min(src.len() / 96 + 64) + 4),
            side: String::with_capacity(src.len() / 64 + 16),
            definitions: Vec::new(),
            labels: refs::Labels::default(),
            line_start: 0,
            line_end: 0,
            line_number: 0,
            prev_line_end: 0,
            offset: 0,
            column: 0,
            first_nonspace: 0,
            first_nonspace_column: 0,
            indent: 0,
            blank: false,
            partially_consumed_tab: false,
            fence_opened: false,
            thematic_break_kill: 0,
            current: 0,
            scratch: String::new(),
            starts: Vec::new(),
            key: String::new(),
            cells: Vec::new(),
        }
    }

    fn finish(mut self) -> Document {
        while self.current != 0 {
            self.current = self.finalize(self.current);
        }
        self.blocks[0].end = self.src.len() as u32;
        self.finalize(0);
        // Lists and items end with their last block, not the blank lines
        // after it. Blocks come after the blocks they are in.
        for id in (1..self.blocks.len()).rev() {
            let b = &self.blocks[id];
            if matches!(b.kind, Kind::List(_) | Kind::Item(_)) && b.last != NONE {
                let end = self.blocks[b.last as usize].end;
                self.blocks[id].end = end.max(self.blocks[id].start);
            }
        }
        // Footnote definitions by label: the first of each.
        let mut footnotes = HashMap::new();
        for (id, b) in self.blocks.iter().enumerate() {
            if let Kind::FootnoteDefinition(f) = b.kind {
                let label = &self.side[f.label.0 as usize..f.label.1 as usize];
                footnotes
                    .entry(refs::normalize_label(label))
                    .or_insert(id as u32);
            }
        }
        // Inlines last: links may refer to definitions further on.
        let mut inlines =
            Vec::with_capacity((self.src.len() / 16).min(self.src.len() / 48 + 128) + 8);
        let mut links = Vec::with_capacity(self.src.len() / 256 + 4);
        crate::inline::Inlines {
            src: self.src,
            blocks: &mut self.blocks,
            lines: &self.lines,
            inlines: &mut inlines,
            links: &mut links,
            side: &mut self.side,
            definitions: &self.definitions,
            labels: &self.labels,
            footnotes: &footnotes,
            options: self.options,
        }
        .parse_all();
        Document {
            src: self.src.to_string(),
            blocks: self.blocks,
            lines: self.lines,
            side: self.side,
            definitions: self.definitions,
            labels: self.labels,
            inlines,
            links,
            options: self.options,
            aligns: self.aligns,
        }
    }

    // -----------------------------------------------------------------
    // The tree
    // -----------------------------------------------------------------

    fn kind(&self, id: u32) -> Kind {
        self.blocks[id as usize].kind
    }

    fn data(&mut self, id: u32) -> &mut BlockData {
        &mut self.blocks[id as usize]
    }

    fn set_blank(&mut self, id: u32, blank: bool) {
        let flags = &mut self.data(id).flags;
        if blank {
            *flags |= LAST_LINE_BLANK;
        } else {
            *flags &= !LAST_LINE_BLANK;
        }
    }

    fn last_line_blank(&self, id: u32) -> bool {
        self.blocks[id as usize].flags & LAST_LINE_BLANK != 0
    }

    /// Add a block of `kind` in `parent`, starting at byte `start`;
    /// closing `parent` and its parents until one can hold it.
    fn add_child(&mut self, mut parent: u32, kind: Kind, start: usize) -> u32 {
        while !can_contain(self.kind(parent), kind) {
            parent = self.finalize(parent);
        }
        let id = self.blocks.len() as u32;
        let prev = self.blocks[parent as usize].last;
        let n = self.lines.len() as u32;
        room(&mut self.blocks, 1, (self.line_start, self.b.len()));
        self.blocks.push(BlockData {
            kind,
            parent,
            first: NONE,
            last: NONE,
            prev,
            next: NONE,
            start: start as u32,
            end: NONE,
            start_line: self.line_number,
            lines: (n, n),
            inline_root: NONE,
            flags: OPEN,
        });
        if prev == NONE {
            self.data(parent).first = id;
        } else {
            self.data(prev).next = id;
        }
        self.data(parent).last = id;
        id
    }

    /// Front matter, from `start` to `found.end`: the document's first
    /// block, already closed.
    fn front_matter(&mut self, start: usize, found: &front_matter::Found) {
        self.line_number = 1;
        let text = (found.text.0 as u32, found.text.1 as u32);
        let kind = Kind::FrontMatter {
            format: found.format,
            text,
        };
        let id = self.add_child(0, kind, start);
        let block = self.data(id);
        block.end = found.end as u32;
        block.flags = 0;
        self.line_number = found.lines;
        self.prev_line_end = found.end;
    }

    /// Take block `id` out of the tree (a paragraph that held only link
    /// reference definitions).
    fn remove(&mut self, id: u32) {
        let BlockData {
            parent, prev, next, ..
        } = self.blocks[id as usize];
        if prev == NONE {
            self.data(parent).first = next;
        } else {
            self.data(prev).next = next;
        }
        if next == NONE {
            self.data(parent).last = prev;
        } else {
            self.data(next).prev = prev;
        }
    }

    /// Close block `id`: settle where it ends, and what it holds. Returns
    /// its parent.
    fn finalize(&mut self, id: u32) -> u32 {
        self.data(id).flags &= !OPEN;
        let b = &self.blocks[id as usize];
        let (parent, kind, start) = (b.parent, b.kind, b.start);
        if self.blocks[id as usize].end == NONE {
            // Where its last line ends: the line before this one (lists
            // and items are set to their last block's end at the end).
            let end = match kind {
                Kind::CodeBlock(code) if !code.fenced => {
                    let lines = self.trim_blank_lines(id);
                    if lines.0 < lines.1 {
                        self.lines[lines.1 as usize - 1].end
                    } else {
                        start
                    }
                }
                _ => self.prev_line_end as u32,
            };
            self.data(id).end = end.max(start);
        }
        match kind {
            Kind::Paragraph => {
                if !self.resolve_definitions(id) {
                    self.remove(id);
                }
            }
            Kind::List(_) => {
                let tight = self.is_tight(id);
                let mut item = self.blocks[id as usize].first;
                while item != NONE {
                    if let Kind::Item(data) = &mut self.data(item).kind {
                        data.tight = tight;
                    }
                    item = self.blocks[item as usize].next;
                }
                if let Kind::List(data) = &mut self.data(id).kind {
                    data.tight = tight;
                }
            }
            _ => {}
        }
        parent
    }

    /// An indented code block's lines without the blank ones at its end.
    fn trim_blank_lines(&mut self, id: u32) -> (u32, u32) {
        let (a, mut b) = self.blocks[id as usize].lines;
        while b > a {
            let line = self.lines[b as usize - 1];
            let text = &self.b[line.start as usize..line.end as usize];
            if !text.iter().all(|&c| c == b' ' || c == b'\t') {
                break;
            }
            b -= 1;
        }
        self.data(id).lines = (a, b);
        (a, b)
    }

    /// Whether a list is tight: no item but the last ends with a blank
    /// line, and no item holds two blocks with a blank line between them.
    fn is_tight(&self, list: u32) -> bool {
        let mut item = self.blocks[list as usize].first;
        while item != NONE {
            let next_item = self.blocks[item as usize].next;
            if self.last_line_blank(item) && next_item != NONE {
                return false;
            }
            let mut sub = self.blocks[item as usize].first;
            while sub != NONE {
                let next_sub = self.blocks[sub as usize].next;
                if (next_item != NONE || next_sub != NONE) && self.ends_with_blank_line(sub) {
                    return false;
                }
                sub = next_sub;
            }
            item = next_item;
        }
        true
    }

    /// Whether a block ends with a blank line, looking into the last item
    /// of lists.
    fn ends_with_blank_line(&self, mut id: u32) -> bool {
        while id != NONE {
            if self.last_line_blank(id) {
                return true;
            }
            id = match self.kind(id) {
                Kind::List(_) | Kind::Item(_) => self.blocks[id as usize].last,
                _ => NONE,
            };
        }
        false
    }

    /// Read the link reference definitions at the start of paragraph
    /// `id`, and take their lines out of it. Whether anything is left.
    fn resolve_definitions(&mut self, id: u32) -> bool {
        let (a, b) = self.blocks[id as usize].lines;
        if a == b {
            return false;
        }
        let lines = &self.lines[a as usize..b as usize];
        // A definition's label ends `]:`, on one line.
        if self.b[lines[0].start as usize] != b'['
            || !lines
                .iter()
                .any(|l| has_label_end(&self.b[l.start as usize..l.end as usize]))
        {
            return true;
        }
        // The lines joined, and where each starts in the join.
        let mut text = std::mem::take(&mut self.scratch);
        let mut starts = std::mem::take(&mut self.starts);
        text.clear();
        starts.clear();
        for line in lines {
            starts.push(text.len());
            text.push_str(&self.src[line.start as usize..line.end as usize]);
            text.push('\n');
        }
        let mut pos = 0;
        while text[pos..].starts_with('[') {
            let Some((n, raw)) = refs::definition(&text[pos..]) else {
                break;
            };
            self.add_definition(raw);
            pos += n;
        }
        let taken = starts.iter().take_while(|&&s| s < pos).count() as u32;
        self.scratch = text;
        self.starts = starts;
        let a = a + taken;
        self.data(id).lines.0 = a;
        if a < b {
            self.data(id).start = self.lines[a as usize].start;
        }
        a < b
    }

    fn add_definition(&mut self, raw: refs::RawDefinition<'_>) {
        let id = self.definitions.len() as u32;
        let mut key = std::mem::take(&mut self.key);
        refs::normalize_label_into(raw.label, &mut key);
        if self.labels.get(&key, &self.side).is_none() {
            let range = self.push_side(&key);
            self.labels.insert(range, id, &self.side);
        }
        self.key = key;
        let label = self.push_side(raw.label);
        let destination = self.push_side_unescaped(raw.destination);
        let title = raw.title.map(|t| self.push_side_unescaped(t));
        self.definitions.push(DefinitionData {
            label,
            destination,
            title,
        });
    }

    /// `s` with its escapes and references decoded, in the side text.
    fn push_side_unescaped(&mut self, s: &str) -> (u32, u32) {
        room_text(&mut self.side, s.len(), (self.line_start, self.b.len()));
        let start = self.side.len() as u32;
        escape::unescape_into(s, &mut self.side);
        (start, self.side.len() as u32)
    }

    fn push_side(&mut self, s: &str) -> (u32, u32) {
        let start = self.side.len() as u32;
        room_text(&mut self.side, s.len(), (self.line_start, self.b.len()));
        self.side.push_str(s);
        (start, self.side.len() as u32)
    }

    // -----------------------------------------------------------------
    // The line
    // -----------------------------------------------------------------

    #[inline]
    fn peek(&self, i: usize) -> Option<u8> {
        (i < self.line_end).then(|| self.b[i])
    }

    /// The line, and `first_nonspace` in it.
    fn line(&self) -> (&'s [u8], usize) {
        (
            &self.b[self.line_start..self.line_end],
            self.first_nonspace - self.line_start,
        )
    }

    /// Move `count` bytes on, or with `columns`, `count` columns (a tab
    /// may be taken in part).
    fn advance_offset(&mut self, mut count: usize, columns: bool) {
        // Without tabs, bytes are columns.
        let end = (self.offset + count).min(self.line_end);
        if !self.b[self.offset..end].contains(&b'\t') {
            if end > self.offset {
                self.partially_consumed_tab = false;
            }
            self.column += end - self.offset;
            self.offset = end;
            return;
        }
        while count > 0 {
            let Some(c) = self.peek(self.offset) else {
                break;
            };
            if c == b'\t' {
                let to_tab = TAB_STOP - self.column % TAB_STOP;
                if columns {
                    self.partially_consumed_tab = to_tab > count;
                    let n = count.min(to_tab);
                    self.column += n;
                    if !self.partially_consumed_tab {
                        self.offset += 1;
                    }
                    count -= n;
                } else {
                    self.partially_consumed_tab = false;
                    self.column += to_tab;
                    self.offset += 1;
                    count -= 1;
                }
            } else {
                self.partially_consumed_tab = false;
                self.offset += 1;
                self.column += 1;
                count -= 1;
            }
        }
    }

    fn find_first_nonspace(&mut self) {
        let mut to_tab = TAB_STOP - self.column % TAB_STOP;
        if self.first_nonspace <= self.offset {
            self.first_nonspace = self.offset;
            self.first_nonspace_column = self.column;
            loop {
                match self.peek(self.first_nonspace) {
                    Some(b' ') => {
                        self.first_nonspace += 1;
                        self.first_nonspace_column += 1;
                        to_tab -= 1;
                        if to_tab == 0 {
                            to_tab = TAB_STOP;
                        }
                    }
                    Some(b'\t') => {
                        self.first_nonspace += 1;
                        self.first_nonspace_column += to_tab;
                        to_tab = TAB_STOP;
                    }
                    _ => break,
                }
            }
        }
        self.indent = self.first_nonspace_column - self.column;
        self.blank = self.peek(self.first_nonspace).is_none();
    }

    fn process_line(&mut self, start: usize, end: usize) {
        self.line_start = start;
        self.line_end = end;
        self.line_number += 1;
        self.offset = start;
        self.column = 0;
        self.first_nonspace = start;
        self.first_nonspace_column = 0;
        self.indent = 0;
        self.blank = false;
        self.partially_consumed_tab = false;
        self.fence_opened = false;
        self.thematic_break_kill = start;
        // A line of a fenced code block at the top level (where most
        // are): unless it may close the block, it's simply a line of it.
        let current = self.current;
        if let Kind::CodeBlock(code) = self.blocks[current as usize].kind
            && code.fenced
            && code.fence_offset == 0
            && self.blocks[current as usize].parent == 0
            && !matches!(self.b.get(start), Some(&c) if c == b' ' || c == b'\t' || c == code.fence_char)
        {
            self.set_blank(current, false);
            self.set_blank(0, false);
            self.push_line(current, start, 0);
            self.prev_line_end = end;
            return;
        }
        let mut all_matched = false;
        if let Some(last_matched) = self.check_open_blocks(&mut all_matched) {
            let mut container = last_matched;
            self.open_new_blocks(&mut container, all_matched);
            self.add_text(container, last_matched);
        }
        self.prev_line_end = end;
    }

    /// Continue the open blocks this line continues: the last one it
    /// continues; `None` when the line closes a fenced code block (and is
    /// done with).
    fn check_open_blocks(&mut self, all_matched: &mut bool) -> Option<u32> {
        let mut container = 0;
        *all_matched = false;
        loop {
            let last = self.blocks[container as usize].last;
            if last == NONE || self.blocks[last as usize].flags & OPEN == 0 {
                *all_matched = true;
                break;
            }
            container = last;
            self.find_first_nonspace();
            let matched = match self.kind(container) {
                Kind::BlockQuote => self.block_quote_prefix(),
                Kind::Item(data) => self.item_prefix(container, data),
                Kind::CodeBlock(code) => self.code_prefix(container, code)?,
                Kind::HtmlBlock(kind) => kind <= 5 || !self.blank,
                Kind::Paragraph => !self.blank,
                // A table goes on while its lines are rows.
                Kind::Table { .. } => {
                    let (line, fns) = self.line();
                    !self.blank && scan::table_row_into(line, fns, &mut self.cells)
                }
                Kind::FootnoteDefinition(_) => self.footnote_prefix(),
                Kind::TableRow { .. } | Kind::TableCell { .. } => false,
                // A heading or thematic break is one line; front matter
                // is closed before the first line.
                Kind::Heading { .. } | Kind::ThematicBreak | Kind::FrontMatter { .. } => false,
                Kind::Document | Kind::List(_) => true,
            };
            if !matched {
                break;
            }
        }
        if !*all_matched {
            container = self.blocks[container as usize].parent;
        }
        Some(container)
    }

    fn block_quote_prefix(&mut self) -> bool {
        if self.indent <= 3 && self.peek(self.first_nonspace) == Some(b'>') {
            self.advance_offset(self.indent + 1, true);
            if is_space_or_tab(self.peek(self.offset)) {
                self.advance_offset(1, true);
            }
            true
        } else {
            false
        }
    }

    /// A footnote definition goes on with four columns of indentation,
    /// or an empty line.
    fn footnote_prefix(&mut self) -> bool {
        if self.indent >= 4 {
            self.advance_offset(4, true);
            true
        } else {
            self.line_start == self.line_end
        }
    }

    fn item_prefix(&mut self, id: u32, data: ListData) -> bool {
        let width = (data.marker_offset + data.padding) as usize;
        if self.indent >= width {
            self.advance_offset(width, true);
            true
        } else if self.blank && self.blocks[id as usize].first != NONE {
            // An item whose first line was blank ends at a blank line.
            self.advance_offset(self.first_nonspace - self.offset, false);
            true
        } else {
            false
        }
    }

    /// `None` when this line is the closing fence.
    fn code_prefix(&mut self, id: u32, code: CodeData) -> Option<bool> {
        if !code.fenced {
            return Some(if self.indent >= CODE_INDENT {
                self.advance_offset(CODE_INDENT, true);
                true
            } else if self.blank {
                self.advance_offset(self.first_nonspace - self.offset, false);
                true
            } else {
                false
            });
        }
        let (line, fns) = self.line();
        if self.indent <= 3
            && at(line, fns) == Some(code.fence_char)
            && let Some(n) = scan::close_code_fence(line, fns, code.fence_char)
            && n as u32 >= code.fence_len
        {
            self.data(id).end = self.line_end as u32;
            self.current = self.finalize(id);
            return None;
        }
        // Up to the opening fence's indentation goes.
        let mut i = code.fence_offset;
        while i > 0 && is_space_or_tab(self.peek(self.offset)) {
            self.advance_offset(1, true);
            i -= 1;
        }
        Some(true)
    }

    /// Open the blocks this line starts.
    fn open_new_blocks(&mut self, container: &mut u32, all_matched: bool) {
        let mut maybe_lazy = self.kind(self.current) == Kind::Paragraph;
        loop {
            let kind = self.kind(*container);
            if matches!(kind, Kind::CodeBlock(_) | Kind::HtmlBlock(_)) {
                break;
            }
            self.find_first_nonspace();
            let indented = self.indent >= CODE_INDENT;
            // Most lines start with text: no block can start there.
            if !indented
                && !self
                    .peek(self.first_nonspace)
                    .is_some_and(|c| BLOCK_START[usize::from(c)])
            {
                break;
            }
            let (line, fns) = self.line();
            let start = self.first_nonspace;
            let paragraph = kind == Kind::Paragraph;
            if !indented && at(line, fns) == Some(b'>') {
                self.advance_offset(self.first_nonspace + 1 - self.offset, false);
                if is_space_or_tab(self.peek(self.offset)) {
                    self.advance_offset(1, true);
                }
                *container = self.add_child(*container, Kind::BlockQuote, start);
            } else if !indented && let Some((level, len)) = scan::atx_heading_start(line, fns) {
                self.advance_offset(self.first_nonspace + len - self.offset, false);
                *container = self.add_child(
                    *container,
                    Kind::Heading {
                        level,
                        setext: false,
                    },
                    start,
                );
            } else if !indented && let Some(len) = scan::open_code_fence(line, fns) {
                let fence_offset = self.indent as u32;
                self.advance_offset(self.first_nonspace + len - self.offset, false);
                let info = self.src[self.offset..self.line_end].trim_matches([' ', '\t']);
                let info = self.push_side_unescaped(info);
                let code = CodeData {
                    fenced: true,
                    fence_char: line[fns],
                    fence_len: len as u32,
                    fence_offset,
                    info,
                };
                *container = self.add_child(*container, Kind::CodeBlock(code), start);
                self.fence_opened = true;
            } else if !indented
                && let Some(html) = scan::html_block_start(line, fns, !paragraph && !maybe_lazy)
            {
                // The tag is part of the block's text: the offset stays.
                *container = self.add_child(*container, Kind::HtmlBlock(html), start);
            } else if !indented
                && paragraph
                && let Some(level) = scan::setext_underline(line, fns)
            {
                if self.resolve_definitions(*container) {
                    let end = self.line_end as u32;
                    let block = self.data(*container);
                    block.kind = Kind::Heading {
                        level,
                        setext: true,
                    };
                    block.end = end;
                    self.advance_offset(self.line_end - self.offset, false);
                }
            } else if !indented
                && paragraph
                && self.options.tables
                && let Some(table) = self.open_table(*container, line, fns)
            {
                *container = table;
                self.advance_offset(self.line_end - self.offset, false);
            } else if !indented
                && !(paragraph && !all_matched)
                && self.thematic_break_kill <= self.first_nonspace
                && match scan::thematic_break(line, fns) {
                    Ok(()) => true,
                    Err(at) => {
                        self.thematic_break_kill = self.line_start + at;
                        false
                    }
                }
            {
                *container = self.add_child(*container, Kind::ThematicBreak, start);
                self.advance_offset(self.line_end - self.offset, false);
            } else if !indented
                && self.options.footnotes
                && let Some((len, label)) = scan::footnote_definition(line, fns)
            {
                let label =
                    self.push_side(&self.src[self.line_start + label.0..self.line_start + label.1]);
                self.advance_offset(self.first_nonspace + len - self.offset, false);
                let data = FootnoteData {
                    label,
                    number: 0,
                    refs: 0,
                };
                *container = self.add_child(*container, Kind::FootnoteDefinition(data), start);
            } else if (!indented || matches!(kind, Kind::List(_)))
                && self.indent < 4
                && let Some(marker) = scan::list_marker(line, fns, paragraph)
            {
                let marker_offset = self.indent as u32;
                self.advance_offset(self.first_nonspace + marker.len - self.offset, false);
                let saved = (self.partially_consumed_tab, self.offset, self.column);
                while self.column - saved.2 <= 5 && is_space_or_tab(self.peek(self.offset)) {
                    self.advance_offset(1, true);
                }
                let spaces = self.column - saved.2;
                let padding = if !(1..5).contains(&spaces) || self.peek(self.offset).is_none() {
                    // Code after the marker, or nothing: the content is
                    // one space past the marker.
                    (self.partially_consumed_tab, self.offset, self.column) = saved;
                    if spaces > 0 {
                        self.advance_offset(1, true);
                    }
                    marker.len + 1
                } else {
                    marker.len + spaces
                };
                let mut data = ListData {
                    ordered: marker.ordered,
                    char: marker.char,
                    start: marker.start,
                    padding: padding as u32,
                    marker_offset,
                    tight: true,
                    task: 0,
                };
                // A task list item: `[ ]` or `[x]` first, then a space.
                if self.options.task_lists {
                    let (line, _) = self.line();
                    if let Some(checked) = scan::task_marker(line, self.offset - self.line_start) {
                        data.task = if checked { 2 } else { 1 };
                        self.advance_offset(3, false);
                    }
                }
                let continues = matches!(kind, Kind::List(list)
                    if list.ordered == data.ordered && list.char == data.char);
                if !continues {
                    *container = self.add_child(*container, Kind::List(data), start);
                }
                *container = self.add_child(*container, Kind::Item(data), start);
            } else if indented && !maybe_lazy && !self.blank {
                // Its indentation is its syntax: the block starts there.
                let start = self.offset;
                self.advance_offset(CODE_INDENT, true);
                let code = CodeData {
                    fenced: false,
                    fence_char: 0,
                    fence_len: 0,
                    fence_offset: 0,
                    info: (0, 0),
                };
                *container = self.add_child(*container, Kind::CodeBlock(code), start);
            } else {
                break;
            }
            if accepts_lines(self.kind(*container)) {
                break;
            }
            maybe_lazy = false;
        }
    }

    /// Add what remains of the line to `container`, or lazily to the open
    /// paragraph; close the blocks the line didn't continue.
    fn add_text(&mut self, mut container: u32, last_matched: u32) {
        self.find_first_nonspace();
        let kind = self.kind(container);
        let last = self.blocks[container as usize].last;
        if self.blank && last != NONE {
            self.set_blank(last, true);
        }
        // Blank lines in fenced code, after a heading or a thematic break,
        // and after the marker of an empty item don't count.
        let blank = self.blank
            && !matches!(
                kind,
                Kind::BlockQuote | Kind::Heading { .. } | Kind::ThematicBreak | Kind::Table { .. }
            )
            && !matches!(kind, Kind::CodeBlock(code) if code.fenced)
            && !(matches!(kind, Kind::Item(_))
                && self.blocks[container as usize].first == NONE
                && self.blocks[container as usize].start_line == self.line_number);
        self.set_blank(container, blank);
        let mut up = self.blocks[container as usize].parent;
        while up != NONE {
            self.set_blank(up, false);
            up = self.blocks[up as usize].parent;
        }

        if self.current != last_matched
            && container == last_matched
            && !self.blank
            && self.kind(self.current) == Kind::Paragraph
        {
            // A lazy continuation line.
            let current = self.current;
            self.push_line(current, self.first_nonspace, 0);
            return;
        }
        while self.current != last_matched {
            self.current = self.finalize(self.current);
        }
        match kind {
            Kind::CodeBlock(_) => {
                if !self.fence_opened {
                    self.add_line(container);
                }
            }
            Kind::HtmlBlock(html) => {
                self.add_line(container);
                let (line, fns) = self.line();
                if html <= 5 && scan::html_block_end(line, fns, html) {
                    self.data(container).end = self.line_end as u32;
                    container = self.finalize(container);
                }
            }
            _ if self.blank => {}
            Kind::Table { .. } => {
                let (line, fns) = self.line();
                let mut cells = std::mem::take(&mut self.cells);
                if scan::table_row_into(line, fns, &mut cells) {
                    let span = (self.first_nonspace, self.line_end);
                    self.add_row(container, span, self.line_start, &cells, false);
                }
                self.cells = cells;
            }
            Kind::Heading { setext: true, .. } => {}
            Kind::Heading { .. } => {
                let end = self.heading_end();
                self.advance_offset(self.first_nonspace - self.offset, false);
                let start = self.offset.min(end);
                self.push_line(container, start, 0);
                if let Some(line) = self.lines.last_mut() {
                    line.end = end as u32;
                }
            }
            Kind::Paragraph => {
                self.advance_offset(self.first_nonspace - self.offset, false);
                self.add_line(container);
            }
            _ => {
                container = self.add_child(container, Kind::Paragraph, self.first_nonspace);
                self.advance_offset(self.first_nonspace - self.offset, false);
                self.add_line(container);
            }
        }
        self.current = container;
    }

    /// Where an ATX heading's text ends: before trailing spaces, and a
    /// closing run of `#`s with a space before it.
    fn heading_end(&self) -> usize {
        let b = self.b;
        let trim = |mut end: usize| {
            while end > self.line_start && matches!(b[end - 1], b' ' | b'\t') {
                end -= 1;
            }
            end
        };
        let end = trim(self.line_end);
        let mut n = end;
        while n > self.line_start && b[n - 1] == b'#' {
            n -= 1;
        }
        if n < end && n > self.line_start && matches!(b[n - 1], b' ' | b'\t') {
            trim(n)
        } else {
            end
        }
    }

    /// A table, if this line (at `fns`) is a delimiter row whose cells are
    /// as many as those of paragraph `id`'s last line, its header. The
    /// paragraph keeps the lines before the header.
    fn open_table(&mut self, id: u32, line: &[u8], fns: usize) -> Option<u32> {
        let aligns = scan::table_delimiter_row(line, fns)?;
        let (a, b) = self.blocks[id as usize].lines;
        if a == b {
            return None;
        }
        let header = self.lines[b as usize - 1];
        let header_text = &self.b[header.start as usize..header.end as usize];
        let cells = scan::table_row(header_text, 0)?;
        if cells.len() != aligns.len() {
            return None;
        }
        // The paragraph without its last line.
        let end = if a < b - 1 {
            Some(self.lines[b as usize - 2].end)
        } else {
            None
        };
        let block = self.data(id);
        block.lines.1 = b - 1;
        block.end = end.unwrap_or(block.start);
        // (`current` stays the closed paragraph, the last block this line
        // matched; adding the row makes the table current.)
        let parent = self.finalize(id);
        let first = self.aligns.len() as u32;
        self.aligns.extend_from_slice(&aligns);
        let table = self.add_child(
            parent,
            Kind::Table {
                aligns: (first, self.aligns.len() as u32),
            },
            header.start as usize,
        );
        self.add_row(
            table,
            (header.start as usize, header.end as usize),
            header.start as usize,
            &cells,
            true,
        );
        self.data(table).end = self.line_end as u32;
        Some(table)
    }

    /// Add a row to `table`: cells at ranges of a line starting at byte
    /// `line_start`, as many as the table has columns (the ones past them
    /// dropped, the missing ones empty). The row starts at `start`.
    fn add_row(
        &mut self,
        table: u32,
        (start, row_end): (usize, usize),
        line_start: usize,
        cells: &[(usize, usize)],
        header: bool,
    ) {
        let Kind::Table { aligns } = self.kind(table) else {
            return;
        };
        let row = self.add_child(table, Kind::TableRow { header }, start);
        let mut end = start as u32;
        for column in 0..aligns.1 - aligns.0 {
            let (a, b) = cells.get(column as usize).map_or((end, end), |&(a, b)| {
                ((line_start + a) as u32, (line_start + b) as u32)
            });
            let cell = self.add_child(row, Kind::TableCell { column }, a as usize);
            let n = self.lines.len() as u32;
            if a < b {
                room(&mut self.lines, 1, (self.line_start, self.b.len()));
                self.lines.push(Line {
                    start: a,
                    end: b,
                    spaces: 0,
                });
            }
            let lines = (n, self.lines.len() as u32);
            let c = self.data(cell);
            c.lines = lines;
            c.end = b;
            c.flags &= !OPEN;
            end = end.max(b);
        }
        let r = self.data(row);
        r.end = row_end as u32;
        r.flags &= !OPEN;
        self.data(table).end = row_end as u32;
    }

    /// Add the rest of the line (a tab partly taken giving its spaces).
    fn add_line(&mut self, id: u32) {
        let mut spaces = 0;
        if self.partially_consumed_tab {
            self.offset += 1;
            spaces = (TAB_STOP - self.column % TAB_STOP) as u8;
        }
        self.push_line(id, self.offset, spaces);
    }

    fn push_line(&mut self, id: u32, start: usize, spaces: u8) {
        let n = self.lines.len() as u32;
        let block = &mut self.blocks[id as usize];
        if block.lines.0 == block.lines.1 {
            // Its first line (again, after definitions taken out).
            block.lines = (n, n);
            if matches!(block.kind, Kind::Paragraph) {
                block.start = start as u32;
            }
        }
        block.lines.1 = n + 1;
        room(&mut self.lines, 1, (self.line_start, self.b.len()));
        self.lines.push(Line {
            start: start as u32,
            end: self.line_end as u32,
            spaces,
        });
    }
}

/// Whether a block of kind `parent` can hold one of kind `child`.
fn can_contain(parent: Kind, child: Kind) -> bool {
    match parent {
        Kind::Document | Kind::BlockQuote | Kind::Item(_) | Kind::FootnoteDefinition(_) => {
            !matches!(
                child,
                Kind::Item(_) | Kind::TableRow { .. } | Kind::TableCell { .. }
            )
        }
        Kind::List(_) => matches!(child, Kind::Item(_)),
        Kind::Table { .. } => matches!(child, Kind::TableRow { .. }),
        Kind::TableRow { .. } => matches!(child, Kind::TableCell { .. }),
        _ => false,
    }
}

/// Whether a block takes lines of text (rather than blocks).
fn accepts_lines(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Paragraph | Kind::Heading { .. } | Kind::CodeBlock(_) | Kind::Table { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans() {
        assert!(has_label_end(b"[foo]: /url"));
        assert!(has_label_end(b"a long line that ends with a label [x]:"));
        assert!(!has_label_end(b"[foo](/url) and [bar] then : apart"));
        assert!(!has_label_end(b"]"));
        assert_eq!(line_end(b"abc\ndef", 0), 3);
        assert_eq!(line_end(b"a line of some length\r\nnext", 0), 21);
        assert_eq!(line_end(b"no end at all, though long", 3), 26);
    }
}

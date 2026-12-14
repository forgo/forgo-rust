//! Inline parsing: a paragraph's or heading's text into emphasis, links,
//! code spans and the rest, as the reference implementation (cmark) does
//! it: one pass left to right, with a stack of emphasis delimiters and one
//! of link brackets, resolved as closers come. No recursion, and every scan
//! that could run to the end of the text remembers when it found nothing,
//! so no input is quadratic.

use std::collections::HashMap;

use crate::ParseOptions;
use crate::doc::{
    BlockData, DefinitionData, IKind, InlineData, Kind, LinkData, LinkKind, NONE, Text,
};
use crate::escape;
use crate::refs;
use crate::room::{room, room_text};

/// Code spans opened by longer runs of backticks are text.
const MAX_BACKTICKS: usize = 1000;

/// Parse the inlines of every paragraph and heading.
pub(crate) struct Inlines<'d> {
    pub(crate) src: &'d str,
    pub(crate) blocks: &'d mut [BlockData],
    pub(crate) lines: &'d [crate::doc::Line],
    pub(crate) inlines: &'d mut Vec<InlineData>,
    pub(crate) links: &'d mut Vec<LinkData>,
    pub(crate) side: &'d mut String,
    pub(crate) definitions: &'d [DefinitionData],
    pub(crate) labels: &'d refs::Labels,
    /// Footnote definitions by normalized label (blocks).
    pub(crate) footnotes: &'d HashMap<String, u32>,
    pub(crate) options: ParseOptions,
}

impl Inlines<'_> {
    pub(crate) fn parse_all(self) {
        let mut content = String::with_capacity(self.src.len().min(512));
        let mut map = Vec::with_capacity(8);
        let mut special = [false; 256];
        for c in *b"\n`\\&<*_[]!" {
            special[usize::from(c)] = true;
        }
        if self.options.strikethrough {
            special[usize::from(b'~')] = true;
        }
        if self.options.autolinks {
            special[usize::from(b':')] = true;
            special[usize::from(b'w')] = true;
        }
        let mut parser = Parser {
            src: self.src,
            options: self.options,
            special,
            cell: false,
            footnotes: self.footnotes,
            footnote_state: HashMap::new(),
            footnote_count: 0,
            content: String::new(),
            map: Vec::new(),
            pos: 0,
            inlines: self.inlines,
            links: self.links,
            side: self.side,
            definitions: self.definitions,
            labels: self.labels,
            delims: Vec::new(),
            last_delim: NONE,
            brackets: Vec::new(),
            links_made: 0,
            backticks: Vec::new(),
            backticks_scanned: false,
            no_close: [false; 4],
            no_quote: [usize::MAX; 2],
            todo: Vec::new(),
            texts: Vec::new(),
            scratch: String::new(),
            last_line: std::cell::Cell::new(0),
            progress: 0,
        };
        for id in 0..self.blocks.len() {
            let block = &self.blocks[id];
            if !matches!(
                block.kind,
                Kind::Paragraph | Kind::Heading { .. } | Kind::TableCell { .. }
            ) {
                continue;
            }
            parser.cell = matches!(block.kind, Kind::TableCell { .. });
            content.clear();
            map.clear();
            let (a, b) = block.lines;
            for (i, line) in self.lines[a as usize..b as usize].iter().enumerate() {
                if i > 0 {
                    content.push('\n');
                }
                map.push((content.len() as u32, line.start));
                content.push_str(&self.src[line.start as usize..line.end as usize]);
            }
            // Trailing spaces end no line.
            let trimmed = content.trim_end_matches([' ', '\t', '\n']).len();
            content.truncate(trimmed);
            std::mem::swap(&mut parser.content, &mut content);
            std::mem::swap(&mut parser.map, &mut map);
            let (start, end) = (block.start, block.end);
            parser.progress = start as usize;
            self.blocks[id].inline_root = if parser.content.is_empty() {
                NONE
            } else {
                parser.parse(start, end)
            };
            std::mem::swap(&mut parser.content, &mut content);
            std::mem::swap(&mut parser.map, &mut map);
        }
        // Footnotes' numbers, in the order they are first referred to.
        for (&definition, &(number, refs)) in &parser.footnote_state {
            if let Kind::FootnoteDefinition(f) = &mut self.blocks[definition as usize].kind {
                f.number = number;
                f.refs = refs;
            }
        }
    }
}

/// An emphasis delimiter run (`*` or `_`), in a list.
#[derive(Clone, Copy, Debug)]
struct Delim {
    /// Its text node.
    node: u32,
    char: u8,
    can_open: bool,
    can_close: bool,
    /// Its length as written (for the rule of three).
    orig: u32,
    /// Where it is in the content: later delimiters are further on.
    position: usize,
    prev: u32,
    next: u32,
}

/// A `[` or `![`, waiting for its `]`.
#[derive(Clone, Copy, Debug)]
struct Bracket {
    node: u32,
    /// Just after it, in the content: where the link text starts.
    position: usize,
    image: bool,
    /// How many links were made before it. Links can't contain links: a
    /// `[` (not `![`) before which a link was made since is no longer a
    /// link's start. (Counting, rather than marking each `[` when a link
    /// is made, keeps `![[]()` repeated linear.)
    links: u32,
    /// Another bracket opened after it (so its text can't be a label).
    bracket_after: bool,
}

struct Parser<'d> {
    src: &'d str,
    options: ParseOptions,
    /// Bytes that may start an inline construct.
    special: [bool; 256],
    /// Parsing a table cell: `\\|` is a pipe even in code and HTML.
    cell: bool,
    footnotes: &'d HashMap<String, u32>,
    /// Per footnote definition referred to: its number, and its
    /// references so far.
    footnote_state: HashMap<u32, (u32, u32)>,
    footnote_count: u32,
    /// The block's lines joined by `\n`, and where each line starts in it
    /// and in the text.
    content: String,
    map: Vec<(u32, u32)>,
    pos: usize,
    inlines: &'d mut Vec<InlineData>,
    links: &'d mut Vec<LinkData>,
    side: &'d mut String,
    definitions: &'d [DefinitionData],
    labels: &'d refs::Labels,
    delims: Vec<Delim>,
    last_delim: u32,
    brackets: Vec<Bracket>,
    /// Links made so far (see [`Bracket::links`]).
    links_made: u32,
    /// Where the last run of each length of backticks starts (once the
    /// text has been scanned to its end for one), up to the longest run
    /// seen.
    backticks: Vec<u32>,
    backticks_scanned: bool,
    /// No `-->`, `?>`, `]]>` or `>` closes a comment, processing
    /// instruction, CDATA section or declaration after a failed scan.
    no_close: [bool; 4],
    /// No `"` or `'` after these positions.
    no_quote: [usize; 2],
    /// Working space, kept between blocks: nodes to visit, text nodes,
    /// and text being put together.
    todo: Vec<u32>,
    texts: Vec<u32>,
    scratch: String,
    /// The line [`Parser::line_of`] found last.
    last_line: std::cell::Cell<usize>,
    /// Where the block being parsed starts: how far through the text.
    progress: usize,
}

/// Which `no_close` flag.
const COMMENT: usize = 0;
const PROCESSING: usize = 1;
const CDATA: usize = 2;
const DECLARATION: usize = 3;

impl Parser<'_> {
    /// Parse the content into a new root's children; the root's id.
    fn parse(&mut self, start: u32, end: u32) -> u32 {
        self.pos = 0;
        self.delims.clear();
        self.last_delim = NONE;
        self.brackets.clear();
        self.links_made = 0;
        self.backticks_scanned = false;
        self.no_close = [false; 4];
        self.no_quote = [usize::MAX; 2];
        let root = self.inlines.len() as u32;
        self.push_inline(InlineData {
            kind: IKind::Root,
            parent: NONE,
            first: NONE,
            last: NONE,
            prev: NONE,
            next: NONE,
            start,
            end,
        });
        while self.pos < self.content.len() {
            self.inline(root);
        }
        self.process_emphasis(0);
        self.merge_text(root);
        if self.options.autolinks && self.content.contains('@') {
            self.email_autolinks(root);
        }
        root
    }

    fn b(&self) -> &[u8] {
        self.content.as_bytes()
    }

    fn peek(&self) -> Option<u8> {
        self.b().get(self.pos).copied()
    }

    // -----------------------------------------------------------------
    // Positions and nodes
    // -----------------------------------------------------------------

    /// The line of the content that position `pos` is on: most often
    /// the only one, or the one asked about last.
    #[inline]
    fn line_of(&self, pos: usize) -> usize {
        let map = &self.map;
        if map.len() == 1 {
            return 0;
        }
        let last = self.last_line.get();
        let on = |i: usize| {
            map[i].0 as usize <= pos && map.get(i + 1).is_none_or(|&(c, _)| pos < c as usize)
        };
        if last < map.len() && on(last) {
            return last;
        }
        let line = map.partition_point(|&(c, _)| c as usize <= pos) - 1;
        self.last_line.set(line);
        line
    }

    /// Where content position `pos` is in the text.
    #[inline]
    fn source(&self, pos: usize) -> u32 {
        let (c, s) = self.map[self.line_of(pos)];
        s + (pos as u32 - c)
    }

    /// The content `a..b` as text: a range of the document's text when on
    /// one line, else copied.
    fn text(&mut self, a: usize, b: usize) -> Text {
        let line_end = self
            .map
            .get(self.line_of(a) + 1)
            .map_or(self.content.len(), |&(c, _)| c as usize - 1);
        if b <= line_end {
            let s = self.source(a);
            Text::source(s, s + (b - a) as u32)
        } else {
            let start = self.side.len() as u32;
            room_text(self.side, b - a, (self.progress, self.src.len()));
            self.side.push_str(&self.content[a..b]);
            Text::side(start, self.side.len() as u32)
        }
    }

    fn side_text(&mut self, s: &str) -> Text {
        let start = self.side.len() as u32;
        room_text(self.side, s.len(), (self.progress, self.src.len()));
        self.side.push_str(s);
        Text::side(start, self.side.len() as u32)
    }

    /// A new node for content `a..b`, not yet in the tree.
    fn node(&mut self, kind: IKind, a: usize, b: usize) -> u32 {
        let (start, end) = (self.source(a), self.source(b));
        let id = self.inlines.len() as u32;
        self.push_inline(InlineData {
            kind,
            parent: NONE,
            first: NONE,
            last: NONE,
            prev: NONE,
            next: NONE,
            start,
            end: end.max(start),
        });
        id
    }

    fn push_inline(&mut self, data: InlineData) {
        room(self.inlines, 1, (self.progress, self.src.len()));
        self.inlines.push(data);
    }

    fn push_link(&mut self, data: LinkData) {
        room(self.links, 1, (self.progress, self.src.len()));
        self.links.push(data);
    }

    fn data(&mut self, id: u32) -> &mut InlineData {
        &mut self.inlines[id as usize]
    }

    fn append(&mut self, parent: u32, id: u32) {
        let last = self.inlines[parent as usize].last;
        let n = self.data(id);
        n.parent = parent;
        n.prev = last;
        n.next = NONE;
        if last == NONE {
            self.data(parent).first = id;
        } else {
            self.data(last).next = id;
        }
        self.data(parent).last = id;
    }

    fn insert_after(&mut self, at: u32, id: u32) {
        let InlineData { parent, next, .. } = self.inlines[at as usize];
        let n = self.data(id);
        n.parent = parent;
        n.prev = at;
        n.next = next;
        self.data(at).next = id;
        if next == NONE {
            self.data(parent).last = id;
        } else {
            self.data(next).prev = id;
        }
    }

    fn unlink(&mut self, id: u32) {
        let InlineData {
            parent, prev, next, ..
        } = self.inlines[id as usize];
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
        let n = self.data(id);
        n.prev = NONE;
        n.next = NONE;
    }

    /// Move the siblings after `from` up to (not including) `until` into
    /// `into`.
    fn adopt(&mut self, from: u32, until: u32, into: u32) {
        let mut id = self.inlines[from as usize].next;
        while id != NONE && id != until {
            let next = self.inlines[id as usize].next;
            self.unlink(id);
            self.append(into, id);
            id = next;
        }
    }

    /// Text for content `a..b`, as a child of `parent` (nothing when empty).
    fn push_text(&mut self, parent: u32, a: usize, b: usize) -> u32 {
        if a >= b {
            return NONE;
        }
        let text = self.text(a, b);
        let id = self.node(IKind::Text(text), a, b);
        self.append(parent, id);
        id
    }

    // -----------------------------------------------------------------
    // The constructs
    // -----------------------------------------------------------------

    fn inline(&mut self, parent: u32) {
        let c = self.b()[self.pos];
        match c {
            b'\n' => self.newline(parent),
            b'`' => self.backticks(parent),
            b'\\' => self.backslash(parent),
            b'&' => self.entity(parent),
            b'<' => self.pointy(parent),
            b'*' | b'_' => self.delim(parent, c),
            b'~' if self.options.strikethrough => self.delim(parent, c),
            b'w' if self.options.autolinks && self.brackets.is_empty() && self.www(parent) => {}
            b':' if self.options.autolinks && self.brackets.is_empty() && self.url(parent) => {}
            b'~' | b'w' | b':' => self.plain(parent),
            b'[' => {
                self.pos += 1;
                let node = self.push_text(parent, self.pos - 1, self.pos);
                self.push_bracket(node, false);
            }
            // With footnotes, `![^` is `!` and a reference (as cmark-gfm
            // reads it), not an image.
            b'!' if self.b().get(self.pos + 1) == Some(&b'[')
                && !(self.options.footnotes && self.b().get(self.pos + 2) == Some(&b'^')) =>
            {
                self.pos += 2;
                let node = self.push_text(parent, self.pos - 2, self.pos);
                self.push_bracket(node, true);
            }
            b']' => self.close_bracket(parent),
            _ => self.plain(parent),
        }
    }

    /// Text from `pos` (at least its first byte) to the next byte that may
    /// start something else.
    fn plain(&mut self, parent: u32) {
        let start = self.pos;
        let (end, text_end) = {
            let b = self.b();
            let mut end = start + 1;
            if self.options.autolinks {
                while end < b.len() {
                    let c = b[end];
                    if self.special[usize::from(c)] {
                        // An autolink's `w` or `:` only where one could
                        // start (see `www` and `url`); else it's text.
                        match c {
                            b'w' if !(is_www_boundary(b[end - 1])
                                && b[end..].starts_with(b"www.")) => {}
                            b':' if !b[end + 1..].starts_with(b"//") => {}
                            _ => break,
                        }
                    }
                    end += 1;
                }
            } else {
                while end < b.len() && !self.special[usize::from(b[end])] {
                    end += 1;
                }
            }
            // Spaces before a line ending end nothing.
            let mut text_end = end;
            if b.get(end) == Some(&b'\n') {
                while text_end > start && matches!(b[text_end - 1], b' ' | b'\t') {
                    text_end -= 1;
                }
            }
            (end, text_end)
        };
        self.pos = end;
        self.push_text(parent, start, text_end);
    }

    fn newline(&mut self, parent: u32) {
        let nl = self.pos;
        self.pos += 1;
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
        let b = self.b();
        let hard = nl >= 2 && b[nl - 1] == b' ' && b[nl - 2] == b' ';
        let (kind, start) = if hard {
            let mut s = nl;
            while s > 0 && b[s - 1] == b' ' {
                s -= 1;
            }
            (IKind::HardBreak, s)
        } else {
            (IKind::SoftBreak, nl)
        };
        let id = self.node(kind, start, nl + 1);
        self.append(parent, id);
    }

    fn backslash(&mut self, parent: u32) {
        let start = self.pos;
        self.pos += 1;
        match self.peek() {
            Some(c) if c.is_ascii_punctuation() => {
                self.pos += 1;
                let text = self.text(start + 1, start + 2);
                let id = self.node(IKind::Text(text), start, start + 2);
                self.append(parent, id);
            }
            Some(b'\n') => {
                self.pos += 1;
                let id = self.node(IKind::HardBreak, start, start + 2);
                self.append(parent, id);
            }
            _ => {
                self.push_text(parent, start, start + 1);
            }
        }
    }

    fn entity(&mut self, parent: u32) {
        let start = self.pos;
        match escape::entity(&self.content[start..]) {
            Some((len, decoded)) => {
                self.pos += len;
                let at = self.side.len() as u32;
                room_text(self.side, 8, (self.progress, self.src.len()));
                decoded.push_to(self.side);
                let text = Text::side(at, self.side.len() as u32);
                let id = self.node(IKind::Text(text), start, start + len);
                self.append(parent, id);
            }
            None => {
                self.pos += 1;
                self.push_text(parent, start, start + 1);
            }
        }
    }

    fn backticks(&mut self, parent: u32) {
        let start = self.pos;
        let n = self.b()[start..].iter().take_while(|&&c| c == b'`').count();
        self.pos += n;
        let Some(end) = self.closing_backticks(n) else {
            self.pos = start + n;
            self.push_text(parent, start, start + n);
            return;
        };
        // Line endings are spaces; one space at each end goes, unless the
        // code is all spaces.
        let (mut a, mut b) = (start + n, end - n);
        let raw = &self.b()[a..b];
        let space = |c: &u8| matches!(c, b' ' | b'\n');
        if raw.len() >= 2 && space(&raw[0]) && space(&raw[raw.len() - 1]) && !raw.iter().all(space)
        {
            a += 1;
            b -= 1;
        }
        let code = &self.content[a..b];
        let text = if !code.contains('\n') && !(self.cell && code.contains("\\|")) {
            self.text(a, b)
        } else {
            room_text(self.side, code.len(), (self.progress, self.src.len()));
            let at = self.side.len() as u32;
            let code = code.replace('\n', " ");
            if self.cell {
                self.side.push_str(&code.replace("\\|", "|"));
            } else {
                self.side.push_str(&code);
            }
            Text::side(at, self.side.len() as u32)
        };
        let id = self.node(IKind::Code(text), start, end);
        self.append(parent, id);
        self.pos = end;
    }

    /// From `pos`, a run of exactly `n` backticks: where it ends.
    fn closing_backticks(&mut self, n: usize) -> Option<usize> {
        if n > MAX_BACKTICKS {
            return None;
        }
        // (A length never seen reads as 0: before here.)
        let last = self.backticks.get(n).map_or(0, |&p| p as usize);
        if self.backticks_scanned && last < self.pos {
            // The text was scanned to its end: no run of `n` after here.
            return None;
        }
        let b = self.content.as_bytes();
        let mut i = self.pos;
        loop {
            while i < b.len() && b[i] != b'`' {
                i += 1;
            }
            if i >= b.len() {
                break;
            }
            let run = b[i..].iter().take_while(|&&c| c == b'`').count();
            if run <= MAX_BACKTICKS {
                if run >= self.backticks.len() {
                    self.backticks.resize(run + 1, 0);
                }
                self.backticks[run] = i as u32;
            }
            i += run;
            if run == n {
                return Some(i);
            }
        }
        self.backticks_scanned = true;
        None
    }

    /// `<`: an autolink, raw HTML, or a `<`.
    fn pointy(&mut self, parent: u32) {
        let start = self.pos;
        let b = self.content.as_bytes();
        if let Some(end) = autolink_uri(b, start + 1) {
            self.autolink(parent, start, end, LinkKind::Autolink);
        } else if let Some(end) = autolink_email(b, start + 1) {
            self.autolink(parent, start, end, LinkKind::Email);
        } else if let Some(end) = self.raw_html(start) {
            let text = self.cell_text(start, end);
            let id = self.node(IKind::Html(text), start, end);
            self.append(parent, id);
            self.pos = end;
        } else {
            self.pos += 1;
            self.push_text(parent, start, start + 1);
        }
    }

    fn autolink(&mut self, parent: u32, start: usize, end: usize, kind: LinkKind) {
        let address = start + 1..end - 1;
        let destination = match kind {
            LinkKind::Email => {
                let mailto = format!("mailto:{}", &self.content[address.clone()]);
                self.side_text(&mailto)
            }
            _ => self.cell_text(address.start, address.end),
        };
        let link = self.links.len() as u32;
        self.push_link(LinkData {
            destination,
            title: Text::default(),
            kind,
        });
        let id = self.node(IKind::Link(link), start, end);
        self.append(parent, id);
        let text = self.cell_text(address.start, address.end);
        let child = self.node(IKind::Text(text), address.start, address.end);
        self.append(id, child);
        self.pos = end;
    }

    /// Content `a..b` as text; in a table cell, `\\|` as `|`.
    fn cell_text(&mut self, a: usize, b: usize) -> Text {
        if self.cell && self.content[a..b].contains("\\|") {
            let s = self.content[a..b].replace("\\|", "|");
            self.side_text(&s)
        } else {
            self.text(a, b)
        }
    }

    /// Raw HTML at `at` (a `<`): where it ends.
    fn raw_html(&mut self, at: usize) -> Option<usize> {
        let b = self.content.as_bytes();
        let rest = &b[at + 1..];
        if rest.starts_with(b"!--") {
            // `<!-->`, `<!--->`, or `<!--` ... `-->`.
            if rest[3..].starts_with(b">") {
                return Some(at + 5);
            }
            if rest[3..].starts_with(b"->") {
                return Some(at + 6);
            }
            return self.until(at + 4, b"-->", COMMENT);
        }
        if rest.starts_with(b"?") {
            return self.until(at + 2, b"?>", PROCESSING);
        }
        if rest.starts_with(b"![CDATA[") {
            return self.until(at + 9, b"]]>", CDATA);
        }
        if rest.starts_with(b"!") && rest.get(1).is_some_and(u8::is_ascii_alphabetic) {
            return self.until(at + 2, b">", DECLARATION);
        }
        if rest.starts_with(b"/") {
            return closing_tag(b, at);
        }
        self.open_tag(at)
    }

    /// The end of the first `close` from `from`, remembering when there is
    /// none (none will be found from later either).
    fn until(&mut self, from: usize, close: &[u8], flag: usize) -> Option<usize> {
        if self.no_close[flag] {
            return None;
        }
        let b = self.content.as_bytes();
        match b.get(from..)?.windows(close.len()).position(|w| w == close) {
            Some(i) => Some(from + i + close.len()),
            None => {
                self.no_close[flag] = true;
                None
            }
        }
    }

    /// An open tag at `at` (a `<`): where it ends. Whitespace may hold a
    /// line ending.
    fn open_tag(&mut self, at: usize) -> Option<usize> {
        let (b, no_quote) = (self.content.as_bytes(), &mut self.no_quote);
        let mut k = at + 1 + tag_name(b, at + 1)?;
        loop {
            let ws = whitespace(b, k);
            let name = attribute_name(b, ws);
            if ws == k || name == 0 {
                break;
            }
            k = ws + name;
            let eq = whitespace(b, k);
            if b.get(eq) == Some(&b'=') {
                let v = whitespace(b, eq + 1);
                k = match *b.get(v)? {
                    q @ (b'"' | b'\'') => find_quote(b, no_quote, q, v + 1)? + 1,
                    _ => {
                        let n = b[v..]
                            .iter()
                            .take_while(|&&c| {
                                !matches!(
                                    c,
                                    b' ' | b'\t' | b'\n' | b'"' | b'\'' | b'=' | b'<' | b'>' | b'`'
                                )
                            })
                            .count();
                        if n == 0 {
                            return None;
                        }
                        v + n
                    }
                };
            }
        }
        k = whitespace(b, k);
        if b.get(k) == Some(&b'/') {
            k += 1;
        }
        (b.get(k) == Some(&b'>')).then_some(k + 1)
    }

    /// `*` or `_`: a run of them, a delimiter if it can open or close.
    fn delim(&mut self, parent: u32, c: u8) {
        let start = self.pos;
        let n = self.b()[start..].iter().take_while(|&&d| d == c).count();
        self.pos += n;
        let before = self.content[..start].chars().next_back().unwrap_or('\n');
        let after = self.content[self.pos..].chars().next().unwrap_or('\n');
        let (ws_before, ws_after) = (escape::is_whitespace(before), escape::is_whitespace(after));
        let (p_before, p_after) = (
            escape::is_punctuation(before),
            escape::is_punctuation(after),
        );
        let left = !ws_after && (!p_after || ws_before || p_before);
        let right = !ws_before && (!p_before || ws_after || p_after);
        let (can_open, can_close) = if c == b'_' {
            (left && (!right || p_before), right && (!left || p_after))
        } else {
            (left, right)
        };
        let node = self.push_text(parent, start, self.pos);
        // Strikethrough is one tilde or two; longer runs are text.
        if (can_open || can_close) && (c != b'~' || n <= 2) {
            let id = self.delims.len() as u32;
            self.delims.push(Delim {
                node,
                char: c,
                can_open,
                can_close,
                orig: n as u32,
                position: start,
                prev: self.last_delim,
                next: NONE,
            });
            if self.last_delim != NONE {
                self.delims[self.last_delim as usize].next = id;
            }
            self.last_delim = id;
        }
    }

    fn push_bracket(&mut self, node: u32, image: bool) {
        if let Some(last) = self.brackets.last_mut() {
            last.bracket_after = true;
        }
        self.brackets.push(Bracket {
            node,
            position: self.pos,
            image,
            links: self.links_made,
            bracket_after: false,
        });
    }

    /// `]`: closes a link or image if what follows makes one.
    fn close_bracket(&mut self, parent: u32) {
        let start = self.pos;
        self.pos += 1;
        let initial = self.pos;
        let Some(&opener) = self.brackets.last() else {
            self.push_text(parent, start, initial);
            return;
        };
        if !opener.image && opener.links != self.links_made {
            self.brackets.pop();
            self.push_text(parent, start, initial);
            return;
        }
        let Some((destination, title, kind)) = self.link_target(opener, initial) else {
            self.pos = initial;
            if self.footnote_ref(opener, initial) {
                return;
            }
            self.brackets.pop();
            self.push_text(parent, start, initial);
            return;
        };
        let link = self.links.len() as u32;
        self.push_link(LinkData {
            destination,
            title,
            kind,
        });
        let opener_start = self.source_start(opener.node);
        let kind = if opener.image {
            IKind::Image(link)
        } else {
            IKind::Link(link)
        };
        let id = self.node(kind, 0, self.pos);
        self.data(id).start = opener_start;
        self.insert_after(opener.node, id);
        // The link text: everything after the bracket.
        let mut child = self.inlines[id as usize].next;
        while child != NONE {
            let next = self.inlines[child as usize].next;
            self.unlink(child);
            self.append(id, child);
            child = next;
        }
        self.unlink(opener.node);
        self.process_emphasis(opener.position);
        self.brackets.pop();
        if !opener.image {
            self.links_made += 1;
        }
    }

    fn source_start(&self, id: u32) -> u32 {
        self.inlines[id as usize].start
    }

    /// `[^label]` with no link made of it: a footnote reference, if a
    /// footnote definition has the label.
    fn footnote_ref(&mut self, opener: Bracket, initial: usize) -> bool {
        if !self.options.footnotes
            || opener.image
            || self.content.as_bytes().get(opener.position) != Some(&b'^')
        {
            return false;
        }
        let label = &self.content[opener.position + 1..initial - 1];
        if label.is_empty() {
            return false;
        }
        let Some(&definition) = self.footnotes.get(&refs::normalize_label(label)) else {
            return false;
        };
        let count = &mut self.footnote_count;
        let state = self.footnote_state.entry(definition).or_insert_with(|| {
            *count += 1;
            (*count, 0)
        });
        state.1 += 1;
        let index = state.1;
        // The emphasis inside the label is spent; the bracket and the
        // label's text go.
        self.process_emphasis(opener.position);
        let id = self.node(IKind::FootnoteRef { definition, index }, 0, initial);
        self.data(id).start = self.source_start(opener.node);
        self.insert_after(opener.node, id);
        let mut gone = opener.node;
        while gone != NONE && gone != id {
            let next = self.inlines[gone as usize].next;
            self.unlink(gone);
            gone = if next == id { NONE } else { next };
        }
        let mut after = self.inlines[id as usize].next;
        while after != NONE {
            let next = self.inlines[after as usize].next;
            self.unlink(after);
            after = next;
        }
        self.brackets.pop();
        true
    }

    // -----------------------------------------------------------------
    // GFM autolinks
    // -----------------------------------------------------------------

    /// `www.` at `pos`, after the start, whitespace or `*_~(`: a link to
    /// `http://` and it. (As cmark-gfm's `www_match`.)
    fn www(&mut self, parent: u32) -> bool {
        let start = self.pos;
        let b = self.content.as_bytes();
        let before_ok = start == 0 || is_www_boundary(b[start - 1]);
        if !before_ok || !b[start..].starts_with(b"www.") {
            return false;
        }
        let domain = check_domain(&self.content[start..], false);
        if domain == 0 {
            return false;
        }
        let mut end = domain;
        while start + end < b.len() && !is_space(b[start + end]) && b[start + end] != b'<' {
            end += 1;
        }
        let end = autolink_delim(&b[start..], end);
        if end == 0 {
            return false;
        }
        let at = self.side.len() as u32;
        room_text(self.side, 7 + end, (self.progress, self.src.len()));
        self.side.push_str("http://");
        self.side.push_str(&self.content[start..start + end]);
        let destination = Text::side(at, self.side.len() as u32);
        self.make_autolink(parent, destination, start, start + end);
        true
    }

    /// `://` at `pos` after `http`, `https` or `ftp`: a link to the
    /// address. (As cmark-gfm's `url_match`; the scheme, already text,
    /// moves into the link.)
    fn url(&mut self, parent: u32) -> bool {
        let start = self.pos;
        let b = self.content.as_bytes();
        if b.len() - start < 4 || b[start + 1] != b'/' || b[start + 2] != b'/' {
            return false;
        }
        let mut rewind = 0;
        while rewind < start && b[start - rewind - 1].is_ascii_alphabetic() {
            rewind += 1;
        }
        let scheme_start = start - rewind;
        let safe = ["http://", "https://", "ftp://"].iter().any(|scheme| {
            let candidate = &self.content[scheme_start..];
            candidate.len() > scheme.len()
                && candidate.as_bytes()[..scheme.len()].eq_ignore_ascii_case(scheme.as_bytes())
                && is_host_char(&candidate[scheme.len()..])
        });
        if !safe {
            return false;
        }
        let domain = check_domain(&self.content[start + 3..], true);
        if domain == 0 {
            return false;
        }
        let mut end = 3 + domain;
        while start + end < b.len() && !is_space(b[start + end]) && b[start + end] != b'<' {
            end += 1;
        }
        let end = autolink_delim(&b[start..], end);
        if end == 0 {
            return false;
        }
        // The scheme leaves the text before it.
        let last = self.inlines[parent as usize].last;
        if last != NONE
            && let IKind::Text(t) = self.inlines[last as usize].kind
            && !t.is_side()
            && t.end == self.source(start)
        {
            let n = rewind.min(t.len() as usize) as u32;
            let node = self.data(last);
            node.kind = IKind::Text(Text::source(t.start, t.end - n));
            node.end -= n;
            if n == t.len() {
                self.unlink(last);
            }
        }
        let destination = self.text(scheme_start, start + end);
        self.make_autolink(parent, destination, scheme_start, start + end);
        true
    }

    /// A link to `destination` whose text is content `a..b`; moves past it.
    fn make_autolink(&mut self, parent: u32, destination: Text, a: usize, b: usize) {
        let link = self.links.len() as u32;
        self.push_link(LinkData {
            destination,
            title: Text::default(),
            kind: LinkKind::Autolink,
        });
        let id = self.node(IKind::Link(link), a, b);
        self.append(parent, id);
        let text = self.text(a, b);
        let child = self.node(IKind::Text(text), a, b);
        self.append(id, child);
        self.pos = b;
    }

    /// Email addresses in text outside links, made links (as cmark-gfm's
    /// autolink `postprocess`).
    fn email_autolinks(&mut self, root: u32) {
        let mut texts = std::mem::take(&mut self.texts);
        let mut todo = std::mem::take(&mut self.todo);
        texts.clear();
        todo.clear();
        todo.push(root);
        while let Some(parent) = todo.pop() {
            let mut id = self.inlines[parent as usize].first;
            while id != NONE {
                match self.inlines[id as usize].kind {
                    IKind::Text(_) => texts.push(id),
                    IKind::Link(_) => {}
                    _ if self.inlines[id as usize].first != NONE => todo.push(id),
                    _ => {}
                }
                id = self.inlines[id as usize].next;
            }
        }
        for &id in &texts {
            self.emails_in(id);
        }
        self.texts = texts;
        self.todo = todo;
    }

    fn text_str(&self, t: Text) -> String {
        let range = t.start as usize..(t.start + t.len()) as usize;
        if t.is_side() {
            self.side[range].to_string()
        } else {
            self.src_text(range)
        }
    }

    fn src_text(&self, range: std::ops::Range<usize>) -> String {
        self.src[range].to_string()
    }

    fn emails_in(&mut self, node: u32) {
        let IKind::Text(t) = self.inlines[node as usize].kind else {
            return;
        };
        // Most text has no `@`: look before copying.
        let range = t.start as usize..(t.start + t.len()) as usize;
        let piece = if t.is_side() {
            &self.side[range]
        } else {
            &self.src[range]
        };
        if !piece.contains('@') {
            return;
        }
        let s = self.text_str(t);
        let data = s.as_bytes();
        let span_start = self.inlines[node as usize].start;
        let mut current = node;
        let (mut start, mut offset, mut remaining) = (0usize, 0usize, data.len());
        'next: while offset < remaining {
            let Some(at) = data[start + offset..start + remaining]
                .iter()
                .position(|&c| c == b'@')
            else {
                break;
            };
            let mut max_rewind = at;
            loop {
                let base = start + offset;
                let (mut auto_mailto, mut xmpp, mut rewind) = (true, false, 0);
                while rewind < max_rewind {
                    let c = data[base + max_rewind - rewind - 1];
                    if c.is_ascii_alphanumeric() || b".+-_".contains(&c) {
                        rewind += 1;
                        continue;
                    }
                    if c == b':' {
                        let at_ = base + max_rewind;
                        if valid_protocol(b"mailto:", data, at_, rewind, max_rewind) {
                            auto_mailto = false;
                            rewind += 1;
                            continue;
                        }
                        if valid_protocol(b"xmpp:", data, at_, rewind, max_rewind) {
                            auto_mailto = false;
                            xmpp = true;
                            rewind += 1;
                            continue;
                        }
                    }
                    break;
                }
                if rewind == 0 {
                    offset += max_rewind + 1;
                    continue 'next;
                }
                let avail = remaining - offset - max_rewind;
                let at_ = base + max_rewind;
                let (mut link_end, mut np) = (1, 0);
                while link_end < avail {
                    let c = data[at_ + link_end];
                    if c.is_ascii_alphanumeric() {
                        link_end += 1;
                        continue;
                    }
                    if c == b'@' {
                        // Another `@`: try again from it.
                        offset += max_rewind + 1;
                        max_rewind = link_end - 1;
                        break;
                    } else if c == b'.'
                        && link_end < avail - 1
                        && data[at_ + link_end + 1].is_ascii_alphanumeric()
                    {
                        np += 1;
                    } else if c == b'/' && xmpp {
                    } else if c != b'-' && c != b'_' {
                        break;
                    }
                    link_end += 1;
                }
                if link_end < avail && data[at_ + link_end] == b'@' {
                    continue;
                }
                let last = data[at_ + link_end - 1];
                if link_end < 2 || np == 0 || (!last.is_ascii_alphabetic() && last != b'.') {
                    offset += max_rewind + link_end;
                    continue 'next;
                }
                let link_end = autolink_delim(&data[at_..], link_end);
                if link_end == 0 {
                    offset += max_rewind + 1;
                    continue 'next;
                }
                // Split: text before, the link, text after.
                let (a, b) = (at_ - rewind, at_ + link_end);
                let address = &s[a..b];
                let destination = if auto_mailto {
                    self.side_text(&format!("mailto:{address}"))
                } else {
                    self.side_text(address)
                };
                let link = self.links.len() as u32;
                self.push_link(LinkData {
                    destination,
                    title: Text::default(),
                    kind: LinkKind::Email,
                });
                let sub = |from: usize, to: usize| {
                    let (s, e) = (t.start + from as u32, t.start + to as u32);
                    if t.is_side() {
                        Text::side(s, e)
                    } else {
                        Text::source(s, e)
                    }
                };
                let span = |n: usize| span_start + n as u32;
                let link_id = self.inlines.len() as u32;
                self.push_inline(InlineData {
                    kind: IKind::Link(link),
                    parent: NONE,
                    first: NONE,
                    last: NONE,
                    prev: NONE,
                    next: NONE,
                    start: span(a),
                    end: span(b),
                });
                self.insert_after(current, link_id);
                let text_id = self.inlines.len() as u32;
                self.push_inline(InlineData {
                    kind: IKind::Text(sub(a, b)),
                    parent: NONE,
                    first: NONE,
                    last: NONE,
                    prev: NONE,
                    next: NONE,
                    start: span(a),
                    end: span(b),
                });
                self.append(link_id, text_id);
                let post = self.inlines.len() as u32;
                self.push_inline(InlineData {
                    kind: IKind::Text(sub(b, start + remaining)),
                    parent: NONE,
                    first: NONE,
                    last: NONE,
                    prev: NONE,
                    next: NONE,
                    start: span(b),
                    end: span(start + remaining),
                });
                self.insert_after(link_id, post);
                let cur = self.data(current);
                cur.kind = IKind::Text(sub(start, a));
                cur.end = span(a);
                if a == start {
                    self.unlink(current);
                }
                current = post;
                start = b;
                remaining = data.len() - b;
                offset = 0;
                if remaining == 0 {
                    self.unlink(post);
                }
                continue 'next;
            }
        }
    }

    /// What follows a link text closed at `initial` (just after `]`): an
    /// inline destination and title, or a reference (full, collapsed or
    /// shortcut) to a definition. Moves past it.
    fn link_target(&mut self, opener: Bracket, initial: usize) -> Option<(Text, Text, LinkKind)> {
        // An inline link: `(destination "title")`.
        if self.b().get(initial) == Some(&b'(') {
            if let Some(found) = self.inline_target(initial + 1) {
                return Some(found);
            }
            self.pos = initial;
        }
        // A reference: `[label]`, `[]`, or nothing.
        let (label, kind) = if self.content[initial..].starts_with("[]") {
            self.pos = initial + 2;
            (None, LinkKind::Collapsed)
        } else if let Some((end, label)) = refs::link_label(&self.content, initial) {
            self.pos = end;
            let a = label.as_ptr() as usize - self.content.as_ptr() as usize;
            (Some((a, a + label.len())), LinkKind::Reference)
        } else {
            (None, LinkKind::Shortcut)
        };
        if self.labels.is_empty() {
            return None;
        }
        let (a, b) = match label {
            Some(label) => label,
            // The link text is the label, unless it holds a bracket (or is
            // too long to be one).
            None if !opener.bracket_after && initial - 1 - opener.position <= 999 => {
                (opener.position, initial - 1)
            }
            None => return None,
        };
        refs::normalize_label_into(&self.content[a..b], &mut self.scratch);
        let def = self.labels.get(self.scratch.as_str(), self.side)?;
        let d = &self.definitions[def as usize];
        let destination = Text::side(d.destination.0, d.destination.1);
        let title = d.title.map_or(Text::default(), |(a, b)| Text::side(a, b));
        Some((destination, title, kind))
    }

    /// An inline link's `destination "title")` from `i` (after `(`).
    fn inline_target(&mut self, i: usize) -> Option<(Text, Text, LinkKind)> {
        let (b, no_quote) = (self.content.as_bytes(), &mut self.no_quote);
        let d = whitespace(b, i);
        let (dest_end, raw_dest) = if b.get(d) == Some(&b')') {
            (d, &self.content[d..d])
        } else {
            let (end, raw) = refs::link_destination(&self.content, d)?;
            (end, raw)
        };
        let t = whitespace(b, dest_end);
        let mut title_end = t;
        let mut raw_title = None;
        if t > dest_end
            && let Some(close) = title_close(b.get(t).copied())
        {
            // With no closing quote anywhere after it, no need to look.
            let found = match close {
                b')' => refs::link_title(&self.content, t),
                q if find_quote(b, no_quote, q, t + 1).is_some() => {
                    refs::link_title(&self.content, t)
                }
                _ => None,
            };
            if let Some((end, title)) = found {
                title_end = end;
                raw_title = Some(title);
            }
        }
        let close = whitespace(b, title_end);
        if b.get(close) != Some(&b')') {
            return None;
        }
        let base = self.content.as_ptr() as usize;
        let range = |s: &str| {
            let a = s.as_ptr() as usize - base;
            (a, a + s.len())
        };
        let dest = range(raw_dest);
        let title = raw_title.map(range);
        self.pos = close + 1;
        let destination = self.unescaped(dest);
        let title = title.map_or(Text::default(), |t| self.unescaped(t));
        Some((destination, title, LinkKind::Inline))
    }

    // -----------------------------------------------------------------
    // Emphasis
    // -----------------------------------------------------------------

    fn remove_delim(&mut self, id: u32) {
        let Delim { prev, next, .. } = self.delims[id as usize];
        if prev != NONE {
            self.delims[prev as usize].next = next;
        }
        if next != NONE {
            self.delims[next as usize].prev = prev;
        } else {
            self.last_delim = prev;
        }
    }

    /// Match the delimiters after `bottom` (a content position) into
    /// emphasis, as the spec's algorithm does.
    fn process_emphasis(&mut self, bottom: usize) {
        // Per closer kind (`_` or `*`, can it open, length mod 3): below
        // here, no opener matches it.
        let mut openers_bottom = [bottom; 18];
        let mut closer = NONE;
        let mut candidate = self.last_delim;
        while candidate != NONE && self.delims[candidate as usize].position >= bottom {
            closer = candidate;
            candidate = self.delims[candidate as usize].prev;
        }
        while closer != NONE {
            let c = self.delims[closer as usize];
            if !c.can_close {
                closer = c.next;
                continue;
            }
            let index = match c.char {
                b'_' => 0,
                b'*' => 6,
                _ => 12,
            } + if c.can_open { 3 } else { 0 }
                + (c.orig % 3) as usize;
            let mut opener = c.prev;
            let mut found = false;
            while opener != NONE && self.delims[opener as usize].position >= openers_bottom[index] {
                let o = self.delims[opener as usize];
                if o.can_open && o.char == c.char {
                    // The rule of three.
                    let odd = (c.can_open || o.can_close)
                        && !c.orig.is_multiple_of(3)
                        && (o.orig + c.orig).is_multiple_of(3);
                    if !odd {
                        found = true;
                        break;
                    }
                }
                opener = o.prev;
            }
            if found && c.char == b'~' {
                closer = self.insert_strikethrough(opener, closer);
            } else if found {
                closer = self.insert_emphasis(opener, closer);
            } else {
                openers_bottom[index] = c.position;
                if !c.can_open {
                    self.remove_delim(closer);
                }
                closer = c.next;
            }
        }
        while self.last_delim != NONE && self.delims[self.last_delim as usize].position >= bottom {
            self.remove_delim(self.last_delim);
        }
    }

    fn text_len(&self, id: u32) -> u32 {
        match self.inlines[id as usize].kind {
            IKind::Text(t) => t.len(),
            _ => 0,
        }
    }

    /// Emphasis (one delimiter each side) or strong emphasis (two) between
    /// `opener` and `closer`; the next closer to look at.
    fn insert_emphasis(&mut self, opener: u32, closer: u32) -> u32 {
        let (o_node, c_node) = (
            self.delims[opener as usize].node,
            self.delims[closer as usize].node,
        );
        let (o_len, c_len) = (self.text_len(o_node), self.text_len(c_node));
        let used = if o_len >= 2 && c_len >= 2 { 2 } else { 1 };
        // The opener gives its last delimiters, the closer its first.
        let start = match &mut self.data(o_node).kind {
            IKind::Text(t) => {
                t.end -= used;
                t.end
            }
            _ => 0,
        };
        self.data(o_node).end -= used;
        let end = match &mut self.data(c_node).kind {
            IKind::Text(t) => {
                t.start += used;
                t.start
            }
            _ => 0,
        };
        self.data(c_node).start += used;
        // The delimiters between them are spent.
        let mut d = self.delims[closer as usize].prev;
        while d != NONE && d != opener {
            let prev = self.delims[d as usize].prev;
            self.remove_delim(d);
            d = prev;
        }
        let kind = if used == 1 {
            IKind::Emphasis
        } else {
            IKind::Strong
        };
        let id = self.inlines.len() as u32;
        self.push_inline(InlineData {
            kind,
            parent: NONE,
            first: NONE,
            last: NONE,
            prev: NONE,
            next: NONE,
            start,
            end,
        });
        self.adopt(o_node, c_node, id);
        self.insert_after(o_node, id);
        if o_len == used {
            self.unlink(o_node);
            self.remove_delim(opener);
        }
        if c_len == used {
            self.unlink(c_node);
            let next = self.delims[closer as usize].next;
            self.remove_delim(closer);
            next
        } else {
            closer
        }
    }

    /// Strikethrough between `opener` and `closer`, if their runs are the
    /// same length; either way the delimiters between are spent. The next
    /// closer to look at. (As cmark-gfm's strikethrough `insert`.)
    fn insert_strikethrough(&mut self, opener: u32, closer: u32) -> u32 {
        let (o_node, c_node) = (
            self.delims[opener as usize].node,
            self.delims[closer as usize].node,
        );
        let next = self.delims[closer as usize].next;
        if self.text_len(o_node) == self.text_len(c_node) {
            let (start, end) = (
                self.inlines[o_node as usize].start,
                self.inlines[c_node as usize].end,
            );
            let id = self.inlines.len() as u32;
            self.push_inline(InlineData {
                kind: IKind::Strikethrough,
                parent: NONE,
                first: NONE,
                last: NONE,
                prev: NONE,
                next: NONE,
                start,
                end,
            });
            self.adopt(o_node, c_node, id);
            self.insert_after(o_node, id);
            self.unlink(o_node);
            self.unlink(c_node);
        }
        let mut d = closer;
        while d != NONE && d != opener {
            let prev = self.delims[d as usize].prev;
            self.remove_delim(d);
            d = prev;
        }
        self.remove_delim(opener);
        next
    }

    /// Join each run of text siblings into one text: a range of the
    /// document's text when they are next to each other there, else
    /// copied once (text either side of an escape, say).
    fn merge_text(&mut self, root: u32) {
        let mut todo = std::mem::take(&mut self.todo);
        todo.clear();
        todo.push(root);
        while let Some(parent) = todo.pop() {
            let mut id = self.inlines[parent as usize].first;
            while id != NONE {
                let IKind::Text(first) = self.inlines[id as usize].kind else {
                    if self.inlines[id as usize].first != NONE {
                        todo.push(id);
                    }
                    id = self.inlines[id as usize].next;
                    continue;
                };
                // The run of texts from `id`.
                let mut last = id;
                let mut contiguous = true;
                let mut prev = first;
                loop {
                    let next = self.inlines[last as usize].next;
                    let Some(IKind::Text(t)) =
                        (next != NONE).then(|| self.inlines[next as usize].kind)
                    else {
                        break;
                    };
                    contiguous &= prev.follows_into(t);
                    prev = t;
                    last = next;
                }
                let after = self.inlines[last as usize].next;
                if last != id {
                    let text = if contiguous {
                        Text::join(first, prev)
                    } else {
                        // Gathered aside first: pieces may be in `side`.
                        self.scratch.clear();
                        let mut n = id;
                        while n != after {
                            if let IKind::Text(t) = self.inlines[n as usize].kind {
                                let range = t.start as usize..(t.start + t.len()) as usize;
                                let piece = if t.is_side() {
                                    &self.side[range]
                                } else {
                                    &self.src[range]
                                };
                                self.scratch.push_str(piece);
                            }
                            n = self.inlines[n as usize].next;
                        }
                        let at = self.side.len() as u32;
                        room_text(
                            self.side,
                            self.scratch.len(),
                            (self.progress, self.src.len()),
                        );
                        self.side.push_str(&self.scratch);
                        Text::side(at, self.side.len() as u32)
                    };
                    let end = self.inlines[last as usize].end;
                    let mut n = self.inlines[id as usize].next;
                    while n != after {
                        let next = self.inlines[n as usize].next;
                        self.unlink(n);
                        n = next;
                    }
                    let node = self.data(id);
                    node.kind = IKind::Text(text);
                    node.end = end;
                }
                id = after;
            }
        }
        self.todo = todo;
    }

    /// Content `a..b` with its escapes and character references decoded:
    /// a range of the document's text when there are none (and it's on one
    /// line), else decoded into `side`.
    fn unescaped(&mut self, (a, b): (usize, usize)) -> Text {
        let raw = &self.content[a..b];
        if !escape::has_escapes(raw) {
            return self.text(a, b);
        }
        let at = self.side.len() as u32;
        room_text(self.side, raw.len(), (self.progress, self.src.len()));
        escape::unescape_into(raw, self.side);
        Text::side(at, self.side.len() as u32)
    }
}

/// Whether `www.` may start an autolink after byte `c`.
fn is_www_boundary(c: u8) -> bool {
    b"*_~(".contains(&c) || is_space(c)
}

/// The next `q` (`"` or `'`) in `b` from `from`, remembering in
/// `no_quote` where there is none after.
fn find_quote(b: &[u8], no_quote: &mut [usize; 2], q: u8, from: usize) -> Option<usize> {
    let slot = usize::from(q == b'\'');
    if from >= no_quote[slot] {
        return None;
    }
    match b[from.min(b.len())..].iter().position(|&c| c == q) {
        Some(i) => Some(from + i),
        None => {
            no_quote[slot] = from;
            None
        }
    }
}

/// ASCII whitespace as cmark's `cmark_isspace` sees it.
fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// Whether `s` starts with a character a host name may hold: not
/// whitespace or punctuation (as GFM sees it). Not at a character's
/// second byte.
fn is_host_char(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| !escape::is_whitespace(c) && !escape::is_punctuation_p(c))
}

/// How much of `s` is a domain: letters, digits, `-`, `_` and `.`, no `_`
/// in its last two parts (unless it has more than ten); with `allow_short`,
/// no `.` needed. 0 if none. (As cmark-gfm's `check_domain`, which looks at
/// neither end byte.)
fn check_domain(s: &str, allow_short: bool) -> usize {
    let data = s.as_bytes();
    let size = data.len();
    let (mut np, mut uscore1, mut uscore2) = (0, 0, 0);
    let mut i = 1;
    while i + 1 < size {
        if data[i] == b'\\' && i + 2 < size {
            i += 1;
        }
        if data[i] == b'_' {
            uscore2 += 1;
        } else if data[i] == b'.' {
            uscore1 = uscore2;
            uscore2 = 0;
            np += 1;
        } else if data[i] != b'-' && !(s.is_char_boundary(i) && is_host_char(&s[i..])) {
            break;
        }
        i += 1;
    }
    if (uscore1 > 0 || uscore2 > 0) && np <= 10 {
        return 0;
    }
    if allow_short || np > 0 { i } else { 0 }
}

/// Where an autolink of `data[..end]` really ends: before a `<`, trailing
/// punctuation, unbalanced closing parentheses, and an entity-like
/// `&name;`. (As cmark-gfm's `autolink_delim`.)
fn autolink_delim(data: &[u8], mut end: usize) -> usize {
    let (mut opening, mut closing) = (0usize, 0usize);
    for (i, &c) in data[..end].iter().enumerate() {
        match c {
            b'<' => {
                end = i;
                break;
            }
            b'(' => opening += 1,
            b')' => closing += 1,
            _ => {}
        }
    }
    while end > 0 {
        match data[end - 1] {
            b')' => {
                if closing <= opening {
                    return end;
                }
                closing -= 1;
                end -= 1;
            }
            b'?' | b'!' | b'.' | b',' | b':' | b'*' | b'_' | b'~' | b'\'' | b'"' => end -= 1,
            b';' => {
                let mut new_end = end.saturating_sub(2);
                while new_end > 0 && data[new_end].is_ascii_alphabetic() {
                    new_end -= 1;
                }
                if new_end + 2 < end && data[new_end] == b'&' {
                    end = new_end;
                } else {
                    end -= 1;
                }
            }
            _ => return end,
        }
    }
    end
}

/// Whether `protocol` (ending in `:`) ends `rewind` bytes before the `@`
/// at `at`, at the start or after a character that isn't alphanumeric.
fn valid_protocol(
    protocol: &[u8],
    data: &[u8],
    at: usize,
    rewind: usize,
    max_rewind: usize,
) -> bool {
    let len = protocol.len();
    if len > max_rewind - rewind {
        return false;
    }
    let from = at - rewind - len;
    if &data[from..from + len] != protocol {
        return false;
    }
    len == max_rewind - rewind || !data[from - 1].is_ascii_alphanumeric()
}

/// Spaces, tabs and line endings from `i`.
fn whitespace(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t' | b'\n')) {
        i += 1;
    }
    i
}

/// The closing delimiter of a title opened by `c`.
fn title_close(c: Option<u8>) -> Option<u8> {
    match c? {
        b'"' => Some(b'"'),
        b'\'' => Some(b'\''),
        b'(' => Some(b')'),
        _ => None,
    }
}

/// The tag name at `i`: its length.
fn tag_name(b: &[u8], i: usize) -> Option<usize> {
    if !b.get(i)?.is_ascii_alphabetic() {
        return None;
    }
    Some(
        1 + b[i + 1..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || **c == b'-')
            .count(),
    )
}

fn attribute_name(b: &[u8], i: usize) -> usize {
    match b.get(i) {
        Some(c) if c.is_ascii_alphabetic() || *c == b'_' || *c == b':' => {
            1 + b[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b':' | b'-'))
                .count()
        }
        _ => 0,
    }
}

/// A closing tag at `at` (`</`): where it ends.
fn closing_tag(b: &[u8], at: usize) -> Option<usize> {
    let k = whitespace(b, at + 2 + tag_name(b, at + 2)?);
    (b.get(k) == Some(&b'>')).then_some(k + 1)
}

/// A URI autolink's `scheme:rest>` from `i` (after `<`): where it ends.
fn autolink_uri(b: &[u8], i: usize) -> Option<usize> {
    if !b.get(i)?.is_ascii_alphabetic() {
        return None;
    }
    let scheme = 1 + b[i + 1..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
        .count();
    if !(2..=32).contains(&scheme) || b.get(i + scheme) != Some(&b':') {
        return None;
    }
    let mut j = i + scheme + 1;
    loop {
        match *b.get(j)? {
            b'>' => return Some(j + 1),
            b'<' | b' ' => return None,
            c if c < 0x20 || c == 0x7f => return None,
            _ => j += 1,
        }
    }
}

/// An email autolink's `address>` from `i` (after `<`): where it ends.
fn autolink_email(b: &[u8], i: usize) -> Option<usize> {
    let local = b[i..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(c))
        .count();
    if local == 0 || b.get(i + local) != Some(&b'@') {
        return None;
    }
    let mut j = i + local + 1;
    loop {
        // A label: letters and digits, hyphens inside, at most 63.
        let n = b[j..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || **c == b'-')
            .count();
        if n == 0 || n > 63 || b[j] == b'-' || b[j + n - 1] == b'-' {
            return None;
        }
        j += n;
        match b.get(j)? {
            b'.' => j += 1,
            b'>' => return Some(j + 1),
            _ => return None,
        }
    }
}

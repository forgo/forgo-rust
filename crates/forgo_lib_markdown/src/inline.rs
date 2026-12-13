//! Inline parsing: a paragraph's or heading's text into emphasis, links,
//! code spans and the rest, as the reference implementation (cmark) does
//! it: one pass left to right, with a stack of emphasis delimiters and one
//! of link brackets, resolved as closers come. No recursion, and every scan
//! that could run to the end of the text remembers when it found nothing,
//! so no input is quadratic.

use std::collections::HashMap;

use crate::doc::{
    BlockData, DefinitionData, IKind, InlineData, Kind, LinkData, LinkKind, NONE, Text,
};
use crate::escape;
use crate::refs;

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
    pub(crate) labels: &'d HashMap<String, u32>,
}

impl Inlines<'_> {
    pub(crate) fn parse_all(self) {
        let mut content = String::new();
        let mut map = Vec::new();
        let mut parser = Parser {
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
            backticks: vec![0; MAX_BACKTICKS + 1],
            backticks_scanned: false,
            no_close: [false; 4],
            no_quote: [usize::MAX; 2],
        };
        for block in self.blocks.iter_mut() {
            if !matches!(block.kind, Kind::Paragraph | Kind::Heading { .. }) {
                continue;
            }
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
            block.inline_root = parser.parse(block.start, block.end);
            std::mem::swap(&mut parser.content, &mut content);
            std::mem::swap(&mut parser.map, &mut map);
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
    /// The block's lines joined by `\n`, and where each line starts in it
    /// and in the text.
    content: String,
    map: Vec<(u32, u32)>,
    pos: usize,
    inlines: &'d mut Vec<InlineData>,
    links: &'d mut Vec<LinkData>,
    side: &'d mut String,
    definitions: &'d [DefinitionData],
    labels: &'d HashMap<String, u32>,
    delims: Vec<Delim>,
    last_delim: u32,
    brackets: Vec<Bracket>,
    /// Links made so far (see [`Bracket::links`]).
    links_made: u32,
    /// Where the last run of each length of backticks starts (once the
    /// text has been scanned to its end for one).
    backticks: Vec<u32>,
    backticks_scanned: bool,
    /// No `-->`, `?>`, `]]>` or `>` closes a comment, processing
    /// instruction, CDATA section or declaration after a failed scan.
    no_close: [bool; 4],
    /// No `"` or `'` after these positions.
    no_quote: [usize; 2],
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
        self.inlines.push(InlineData {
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

    /// Where content position `pos` is in the text.
    fn source(&self, pos: usize) -> u32 {
        let line = self.map.partition_point(|&(c, _)| c as usize <= pos) - 1;
        let (c, s) = self.map[line];
        s + (pos as u32 - c)
    }

    /// The content `a..b` as text: a range of the document's text when on
    /// one line, else copied.
    fn text(&mut self, a: usize, b: usize) -> Text {
        let line_end = self
            .map
            .get(self.map.partition_point(|&(c, _)| c as usize <= a))
            .map_or(self.content.len(), |&(c, _)| c as usize - 1);
        if b <= line_end {
            let s = self.source(a);
            Text::source(s, s + (b - a) as u32)
        } else {
            let start = self.side.len() as u32;
            self.side.push_str(&self.content[a..b]);
            Text::side(start, self.side.len() as u32)
        }
    }

    fn side_text(&mut self, s: &str) -> Text {
        let start = self.side.len() as u32;
        self.side.push_str(s);
        Text::side(start, self.side.len() as u32)
    }

    /// A new node for content `a..b`, not yet in the tree.
    fn node(&mut self, kind: IKind, a: usize, b: usize) -> u32 {
        let (start, end) = (self.source(a), self.source(b));
        let id = self.inlines.len() as u32;
        self.inlines.push(InlineData {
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
            b'[' => {
                self.pos += 1;
                let node = self.push_text(parent, self.pos - 1, self.pos);
                self.push_bracket(node, false);
            }
            b'!' if self.b().get(self.pos + 1) == Some(&b'[') => {
                self.pos += 2;
                let node = self.push_text(parent, self.pos - 2, self.pos);
                self.push_bracket(node, true);
            }
            b']' => self.close_bracket(parent),
            _ => {
                let start = self.pos;
                let (end, text_end) = {
                    let b = self.b();
                    let mut end = start + 1;
                    while end < b.len() && !is_special(b[end]) {
                        end += 1;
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
        }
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
                let mut s = String::new();
                decoded.push_to(&mut s);
                let text = self.side_text(&s);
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
        let mut code = self.content[start + n..end - n].replace('\n', " ");
        if code.len() >= 2
            && code.starts_with(' ')
            && code.ends_with(' ')
            && code.bytes().any(|c| c != b' ')
        {
            code = code[1..code.len() - 1].to_string();
        }
        let text = self.side_text(&code);
        let id = self.node(IKind::Code(text), start, end);
        self.append(parent, id);
        self.pos = end;
    }

    /// From `pos`, a run of exactly `n` backticks: where it ends.
    fn closing_backticks(&mut self, n: usize) -> Option<usize> {
        if n > MAX_BACKTICKS {
            return None;
        }
        if self.backticks_scanned && (self.backticks[n] as usize) < self.pos {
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
            let text = self.text(start, end);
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
            _ => self.text(address.start, address.end),
        };
        let link = self.links.len() as u32;
        self.links.push(LinkData {
            destination,
            title: Text::default(),
            kind,
        });
        let id = self.node(IKind::Link(link), start, end);
        self.append(parent, id);
        self.push_text(id, address.start, address.end);
        self.pos = end;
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
        if can_open || can_close {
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
            self.brackets.pop();
            self.pos = initial;
            self.push_text(parent, start, initial);
            return;
        };
        let link = self.links.len() as u32;
        self.links.push(LinkData {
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
            (Some(label.to_string()), LinkKind::Reference)
        } else {
            (None, LinkKind::Shortcut)
        };
        let label = match label {
            Some(label) => label,
            // The link text is the label, unless it holds a bracket (or is
            // too long to be one).
            None if !opener.bracket_after && initial - 1 - opener.position <= 999 => {
                self.content[opener.position..initial - 1].to_string()
            }
            None => return None,
        };
        let def = *self.labels.get(&refs::normalize_label(&label))?;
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
            (d, "")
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
        let destination = escape::unescape(raw_dest).into_owned();
        let title = raw_title.map(|t| escape::unescape(t).into_owned());
        self.pos = close + 1;
        let destination = self.side_text(&destination);
        let title = match title {
            Some(t) => self.side_text(&t),
            None => Text::default(),
        };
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
        let mut openers_bottom = [bottom; 12];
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
            let index = if c.char == b'_' { 0 } else { 6 }
                + if c.can_open { 3 } else { 0 }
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
            if found {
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
        self.inlines.push(InlineData {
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

    /// Join text siblings that are next to each other in the document's
    /// text (a `[` left as text and the words after it, say).
    fn merge_text(&mut self, root: u32) {
        let mut todo = vec![root];
        while let Some(parent) = todo.pop() {
            let mut id = self.inlines[parent as usize].first;
            while id != NONE {
                let next = self.inlines[id as usize].next;
                if let (IKind::Text(a), Some(IKind::Text(b))) = (
                    self.inlines[id as usize].kind,
                    (next != NONE).then(|| self.inlines[next as usize].kind),
                ) && a.follows_into(b)
                {
                    let end = self.inlines[next as usize].end;
                    let n = self.data(id);
                    n.kind = IKind::Text(Text::join(a, b));
                    n.end = end;
                    self.unlink(next);
                    continue;
                }
                if self.inlines[id as usize].first != NONE {
                    todo.push(id);
                }
                id = next;
            }
        }
    }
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

/// Bytes that may start an inline construct.
fn is_special(c: u8) -> bool {
    matches!(
        c,
        b'\n' | b'`' | b'\\' | b'&' | b'<' | b'*' | b'_' | b'[' | b']' | b'!'
    )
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

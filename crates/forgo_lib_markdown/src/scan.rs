//! Recognizing the starts and ends of blocks in a line: each function
//! looks at the bytes of one line (without its line ending) from a given
//! position, as CommonMark 0.31.2 defines the construct.

/// The byte at `i`, if the line has one.
#[inline]
pub(crate) fn at(line: &[u8], i: usize) -> Option<u8> {
    line.get(i).copied()
}

#[inline]
pub(crate) fn is_space_or_tab(c: Option<u8>) -> bool {
    matches!(c, Some(b' ' | b'\t'))
}

/// Spaces and tabs from `i` to the end of the line.
pub(crate) fn rest_is_blank(line: &[u8], i: usize) -> bool {
    line.get(i..)
        .is_none_or(|rest| rest.iter().all(|&c| c == b' ' || c == b'\t'))
}

/// An ATX heading's opening `#`s at `i`: their count (1 to 6) and the
/// length of the opening with the spaces after it, if one starts there.
pub(crate) fn atx_heading_start(line: &[u8], i: usize) -> Option<(u8, usize)> {
    let hashes = line[i..].iter().take_while(|&&c| c == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let mut end = i + hashes;
    match at(line, end) {
        None => {}
        Some(b' ' | b'\t') => {
            while is_space_or_tab(at(line, end)) {
                end += 1;
            }
        }
        Some(_) => return None,
    }
    Some((hashes as u8, end - i))
}

/// An opening code fence at `i`: three or more backticks (with no
/// backtick in the rest of the line) or tildes. Its length.
pub(crate) fn open_code_fence(line: &[u8], i: usize) -> Option<usize> {
    let c = at(line, i)?;
    if c != b'`' && c != b'~' {
        return None;
    }
    let n = line[i..].iter().take_while(|&&d| d == c).count();
    if n < 3 || (c == b'`' && line[i + n..].contains(&b'`')) {
        return None;
    }
    Some(n)
}

/// A closing code fence of `fence` characters at `i`: the length of the
/// run, if only spaces and tabs follow it.
pub(crate) fn close_code_fence(line: &[u8], i: usize, fence: u8) -> Option<usize> {
    let n = line[i..].iter().take_while(|&&d| d == fence).count();
    (n >= 3 && rest_is_blank(line, i + n)).then_some(n)
}

/// A setext heading underline at `i`: the heading's level (`=` makes 1,
/// `-` makes 2).
pub(crate) fn setext_underline(line: &[u8], i: usize) -> Option<u8> {
    let c = at(line, i)?;
    let level = match c {
        b'=' => 1,
        b'-' => 2,
        _ => return None,
    };
    let n = line[i..].iter().take_while(|&&d| d == c).count();
    rest_is_blank(line, i + n).then_some(level)
}

/// A thematic break at `i`: three or more `*`, `-` or `_` (the same one),
/// with only spaces and tabs between and after them. If not, where the
/// line stops being one: no thematic break starts before there either
/// (what is before it is the same character and spaces).
pub(crate) fn thematic_break(line: &[u8], i: usize) -> Result<(), usize> {
    let Some(c @ (b'*' | b'-' | b'_')) = at(line, i) else {
        return Err(i);
    };
    let mut count = 0;
    for (j, &d) in line.iter().enumerate().skip(i) {
        if d == c {
            count += 1;
        } else if d != b' ' && d != b'\t' {
            return Err(j);
        }
    }
    if count >= 3 { Ok(()) } else { Err(line.len()) }
}

/// A list marker at `i`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Marker {
    /// Its length in bytes.
    pub(crate) len: usize,
    pub(crate) ordered: bool,
    /// `-`, `+` or `*` for a bullet; `.` or `)` after an ordered number.
    pub(crate) char: u8,
    pub(crate) start: u32,
}

/// A list marker at `i`, followed by a space, a tab or the end of the
/// line. When it would interrupt a paragraph, an ordered one must be `1`
/// and the item must not start blank.
pub(crate) fn list_marker(line: &[u8], i: usize, interrupts_paragraph: bool) -> Option<Marker> {
    let c = at(line, i)?;
    let marker = match c {
        b'*' | b'-' | b'+' => Marker {
            len: 1,
            ordered: false,
            char: c,
            start: 0,
        },
        b'0'..=b'9' => {
            let digits = line[i..]
                .iter()
                .take(9)
                .take_while(|d| d.is_ascii_digit())
                .count();
            let start = line[i..i + digits]
                .iter()
                .fold(0u32, |n, &d| n * 10 + u32::from(d - b'0'));
            if interrupts_paragraph && start != 1 {
                return None;
            }
            let delimiter = at(line, i + digits)?;
            if delimiter != b'.' && delimiter != b')' {
                return None;
            }
            Marker {
                len: digits + 1,
                ordered: true,
                char: delimiter,
                start,
            }
        }
        _ => return None,
    };
    let after = i + marker.len;
    if !matches!(at(line, after), None | Some(b' ' | b'\t')) {
        return None;
    }
    if interrupts_paragraph && rest_is_blank(line, after) {
        return None;
    }
    Some(marker)
}

/// The block-level tag names of HTML block start condition 6.
const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// The tags of HTML block start condition 1, whose blocks run to their
/// closing tag.
const RAW_TAGS: &[&str] = &["pre", "script", "style", "textarea"];

/// Whether `line[i..]` starts with `prefix`, ASCII case-insensitively.
fn starts_with_ignore_case(line: &[u8], i: usize, prefix: &str) -> bool {
    line.get(i..i + prefix.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(prefix.as_bytes()))
}

/// The tag name at `i` (a letter, then letters, digits and hyphens).
fn tag_name(line: &[u8], i: usize) -> Option<usize> {
    if !at(line, i)?.is_ascii_alphabetic() {
        return None;
    }
    Some(
        1 + line[i + 1..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || **c == b'-')
            .count(),
    )
}

/// The kind (1 to 7) of HTML block that starts at `i` (a `<`); kind 7
/// only where it may (it can't interrupt a paragraph).
pub(crate) fn html_block_start(line: &[u8], i: usize, allow_7: bool) -> Option<u8> {
    if at(line, i) != Some(b'<') {
        return None;
    }
    let j = i + 1;
    // 1: <pre, <script, <style, <textarea.
    for tag in RAW_TAGS {
        if starts_with_ignore_case(line, j, tag)
            && matches!(at(line, j + tag.len()), None | Some(b' ' | b'\t' | b'>'))
        {
            return Some(1);
        }
    }
    if line[j..].starts_with(b"!--") {
        return Some(2);
    }
    if at(line, j) == Some(b'?') {
        return Some(3);
    }
    if at(line, j) == Some(b'!') && at(line, j + 1).is_some_and(|c| c.is_ascii_alphabetic()) {
        return Some(4);
    }
    if line[j..].starts_with(b"![CDATA[") {
        return Some(5);
    }
    // 6: a block-level tag, opening or closing.
    let name_at = if at(line, j) == Some(b'/') { j + 1 } else { j };
    if let Some(len) = tag_name(line, name_at) {
        let name = &line[name_at..name_at + len];
        if BLOCK_TAGS
            .iter()
            .any(|t| t.as_bytes().eq_ignore_ascii_case(name))
        {
            let after = name_at + len;
            let ends = match at(line, after) {
                None | Some(b' ' | b'\t' | b'>') => true,
                Some(b'/') => at(line, after + 1) == Some(b'>'),
                _ => false,
            };
            if ends {
                return Some(6);
            }
        }
    }
    // 7: any other complete opening or closing tag, alone on the line.
    if allow_7 {
        let end = if at(line, j) == Some(b'/') {
            closing_tag(line, i)
        } else {
            open_tag(line, i)
        };
        if let Some(end) = end {
            let name_at = if at(line, j) == Some(b'/') { j + 1 } else { j };
            let len = tag_name(line, name_at).unwrap_or(0);
            let name = &line[name_at..name_at + len];
            if !RAW_TAGS
                .iter()
                .any(|t| t.as_bytes().eq_ignore_ascii_case(name))
                && rest_is_blank(line, end)
            {
                return Some(7);
            }
        }
    }
    None
}

/// Spaces and tabs from `i`.
fn spaces(line: &[u8], mut i: usize) -> usize {
    while is_space_or_tab(at(line, i)) {
        i += 1;
    }
    i
}

/// An HTML open tag at `i` (a `<`), all on this line: where it ends.
pub(crate) fn open_tag(line: &[u8], i: usize) -> Option<usize> {
    let mut k = i + 1 + tag_name(line, i + 1)?;
    loop {
        // An attribute needs whitespace before it.
        let ws = spaces(line, k);
        let name_len = attribute_name(line, ws);
        if ws == k || name_len == 0 {
            break;
        }
        k = ws + name_len;
        // An optional value.
        let eq = spaces(line, k);
        if at(line, eq) == Some(b'=') {
            let v = spaces(line, eq + 1);
            k = attribute_value(line, v)?;
        }
    }
    k = spaces(line, k);
    if at(line, k) == Some(b'/') {
        k += 1;
    }
    (at(line, k) == Some(b'>')).then_some(k + 1)
}

/// An HTML closing tag at `i` (`</`), all on this line: where it ends.
pub(crate) fn closing_tag(line: &[u8], i: usize) -> Option<usize> {
    let k = spaces(line, i + 2 + tag_name(line, i + 2)?);
    (at(line, k) == Some(b'>')).then_some(k + 1)
}

/// The length of an attribute name at `i` (0 if none).
fn attribute_name(line: &[u8], i: usize) -> usize {
    match at(line, i) {
        Some(c) if c.is_ascii_alphabetic() || c == b'_' || c == b':' => {
            1 + line[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b':' | b'-'))
                .count()
        }
        _ => 0,
    }
}

/// An attribute value at `i`: unquoted, or in single or double quotes.
/// Where it ends.
fn attribute_value(line: &[u8], i: usize) -> Option<usize> {
    match at(line, i)? {
        q @ (b'"' | b'\'') => {
            let close = line[i + 1..].iter().position(|&c| c == q)?;
            Some(i + 1 + close + 1)
        }
        _ => {
            let n = line[i..]
                .iter()
                .take_while(|&&c| {
                    !matches!(
                        c,
                        b' ' | b'\t' | b'\n' | b'"' | b'\'' | b'=' | b'<' | b'>' | b'`'
                    )
                })
                .count();
            (n > 0).then_some(i + n)
        }
    }
}

/// Whether the line, from `i`, meets the end condition of an HTML block
/// of `kind` (1 to 5; 6 and 7 end at a blank line).
pub(crate) fn html_block_end(line: &[u8], i: usize, kind: u8) -> bool {
    let rest = &line[i.min(line.len())..];
    match kind {
        1 => {
            let lower = rest.to_ascii_lowercase();
            RAW_TAGS.iter().any(|t| {
                let close = format!("</{t}>");
                lower.windows(close.len()).any(|w| w == close.as_bytes())
            })
        }
        2 => rest.windows(3).any(|w| w == b"-->"),
        3 => rest.windows(2).any(|w| w == b"?>"),
        4 => rest.contains(&b'>'),
        5 => rest.windows(3).any(|w| w == b"]]>"),
        _ => false,
    }
}

/// A table row from `i`: its cells, separated by `|` (`\\|` is a pipe,
/// not a separator), leading and trailing pipes optional; each cell's
/// range in the line, trimmed. `None` if no cell. (As cmark-gfm's
/// `row_from_string` reads one line.)
pub(crate) fn table_row(line: &[u8], i: usize) -> Option<Vec<(usize, usize)>> {
    let mut cells = Vec::new();
    table_row_into(line, i, &mut cells).then_some(cells)
}

/// [`table_row`] into `cells` (cleared first): whether it is one.
pub(crate) fn table_row_into(line: &[u8], i: usize, cells: &mut Vec<(usize, usize)>) -> bool {
    cells.clear();
    // A pipe and the spaces after it.
    let cell_end = |at: usize| -> usize {
        if line.get(at) == Some(&b'|') {
            1 + line[at + 1..]
                .iter()
                .take_while(|&&c| c == b' ' || c == b'\t')
                .count()
        } else {
            0
        }
    };
    let cell = |at: usize| -> usize {
        let mut j = at;
        while j < line.len() {
            match line[j] {
                b'|' => break,
                b'\\' if line.get(j + 1) == Some(&b'|') => j += 2,
                _ => j += 1,
            }
        }
        j - at
    };
    let mut offset = i + cell_end(i);
    let mut more = true;
    while offset < line.len() && more {
        let n = cell(offset);
        let pipe = cell_end(offset + n);
        if n > 0 || pipe > 0 {
            let (mut a, mut b) = (offset, offset + n);
            while a < b && matches!(line[a], b' ' | b'\t') {
                a += 1;
            }
            while b > a && matches!(line[b - 1], b' ' | b'\t') {
                b -= 1;
            }
            cells.push((a, b));
        }
        offset += n + pipe;
        if pipe == 0 {
            // The last cell: only spaces may follow.
            while matches!(line.get(offset), Some(b' ' | b'\t')) {
                offset += 1;
            }
            more = false;
        }
    }
    offset == line.len() && !cells.is_empty()
}

/// A table's delimiter row from `i`: each cell's alignment (0 none, 1
/// left, 2 center, 3 right), if every cell is `:?-+:?`.
pub(crate) fn table_delimiter_row(line: &[u8], i: usize) -> Option<Vec<u8>> {
    // Most lines have other characters: no need to look for cells.
    let rest = &line[i.min(line.len())..];
    if !rest.contains(&b'-')
        || !rest
            .iter()
            .all(|c| matches!(c, b'|' | b'-' | b':' | b' ' | b'\t'))
    {
        return None;
    }
    let cells = table_row(line, i)?;
    cells
        .iter()
        .map(|&(a, b)| {
            let cell = &line[a..b];
            let left = cell.first() == Some(&b':');
            let right = cell.len() > 1 && cell.last() == Some(&b':');
            let dashes = &cell[usize::from(left)..cell.len() - usize::from(right)];
            if dashes.is_empty() || dashes.iter().any(|&c| c != b'-') {
                return None;
            }
            Some(match (left, right) {
                (false, false) => 0,
                (true, false) => 1,
                (true, true) => 2,
                (false, true) => 3,
            })
        })
        .collect()
}

/// A footnote definition's opening at `i` (`[^label]:` and the spaces
/// after it; no space or tab in the label): its length, and the label's
/// range.
pub(crate) fn footnote_definition(line: &[u8], i: usize) -> Option<(usize, (usize, usize))> {
    if !line[i..].starts_with(b"[^") {
        return None;
    }
    let label = i + 2;
    let n = line[label..]
        .iter()
        .take_while(|&&c| !matches!(c, b']' | b' ' | b'\t' | b'\r' | b'\n' | 0))
        .count();
    if n == 0 || !line[label + n..].starts_with(b"]:") {
        return None;
    }
    let mut end = label + n + 2;
    while matches!(line.get(end), Some(b' ' | b'\t')) {
        end += 1;
    }
    Some((end - i, (label, label + n)))
}

/// A task list item's marker at `i`: `[ ]`, `[x]` or `[X]`, then a space or
/// tab. Whether it is checked.
pub(crate) fn task_marker(line: &[u8], i: usize) -> Option<bool> {
    let checked = match line.get(i..i + 3)? {
        b"[ ]" => false,
        b"[x]" | b"[X]" => true,
        _ => return None,
    };
    matches!(line.get(i + 3), Some(b' ' | b'\t')).then_some(checked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_starts() {
        assert_eq!(atx_heading_start(b"### a", 0), Some((3, 4)));
        assert_eq!(atx_heading_start(b"#", 0), Some((1, 1)));
        assert_eq!(atx_heading_start(b"#a", 0), None);
        assert_eq!(atx_heading_start(b"####### a", 0), None);
        assert_eq!(open_code_fence(b"```rust", 0), Some(3));
        assert_eq!(open_code_fence(b"``` a`b", 0), None);
        assert_eq!(open_code_fence(b"~~~~ a`b", 0), Some(4));
        assert_eq!(close_code_fence(b"````  ", 0, b'`'), Some(4));
        assert_eq!(close_code_fence(b"``` x", 0, b'`'), None);
        assert_eq!(setext_underline(b"=== ", 0), Some(1));
        assert_eq!(setext_underline(b"-- -", 0), None);
        assert!(thematic_break(b"- - -", 0).is_ok());
        assert_eq!(thematic_break(b"--", 0), Err(2));
        assert_eq!(thematic_break(b"-*-", 0), Err(1));
        assert_eq!(thematic_break(b"- - - a", 0), Err(6));
        let m = list_marker(b"12) x", 0, false).unwrap();
        assert_eq!((m.len, m.ordered, m.char, m.start), (3, true, b')', 12));
        assert!(list_marker(b"2. x", 0, true).is_none());
        assert!(list_marker(b"-", 0, true).is_none());
        assert!(list_marker(b"-a", 0, false).is_none());
        assert!(list_marker(b"1234567890. x", 0, false).is_none());
    }

    #[test]
    fn tables() {
        let cells = |s: &str| {
            table_row(s.as_bytes(), 0).map(|v| {
                v.iter()
                    .map(|&(a, b)| s[a..b].to_string())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(cells("| a | b |"), Some(vec!["a".into(), "b".into()]));
        assert_eq!(cells("a | b"), Some(vec!["a".into(), "b".into()]));
        assert_eq!(
            cells("| a || c |  "),
            Some(vec!["a".into(), "".into(), "c".into()])
        );
        assert_eq!(cells(r"| a \| b |"), Some(vec![r"a \| b".into()]));
        assert_eq!(cells("x"), Some(vec!["x".into()]));
        assert_eq!(cells("|"), None);
        assert_eq!(
            table_delimiter_row(b"| :-- | --- | :-: | --: |", 0),
            Some(vec![1, 0, 2, 3])
        );
        assert_eq!(table_delimiter_row(b"--- |", 0), Some(vec![0]));
        assert_eq!(table_delimiter_row(b"| - | x |", 0), None);
        assert_eq!(table_delimiter_row(b"| : |", 0), None);
        assert_eq!(footnote_definition(b"[^a-b]:  x", 0), Some((9, (2, 5))));
        assert_eq!(footnote_definition(b"[^a b]: x", 0), None);
        assert_eq!(footnote_definition(b"[^]: x", 0), None);
        assert_eq!(task_marker(b"[x] a", 0), Some(true));
        assert_eq!(task_marker(b"[ ]\ta", 0), Some(false));
        assert_eq!(task_marker(b"[ ]", 0), None);
        assert_eq!(task_marker(b"[@] a", 0), None);
    }

    #[test]
    fn html_blocks() {
        assert_eq!(html_block_start(b"<script>", 0, false), Some(1));
        assert_eq!(html_block_start(b"<pre", 0, false), Some(1));
        assert_eq!(html_block_start(b"<prex", 0, false), None);
        assert_eq!(html_block_start(b"<!-- x", 0, false), Some(2));
        assert_eq!(html_block_start(b"<?php", 0, false), Some(3));
        assert_eq!(html_block_start(b"<!DOCTYPE html>", 0, false), Some(4));
        assert_eq!(html_block_start(b"<![CDATA[", 0, false), Some(5));
        assert_eq!(html_block_start(b"<DIV class=x>", 0, false), Some(6));
        assert_eq!(html_block_start(b"</table>", 0, false), Some(6));
        assert_eq!(html_block_start(b"<div/>", 0, false), Some(6));
        assert_eq!(html_block_start(b"<a href=\"x\">", 0, false), None);
        assert_eq!(html_block_start(b"<a href=\"x\">", 0, true), Some(7));
        assert_eq!(html_block_start(b"<a href=\"x\"> b", 0, true), None);
        assert_eq!(html_block_start(b"</a >", 0, true), Some(7));
        assert_eq!(html_block_start(b"<x y z='1' w=2 />", 0, true), Some(7));
        assert!(html_block_end(b"a </SCRIPT> b", 0, 1));
        assert!(html_block_end(b"--> x", 0, 2));
        assert!(!html_block_end(b"- ->", 0, 2));
    }
}

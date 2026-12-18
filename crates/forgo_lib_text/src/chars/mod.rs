//! Characters as VS Code's cursor sees them (`strings.ts`, `cursorColumns.ts`):
//! grapheme clusters by VS Code's table and rules, a delete to the left (one
//! code point, or an emoji with its modifiers), and visible columns (a tab to
//! the next stop; two columns for full-width characters and emoji). Offsets
//! are bytes, at characters' starts.

mod graphemes;

/// A code point's grapheme break type (Unicode's, as VS Code's table has it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Break {
    Other,
    Prepend,
    Cr,
    Lf,
    Control,
    Extend,
    RegionalIndicator,
    SpacingMark,
    L,
    V,
    T,
    Lv,
    Lvt,
    Zwj,
    ExtendedPictographic,
}

use Break::*;

fn break_type(c: char) -> Break {
    let cp = c as u32;
    if cp < 32 {
        return match cp {
            10 => Lf,
            13 => Cr,
            _ => Control,
        };
    }
    if cp < 127 {
        return Other;
    }
    let ranges = graphemes::RANGES;
    match ranges.binary_search_by(|&(first, last, _)| {
        if cp < first {
            std::cmp::Ordering::Greater
        } else if cp > last {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(i) => ranges[i].2,
        Err(_) => Other,
    }
}

/// Whether a cluster ends between characters of types `a` and `b`, as VS
/// Code's `breakBetweenGraphemeBreakType` decides (Unicode's rules, with
/// GB11 and GB12/13 looking at the pair alone).
fn breaks(a: Break, b: Break) -> bool {
    if a == Other {
        return b != Extend && b != SpacingMark;
    }
    if a == Cr && b == Lf {
        return false; // GB3
    }
    if matches!(a, Control | Cr | Lf) || matches!(b, Control | Cr | Lf) {
        return true; // GB4, GB5
    }
    if a == L && matches!(b, L | V | Lv | Lvt) {
        return false; // GB6
    }
    if matches!(a, Lv | V) && matches!(b, V | T) {
        return false; // GB7
    }
    if matches!(a, Lvt | T) && b == T {
        return false; // GB8
    }
    if matches!(b, Extend | Zwj | SpacingMark) || a == Prepend {
        return false; // GB9, GB9a, GB9b
    }
    if a == Zwj && b == ExtendedPictographic {
        return false; // GB11
    }
    !(a == RegionalIndicator && b == RegionalIndicator) // GB12, GB13
}

/// The length in bytes of the character (grapheme cluster) that starts at
/// `at` in `s`; 0 at the end.
pub fn next_char_len(s: &str, at: usize) -> usize {
    let mut chars = s[at..].char_indices();
    let Some((_, first)) = chars.next() else {
        return 0;
    };
    let mut kind = break_type(first);
    let mut end = first.len_utf8();
    for (i, c) in chars {
        let next = break_type(c);
        if breaks(kind, next) {
            break;
        }
        kind = next;
        end = i + c.len_utf8();
    }
    end
}

/// The length in bytes of the character (grapheme cluster) that ends at
/// `at` in `s`; 0 at the start.
pub fn prev_char_len(s: &str, at: usize) -> usize {
    let mut chars = s[..at].char_indices().rev();
    let Some((start, last)) = chars.next() else {
        return 0;
    };
    let mut kind = break_type(last);
    let mut begin = start;
    for (i, c) in chars {
        let prev = break_type(c);
        if breaks(prev, kind) {
            break;
        }
        kind = prev;
        begin = i;
    }
    at - begin
}

/// Where a delete to the left of `at` (Backspace) starts, as VS Code's
/// `getLeftDeleteOffset` has it: before an emoji with its modifiers (skin
/// tones, U+FE0F, a keycap) and a joiner before it, else before one code
/// point (not a whole cluster: `é` written as `e` and an accent loses the
/// accent first).
pub fn left_delete_offset(s: &str, at: usize) -> usize {
    if at == 0 {
        return 0;
    }
    let before = &s[..at];
    let mut chars = before.char_indices().rev().peekable();
    // An emoji component: modifiers, then its base.
    let mut emoji = None;
    let mut it = chars.clone();
    while let Some((i, c)) = it.next() {
        let cp = c as u32;
        if (0x1F3FB..=0x1F3FF).contains(&cp) || cp == 0xFE0F || cp == 0x20E3 {
            if i == 0 {
                break;
            }
            continue;
        }
        if is_emoji_imprecise(c) {
            let mut start = i;
            if let Some(&(j, '\u{200D}')) = it.peek() {
                start = j;
            }
            emoji = Some(start);
        }
        break;
    }
    if let Some(start) = emoji {
        return start;
    }
    chars.next().map_or(0, |(i, _)| i)
}

/// Whether VS Code counts `c` two columns wide as a full-width character
/// (`isFullWidthCharacter`: CJK, Hangul, full-width forms).
pub fn is_full_width(c: char) -> bool {
    let c = c as u32;
    (0x2E80..=0xD7AF).contains(&c)
        || (0xF900..=0xFAFF).contains(&c)
        || (0xFF01..=0xFF5E).contains(&c)
        || (0xFFE0..=0xFFE6).contains(&c)
}

/// Whether VS Code takes `c` for an emoji, quickly and roughly
/// (`isEmojiImprecise`).
pub fn is_emoji_imprecise(c: char) -> bool {
    let x = c as u32;
    (0x1F1E6..=0x1F1FF).contains(&x)
        || x == 8986
        || x == 8987
        || x == 9200
        || x == 9203
        || (9728..=10175).contains(&x)
        || x == 11088
        || x == 11093
        || (127744..=128591).contains(&x)
        || (128640..=128764).contains(&x)
        || (128992..=129008).contains(&x)
        || (129280..=129535).contains(&x)
        || (129648..=129782).contains(&x)
}

/// The visible column after a character starting with `c`, from `column`.
fn advance(c: char, column: usize, tab_size: usize) -> usize {
    if c == '\t' {
        next_tab_stop(column, tab_size)
    } else if is_full_width(c) || is_emoji_imprecise(c) {
        column + 2
    } else {
        column + 1
    }
}

/// The visible column (from 0) of byte `at` of `line`, with tabs to the next
/// multiple of `tab_size`, and two columns for full-width characters and
/// emoji, each cluster counted by its first character (VS Code's
/// `visibleColumnFromColumn`). Past the end counts as the end.
pub fn visible_column(line: &str, at: usize, tab_size: usize) -> usize {
    let text = &line[..at.min(line.len())];
    let mut column = 0;
    let mut i = 0;
    while i < text.len() {
        let c = text[i..].chars().next().expect("a character");
        column = advance(c, column, tab_size);
        i += next_char_len(text, i);
    }
    column
}

/// The byte of `line` nearest visible column `column`, at a character's
/// start (the earlier on a tie), or the end past it (VS Code's
/// `columnFromVisibleColumn`).
pub fn column_from_visible(line: &str, column: usize, tab_size: usize) -> usize {
    if column == 0 {
        return 0;
    }
    let (mut before, mut at) = (0, 0);
    while at < line.len() {
        let c = line[at..].chars().next().expect("a character");
        let after = advance(c, before, tab_size);
        let next = at + next_char_len(line, at);
        if after >= column {
            return if after - column < column - before {
                next
            } else {
                at
            };
        }
        before = after;
        at = next;
    }
    line.len()
}

/// The tab stop after visible column `column` (VS Code's `nextRenderTabStop`).
pub fn next_tab_stop(column: usize, tab_size: usize) -> usize {
    column + tab_size - column % tab_size
}

/// The tab stop before the 1-based column `column` (VS Code's
/// `prevRenderTabStop`).
pub fn prev_tab_stop(column: usize, tab_size: usize) -> usize {
    column.saturating_sub(1) - column.saturating_sub(1) % tab_size
}

#[cfg(test)]
mod tests {
    use super::*;

    /// VS Code's 1-based UTF-16 column `column` of `line`, as a byte (None
    /// inside a surrogate pair, where only JavaScript can be).
    fn byte(line: &str, column: usize) -> Option<usize> {
        let mut units = 0;
        for (i, c) in line.char_indices() {
            if units == column - 1 {
                return Some(i);
            }
            units += c.len_utf16();
            if units > column - 1 {
                return None;
            }
        }
        (units >= column - 1).then_some(line.len())
    }

    /// The other way: a byte as VS Code's 1-based UTF-16 column.
    fn column(line: &str, at: usize) -> usize {
        line[..at].encode_utf16().count() + 1
    }

    /// VS Code's `cursorColumns.test.ts`, `visibleColumnFromColumn` (the
    /// cases with a column inside a surrogate pair left out).
    #[test]
    fn visible_columns() {
        let cases: &[(&str, &[(isize, usize)])] = &[
            (
                "\t\tvar x = 3;",
                &[
                    (1, 0),
                    (2, 4),
                    (3, 8),
                    (4, 9),
                    (5, 10),
                    (6, 11),
                    (7, 12),
                    (8, 13),
                    (9, 14),
                    (10, 15),
                    (11, 16),
                    (12, 17),
                    (13, 18),
                ],
            ),
            (
                "\t \tvar x = 3;",
                &[
                    (1, 0),
                    (2, 4),
                    (3, 5),
                    (4, 8),
                    (5, 9),
                    (6, 10),
                    (7, 11),
                    (8, 12),
                    (9, 13),
                    (10, 14),
                    (11, 15),
                    (12, 16),
                    (13, 17),
                    (14, 18),
                ],
            ),
            (
                "\t  \tx\t",
                &[
                    (-1, 0),
                    (0, 0),
                    (1, 0),
                    (2, 4),
                    (3, 5),
                    (4, 6),
                    (5, 8),
                    (6, 9),
                    (7, 12),
                    (8, 12),
                    (9, 12),
                ],
            ),
            ("baz", &[(1, 0), (2, 1), (3, 2), (4, 3)]),
            ("📚az", &[(1, 0), (3, 2), (4, 3), (5, 4)]),
        ];
        for &(line, cases) in cases {
            for &(col, expected) in cases {
                let at = if col < 1 {
                    0
                } else {
                    byte(line, col as usize).unwrap_or(line.len())
                };
                assert_eq!(
                    visible_column(line, at, 4),
                    expected,
                    "{line:?} column {col}"
                );
            }
        }
    }

    /// VS Code's `cursorColumns.test.ts`, `columnFromVisibleColumn`.
    #[test]
    fn columns_from_visible() {
        let cases: &[(&str, &[(isize, usize)])] = &[
            (
                "\t\tvar x = 3;",
                &[
                    (1, 1),
                    (2, 1),
                    (3, 2),
                    (4, 2),
                    (5, 2),
                    (6, 2),
                    (7, 3),
                    (8, 3),
                    (9, 4),
                    (10, 5),
                    (11, 6),
                    (12, 7),
                    (13, 8),
                    (14, 9),
                    (15, 10),
                    (16, 11),
                    (17, 12),
                    (18, 13),
                ],
            ),
            (
                "\t \tvar x = 3;",
                &[
                    (0, 1),
                    (1, 1),
                    (2, 1),
                    (3, 2),
                    (4, 2),
                    (5, 3),
                    (6, 3),
                    (7, 4),
                    (8, 4),
                    (9, 5),
                    (10, 6),
                    (11, 7),
                    (12, 8),
                    (13, 9),
                    (14, 10),
                    (15, 11),
                    (16, 12),
                    (17, 13),
                    (18, 14),
                ],
            ),
            (
                "\t  \tx\t",
                &[
                    (-2, 1),
                    (-1, 1),
                    (0, 1),
                    (1, 1),
                    (2, 1),
                    (3, 2),
                    (4, 2),
                    (5, 3),
                    (6, 4),
                    (7, 4),
                    (8, 5),
                    (9, 6),
                    (10, 6),
                    (11, 7),
                    (12, 7),
                    (13, 7),
                    (14, 7),
                ],
            ),
            ("baz", &[(0, 1), (1, 2), (2, 3), (3, 4)]),
            ("📚az", &[(0, 1), (1, 1), (2, 3), (3, 4), (4, 5)]),
        ];
        for &(line, cases) in cases {
            for &(visible, expected) in cases {
                let at = column_from_visible(line, visible.max(0) as usize, 4);
                assert_eq!(
                    column(line, at),
                    expected,
                    "{line:?} visible column {visible}"
                );
            }
        }
    }

    /// VS Code's `cursorColumns.test.ts`, the tab stops.
    #[test]
    fn tab_stops() {
        let next: [(usize, [usize; 9]); 3] = [
            (4, [4, 4, 4, 4, 8, 8, 8, 8, 12]),
            (2, [2, 2, 4, 4, 6, 6, 8, 8, 10]),
            (1, [1, 2, 3, 4, 5, 6, 7, 8, 9]),
        ];
        for (tab, expected) in next {
            for (v, &e) in expected.iter().enumerate() {
                assert_eq!(next_tab_stop(v, tab), e, "next from {v}, tab {tab}");
            }
        }
        let prev: [(usize, [usize; 10]); 3] = [
            (4, [0, 0, 0, 0, 0, 4, 4, 4, 4, 8]),
            (2, [0, 0, 0, 2, 2, 4, 4, 6, 6, 8]),
            (1, [0, 0, 1, 2, 3, 4, 5, 6, 7, 8]),
        ];
        for (tab, expected) in prev {
            for (c, &e) in expected.iter().enumerate() {
                assert_eq!(prev_tab_stop(c, tab), e, "prev from {c}, tab {tab}");
            }
        }
    }

    /// VS Code's `strings.test.ts`, `getGraphemeBreakType`; and clusters as
    /// its cursor steps over them.
    #[test]
    fn clusters() {
        assert_eq!(break_type('\u{BC1}'), SpacingMark);
        fn steps(s: &str) -> Vec<&str> {
            let mut v = Vec::new();
            let mut i = 0;
            while i < s.len() {
                let n = next_char_len(s, i);
                v.push(&s[i..i + n]);
                i += n;
            }
            let mut back = Vec::new();
            let mut j = s.len();
            while j > 0 {
                let n = prev_char_len(s, j);
                back.push(&s[j - n..j]);
                j -= n;
            }
            back.reverse();
            assert_eq!(v, back, "{s:?} forwards and back");
            v
        }
        assert_eq!(steps("ab"), ["a", "b"]);
        assert_eq!(steps("e\u{301}x"), ["e\u{301}", "x"]);
        assert_eq!(steps("a\r\nb"), ["a", "\r\n", "b"]);
        assert_eq!(steps("👨‍👩‍👧x"), ["👨‍👩‍👧", "x"]);
        assert_eq!(steps("🇩🇪🇫🇷"), ["🇩🇪🇫🇷"]); // pairs alone: VS Code's simplification
        assert_eq!(steps("👍🏽!"), ["👍🏽", "!"]);
        assert_eq!(steps("각"), ["각"]);
        assert_eq!(
            steps("\u{1100}\u{1161}\u{11A8}"),
            ["\u{1100}\u{1161}\u{11A8}"]
        );
        assert_eq!(steps("กำ"), ["กำ"]); // Thai SARA AM is a spacing mark
    }

    #[test]
    fn deleting_left() {
        fn del(s: &str) -> &str {
            &s[..left_delete_offset(s, s.len())]
        }
        assert_eq!(del("ab"), "a");
        assert_eq!(del("e\u{301}"), "e"); // a code point, not the cluster
        assert_eq!(del("x👍🏽"), "x"); // an emoji with its skin tone
        assert_eq!(del("x👨‍👩‍👧"), "x👨‍👩"); // a component, and the joiner before it
        assert_eq!(del("x❤️"), "x"); // with U+FE0F
        assert_eq!(del("x1\u{FE0F}\u{20E3}"), "x1\u{FE0F}"); // a keycap's digit isn't an emoji
        assert_eq!(del("\u{FE0F}"), ""); // a lone modifier: a code point
        assert_eq!(left_delete_offset("abc", 0), 0);
    }
}

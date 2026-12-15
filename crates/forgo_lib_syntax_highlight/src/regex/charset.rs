//! [`CharSet`]: a set of characters, as sorted ranges of code points, with
//! a bitmap for ASCII.

use super::unicode;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(crate) struct CharSet {
    /// Sorted, disjoint, not adjacent; inclusive (once settled).
    ranges: Vec<(u32, u32)>,
    ascii: [u64; 2],
    /// Ranges were added since the last sort: `settle` before reading.
    dirty: bool,
}

impl CharSet {
    pub(crate) fn new() -> CharSet {
        CharSet::default()
    }

    pub(crate) fn from_ranges(ranges: impl IntoIterator<Item = (u32, u32)>) -> CharSet {
        let mut s = CharSet::new();
        for (a, b) in ranges {
            s.ranges.push((a, b));
        }
        s.normalize();
        s
    }

    /// A Unicode property, by its index in `unicode::PROPERTIES`.
    pub(crate) fn property(index: usize) -> CharSet {
        let (start, len) = unicode::PROPERTIES[index];
        let ranges = &unicode::RANGES[start as usize..(start + len) as usize];
        let mut s = CharSet {
            ranges: ranges.to_vec(),
            ascii: [0; 2],
            dirty: false,
        };
        s.fill_ascii();
        s
    }

    /// The property named `name`, as `\p{...}` names it (case, spaces,
    /// `-` and `_` ignored).
    pub(crate) fn named(name: &str) -> Option<CharSet> {
        CharSet::named_index(name).map(CharSet::property)
    }

    /// The index in `unicode::PROPERTIES` of the property named `name`.
    pub(crate) fn named_index(name: &str) -> Option<usize> {
        let key: String = name
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '_'))
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let i = unicode::NAMES
            .binary_search_by(|(n, _)| (*n).cmp(key.as_str()))
            .ok()?;
        Some(unicode::NAMES[i].1 as usize)
    }

    pub(crate) fn ranges(&self) -> &[(u32, u32)] {
        debug_assert!(!self.dirty);
        &self.ranges
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Adds a range; sorted when the set is next settled.
    pub(crate) fn add(&mut self, a: u32, b: u32) {
        self.ranges.push((a, b));
        self.dirty = true;
    }

    /// Sorts and merges what was added: the set is ready to read.
    pub(crate) fn settle(&mut self) {
        if self.dirty {
            self.normalize();
        }
    }

    pub(crate) fn add_char(&mut self, c: u32) {
        self.add(c, c);
    }

    pub(crate) fn union(&mut self, other: &CharSet) {
        self.ranges.extend_from_slice(&other.ranges);
        self.normalize();
    }

    pub(crate) fn negate(&mut self) {
        self.settle();
        let mut out = Vec::with_capacity(self.ranges.len() + 1);
        let mut next = 0u32;
        for &(a, b) in &self.ranges {
            if a > next {
                out.push((next, a - 1));
            }
            next = b + 1;
        }
        if next <= 0x10FFFF {
            out.push((next, 0x10FFFF));
        }
        self.ranges = out;
        self.fill_ascii();
    }

    pub(crate) fn negated(&self) -> CharSet {
        let mut s = self.clone();
        s.negate();
        s
    }

    pub(crate) fn intersect(&mut self, other: &CharSet) {
        self.settle();
        let settled;
        let other = if other.dirty {
            let mut o = other.clone();
            o.settle();
            settled = o;
            &settled
        } else {
            other
        };
        let (a, b) = (&self.ranges, &other.ranges);
        let mut out = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            let lo = a[i].0.max(b[j].0);
            let hi = a[i].1.min(b[j].1);
            if lo <= hi {
                out.push((lo, hi));
            }
            if a[i].1 < b[j].1 {
                i += 1;
            } else {
                j += 1;
            }
        }
        self.ranges = out;
        self.fill_ascii();
    }

    /// Adds every character that folds together with one in the set
    /// (simple case folding), for case-insensitive matching.
    pub(crate) fn add_case_variants(&mut self) {
        self.settle();
        // The fold groups with a character in the set: found from the
        // set's ranges in an index of every character of every group.
        let index = fold_index();
        let mut groups = Vec::new();
        for &(a, b) in &self.ranges {
            let from = index.partition_point(|&(c, _)| c < a);
            for &(c, g) in &index[from..] {
                if c > b {
                    break;
                }
                groups.push(g);
            }
        }
        if groups.is_empty() {
            return;
        }
        groups.sort_unstable();
        groups.dedup();
        for g in groups {
            let (folded, start, len) = unicode::FOLD_GROUPS[g as usize];
            self.ranges.push((folded, folded));
            let members = &unicode::FOLD_MEMBERS[start as usize..start as usize + len as usize];
            self.ranges.extend(members.iter().map(|&m| (m, m)));
        }
        self.normalize();
    }

    #[inline]
    pub(crate) fn contains(&self, c: u32) -> bool {
        debug_assert!(!self.dirty);
        if c < 128 {
            return self.ascii[(c >> 6) as usize] >> (c & 63) & 1 != 0;
        }
        // Ranges are sorted: the last whose start is <= c.
        let i = self.ranges.partition_point(|&(a, _)| a <= c);
        i > 0 && self.ranges[i - 1].1 >= c
    }

    /// Whether the set holds every character from 0 to 0x10FFFF.
    pub(crate) fn is_full(&self) -> bool {
        debug_assert!(!self.dirty);
        self.ranges == [(0, 0x10FFFF)]
    }

    /// The only character in the set, if it has one.
    pub(crate) fn single(&self) -> Option<u32> {
        match self.ranges.as_slice() {
            [(a, b)] if a == b => Some(*a),
            _ => None,
        }
    }

    /// The bytes a character in the set can start with (its UTF-8 lead
    /// byte).
    pub(crate) fn first_bytes(&self, out: &mut [bool; 256]) {
        debug_assert!(!self.dirty);
        for &(a, b) in &self.ranges {
            if a < 0x80 {
                for c in a..=b.min(0x7F) {
                    out[c as usize] = true;
                }
            }
            // Lead bytes of the multibyte part of the range: approximate
            // by every lead byte the range's ends could have.
            if b >= 0x80 {
                let lo = lead(a.max(0x80));
                let hi = lead(b);
                for x in lo..=hi {
                    out[x as usize] = true;
                }
            }
        }
    }

    fn normalize(&mut self) {
        self.dirty = false;
        self.ranges.sort_unstable();
        let mut out: Vec<(u32, u32)> = Vec::with_capacity(self.ranges.len());
        for &(a, b) in &self.ranges {
            if a > b {
                continue;
            }
            match out.last_mut() {
                Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
                _ => out.push((a, b)),
            }
        }
        self.ranges = out;
        self.fill_ascii();
    }

    fn fill_ascii(&mut self) {
        self.ascii = [0; 2];
        for &(a, b) in &self.ranges {
            if a >= 128 {
                break;
            }
            for c in a..=b.min(127) {
                self.ascii[(c >> 6) as usize] |= 1 << (c & 63);
            }
        }
    }
}

/// The first byte of the UTF-8 encoding of `c`.
fn lead(c: u32) -> u8 {
    match c {
        0..=0x7F => c as u8,
        0x80..=0x7FF => 0xC0 | (c >> 6) as u8,
        0x800..=0xFFFF => 0xE0 | (c >> 12) as u8,
        _ => 0xF0 | (c >> 18) as u8,
    }
}

/// Every character of every fold group (its folded form and members),
/// sorted, with its group.
fn fold_index() -> &'static [(u32, u32)] {
    static INDEX: std::sync::OnceLock<Vec<(u32, u32)>> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| {
        let mut v = Vec::new();
        for (g, &(folded, start, len)) in unicode::FOLD_GROUPS.iter().enumerate() {
            v.push((folded, g as u32));
            for &m in &unicode::FOLD_MEMBERS[start as usize..start as usize + len as usize] {
                v.push((m, g as u32));
            }
        }
        v.sort_unstable();
        v
    })
}

/// What `c` folds to (simple case folding); itself if nothing.
pub(crate) fn fold(c: u32) -> u32 {
    if c < 128 {
        return if c.wrapping_sub(b'A' as u32) < 26 {
            c + 32
        } else {
            c
        };
    }
    match unicode::FOLD.binary_search_by_key(&c, |&(from, _)| from) {
        Ok(i) => unicode::FOLD[i].1,
        Err(_) => c,
    }
}

/// What `c` folds to with full case folding (`ß` to `ss`): up to three
/// characters, and how many.
#[inline]
pub(crate) fn fold_full(c: u32) -> ([u32; 3], usize) {
    if c >= 0xDF
        && let Ok(i) = unicode::FOLD_FULL.binary_search_by_key(&c, |&(from, _)| from)
    {
        let seq = unicode::FOLD_FULL[i].1;
        let n = seq.iter().take_while(|&&x| x != 0).count();
        return (seq, n);
    }
    ([fold(c), 0, 0], 1)
}

/// The characters whose full folding starts with `c` (folded): for the
/// bytes a case-insensitive match can start with.
pub(crate) fn fold_starters(c: u32) -> CharSet {
    let mut set = CharSet::from_ranges([(c, c)]);
    set.add_case_variants();
    for &(from, seq) in unicode::FOLD_FULL.iter() {
        if seq[0] == c {
            set.add_char(from);
        }
    }
    set.settle();
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets() {
        let mut s = CharSet::from_ranges([
            (b'a' as u32, b'c' as u32),
            (0x100, 0x200),
            (b'd' as u32, b'd' as u32),
        ]);
        assert_eq!(s.ranges(), &[(0x61, 0x64), (0x100, 0x200)]);
        assert!(
            s.contains('b' as u32)
                && s.contains(0x150)
                && !s.contains(0x201)
                && !s.contains('e' as u32)
        );
        s.negate();
        assert!(!s.contains('b' as u32) && s.contains(0) && s.contains(0x10FFFF));
        s.negate();
        let mut t = CharSet::from_ranges([(0x62, 0x150)]);
        t.intersect(&s);
        assert_eq!(t.ranges(), &[(0x62, 0x64), (0x100, 0x150)]);
    }

    #[test]
    fn properties() {
        let l = CharSet::named("L").unwrap();
        assert!(l.contains('a' as u32) && l.contains('é' as u32) && !l.contains('1' as u32));
        assert_eq!(CharSet::named("Lowercase_Letter"), CharSet::named("ll"));
        assert_eq!(CharSet::named("Greek"), CharSet::named("grek"));
        let punct = CharSet::named("punct").unwrap();
        assert!(punct.contains('!' as u32) && !punct.contains('+' as u32));
        assert!(
            CharSet::named("In_Enclosed_CJK_Letters_and_Months")
                .unwrap()
                .contains(0x32FF)
        );
        assert!(CharSet::named("nope").is_none());
    }

    #[test]
    fn folding() {
        assert_eq!(fold('A' as u32), 'a' as u32);
        assert_eq!(fold(0x212A), 'k' as u32); // Kelvin sign
        let mut s = CharSet::from_ranges([('k' as u32, 'k' as u32)]);
        s.add_case_variants();
        assert!(s.contains('K' as u32) && s.contains(0x212A));
    }
}

use core::fmt;
use core::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Not, Sub};

/// A set of byte values: 256 bits in four words, byte `b` at bit `b % 64`
/// of word `b / 64`.
///
/// Every operation is a few instructions, and most are `const`, so a set
/// can be built at compile time:
///
/// ```
/// use forgo_lib_bits::ByteSet;
///
/// const WORD: ByteSet = ByteSet::range(b'a', b'z')
///     .union(ByteSet::range(b'A', b'Z'))
///     .union(ByteSet::range(b'0', b'9'))
///     .with(b'_');
/// assert_eq!(WORD.len(), 63);
/// assert!(WORD.contains(b'_') && !WORD.contains(b'-'));
/// assert_eq!(WORD.iter().next(), Some(b'0'));
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ByteSet([u64; 4]);

impl ByteSet {
    /// No bytes.
    pub const EMPTY: ByteSet = ByteSet([0; 4]);
    /// Every byte.
    pub const FULL: ByteSet = ByteSet([u64::MAX; 4]);
    /// The ASCII bytes, 0 to 0x7f.
    pub const ASCII: ByteSet = ByteSet([u64::MAX, u64::MAX, 0, 0]);

    /// The set with these bits: byte `b` at bit `b % 64` of word `b / 64`.
    #[inline]
    pub const fn from_words(words: [u64; 4]) -> ByteSet {
        ByteSet(words)
    }

    /// This set's bits, as [`from_words`](ByteSet::from_words) takes them.
    #[inline]
    pub const fn words(self) -> [u64; 4] {
        self.0
    }

    /// The bytes in `bytes`.
    pub const fn of(bytes: &[u8]) -> ByteSet {
        let mut s = ByteSet::EMPTY;
        let mut i = 0;
        while i < bytes.len() {
            s = s.with(bytes[i]);
            i += 1;
        }
        s
    }

    /// The bytes from `lo` to `hi`, both included (none if `lo > hi`).
    pub const fn range(lo: u8, hi: u8) -> ByteSet {
        let mut s = ByteSet::EMPTY;
        let mut b = lo as usize;
        while b <= hi as usize {
            s.0[b / 64] |= 1 << (b % 64);
            b += 1;
        }
        s
    }

    /// The bytes marked in `table`.
    pub const fn from_table(table: &[bool; 256]) -> ByteSet {
        // No branches: each entry shifted into place.
        let mut s = ByteSet::EMPTY;
        let mut b = 0;
        while b < 256 {
            s.0[b / 64] |= (table[b] as u64) << (b % 64);
            b += 1;
        }
        s
    }

    /// The bytes for which `f` is true.
    pub fn from_fn(mut f: impl FnMut(u8) -> bool) -> ByteSet {
        let mut s = ByteSet::EMPTY;
        for b in 0..=255 {
            if f(b) {
                s.insert(b);
            }
        }
        s
    }

    /// A table of this set: `true` at each byte in it.
    pub const fn table(self) -> [bool; 256] {
        let mut t = [false; 256];
        let mut b = 0;
        while b < 256 {
            t[b] = self.contains(b as u8);
            b += 1;
        }
        t
    }

    /// Whether `b` is in the set.
    #[inline(always)]
    pub const fn contains(&self, b: u8) -> bool {
        self.0[(b / 64) as usize] >> (b % 64) & 1 != 0
    }

    /// This set with `b` added.
    #[inline]
    #[must_use]
    pub const fn with(mut self, b: u8) -> ByteSet {
        self.0[(b / 64) as usize] |= 1 << (b % 64);
        self
    }

    /// This set without `b`.
    #[inline]
    #[must_use]
    pub const fn without(mut self, b: u8) -> ByteSet {
        self.0[(b / 64) as usize] &= !(1 << (b % 64));
        self
    }

    /// Adds `b`.
    #[inline]
    pub fn insert(&mut self, b: u8) {
        *self = self.with(b);
    }

    /// Removes `b`.
    #[inline]
    pub fn remove(&mut self, b: u8) {
        *self = self.without(b);
    }

    /// How many bytes are in the set.
    #[inline]
    pub const fn len(&self) -> usize {
        let [a, b, c, d] = self.0;
        (a.count_ones() + b.count_ones() + c.count_ones() + d.count_ones()) as usize
    }

    /// Whether the set has no bytes.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        let [a, b, c, d] = self.0;
        a | b | c | d == 0
    }

    /// The bytes in either set.
    #[inline]
    #[must_use]
    pub const fn union(self, other: ByteSet) -> ByteSet {
        let (a, b) = (self.0, other.0);
        ByteSet([a[0] | b[0], a[1] | b[1], a[2] | b[2], a[3] | b[3]])
    }

    /// The bytes in both sets.
    #[inline]
    #[must_use]
    pub const fn intersection(self, other: ByteSet) -> ByteSet {
        let (a, b) = (self.0, other.0);
        ByteSet([a[0] & b[0], a[1] & b[1], a[2] & b[2], a[3] & b[3]])
    }

    /// The bytes in this set and not in `other`.
    #[inline]
    #[must_use]
    pub const fn difference(self, other: ByteSet) -> ByteSet {
        self.intersection(other.complement())
    }

    /// The bytes not in this set.
    #[inline]
    #[must_use]
    pub const fn complement(self) -> ByteSet {
        let a = self.0;
        ByteSet([!a[0], !a[1], !a[2], !a[3]])
    }

    /// Whether every byte of this set is in `other`.
    #[inline]
    pub const fn is_subset(&self, other: &ByteSet) -> bool {
        self.difference(*other).is_empty()
    }

    /// The bytes in the set, in increasing order.
    pub fn iter(&self) -> Iter {
        Iter {
            words: self.0,
            word: 0,
        }
    }
}

/// The bytes of a [`ByteSet`], in increasing order.
#[derive(Clone, Debug)]
pub struct Iter {
    words: [u64; 4],
    word: usize,
}

impl Iterator for Iter {
    type Item = u8;

    #[inline]
    fn next(&mut self) -> Option<u8> {
        while self.word < 4 {
            let w = &mut self.words[self.word];
            if *w != 0 {
                let bit = w.trailing_zeros() as usize;
                *w &= *w - 1;
                return Some((self.word * 64 + bit) as u8);
            }
            self.word += 1;
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = ByteSet(self.words).len();
        (n, Some(n))
    }
}

impl ExactSizeIterator for Iter {}

impl IntoIterator for ByteSet {
    type Item = u8;
    type IntoIter = Iter;

    fn into_iter(self) -> Iter {
        self.iter()
    }
}

impl IntoIterator for &ByteSet {
    type Item = u8;
    type IntoIter = Iter;

    fn into_iter(self) -> Iter {
        self.iter()
    }
}

impl FromIterator<u8> for ByteSet {
    fn from_iter<I: IntoIterator<Item = u8>>(iter: I) -> ByteSet {
        let mut s = ByteSet::EMPTY;
        s.extend(iter);
        s
    }
}

impl Extend<u8> for ByteSet {
    fn extend<I: IntoIterator<Item = u8>>(&mut self, iter: I) {
        for b in iter {
            self.insert(b);
        }
    }
}

impl BitOr for ByteSet {
    type Output = ByteSet;

    #[inline]
    fn bitor(self, other: ByteSet) -> ByteSet {
        self.union(other)
    }
}

impl BitOrAssign for ByteSet {
    #[inline]
    fn bitor_assign(&mut self, other: ByteSet) {
        *self = self.union(other);
    }
}

impl BitAnd for ByteSet {
    type Output = ByteSet;

    #[inline]
    fn bitand(self, other: ByteSet) -> ByteSet {
        self.intersection(other)
    }
}

impl BitAndAssign for ByteSet {
    #[inline]
    fn bitand_assign(&mut self, other: ByteSet) {
        *self = self.intersection(other);
    }
}

impl Sub for ByteSet {
    type Output = ByteSet;

    #[inline]
    fn sub(self, other: ByteSet) -> ByteSet {
        self.difference(other)
    }
}

impl Not for ByteSet {
    type Output = ByteSet;

    #[inline]
    fn not(self) -> ByteSet {
        self.complement()
    }
}

/// Runs of bytes, printable ASCII as characters: `{'0'-'9', '_', 0x80-0xff}`.
impl fmt::Debug for ByteSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let one = |f: &mut fmt::Formatter<'_>, b: u8| {
            if b.is_ascii_graphic() || b == b' ' {
                write!(f, "{:?}", b as char)
            } else {
                write!(f, "{b:#04x}")
            }
        };
        f.write_str("{")?;
        let mut bytes = self.iter().peekable();
        let mut sep = "";
        while let Some(lo) = bytes.next() {
            let mut hi = lo;
            while bytes.peek() == Some(&hi.wrapping_add(1)) && hi != 255 {
                hi = bytes.next().expect("peeked");
            }
            f.write_str(sep)?;
            one(f, lo)?;
            if hi != lo {
                f.write_str("-")?;
                one(f, hi)?;
            }
            sep = ", ";
        }
        f.write_str("}")
    }
}

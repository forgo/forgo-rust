//! Canonical prefix codes (RFC 1951 §3.2.2): decoding tables, and
//! length-limited codes for the encoder.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

/// The longest code DEFLATE allows.
pub(crate) const MAX_BITS: usize = 15;

/// Bits the first-level table looks up at once. Longer codes continue in
/// a second-level table under their first `ROOT_BITS` bits.
pub(crate) const ROOT_BITS: u32 = 10;
const ROOT: usize = 1 << ROOT_BITS;
const ROOT_MASK: u64 = ROOT as u64 - 1;

/// An entry that links to a second-level table: its bits 8..12 are that
/// table's index bits, and bits 12..28 where it starts.
const LINK: u32 = 1 << 31;

/// Whether a code with these lengths may be incomplete.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Literal/length and distance codes: a single code of one bit is
    /// allowed (and all lengths zero, for distances: no matches), as zlib
    /// allows them.
    Data,
    /// The code-length code: it must be complete.
    CodeLengths,
}

/// A decoding table. A leaf entry is `(payload << 8) | length`, where the
/// payload is what the caller chose to store for the symbol (at most 23
/// bits); `0` marks bits that match no code.
#[derive(Debug)]
pub(crate) struct Decoder {
    root: Box<[u32; ROOT]>,
    sub: Vec<u32>,
}

/// Why lengths don't make a code.
pub(crate) struct Invalid;

/// Reverses the low `len` bits of `code`: DEFLATE packs codes starting
/// with their most significant bit, and the reader takes bits from the
/// least significant end.
#[inline]
pub(crate) fn reverse(code: u32, len: u32) -> u32 {
    code.reverse_bits() >> (32 - len)
}

/// The canonical codes of `lengths` (RFC 1951 §3.2.2), each in the order
/// it's read: bit-reversed.
pub(crate) fn codes(lengths: &[u8]) -> Vec<u16> {
    let mut count = [0u32; MAX_BITS + 1];
    for &l in lengths {
        count[l as usize] += 1;
    }
    count[0] = 0;
    let mut next = [0u32; MAX_BITS + 1];
    let mut code = 0;
    for bits in 1..=MAX_BITS {
        code = (code + count[bits - 1]) << 1;
        next[bits] = code;
    }
    lengths
        .iter()
        .map(|&l| {
            if l == 0 {
                0
            } else {
                let c = next[l as usize];
                next[l as usize] += 1;
                reverse(c, l as u32) as u16
            }
        })
        .collect()
}

impl Decoder {
    /// The table for the code with these lengths (0 for symbols without a
    /// code), with `payload(symbol)` stored for each symbol.
    pub(crate) fn new(
        lengths: &[u8],
        kind: Kind,
        payload: impl Fn(usize) -> u32,
    ) -> Result<Decoder, Invalid> {
        let mut count = [0i32; MAX_BITS + 1];
        let mut max = 0;
        for &l in lengths {
            count[l as usize] += 1;
            max = max.max(l as usize);
        }
        count[0] = 0;
        // Kraft: what's left of the code space after each length.
        let mut left: i32 = 1;
        for &c in &count[1..] {
            left = (left << 1) - c;
            if left < 0 {
                return Err(Invalid);
            }
        }
        let incomplete_allowed = match kind {
            // zlib accepts an incomplete code only when it is one code of
            // one bit, or none at all.
            Kind::Data => max <= 1,
            Kind::CodeLengths => false,
        };
        if left > 0 && !incomplete_allowed {
            return Err(Invalid);
        }

        let codes = codes(lengths);
        let mut root = Box::new([0u32; ROOT]);
        let mut sub = Vec::new();

        // Each long code's root slot gets a second-level table sized for
        // the longest code under it.
        let mut longest = [0u8; ROOT];
        for (&l, &c) in lengths.iter().zip(&codes) {
            if l as u32 > ROOT_BITS {
                let slot = c as usize & (ROOT - 1);
                longest[slot] = longest[slot].max(l);
            }
        }
        for (slot, &l) in longest.iter().enumerate() {
            if l > 0 {
                let bits = l as u32 - ROOT_BITS;
                let start = sub.len();
                sub.resize(start + (1 << bits), 0);
                root[slot] = LINK | ((start as u32) << 12) | (bits << 8);
            }
        }

        for (sym, (&l, &c)) in lengths.iter().zip(&codes).enumerate() {
            if l == 0 {
                continue;
            }
            let leaf = (payload(sym) << 8) | l as u32;
            let l = l as u32;
            if l <= ROOT_BITS {
                let mut i = c as usize;
                while i < ROOT {
                    root[i] = leaf;
                    i += 1 << l;
                }
            } else {
                let link = root[c as usize & (ROOT - 1)];
                let bits = (link >> 8) & 0xF;
                let start = ((link >> 12) & 0xFFFF) as usize;
                let mut i = (c as usize) >> ROOT_BITS;
                while i < 1 << bits {
                    sub[start + i] = leaf;
                    i += 1 << (l - ROOT_BITS);
                }
            }
        }
        Ok(Decoder { root, sub })
    }

    /// The entry for the next bits: `(payload << 8) | length`, or 0 when
    /// they match no code. `bits` must hold at least the longest code.
    #[inline(always)]
    pub(crate) fn lookup(&self, bits: u64) -> u32 {
        let e = self.root[(bits & ROOT_MASK) as usize];
        if e & LINK == 0 {
            return e;
        }
        self.link(e, bits)
    }

    #[cold]
    #[inline(never)]
    fn link(&self, e: u32, bits: u64) -> u32 {
        let width = (e >> 8) & 0xF;
        let start = ((e >> 12) & 0xFFFF) as usize;
        let i = ((bits >> ROOT_BITS) & ((1 << width) - 1)) as usize;
        self.sub.get(start + i).copied().unwrap_or(0)
    }
}

/// Code lengths for symbols of these frequencies, none longer than
/// `limit`, with as few bits in total as the limit allows (very nearly:
/// see `enforce_limit`). Symbols of frequency 0 get no code. When fewer
/// than two symbols occur, two get codes of one bit anyway, so that the
/// code is complete and every decoder accepts it.
pub(crate) fn lengths(freqs: &[u32], limit: usize) -> Vec<u8> {
    let mut out = vec![0u8; freqs.len()];
    // Leaves sorted by frequency, then symbol.
    let mut leaves: Vec<(u32, u16)> = freqs
        .iter()
        .enumerate()
        .filter(|&(_, &f)| f > 0)
        .map(|(s, &f)| (f, s as u16))
        .collect();
    if leaves.len() < 2 {
        let used = leaves.first().map_or(0, |&(_, s)| s as usize);
        out[used] = 1;
        out[if used == 0 { 1 } else { 0 }] = 1;
        return out;
    }
    leaves.sort_unstable();
    let n = leaves.len();

    // Huffman's algorithm with two queues: the sorted leaves, and the
    // internal nodes, which are made in order of weight.
    let mut weight = vec![0u64; 2 * n - 1];
    let mut parent = vec![0usize; 2 * n - 1];
    for (i, &(f, _)) in leaves.iter().enumerate() {
        weight[i] = f as u64;
    }
    let (mut leaf, mut inner, mut next) = (0, n, n);
    let take = |weight: &[u64], leaf: &mut usize, inner: &mut usize, next: usize| {
        if *leaf < n && (*inner >= next || weight[*leaf] <= weight[*inner]) {
            *leaf += 1;
            *leaf - 1
        } else {
            *inner += 1;
            *inner - 1
        }
    };
    while next < 2 * n - 1 {
        let a = take(&weight, &mut leaf, &mut inner, next);
        let b = take(&weight, &mut leaf, &mut inner, next);
        weight[next] = weight[a] + weight[b];
        parent[a] = next;
        parent[b] = next;
        next += 1;
    }
    // Depths, from the root down: parents come after their children.
    let mut depth = vec![0usize; 2 * n - 1];
    for i in (0..2 * n - 2).rev() {
        depth[i] = depth[parent[i]] + 1;
    }

    let mut count = vec![0usize; n.max(limit) + 1];
    for &d in &depth[..n] {
        count[d] += 1;
    }
    enforce_limit(&mut count, limit);

    // The most frequent symbols (at the end of `leaves`) get the shortest
    // codes.
    let mut sym = leaves.iter().rev();
    for (len, &c) in count.iter().enumerate().take(limit + 1).skip(1) {
        for _ in 0..c {
            if let Some(&(_, s)) = sym.next() {
                out[s as usize] = len as u8;
            }
        }
    }
    out
}

/// Makes the counts of code lengths fit in `limit` bits while keeping the
/// code complete: codes longer than the limit are shortened to it, and
/// then the code space they overfill is freed by lengthening the longest
/// codes still shorter than the limit (as miniz does). Within the limit
/// the lengths stay close to optimal.
fn enforce_limit(count: &mut [usize], limit: usize) {
    let over: usize = count[limit + 1..].iter().sum();
    if over == 0 {
        return;
    }
    for c in &mut count[limit + 1..] {
        *c = 0;
    }
    count[limit] += over;
    let mut total: usize = (1..=limit).map(|i| count[i] << (limit - i)).sum();
    while total > 1 << limit {
        count[limit] -= 1;
        for i in (1..limit).rev() {
            if count[i] != 0 {
                count[i] -= 1;
                count[i + 1] += 2;
                break;
            }
        }
        total -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kraft(lengths: &[u8]) -> f64 {
        lengths
            .iter()
            .filter(|&&l| l > 0)
            .map(|&l| 0.5f64.powi(l as i32))
            .sum()
    }

    #[test]
    fn limited_codes_are_complete() {
        // Fibonacci frequencies make the deepest Huffman trees.
        let mut f = vec![1u32, 1];
        while f.len() < 40 {
            let n = f[f.len() - 1] + f[f.len() - 2];
            f.push(n);
        }
        for limit in [7, 9, 15] {
            let l = lengths(&f, limit);
            assert!(l.iter().all(|&x| x as usize <= limit && x > 0));
            assert!((kraft(&l) - 1.0).abs() < 1e-12, "limit {limit}");
        }
    }

    #[test]
    fn one_symbol_gets_a_partner() {
        let mut f = vec![0u32; 30];
        f[7] = 5;
        let l = lengths(&f, 15);
        assert_eq!(l[7], 1);
        assert_eq!(l.iter().filter(|&&x| x == 1).count(), 2);
    }

    #[test]
    fn tables_decode_every_code() {
        let freqs: Vec<u32> = (0..286).map(|i| 1 + (i * i) % 1000).collect();
        let lens = lengths(&freqs, 15);
        let codes = codes(&lens);
        let d = Decoder::new(&lens, Kind::Data, |s| s as u32).ok().unwrap();
        for (s, (&l, &c)) in lens.iter().zip(&codes).enumerate() {
            let e = d.lookup(c as u64 | (0x5A5A << l));
            assert_eq!(e, ((s as u32) << 8) | l as u32);
        }
    }
}

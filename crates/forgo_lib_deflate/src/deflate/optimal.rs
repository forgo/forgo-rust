//! Level 10: optimal parsing, after zopfli's design.
//!
//! The levels below choose each match as they go. Here every useful match
//! at every position of a chunk is found first; then the cheapest way
//! through the chunk, literal by literal and match by match, is found as
//! a shortest path, priced by the bits each symbol costs under the codes
//! the last path would get. A few passes let the prices and the path
//! settle; the cheapest path found is written as the chunk's block.

use alloc::vec;
use alloc::vec::Vec;

use super::{BitWriter, Compressor, DynamicHeader, HASH_LEN, NONE, load32, match_len};
use crate::huffman::{self, MAX_BITS};
use crate::tables::{
    DIST_EXTRA, DIST_SYMBOLS, END_OF_BLOCK, LEN_CODE, LEN_EXTRA, LIT_SYMBOLS, MAX_MATCH, MIN_MATCH,
    WINDOW, dist_code,
};

/// Input bytes parsed together, then split into blocks.
const CHUNK: usize = 1 << 17;
/// Blocks are split no smaller than this many symbols.
const MIN_BLOCK: usize = 512;
/// Split points tried in a block.
const SPLITS: usize = 16;
/// Chain links followed for each position's matches.
const CHAIN: usize = 1024;
/// A match at least this long is the only one looked for until it ends:
/// long runs would otherwise cost a search at every position in them.
const LONG: usize = 128;
/// Rounds of pricing and parsing.
const PASSES: usize = 4;
/// What a symbol the last path didn't use is priced at.
const UNSEEN: u32 = MAX_BITS as u32;

/// The matches at each position of a chunk: for each, matches of growing
/// length, each the nearest of its length.
struct Matches {
    /// Where each position's matches start in `list` (one more entry than
    /// positions, for the end).
    starts: Vec<u32>,
    /// (length, distance).
    list: Vec<(u16, u16)>,
}

/// One step of a path: a literal (distance 0), or a match.
#[derive(Clone, Copy)]
struct Step {
    len: u16,
    dist: u16,
}

/// Bits per symbol.
struct Prices {
    lit: [u32; LIT_SYMBOLS],
    dist: [u32; DIST_SYMBOLS],
    /// Each match length's literal/length code and extra bits.
    len: [u32; MAX_MATCH + 1],
}

impl Prices {
    fn new(lit_freq: &[u32; LIT_SYMBOLS], dist_freq: &[u32; DIST_SYMBOLS]) -> Prices {
        let lit_len = huffman::lengths(lit_freq, MAX_BITS);
        let dist_len = huffman::lengths(dist_freq, MAX_BITS);
        let price = |l: u8| if l == 0 { UNSEEN } else { l as u32 };
        let mut lit = [0; LIT_SYMBOLS];
        for (p, &l) in lit.iter_mut().zip(&lit_len) {
            *p = price(l);
        }
        let mut dist = [0; DIST_SYMBOLS];
        for (i, p) in dist.iter_mut().enumerate() {
            *p = price(dist_len[i]) + DIST_EXTRA[i] as u32;
        }
        let mut len = [0; MAX_MATCH + 1];
        for (l, p) in len.iter_mut().enumerate().skip(MIN_MATCH) {
            let code = LEN_CODE[l] as usize;
            *p = lit[257 + code] + LEN_EXTRA[code] as u32;
        }
        Prices { lit, dist, len }
    }
}

/// A path's symbol frequencies, and the bits its block's data would take
/// under the codes they'd get (the header aside).
fn frequencies(data: &[u8], path: &[Step]) -> ([u32; LIT_SYMBOLS], [u32; DIST_SYMBOLS], u64) {
    let mut lit = [0u32; LIT_SYMBOLS];
    let mut dist = [0u32; DIST_SYMBOLS];
    let mut extra = 0u64;
    let mut pos = 0;
    for s in path {
        if s.dist == 0 {
            lit[data[pos] as usize] += 1;
        } else {
            let code = LEN_CODE[s.len as usize] as usize;
            lit[257 + code] += 1;
            let dc = dist_code(s.dist as usize);
            dist[dc] += 1;
            extra += LEN_EXTRA[code] as u64 + DIST_EXTRA[dc] as u64;
        }
        pos += s.len as usize;
    }
    lit[END_OF_BLOCK] += 1;
    let bits = |freq: &[u32]| -> u64 {
        let lengths = huffman::lengths(freq, MAX_BITS);
        freq.iter()
            .zip(&lengths)
            .map(|(&f, &l)| f as u64 * l as u64)
            .sum()
    };
    let total = bits(&lit) + bits(&dist) + extra;
    (lit, dist, total)
}

/// The bits of a dynamic block of these steps (of `data`), header
/// included.
fn block_bits(data: &[u8], path: &[Step]) -> u64 {
    let (lit, dist, bits) = frequencies(data, path);
    let header = DynamicHeader::new(
        &huffman::lengths(&lit, MAX_BITS),
        &huffman::lengths(&dist, MAX_BITS),
    );
    3 + header.bits() as u64 + bits
}

/// Where to end blocks in `path` (whose steps start at `data`): step
/// indexes, the last its length. Each block is split in two wherever that
/// costs fewer bits, and the halves are split in turn.
fn split(data: &[u8], path: &[Step], first: usize, ends: &mut Vec<usize>) {
    let whole = block_bits(data, path);
    let mut best: Option<(u64, usize, usize)> = None;
    if path.len() >= 2 * MIN_BLOCK {
        for j in 1..SPLITS {
            let at = path.len() * j / SPLITS;
            if at < MIN_BLOCK || path.len() - at < MIN_BLOCK {
                continue;
            }
            let bytes: usize = path[..at].iter().map(|s| s.len as usize).sum();
            let bits = block_bits(data, &path[..at]) + block_bits(&data[bytes..], &path[at..]);
            if bits < whole && best.is_none_or(|(b, _, _)| bits < b) {
                best = Some((bits, at, bytes));
            }
        }
    }
    match best {
        Some((_, at, bytes)) => {
            split(data, &path[..at], first, ends);
            split(&data[bytes..], &path[at..], first + at, ends);
        }
        None => ends.push(first + path.len()),
    }
}

impl Compressor<'_> {
    /// Compresses the whole input, a chunk at a time.
    pub(super) fn run_optimal(mut self, w: &mut BitWriter<'_>) {
        let n = self.data.len();
        let mut matches = Matches {
            starts: Vec::new(),
            list: Vec::new(),
        };
        let mut start = 0;
        while start < n {
            let end = (start + CHUNK).min(n);
            self.find(&mut matches, start, end);
            let path = self.parse(&matches, start, end);
            let mut ends = Vec::new();
            split(&self.data[start..end], &path, 0, &mut ends);
            let mut pos = start;
            let mut i = 0;
            for block_end in ends {
                for s in &path[i..block_end] {
                    if s.dist == 0 {
                        self.push_literal(self.data[pos]);
                    } else {
                        self.push_match(s.len as usize, s.dist as usize);
                    }
                    pos += s.len as usize;
                }
                i = block_end;
                self.flush(w, pos, pos == n);
            }
            start = end;
        }
    }

    /// Enters every position of `start..end` in the hash chains, and finds
    /// each one's matches (within the chunk).
    fn find(&mut self, m: &mut Matches, start: usize, end: usize) {
        m.starts.clear();
        m.list.clear();
        let data = self.data;
        // Positions inside a long match get no search of their own.
        let mut skip_to = start;
        for pos in start..end {
            let cands = self.insert(pos);
            m.starts.push(m.list.len() as u32);
            let max_len = (end - pos).min(MAX_MATCH);
            if pos < skip_to || max_len < MIN_MATCH {
                continue;
            }
            let first = m.list.len();
            self.chain_matches(pos, cands.chain, max_len, &mut m.list);
            // The nearest three-byte match, if nearer than the chain's
            // first (which, at least four long, also serves for three).
            let c = cands.three as usize;
            if cands.three != NONE
                && c < pos
                && pos - c <= WINDOW
                && data[c..c + MIN_MATCH] == data[pos..pos + MIN_MATCH]
            {
                let d = (pos - c) as u16;
                if m.list.get(first).is_none_or(|&(_, d0)| d < d0) {
                    m.list.insert(first, (MIN_MATCH as u16, d));
                }
            }
            if let Some(&(len, _)) = m.list.last().filter(|_| m.list.len() > first)
                && len as usize >= LONG
            {
                skip_to = pos + len as usize;
            }
        }
        m.starts.push(m.list.len() as u32);
    }

    /// Appends the matches for `pos` along its hash chain from `cand`, up
    /// to `max_len` long: each longer than the one before, and so further
    /// back.
    fn chain_matches(&self, pos: usize, mut cand: u32, max_len: usize, out: &mut Vec<(u16, u16)>) {
        let data = self.data;
        let mut best = HASH_LEN - 1;
        if max_len <= best || pos + HASH_LEN > data.len() {
            return;
        }
        let first = load32(data, pos);
        let mut tail = load32(data, pos + best - 3);
        // As in `chain_match`: links from `limit` on are their own.
        let limit = (pos + 2).saturating_sub(WINDOW);
        let mut chain = CHAIN;
        while cand != NONE && chain > 0 {
            let c = cand as usize;
            if c < limit {
                break;
            }
            if load32(data, c + best - 3) == tail && load32(data, c) == first {
                let len = match_len(data, c, pos, max_len);
                if len > best {
                    best = len;
                    out.push((len as u16, (pos - c) as u16));
                    if len == max_len {
                        break;
                    }
                    tail = load32(data, pos + best - 3);
                }
            }
            cand = self.prev[c % WINDOW];
            chain -= 1;
        }
    }

    /// The cheapest path through `start..end` found in `PASSES` rounds
    /// from each of two starts: a greedy path (the longest match wherever
    /// there is one), and literals alone. Prices learned from one start
    /// tend to keep its kind of path: from the greedy one, matches make
    /// literals look dear; where literals are cheap to code (filtered
    /// image rows, say), the start from literals finds that out.
    fn parse(&self, m: &Matches, start: usize, end: usize) -> Vec<Step> {
        let data = &self.data[start..end];
        let len = end - start;
        let mut greedy = Vec::new();
        let mut pos = 0;
        while pos < len {
            let ms = &m.list[m.starts[pos] as usize..m.starts[pos + 1] as usize];
            let (l, d) = ms.last().copied().unwrap_or((1, 0));
            greedy.push(Step { len: l, dist: d });
            pos += l as usize;
        }
        let literals = vec![Step { len: 1, dist: 0 }; len];
        let mut best: Option<(u64, Vec<Step>)> = None;
        let mut cost = vec![u32::MAX; len + 1];
        let mut came = vec![Step { len: 0, dist: 0 }; len + 1];
        for first in [greedy, literals] {
            let (mut lit, mut dist, bits) = frequencies(data, &first);
            if best.as_ref().is_none_or(|(b, _)| bits < *b) {
                best = Some((bits, first));
            }
            for _ in 0..PASSES {
                let path = shortest(data, m, &Prices::new(&lit, &dist), &mut cost, &mut came);
                let bits;
                (lit, dist, bits) = frequencies(data, &path);
                if best.as_ref().is_none_or(|(b, _)| bits < *b) {
                    best = Some((bits, path));
                }
            }
        }
        best.map(|(_, path)| path).unwrap_or_default()
    }
}

/// The cheapest path through `data` (a chunk, whose matches are `m`)
/// under `prices`. `cost` and `came` are room for `data.len() + 1` each.
fn shortest(
    data: &[u8],
    m: &Matches,
    prices: &Prices,
    cost: &mut [u32],
    came: &mut [Step],
) -> Vec<Step> {
    let len = data.len();
    cost.fill(u32::MAX);
    cost[0] = 0;
    for i in 0..len {
        let here = cost[i];
        if here == u32::MAX {
            continue;
        }
        let c = here + prices.lit[data[i] as usize];
        if c < cost[i + 1] {
            cost[i + 1] = c;
            came[i + 1] = Step { len: 1, dist: 0 };
        }
        // Lengths up to each match's use its distance: the nearest one
        // that long.
        let mut l = MIN_MATCH;
        for &(ml, d) in &m.list[m.starts[i] as usize..m.starts[i + 1] as usize] {
            let dc = here + prices.dist[dist_code(d as usize)];
            while l <= ml as usize {
                let c = dc + prices.len[l];
                if c < cost[i + l] {
                    cost[i + l] = c;
                    came[i + l] = Step {
                        len: l as u16,
                        dist: d,
                    };
                }
                l += 1;
            }
        }
    }
    let mut path = Vec::new();
    let mut at = len;
    while at > 0 {
        let s = came[at];
        path.push(s);
        at -= s.len as usize;
    }
    path.reverse();
    path
}

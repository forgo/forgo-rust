//! Compression to raw DEFLATE streams (RFC 1951).

mod optimal;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use crate::huffman::{self, MAX_BITS};
use crate::tables::{
    CL_ORDER, CL_SYMBOLS, DIST_BASE, DIST_EXTRA, DIST_SYMBOLS, END_OF_BLOCK, FIXED_DIST_LENGTHS,
    LEN_BASE, LEN_CODE, LEN_EXTRA, LIT_SYMBOLS, MAX_MATCH, MIN_MATCH, WINDOW, dist_code,
    fixed_lit_lengths,
};

/// How hard to compress: 0 stores the data as is, 1 is fastest, 9 is
/// zlib's smallest, and 10 ([`Level::OPTIMAL`]) is smaller still, far more
/// slowly. Levels 0 to 9 follow zlib's.
///
/// ```
/// use forgo_lib_deflate::Level;
///
/// assert_eq!(Level::new(6), Some(Level::DEFAULT));
/// assert_eq!(Level::new(10), Some(Level::OPTIMAL));
/// assert_eq!(Level::new(11), None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Level(u8);

impl Level {
    /// Level 0: stored blocks, no compression.
    pub const NONE: Level = Level(0);
    /// Level 1: the fastest.
    pub const FASTEST: Level = Level(1);
    /// Level 6: zlib's default balance.
    pub const DEFAULT: Level = Level(6);
    /// Level 9: zlib's smallest output.
    pub const BEST: Level = Level(9);
    /// Level 10: the smallest output, from optimal parsing (after zopfli):
    /// a few percent smaller than level 9, and tens of times slower.
    pub const OPTIMAL: Level = Level(10);

    /// Level `n`, if it's 0 to 10.
    pub const fn new(n: u8) -> Option<Level> {
        if n <= 10 { Some(Level(n)) } else { None }
    }

    /// The level's number.
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Default for Level {
    fn default() -> Level {
        Level::DEFAULT
    }
}

/// The match finder's settings for a level (zlib's `configuration_table`).
struct Config {
    /// Lazy levels: a match this long already cuts the next search to a
    /// quarter of the chain.
    good: usize,
    /// Lazy levels: the longest match that's still worth checking whether
    /// the next position has a longer one. Greedy levels: the longest
    /// match whose positions are all entered in the hash chains.
    lazy: usize,
    /// A match this long ends the search.
    nice: usize,
    /// The most chain links to follow.
    chain: usize,
    lazy_matching: bool,
}

const fn config(level: u8) -> Config {
    let (good, lazy, nice, chain, lazy_matching) = match level {
        1 => (4, 4, 8, 4, false),
        2 => (4, 5, 16, 8, false),
        3 => (4, 6, 32, 32, false),
        4 => (4, 4, 16, 16, true),
        5 => (8, 16, 32, 32, true),
        6 => (8, 16, 128, 128, true),
        7 => (8, 32, 128, 256, true),
        8 => (32, 128, 258, 1024, true),
        _ => (32, 258, 258, 4096, true),
    };
    Config {
        good,
        lazy,
        nice,
        chain,
        lazy_matching,
    }
}

/// Symbols per block before it's written.
const BLOCK_SYMBOLS: usize = 1 << 14;
/// A three-byte match further back than this costs more than its literals
/// (zlib's `TOO_FAR`).
const TOO_FAR: usize = 4096;

/// Positions are hashed by their next four bytes: a three-byte match is
/// rarely worth its bits, and chains of four-byte hashes hold far fewer
/// candidates that can't match.
const HASH_LEN: usize = 4;
const HASH_BITS: u32 = 16;
/// Three-byte matches come from a table of the latest position for each
/// hash of three bytes, with no chain: only near ones are worth having.
const HASH3_BITS: u32 = 15;
/// Levels 1 to 3: the table's `1 << FAST_BITS` buckets.
const FAST_BITS: u32 = 15;
/// Levels 1 to 3 enter at most this many of a match's positions in its table.
const FAST_ENTER: usize = 16;
const NONE: u32 = u32::MAX;

/// Writes bits least significant first.
pub(crate) struct BitWriter<'a> {
    out: &'a mut Vec<u8>,
    buf: u64,
    count: u32,
}

impl<'a> BitWriter<'a> {
    fn new(out: &'a mut Vec<u8>) -> BitWriter<'a> {
        BitWriter {
            out,
            buf: 0,
            count: 0,
        }
    }

    /// Writes the low `n` bits of `bits` (at most 32 at a time: fewer than
    /// 32 are held between calls).
    #[inline]
    fn put(&mut self, bits: u32, n: u32) {
        self.buf |= (bits as u64) << self.count;
        self.count += n;
        if self.count >= 32 {
            self.out.extend_from_slice(&(self.buf as u32).to_le_bytes());
            self.buf >>= 32;
            self.count -= 32;
        }
    }

    /// Pads with zeros to a byte boundary and writes what's held.
    fn align(&mut self) {
        let bytes = self.count.div_ceil(8) as usize;
        self.out.extend_from_slice(&self.buf.to_le_bytes()[..bytes]);
        self.buf = 0;
        self.count = 0;
    }

    /// Bits written so far (those held included).
    fn bit_len(&self) -> usize {
        self.out.len() * 8 + self.count as usize
    }
}

/// Appends the raw DEFLATE stream of `data` to `out`.
pub(crate) fn deflate(data: &[u8], level: Level, out: &mut Vec<u8>) {
    let mut w = BitWriter::new(out);
    if level.0 == 0 || data.is_empty() {
        write_stored(&mut w, data, true);
        w.align();
        return;
    }
    let c = Compressor::new(data, config(level.0));
    if level.0 == 1 {
        c.run_fast::<2>(&mut w);
    } else if level.0 == 2 {
        c.run_fast::<4>(&mut w);
    } else if level.0 == 3 {
        c.run_fast::<8>(&mut w);
    } else if level.0 == 10 {
        c.run_optimal(&mut w);
    } else {
        c.run(&mut w);
    }
    w.align();
}

/// Writes `data` as stored blocks.
fn write_stored(w: &mut BitWriter<'_>, data: &[u8], last: bool) {
    let mut chunks = data.chunks(0xFFFF).peekable();
    if data.is_empty() {
        w.put(last as u32, 3);
        w.align();
        w.out.extend_from_slice(&[0, 0, 0xFF, 0xFF]);
        return;
    }
    while let Some(chunk) = chunks.next() {
        let final_chunk = last && chunks.peek().is_none();
        w.put(final_chunk as u32, 3);
        w.align();
        let len = chunk.len() as u16;
        w.out.extend_from_slice(&len.to_le_bytes());
        w.out.extend_from_slice(&(!len).to_le_bytes());
        w.out.extend_from_slice(chunk);
    }
}

/// Where to look for a position's matches: the position before it in its
/// hash chain, and the latest with the same three bytes' hash.
#[derive(Clone, Copy)]
struct Candidates {
    chain: u32,
    three: u32,
}

/// A match or a literal: a literal is its byte with distance 0.
#[derive(Clone, Copy)]
struct Symbol(u32);

impl Symbol {
    fn literal(b: u8) -> Symbol {
        Symbol(b as u32)
    }
    fn matched(len: usize, dist: usize) -> Symbol {
        Symbol(((dist as u32) << 16) | len as u32)
    }
    fn dist(self) -> usize {
        (self.0 >> 16) as usize
    }
    fn len_or_byte(self) -> usize {
        (self.0 & 0xFFFF) as usize
    }
}

struct Compressor<'a> {
    data: &'a [u8],
    cfg: Config,
    /// For each hash, the latest position with it.
    head: Box<[u32; 1 << HASH_BITS]>,
    /// For each hash of three bytes, the latest position with it.
    head3: Box<[u32; 1 << HASH3_BITS]>,
    /// For each position (modulo the window), the previous one with the
    /// same hash.
    prev: Box<[u32; WINDOW]>,
    symbols: Vec<Symbol>,
    lit_freq: [u32; LIT_SYMBOLS],
    dist_freq: [u32; DIST_SYMBOLS],
    block_start: usize,
    /// The bits each symbol cost in the last block written.
    cost: Costs,
}

/// Bits per symbol, to judge whether a match is worth its bits.
struct Costs {
    lit: [u8; LIT_SYMBOLS],
    dist: [u8; DIST_SYMBOLS],
}

impl Costs {
    /// Before any block: the fixed codes' lengths.
    fn fixed() -> Costs {
        let mut lit = [0; LIT_SYMBOLS];
        lit.copy_from_slice(&fixed_lit_lengths()[..LIT_SYMBOLS]);
        Costs {
            lit,
            dist: [5; DIST_SYMBOLS],
        }
    }

    /// A block's code lengths; symbols it didn't use are taken to be
    /// costly, but not out of reach.
    fn set(&mut self, lit: &[u8], dist: &[u8]) {
        for (c, &l) in self.lit.iter_mut().zip(lit) {
            *c = if l == 0 { 13 } else { l };
        }
        for (c, &l) in self.dist.iter_mut().zip(dist) {
            *c = if l == 0 { 13 } else { l };
        }
    }
}

impl<'a> Compressor<'a> {
    fn new(data: &'a [u8], cfg: Config) -> Compressor<'a> {
        Compressor {
            data,
            cfg,
            head: table(),
            head3: table(),
            prev: table(),
            symbols: Vec::with_capacity(BLOCK_SYMBOLS),
            lit_freq: [0; LIT_SYMBOLS],
            dist_freq: [0; DIST_SYMBOLS],
            block_start: 0,
            cost: Costs::fixed(),
        }
    }

    #[inline]
    fn hash(&self, pos: usize) -> usize {
        (load32(self.data, pos).wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
    }

    /// Enters `pos` in its hash chain and the three-byte table, and gives
    /// the positions before it in each: where to look for its matches.
    #[inline]
    fn insert(&mut self, pos: usize) -> Candidates {
        let data = self.data;
        if pos + HASH_LEN > data.len() {
            return Candidates {
                chain: NONE,
                three: NONE,
            };
        }
        let v = load32(data, pos);
        let h3 = ((v << 8).wrapping_mul(0x9E37_79B1) >> (32 - HASH3_BITS)) as usize;
        let three = self.head3[h3];
        self.head3[h3] = pos as u32;
        let h = self.hash(pos);
        let before = self.head[h];
        self.prev[pos % WINDOW] = before;
        self.head[h] = pos as u32;
        Candidates {
            chain: before,
            three,
        }
    }

    /// The longest match for `pos` worth having, longer than `at_least`:
    /// (length, distance), or length 0.
    fn longest_match(
        &self,
        pos: usize,
        cands: Candidates,
        at_least: usize,
        chain: usize,
    ) -> (usize, usize) {
        let found = self.chain_match(pos, cands.chain, at_least, chain);
        if found.0 > 0 || at_least >= MIN_MATCH {
            return found;
        }
        // A near three-byte match, if it costs fewer bits than its
        // literals.
        let data = self.data;
        let c = cands.three as usize;
        if cands.three == NONE
            || c >= pos
            || pos - c > TOO_FAR
            || pos + MIN_MATCH > data.len()
            || data[c..c + MIN_MATCH] != data[pos..pos + MIN_MATCH]
        {
            return (0, 0);
        }
        let dist = pos - c;
        let dc = dist_code(dist);
        let as_match = self.cost.lit[257 + LEN_CODE[MIN_MATCH] as usize] as u32
            + self.cost.dist[dc] as u32
            + DIST_EXTRA[dc] as u32;
        let as_literals: u32 = data[pos..pos + MIN_MATCH]
            .iter()
            .map(|&b| self.cost.lit[b as usize] as u32)
            .sum();
        if as_match < as_literals {
            (MIN_MATCH, dist)
        } else {
            (0, 0)
        }
    }

    /// The longest match for `pos` along the hash chain from `cand`,
    /// longer than `at_least` (and than 3): (length, distance), or
    /// length 0.
    fn chain_match(
        &self,
        pos: usize,
        mut cand: u32,
        at_least: usize,
        chain: usize,
    ) -> (usize, usize) {
        let data = self.data;
        let max_len = (data.len() - pos).min(MAX_MATCH);
        let mut best = at_least.max(HASH_LEN - 1);
        if max_len <= best {
            return (0, 0);
        }
        let first = load32(data, pos);
        let mut end = load32(data, pos + best - 3);
        let mut best_dist = 0;
        let mut chain = chain;
        // Every candidate is before `pos` and older than the one before it.
        // A position's link is overwritten when the one a window later is
        // entered, and positions up to `pos + 1` are: links of positions
        // from `limit` on are their own.
        let limit = (pos + 2).saturating_sub(WINDOW);
        while cand != NONE && chain > 0 {
            let c = cand as usize;
            if c < limit {
                break;
            }
            if load32(data, c + best - 3) == end && load32(data, c) == first {
                let len = match_len(data, c, pos, max_len);
                if len > best {
                    best = len;
                    best_dist = pos - c;
                    if len >= self.cfg.nice || len == max_len {
                        break;
                    }
                    end = load32(data, pos + best - 3);
                }
            }
            cand = self.prev[c % WINDOW];
            chain -= 1;
        }
        if best_dist == 0 {
            (0, 0)
        } else {
            (best, best_dist)
        }
    }

    fn push_literal(&mut self, b: u8) {
        self.lit_freq[b as usize] += 1;
        self.symbols.push(Symbol::literal(b));
    }

    fn push_match(&mut self, len: usize, dist: usize) {
        self.lit_freq[257 + LEN_CODE[len] as usize] += 1;
        self.dist_freq[dist_code(dist)] += 1;
        self.symbols.push(Symbol::matched(len, dist));
    }

    /// Levels 1 to 3: greedy matching from a hash table whose buckets hold
    /// the latest `WAYS` positions with each four-byte hash, instead of
    /// chains (as libdeflate's fastest level does).
    fn run_fast<const WAYS: usize>(mut self, w: &mut BitWriter<'_>) {
        let data = self.data;
        let n = data.len();
        let mut table = vec![NONE; WAYS << FAST_BITS];
        let bucket = |pos: usize| -> usize {
            ((load32(data, pos).wrapping_mul(0x9E37_79B1) >> (32 - FAST_BITS)) as usize) * WAYS
        };
        // Enters `pos` at the front of its bucket, dropping the oldest.
        let enter = |table: &mut [u32], b: usize, pos: usize| {
            for i in (1..WAYS).rev() {
                table[b + i] = table[b + i - 1];
            }
            table[b] = pos as u32;
        };
        let mut pos = 0;
        while pos < n {
            if self.symbols.len() >= BLOCK_SYMBOLS {
                self.flush(w, pos, false);
            }
            if pos + HASH_LEN > n {
                self.push_literal(data[pos]);
                pos += 1;
                continue;
            }
            let b = bucket(pos);
            let max_len = (n - pos).min(MAX_MATCH);
            let first = load32(data, pos);
            let (mut best, mut best_dist) = (0, 0);
            for &cand in &table[b..b + WAYS] {
                let c = cand as usize;
                if cand == NONE || pos - c > WINDOW {
                    continue;
                }
                if load32(data, c) == first {
                    let len = match_len(data, c, pos, max_len);
                    if len > best {
                        best = len;
                        best_dist = pos - c;
                    }
                }
            }
            enter(&mut table, b, pos);
            if best < HASH_LEN {
                self.push_literal(data[pos]);
                pos += 1;
                continue;
            }
            self.push_match(best, best_dist);
            // Entering the start of a match is enough: later positions in
            // a long one rarely start the next match.
            let end = (pos + best.min(FAST_ENTER)).min(n.saturating_sub(HASH_LEN - 1));
            for p in pos + 1..end {
                enter(&mut table, bucket(p), p);
            }
            pos += best;
        }
        self.flush(w, n, true);
    }

    fn run(mut self, w: &mut BitWriter<'_>) {
        let n = self.data.len();
        let mut pos = 0;
        // A match found at `pos` by the lazy check one step back.
        let mut carried: Option<(usize, usize)> = None;
        while pos < n {
            if self.symbols.len() >= BLOCK_SYMBOLS {
                self.flush(w, pos, false);
            }
            let (len, dist) = match carried.take() {
                Some(m) => m,
                None => {
                    let cand = self.insert(pos);
                    self.longest_match(pos, cand, 0, self.cfg.chain)
                }
            };
            if len < MIN_MATCH {
                self.push_literal(self.data[pos]);
                pos += 1;
                continue;
            }
            if self.cfg.lazy_matching && len < self.cfg.lazy && pos + 1 < n {
                let chain = if len >= self.cfg.good {
                    self.cfg.chain >> 2
                } else {
                    self.cfg.chain
                };
                let cand = self.insert(pos + 1);
                let next = self.longest_match(pos + 1, cand, len, chain);
                if next.0 > len {
                    self.push_literal(self.data[pos]);
                    pos += 1;
                    carried = Some(next);
                    continue;
                }
                self.push_match(len, dist);
                for p in pos + 2..pos + len {
                    self.insert(p);
                }
            } else {
                self.push_match(len, dist);
                if self.cfg.lazy_matching || len <= self.cfg.lazy {
                    for p in pos + 1..pos + len {
                        self.insert(p);
                    }
                }
            }
            pos += len;
        }
        self.flush(w, n, true);
    }

    /// Writes the block of the symbols so far, covering the input up to
    /// `end`, in whichever form is smallest.
    fn flush(&mut self, w: &mut BitWriter<'_>, end: usize, last: bool) {
        self.lit_freq[END_OF_BLOCK] += 1;
        let raw = &self.data[self.block_start..end];

        let lit_dyn = huffman::lengths(&self.lit_freq, MAX_BITS);
        let dist_dyn = huffman::lengths(&self.dist_freq, MAX_BITS);
        let header = DynamicHeader::new(&lit_dyn, &dist_dyn);
        let fixed_lit = fixed_lit_lengths();

        let dyn_bits = 3 + header.bits() + self.data_bits(&lit_dyn, &dist_dyn);
        let fixed_bits = 3 + self.data_bits(&fixed_lit, &FIXED_DIST_LENGTHS);
        let pad = (8 - (w.bit_len() + 3) % 8) % 8;
        let stored_bits = raw.len() * 8 + raw.len().div_ceil(0xFFFF).max(1) * (3 + 32) + pad + 7;

        if stored_bits < dyn_bits.min(fixed_bits) {
            write_stored(w, raw, last);
        } else if fixed_bits <= dyn_bits {
            w.put(last as u32 | (1 << 1), 3);
            self.write_symbols(w, &fixed_lit, &FIXED_DIST_LENGTHS);
        } else {
            w.put(last as u32 | (2 << 1), 3);
            header.write(w);
            self.write_symbols(w, &lit_dyn, &dist_dyn);
        }
        self.cost.set(&lit_dyn, &dist_dyn);

        self.symbols.clear();
        self.lit_freq = [0; LIT_SYMBOLS];
        self.dist_freq = [0; DIST_SYMBOLS];
        self.block_start = end;
    }

    /// The bits of the block's symbols and end-of-block code under these
    /// code lengths.
    fn data_bits(&self, lit: &[u8], dist: &[u8]) -> usize {
        let mut bits = 0;
        for (s, &f) in self.lit_freq.iter().enumerate() {
            let extra = if s > 256 { LEN_EXTRA[s - 257] } else { 0 };
            bits += f as usize * (lit[s] + extra) as usize;
        }
        for (s, &f) in self.dist_freq.iter().enumerate() {
            bits += f as usize * (dist[s] + DIST_EXTRA[s]) as usize;
        }
        bits
    }

    fn write_symbols(&self, w: &mut BitWriter<'_>, lit: &[u8], dist: &[u8]) {
        let lit_codes = huffman::codes(lit);
        let dist_codes = huffman::codes(dist);
        // Each length's code and extra bits, as one write: (bits, count).
        let mut lengths = [(0u32, 0u32); MAX_MATCH + 1];
        for (len, entry) in lengths.iter_mut().enumerate().skip(MIN_MATCH) {
            let lc = LEN_CODE[len] as usize;
            let n = lit[257 + lc] as u32;
            let extra = (len - LEN_BASE[lc] as usize) as u32;
            *entry = (
                lit_codes[257 + lc] as u32 | (extra << n),
                n + LEN_EXTRA[lc] as u32,
            );
        }
        for &s in &self.symbols {
            let d = s.dist();
            if d == 0 {
                let b = s.len_or_byte();
                w.put(lit_codes[b] as u32, lit[b] as u32);
            } else {
                let (bits, n) = lengths[s.len_or_byte()];
                w.put(bits, n);
                // At most 15 bits of code and 13 extra.
                let dc = dist_code(d);
                let n = dist[dc] as u32;
                let extra = (d - DIST_BASE[dc] as usize) as u32;
                w.put(
                    dist_codes[dc] as u32 | (extra << n),
                    n + DIST_EXTRA[dc] as u32,
                );
            }
        }
        w.put(lit_codes[END_OF_BLOCK] as u32, lit[END_OF_BLOCK] as u32);
    }
}

/// A table of `N` entries, none of them a position.
fn table<const N: usize>() -> Box<[u32; N]> {
    vec![NONE; N]
        .into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| unreachable!())
}

/// The four bytes at `i`, little-endian.
#[inline]
fn load32(data: &[u8], i: usize) -> u32 {
    let b = &data[i..i + 4];
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// The length of the match between `data[a..]` and `data[b..]`, `a < b`,
/// up to `max`.
#[inline]
fn match_len(data: &[u8], a: usize, b: usize, max: usize) -> usize {
    let mut len = 0;
    while len + 8 <= max {
        let x = u64::from_le_bytes(data[a + len..a + len + 8].try_into().unwrap_or([0; 8]));
        let y = u64::from_le_bytes(data[b + len..b + len + 8].try_into().unwrap_or([0; 8]));
        let diff = x ^ y;
        if diff != 0 {
            return len + (diff.trailing_zeros() / 8) as usize;
        }
        len += 8;
    }
    while len < max && data[a + len] == data[b + len] {
        len += 1;
    }
    len
}

/// A dynamic block's header: its code lengths, run-length coded, under
/// the code-length code (RFC 1951 §3.2.7).
struct DynamicHeader {
    hlit: usize,
    hdist: usize,
    hclen: usize,
    cl_lengths: Vec<u8>,
    /// (code-length symbol, its extra bits' value).
    runs: Vec<(u8, u8)>,
}

impl DynamicHeader {
    fn new(lit: &[u8], dist: &[u8]) -> DynamicHeader {
        let hlit = lit
            .iter()
            .rposition(|&l| l != 0)
            .map_or(0, |i| i + 1)
            .max(257);
        let hdist = dist
            .iter()
            .rposition(|&l| l != 0)
            .map_or(0, |i| i + 1)
            .max(1);
        let mut all = Vec::with_capacity(hlit + hdist);
        all.extend_from_slice(&lit[..hlit]);
        all.extend_from_slice(&dist[..hdist]);
        let runs = run_lengths(&all);
        let mut freq = [0u32; CL_SYMBOLS];
        for &(s, _) in &runs {
            freq[s as usize] += 1;
        }
        let cl_lengths = huffman::lengths(&freq, 7);
        let hclen = CL_ORDER
            .iter()
            .rposition(|&s| cl_lengths[s] != 0)
            .map_or(0, |i| i + 1)
            .max(4);
        DynamicHeader {
            hlit,
            hdist,
            hclen,
            cl_lengths,
            runs,
        }
    }

    fn bits(&self) -> usize {
        let mut bits = 5 + 5 + 4 + 3 * self.hclen;
        for &(s, _) in &self.runs {
            bits += self.cl_lengths[s as usize] as usize + extra_bits(s) as usize;
        }
        bits
    }

    fn write(&self, w: &mut BitWriter<'_>) {
        w.put((self.hlit - 257) as u32, 5);
        w.put((self.hdist - 1) as u32, 5);
        w.put((self.hclen - 4) as u32, 4);
        for &s in &CL_ORDER[..self.hclen] {
            w.put(self.cl_lengths[s] as u32, 3);
        }
        let codes = huffman::codes(&self.cl_lengths);
        for &(s, extra) in &self.runs {
            w.put(codes[s as usize] as u32, self.cl_lengths[s as usize] as u32);
            w.put(extra as u32, extra_bits(s));
        }
    }
}

fn extra_bits(cl_symbol: u8) -> u32 {
    match cl_symbol {
        16 => 2,
        17 => 3,
        18 => 7,
        _ => 0,
    }
}

/// Code lengths as code-length symbols: 16 repeats the previous length
/// 3–6 times, 17 and 18 give 3–10 and 11–138 zeros.
fn run_lengths(lengths: &[u8]) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lengths.len() {
        let v = lengths[i];
        let mut run = 1;
        while i + run < lengths.len() && lengths[i + run] == v {
            run += 1;
        }
        i += run;
        if v == 0 {
            let mut r = run;
            while r >= 11 {
                let k = r.min(138);
                out.push((18, (k - 11) as u8));
                r -= k;
            }
            if r >= 3 {
                out.push((17, (r - 3) as u8));
                r = 0;
            }
            out.extend(core::iter::repeat_n((0, 0), r));
        } else {
            out.push((v, 0));
            let mut r = run - 1;
            while r >= 3 {
                let k = r.min(6);
                out.push((16, (k - 3) as u8));
                r -= k;
            }
            out.extend(core::iter::repeat_n((v, 0), r));
        }
    }
    out
}

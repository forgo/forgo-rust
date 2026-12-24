//! Compression to raw DEFLATE streams (RFC 1951).

use alloc::vec;
use alloc::vec::Vec;

use crate::huffman::{self, MAX_BITS};
use crate::tables::{
    CL_ORDER, CL_SYMBOLS, DIST_BASE, DIST_EXTRA, DIST_SYMBOLS, END_OF_BLOCK, FIXED_DIST_LENGTHS,
    LEN_BASE, LEN_CODE, LEN_EXTRA, LIT_SYMBOLS, MAX_MATCH, MIN_MATCH, WINDOW, dist_code,
    fixed_lit_lengths,
};

/// How hard to compress: 0 stores the data as is, 1 is fastest, 9 makes
/// the smallest output. The levels follow zlib's.
///
/// ```
/// use forgo_lib_deflate::Level;
///
/// assert_eq!(Level::new(6), Some(Level::DEFAULT));
/// assert_eq!(Level::new(10), None);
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
    /// Level 9: the smallest output.
    pub const BEST: Level = Level(9);

    /// Level `n`, if it's 0 to 9.
    pub const fn new(n: u8) -> Option<Level> {
        if n <= 9 { Some(Level(n)) } else { None }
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
/// A match of the shortest length this far back costs more than its
/// literals (zlib's `TOO_FAR`).
const TOO_FAR: usize = 4096;

const HASH_BITS: u32 = 15;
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

    /// Writes the low `n` bits of `bits` (at most 16 at a time).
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
    Compressor::new(data, config(level.0)).run(&mut w);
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
    head: Vec<u32>,
    /// For each position (modulo the window), the previous one with the
    /// same hash.
    prev: Vec<u32>,
    symbols: Vec<Symbol>,
    lit_freq: [u32; LIT_SYMBOLS],
    dist_freq: [u32; DIST_SYMBOLS],
    block_start: usize,
}

impl<'a> Compressor<'a> {
    fn new(data: &'a [u8], cfg: Config) -> Compressor<'a> {
        Compressor {
            data,
            cfg,
            head: vec![NONE; 1 << HASH_BITS],
            prev: vec![NONE; WINDOW],
            symbols: Vec::with_capacity(BLOCK_SYMBOLS),
            lit_freq: [0; LIT_SYMBOLS],
            dist_freq: [0; DIST_SYMBOLS],
            block_start: 0,
        }
    }

    #[inline]
    fn hash(&self, pos: usize) -> usize {
        let d = self.data;
        let v = (d[pos] as u32) | ((d[pos + 1] as u32) << 8) | ((d[pos + 2] as u32) << 16);
        (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
    }

    /// Enters `pos` in its hash chain, and gives the position before it in
    /// the chain.
    #[inline]
    fn insert(&mut self, pos: usize) -> u32 {
        if pos + MIN_MATCH > self.data.len() {
            return NONE;
        }
        let h = self.hash(pos);
        let before = self.head[h];
        self.prev[pos % WINDOW] = before;
        self.head[h] = pos as u32;
        before
    }

    /// The longest match for `pos` along the chain from `cand`, longer
    /// than `at_least`: (length, distance), or length 0.
    fn longest_match(
        &self,
        pos: usize,
        mut cand: u32,
        at_least: usize,
        chain: usize,
    ) -> (usize, usize) {
        let data = self.data;
        let max_len = (data.len() - pos).min(MAX_MATCH);
        if max_len < MIN_MATCH {
            return (0, 0);
        }
        let mut best = at_least.max(MIN_MATCH - 1);
        let mut best_dist = 0;
        let mut chain = chain;
        while cand != NONE && chain > 0 {
            let c = cand as usize;
            if c >= pos || pos - c > WINDOW {
                break;
            }
            if best < max_len && data[c + best] == data[pos + best] && data[c] == data[pos] {
                let len = match_len(data, c, pos, max_len);
                if len > best {
                    best = len;
                    best_dist = pos - c;
                    if len >= self.cfg.nice || len == max_len {
                        break;
                    }
                }
            }
            let next = self.prev[c % WINDOW];
            if next != NONE && next as usize >= c {
                break;
            }
            cand = next;
            chain -= 1;
        }
        if best_dist == 0 || (best == MIN_MATCH && best_dist > TOO_FAR) {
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
        for &s in &self.symbols {
            let d = s.dist();
            if d == 0 {
                let b = s.len_or_byte();
                w.put(lit_codes[b] as u32, lit[b] as u32);
            } else {
                let len = s.len_or_byte();
                let lc = LEN_CODE[len] as usize;
                w.put(lit_codes[257 + lc] as u32, lit[257 + lc] as u32);
                w.put((len - LEN_BASE[lc] as usize) as u32, LEN_EXTRA[lc] as u32);
                let dc = dist_code(d);
                w.put(dist_codes[dc] as u32, dist[dc] as u32);
                w.put((d - DIST_BASE[dc] as usize) as u32, DIST_EXTRA[dc] as u32);
            }
        }
        w.put(lit_codes[END_OF_BLOCK] as u32, lit[END_OF_BLOCK] as u32);
    }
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

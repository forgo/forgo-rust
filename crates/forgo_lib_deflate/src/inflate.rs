//! Decompression of raw DEFLATE streams (RFC 1951).

use alloc::vec::Vec;

use crate::error::{Error, ErrorKind};
use crate::huffman::{Decoder, Kind};
use crate::tables::{
    CL_ORDER, CL_SYMBOLS, DIST_BASE, DIST_EXTRA, END_OF_BLOCK, FIXED_DIST_LENGTHS, LEN_BASE,
    LEN_EXTRA, fixed_lit_lengths,
};

/// Limits on decompression, against inputs made to expand without end
/// ("decompression bombs").
///
/// ```
/// use forgo_lib_deflate::{ErrorKind, Level, Limits, decompress_with};
///
/// let packed = forgo_lib_deflate::compress(&[0u8; 100_000], Level::DEFAULT);
/// let err = decompress_with(&packed, Limits::new().max_output(1000)).unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::OutputLimit);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    max_output: usize,
    expected: usize,
}

impl Limits {
    /// No limits.
    pub const fn new() -> Limits {
        Limits {
            max_output: usize::MAX,
            expected: 0,
        }
    }

    /// At most `bytes` of output: more is [`ErrorKind::OutputLimit`].
    pub const fn max_output(self, bytes: usize) -> Limits {
        Limits {
            max_output: bytes,
            ..self
        }
    }

    /// The output is expected to be `bytes` long (a PNG decoder, say,
    /// knows its image's size): room for it is made at once, instead of
    /// growing the output as it's written. A wrong guess costs only time
    /// and memory, and no more than [`max_output`](Limits::max_output) is
    /// ever made room for.
    ///
    /// ```
    /// use forgo_lib_deflate::{Level, Limits, decompress_with};
    ///
    /// let data = vec![7u8; 50_000];
    /// let packed = forgo_lib_deflate::compress(&data, Level::DEFAULT);
    /// let out = decompress_with(&packed, Limits::new().expect_output(data.len())).unwrap();
    /// assert_eq!(out.data, data);
    /// ```
    pub const fn expect_output(self, bytes: usize) -> Limits {
        Limits {
            expected: bytes,
            ..self
        }
    }

    /// The most output allowed.
    pub const fn output(&self) -> usize {
        self.max_output
    }
}

impl Default for Limits {
    fn default() -> Limits {
        Limits::new()
    }
}

/// Decompressed data, and how much of the input its stream took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decompressed {
    /// The data.
    pub data: Vec<u8>,
    /// The bytes of input the stream took (its trailer included, for zlib
    /// and gzip). Any after it were not read.
    pub consumed: usize,
}

/// Reads bits from a byte slice, least significant bit first.
///
/// Past the end of the input it reads zeros, which it counts as `pad`; a
/// read that would take any of them is [`ErrorKind::UnexpectedEnd`]. This
/// lets the decoder look ahead by a longest code near the end of the
/// input.
pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    /// The next byte to load.
    pos: usize,
    /// Loaded bits, the next one lowest. Bits above `count` can hold the
    /// bytes after them (the fast refill loads eight at a time), which the
    /// next refill puts there again.
    buf: u64,
    count: u32,
    /// How many of the top `count` bits are padding past the input.
    pad: u32,
}

impl<'a> BitReader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> BitReader<'a> {
        BitReader {
            data,
            pos: 0,
            buf: 0,
            count: 0,
            pad: 0,
        }
    }

    /// Loads bits until at least 56 are held.
    #[inline]
    fn refill(&mut self) {
        if self.count >= 56 {
            return;
        }
        if let Some(bytes) = self.data.get(self.pos..self.pos + 8) {
            let v = u64::from_le_bytes(bytes.try_into().unwrap_or([0; 8]));
            self.buf |= v << self.count;
            let take = (63 - self.count) >> 3;
            self.pos += take as usize;
            self.count += take * 8;
        } else {
            while self.count <= 56 {
                if let Some(&b) = self.data.get(self.pos) {
                    self.buf |= (b as u64) << self.count;
                    self.pos += 1;
                } else {
                    self.pad += 8;
                }
                self.count += 8;
            }
        }
    }

    fn error(&self, kind: ErrorKind) -> Error {
        Error::new(kind, self.consumed())
    }

    /// Drops `n` bits.
    #[inline]
    fn consume(&mut self, n: u32) -> Result<(), Error> {
        if n + self.pad > self.count {
            return Err(self.error(ErrorKind::UnexpectedEnd));
        }
        self.buf >>= n;
        self.count -= n;
        Ok(())
    }

    /// The next `n` bits (at most 32) as a number.
    #[inline]
    pub(crate) fn bits(&mut self, n: u32) -> Result<u32, Error> {
        if self.count < n + self.pad || self.count < 32 {
            self.refill();
        }
        let v = (self.buf & ((1u64 << n) - 1)) as u32;
        self.consume(n)?;
        Ok(v)
    }

    /// The payload of the next symbol of `table`'s code.
    #[inline]
    fn decode(&mut self, table: &Decoder) -> Result<u32, Error> {
        if self.count < 32 {
            self.refill();
        }
        let e = table.lookup(self.buf);
        let len = e & 0xFF;
        if len == 0 {
            return Err(self.error(ErrorKind::InvalidCode));
        }
        self.consume(len)?;
        Ok(e >> 8)
    }

    /// Skips to the next byte boundary and hands back what's loaded, so
    /// that bytes can be read directly.
    fn align(&mut self) -> Result<(), Error> {
        self.consume(self.count % 8)?;
        let real = (self.count - self.pad) / 8;
        self.pos -= real as usize;
        self.buf = 0;
        self.count = 0;
        self.pad = 0;
        Ok(())
    }

    /// The next `n` bytes, read directly; the reader must be aligned.
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let data: &'a [u8] = self.data;
        let out = data
            .get(self.pos..self.pos + n)
            .ok_or(Error::new(ErrorKind::UnexpectedEnd, data.len()))?;
        self.pos += n;
        Ok(out)
    }

    /// The bytes read so far, a partly read byte included.
    pub(crate) fn consumed(&self) -> usize {
        self.pos - ((self.count.saturating_sub(self.pad)) / 8) as usize
    }
}

/// Decompresses a raw DEFLATE stream. Bytes after the stream's final block
/// are left unread; [`Decompressed::consumed`] counts the ones it took.
pub(crate) fn inflate(input: &[u8], limits: Limits, out: &mut Vec<u8>) -> Result<usize, Error> {
    // `out[..pos]` is the output; the rest is room, kept from block to
    // block so that it's zeroed once.
    let mut pos = out.len();
    // The expected output is the whole of it (earlier gzip members
    // included), with room for the fast loop past its end.
    let room = limits.expected.min(limits.max_output).saturating_add(SLACK);
    if limits.expected > 0 && out.len() < room {
        out.resize(room, 0);
    }
    let result = blocks(input, limits, out, &mut pos);
    out.truncate(pos);
    result
}

fn blocks(
    input: &[u8],
    limits: Limits,
    out: &mut Vec<u8>,
    pos: &mut usize,
) -> Result<usize, Error> {
    let mut r = BitReader::new(input);
    let mut fixed: Option<(Decoder, Decoder)> = None;
    loop {
        let header = r.bits(3)?;
        let last = header & 1 != 0;
        match header >> 1 {
            0 => stored(&mut r, limits, out, pos)?,
            1 => {
                if fixed.is_none() {
                    let lit = Decoder::new(&fixed_lit_lengths(), Kind::Data, lit_payload);
                    let dist = Decoder::new(&FIXED_DIST_LENGTHS, Kind::Data, dist_payload);
                    if let (Ok(l), Ok(d)) = (lit, dist) {
                        fixed = Some((l, d));
                    }
                }
                let Some((lit, dist)) = fixed.as_ref() else {
                    return Err(r.error(ErrorKind::InvalidCodeLengths));
                };
                codes(&mut r, lit, dist, limits, out, pos)?;
            }
            2 => {
                let (lit, dist) = dynamic_tables(&mut r)?;
                codes(&mut r, &lit, &dist, limits, out, pos)?;
            }
            _ => return Err(r.error(ErrorKind::InvalidBlockType)),
        }
        if last {
            return Ok(r.consumed());
        }
    }
}

fn stored(
    r: &mut BitReader<'_>,
    limits: Limits,
    out: &mut Vec<u8>,
    pos: &mut usize,
) -> Result<(), Error> {
    r.align()?;
    let at = r.consumed();
    let header = r.bytes(4)?;
    let len = u16::from_le_bytes([header[0], header[1]]);
    let nlen = u16::from_le_bytes([header[2], header[3]]);
    if len != !nlen {
        return Err(Error::new(ErrorKind::StoredLengthMismatch, at));
    }
    let len = len as usize;
    if *pos + len > limits.max_output {
        return Err(Error::new(ErrorKind::OutputLimit, at));
    }
    let bytes = r.bytes(len)?;
    grow(out, *pos + len, limits);
    out[*pos..*pos + len].copy_from_slice(bytes);
    *pos += len;
    Ok(())
}

/// Reads a dynamic block's code lengths (RFC 1951 §3.2.7).
fn dynamic_tables(r: &mut BitReader<'_>) -> Result<(Decoder, Decoder), Error> {
    let hlit = r.bits(5)? as usize + 257;
    let hdist = r.bits(5)? as usize + 1;
    let hclen = r.bits(4)? as usize + 4;
    // HLIT can declare 286 or 287 codes, and HDIST 31 or 32: their
    // symbols are reserved, but zlib accepts lengths for them (and fails
    // only if one is decoded), and so does this.
    let mut cl = [0u8; CL_SYMBOLS];
    for &i in &CL_ORDER[..hclen] {
        cl[i] = r.bits(3)? as u8;
    }
    let cl_table = Decoder::new(&cl, Kind::CodeLengths, |s| s as u32)
        .map_err(|_| r.error(ErrorKind::InvalidCodeLengths))?;

    let mut lengths = [0u8; 288 + 32];
    let total = hlit + hdist;
    let mut i = 0;
    while i < total {
        let sym = r.decode(&cl_table)? as usize;
        let (value, repeat) = match sym {
            0..=15 => (sym as u8, 1),
            16 => {
                if i == 0 {
                    return Err(r.error(ErrorKind::InvalidCodeLengths));
                }
                (lengths[i - 1], 3 + r.bits(2)? as usize)
            }
            17 => (0, 3 + r.bits(3)? as usize),
            _ => (0, 11 + r.bits(7)? as usize),
        };
        if i + repeat > total {
            return Err(r.error(ErrorKind::InvalidCodeLengths));
        }
        lengths[i..i + repeat].fill(value);
        i += repeat;
    }
    let (lit, dist) = lengths[..total].split_at(hlit);
    if lit[END_OF_BLOCK] == 0 {
        return Err(r.error(ErrorKind::InvalidCodeLengths));
    }
    let lit = Decoder::new(lit, Kind::Data, lit_payload)
        .map_err(|_| r.error(ErrorKind::InvalidCodeLengths))?;
    let dist = Decoder::new(dist, Kind::Data, dist_payload)
        .map_err(|_| r.error(ErrorKind::InvalidCodeLengths))?;
    Ok((lit, dist))
}

// What the literal/length and distance tables store for each symbol: its
// kind (2 bits), then for a length or distance its extra bits (4 bits) and
// its base (from bit 6), so that the loops need no other tables.
const LITERAL: u32 = 0;
const END: u32 = 1;
const MATCH: u32 = 2;
const RESERVED: u32 = 3;

fn lit_payload(sym: usize) -> u32 {
    match sym {
        0..=255 => (sym as u32) << 2 | LITERAL,
        256 => END,
        257..=285 => {
            let i = sym - 257;
            (LEN_BASE[i] as u32) << 6 | (LEN_EXTRA[i] as u32) << 2 | MATCH
        }
        _ => RESERVED,
    }
}

fn dist_payload(sym: usize) -> u32 {
    match sym {
        0..=29 => (DIST_BASE[sym] as u32) << 6 | (DIST_EXTRA[sym] as u32) << 2 | MATCH,
        _ => RESERVED,
    }
}

/// A match's base and extra bits from its payload.
#[inline(always)]
fn base_extra(payload: u32) -> (usize, u32) {
    ((payload >> 6) as usize, (payload >> 2) & 0xF)
}

/// Output room kept ahead of the write position by the fast loop: a
/// longest match, and the up to 15 bytes its 16-byte copies write past it.
const SLACK: usize = 258 + 16;

/// Decodes a block's literals and matches, through its end-of-block code.
///
/// While at least 8 bytes of input are left, a fast loop takes each symbol
/// with one refill of the bit buffer (56 bits or more: a length code, its
/// extra bits, a distance code and its extra bits take at most 48), and
/// writes into output sized ahead of it. Near the end of the input the
/// careful loop, which checks every read, finishes the block.
fn codes(
    r: &mut BitReader<'_>,
    lit: &Decoder,
    dist: &Decoder,
    limits: Limits,
    out: &mut Vec<u8>,
    pos: &mut usize,
) -> Result<(), Error> {
    if fast(r, lit, dist, limits, out, pos)? {
        Ok(())
    } else {
        careful(r, lit, dist, limits, out, pos)
    }
}

/// Makes `out` at least `need` long, growing it by doubling (but not far
/// past the output limit).
#[inline]
fn grow(out: &mut Vec<u8>, need: usize, limits: Limits) {
    if out.len() < need {
        let want = (out.len() * 2).max(need).max(4096);
        let cap = limits.max_output.saturating_add(SLACK).max(need);
        out.resize(want.min(cap), 0);
    }
}

/// Where the fast loop must check its output: `SLACK` before the end of
/// the room, or at the output limit.
#[inline]
fn room_end(out: &[u8], max: usize) -> usize {
    out.len().saturating_sub(SLACK).min(max)
}

/// The fast loop: `Ok(true)` at the end of the block, `Ok(false)` when the
/// input left is too short for it, or the output has reached its limit. `out[..*pos]` is the output; the rest
/// is room.
fn fast(
    r: &mut BitReader<'_>,
    lit: &Decoder,
    dist: &Decoder,
    limits: Limits,
    out: &mut Vec<u8>,
    pos: &mut usize,
) -> Result<bool, Error> {
    let max = limits.max_output;
    let mut p = *pos;
    // Below `room`, a longest match fits in the output's room, and is
    // within the limit: one compare a symbol checks both.
    let mut room = room_end(out, max);
    // The reader's state and the output, held here (in registers) until
    // the loop ends.
    let data = r.data;
    let (mut buf, mut count, mut at) = (r.buf, r.count, r.pos);
    let mut o: &mut [u8] = out;
    // A refill reads the 8 bytes at `at`: from `last` on, the last ones.
    let Some(last) = data.len().checked_sub(8) else {
        return Ok(false);
    };
    let result: Result<bool, ErrorKind> = loop {
        if at > last {
            break Ok(false);
        }
        let mut word = [0u8; 8];
        word.copy_from_slice(&data[at..at + 8]);
        if p >= room {
            if p >= max {
                // At the limit, only the end of the block may follow: the
                // careful loop checks each symbol against it.
                break Ok(false);
            }
            grow(out, p + SLACK, limits);
            room = room_end(out, max);
            o = out;
        }
        // Refill to at least 56 bits, without a branch: load 8 bytes, and
        // keep the whole ones that fit (the rest are loaded again next).
        buf |= u64::from_le_bytes(word) << count;
        let take = (63 - count) >> 3;
        at += take as usize;
        count += take * 8;
        let e = lit.lookup(buf);
        let len = e & 0xFF;
        if len == 0 {
            break Err(ErrorKind::InvalidCode);
        }
        buf >>= len;
        count -= len;
        let payload = e >> 8;
        match payload & 3 {
            LITERAL => {
                o[p] = (payload >> 2) as u8;
                p += 1;
                // Two more literals, if they're next: at least 41 bits
                // were left, enough for two codes. `p` stays below `room`
                // plus 2, within the room, but may pass the limit.
                let e = lit.lookup(buf);
                let len = e & 0xFF;
                if len != 0 && (e >> 8) & 3 == LITERAL && p < max {
                    buf >>= len;
                    count -= len;
                    o[p] = (e >> 10) as u8;
                    p += 1;
                    let e = lit.lookup(buf);
                    let len = e & 0xFF;
                    if len != 0 && (e >> 8) & 3 == LITERAL && p < max {
                        buf >>= len;
                        count -= len;
                        o[p] = (e >> 10) as u8;
                        p += 1;
                    }
                }
                continue;
            }
            MATCH => {}
            END => break Ok(true),
            _ => break Err(ErrorKind::InvalidSymbol),
        }
        let (base, extra) = base_extra(payload);
        let length = base + (buf & ((1 << extra) - 1)) as usize;
        buf >>= extra;
        count -= extra;
        let e = dist.lookup(buf);
        let len = e & 0xFF;
        if len == 0 {
            break Err(ErrorKind::InvalidCode);
        }
        buf >>= len;
        count -= len;
        let payload = e >> 8;
        if payload & 3 != MATCH {
            break Err(ErrorKind::InvalidSymbol);
        }
        let (base, extra) = base_extra(payload);
        let distance = base + (buf & ((1 << extra) - 1)) as usize;
        buf >>= extra;
        count -= extra;
        if distance > p {
            break Err(ErrorKind::DistanceTooFar);
        }
        if p + length > max {
            break Err(ErrorKind::OutputLimit);
        }
        copy_within(o, p, distance, length);
        p += length;
    };
    (r.buf, r.count, r.pos) = (buf, count, at);
    *pos = p;
    result.map_err(|kind| r.error(kind))
}

/// Copies `len` bytes from `distance` back to `out[pos..]`, which may
/// overlap them (a run), writing up to 15 bytes of room past them.
#[inline(always)]
fn copy_within(out: &mut [u8], pos: usize, distance: usize, len: usize) {
    let src = pos - distance;
    if distance >= 16 {
        // Each 16 bytes read were written before: src + i + 16 <= pos + i.
        let mut i = 0;
        while i < len {
            let mut v = [0u8; 16];
            v.copy_from_slice(&out[src + i..src + i + 16]);
            out[pos + i..pos + i + 16].copy_from_slice(&v);
            i += 16;
        }
    } else if distance >= 8 {
        // Each 8 bytes read were written before: src + i + 8 <= pos + i.
        let mut i = 0;
        while i < len {
            let mut v = [0u8; 8];
            v.copy_from_slice(&out[src + i..src + i + 8]);
            out[pos + i..pos + i + 8].copy_from_slice(&v);
            i += 8;
        }
    } else if distance == 1 {
        let b = out[src];
        out[pos..pos + len].fill(b);
    } else {
        for i in 0..len {
            out[pos + i] = out[src + i];
        }
    }
}

/// The careful loop, for the last bytes of the input: every read checked.
fn careful(
    r: &mut BitReader<'_>,
    lit: &Decoder,
    dist: &Decoder,
    limits: Limits,
    out: &mut Vec<u8>,
    pos: &mut usize,
) -> Result<(), Error> {
    loop {
        let payload = r.decode(lit)?;
        match payload & 3 {
            LITERAL => {
                if *pos >= limits.max_output {
                    return Err(r.error(ErrorKind::OutputLimit));
                }
                grow(out, *pos + 1, limits);
                out[*pos] = (payload >> 2) as u8;
                *pos += 1;
                continue;
            }
            MATCH => {}
            END => return Ok(()),
            _ => return Err(r.error(ErrorKind::InvalidSymbol)),
        }
        let (base, extra) = base_extra(payload);
        let len = base + r.bits(extra)? as usize;
        let payload = r.decode(dist)?;
        if payload & 3 != MATCH {
            return Err(r.error(ErrorKind::InvalidSymbol));
        }
        let (base, extra) = base_extra(payload);
        let distance = base + r.bits(extra)? as usize;
        if distance > *pos {
            return Err(r.error(ErrorKind::DistanceTooFar));
        }
        if *pos + len > limits.max_output {
            return Err(r.error(ErrorKind::OutputLimit));
        }
        grow(out, *pos + len, limits);
        let p = *pos;
        for i in 0..len {
            out[p + i] = out[p - distance + i];
        }
        *pos += len;
    }
}

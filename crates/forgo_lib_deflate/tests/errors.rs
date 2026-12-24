//! Malformed streams: each error kind from a stream made to have it, and
//! no panic on any input.

mod common;

use common::{Lcg, input, streams};
use forgo_lib_deflate::{
    ErrorKind, Level, Limits, adler32, decompress, decompress_with, gzip, zlib,
};

/// Packs bits, least significant first, as DEFLATE reads them.
struct Bits {
    out: Vec<u8>,
    n: usize,
}

impl Bits {
    fn new() -> Bits {
        Bits {
            out: Vec::new(),
            n: 0,
        }
    }
    /// `count` bits of `v`, least significant first.
    fn put(mut self, v: u32, count: usize) -> Bits {
        for i in 0..count {
            if self.n.is_multiple_of(8) {
                self.out.push(0);
            }
            if v >> i & 1 != 0 {
                *self.out.last_mut().unwrap() |= 1 << (self.n % 8);
            }
            self.n += 1;
        }
        self
    }
    /// A prefix code: most significant bit first.
    fn code(mut self, code: u32, len: usize) -> Bits {
        for i in (0..len).rev() {
            self = self.put(code >> i & 1, 1);
        }
        self
    }
    fn done(self) -> Vec<u8> {
        self.out
    }
}

fn kind(input: &[u8]) -> ErrorKind {
    decompress(input).expect_err("should fail").kind()
}

/// A fixed-code block's literal `b` (< 144): 8 bits from 0x30.
fn fixed_lit(b: Bits, byte: u32) -> Bits {
    b.code(0x30 + byte, 8)
}

#[test]
fn empty_input() {
    assert_eq!(kind(&[]), ErrorKind::UnexpectedEnd);
}

#[test]
fn reserved_block_type() {
    assert_eq!(
        kind(&Bits::new().put(1, 1).put(3, 2).done()),
        ErrorKind::InvalidBlockType
    );
}

#[test]
fn stored_length_mismatch() {
    assert_eq!(
        kind(&[0x01, 0x05, 0x00, 0x00, 0x00]),
        ErrorKind::StoredLengthMismatch
    );
    // And a valid one, then one cut short.
    assert_eq!(
        decompress(&[0x01, 0x02, 0x00, 0xFD, 0xFF, b'h', b'i']).unwrap(),
        b"hi"
    );
    assert_eq!(
        kind(&[0x01, 0x02, 0x00, 0xFD, 0xFF, b'h']),
        ErrorKind::UnexpectedEnd
    );
}

#[test]
fn fixed_block_symbols() {
    // "a" then end of block (seven zero bits).
    let ok = fixed_lit(Bits::new().put(1, 1).put(1, 2), b'a' as u32)
        .code(0, 7)
        .done();
    assert_eq!(decompress(&ok).unwrap(), b"a");
    // Length symbol 286 (8 bits, 0xC0 + 6): reserved.
    let bad = Bits::new().put(1, 1).put(1, 2).code(0xC0 + 6, 8).done();
    assert_eq!(kind(&bad), ErrorKind::InvalidSymbol);
    // Distance symbol 30: reserved. Length symbol 257 is 7 bits 0000001.
    let bad = fixed_lit(Bits::new().put(1, 1).put(1, 2), 0)
        .code(1, 7)
        .code(30, 5)
        .done();
    assert_eq!(kind(&bad), ErrorKind::InvalidSymbol);
    // A match before any output.
    let bad = Bits::new().put(1, 1).put(1, 2).code(1, 7).code(0, 5).done();
    assert_eq!(kind(&bad), ErrorKind::DistanceTooFar);
    // Distance 2 after one byte.
    let bad = fixed_lit(Bits::new().put(1, 1).put(1, 2), 0)
        .code(1, 7)
        .code(1, 5)
        .done();
    assert_eq!(kind(&bad), ErrorKind::DistanceTooFar);
}

/// A dynamic block header: HLIT, HDIST, HCLEN, then the code-length code's
/// lengths in their order.
fn dynamic(hlit: u32, hdist: u32, cl: &[u32]) -> Bits {
    let mut b = Bits::new()
        .put(1, 1)
        .put(2, 2)
        .put(hlit - 257, 5)
        .put(hdist - 1, 5)
        .put(cl.len() as u32 - 4, 4);
    for &l in cl {
        b = b.put(l, 3);
    }
    b
}

#[test]
fn invalid_code_lengths() {
    // An over-subscribed code-length code: three codes of one bit (16, 17,
    // 18 come first in the order).
    let bad = dynamic(257, 1, &[1, 1, 1, 0]).done();
    assert_eq!(kind(&bad), ErrorKind::InvalidCodeLengths);
    // An incomplete code-length code: one code of two bits.
    let bad = dynamic(257, 1, &[2, 0, 0, 0]).done();
    assert_eq!(kind(&bad), ErrorKind::InvalidCodeLengths);
    // 16 (repeat) first, with nothing to repeat. Code-length code: 16 and
    // 0 of one bit each; codes go in symbol order, so 0 is code 0 and 16
    // code 1.
    let bad = dynamic(257, 1, &[1, 0, 0, 1]).code(1, 1).put(0, 2).done();
    assert_eq!(kind(&bad), ErrorKind::InvalidCodeLengths);
    // Repeats past the declared lengths: 18 (zeros) with 138, twice, for
    // 276 lengths of 258. Code-length code: 18 and 0 of one bit (in the
    // order 16, 17, 18, 0: lengths 0, 0, 1, 1), so 0 is code 0 and 18 code
    // 1.
    let bad = dynamic(257, 1, &[0, 0, 1, 1])
        .code(1, 1)
        .put(127, 7)
        .code(1, 1)
        .put(127, 7)
        .done();
    assert_eq!(kind(&bad), ErrorKind::InvalidCodeLengths);
    // No end-of-block code: all 258 lengths zero (138 + 120).
    let bad = dynamic(257, 1, &[0, 0, 1, 1])
        .code(1, 1)
        .put(127, 7)
        .code(1, 1)
        .put(109, 7)
        .done();
    assert_eq!(kind(&bad), ErrorKind::InvalidCodeLengths);
}

#[test]
fn bits_matching_no_code() {
    // Literal/length code: only 256 (end of block), one bit, which is
    // incomplete but allowed; the bit 1 matches nothing. Lengths: 256
    // zeros (18 × 2: 138 + 118), then 1, then a 0 for the distance.
    // Code-length code: 0, 1 and 18 at two bits (order 16 17 18 0 8 7 9 6
    // 10 5 11 4 12 3 13 2 14 1); codes go in symbol order: 0 → 00, 1 → 01,
    // 18 → 10.
    let mut cl = vec![0u32; 18];
    cl[2] = 2; // 18
    cl[3] = 2; // 0
    cl[17] = 2; // 1
    let bad = dynamic(257, 1, &cl)
        .code(0b10, 2)
        .put(127, 7)
        .code(0b10, 2)
        .put(107, 7)
        .code(0b01, 2)
        .code(0b00, 2)
        .code(1, 1)
        .done();
    // That code-length code is incomplete (three codes of two bits).
    assert_eq!(kind(&bad), ErrorKind::InvalidCodeLengths);
    // With a fourth (17) it's complete, 17 → 10 and 18 → 11, and the
    // stream's bit 1 is no code.
    cl[1] = 2;
    let bad = dynamic(257, 1, &cl)
        .code(0b11, 2)
        .put(127, 7)
        .code(0b11, 2)
        .put(107, 7)
        .code(0b01, 2)
        .code(0b00, 2)
        .code(1, 1)
        .done();
    assert_eq!(kind(&bad), ErrorKind::InvalidCode);
    // The bit 0 is end of block: an empty block.
    let ok = dynamic(257, 1, &cl)
        .code(0b11, 2)
        .put(127, 7)
        .code(0b11, 2)
        .put(107, 7)
        .code(0b01, 2)
        .code(0b00, 2)
        .code(0, 1)
        .done();
    assert_eq!(decompress(&ok).unwrap(), b"");
}

#[test]
fn trailing_data() {
    let mut packed = forgo_lib_deflate::compress(b"abc", Level::DEFAULT);
    let n = packed.len();
    packed.push(0);
    assert_eq!(kind(&packed), ErrorKind::TrailingData);
    let d = decompress_with(&packed, Limits::new()).unwrap();
    assert_eq!((d.data.as_slice(), d.consumed), (&b"abc"[..], n));
}

#[test]
fn zlib_errors() {
    let good = zlib::compress(b"hello", Level::DEFAULT);
    assert_eq!(zlib::decompress(&good).unwrap(), b"hello");
    let mut bad = good.clone();
    bad[0] = 0x79; // method 9
    assert_eq!(
        zlib::decompress(&bad).unwrap_err().kind(),
        ErrorKind::InvalidHeader
    );
    let mut bad = good.clone();
    bad[1] ^= 1; // check bits
    assert_eq!(
        zlib::decompress(&bad).unwrap_err().kind(),
        ErrorKind::InvalidHeader
    );
    // FDICT, with the check bits fixed.
    let flg = (0x20u16..0x40)
        .find(|f| (0x7800 | f).is_multiple_of(31))
        .unwrap() as u8;
    let bad = [0x78, flg, 0, 0, 0, 0];
    assert_eq!(
        zlib::decompress(&bad).unwrap_err().kind(),
        ErrorKind::PresetDictionary
    );
    let mut bad = good.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert_eq!(
        zlib::decompress(&bad).unwrap_err().kind(),
        ErrorKind::ChecksumMismatch
    );
    let bad = &good[..good.len() - 1];
    assert_eq!(
        zlib::decompress(bad).unwrap_err().kind(),
        ErrorKind::UnexpectedEnd
    );
    let mut bad = good.clone();
    bad.push(0);
    assert_eq!(
        zlib::decompress(&bad).unwrap_err().kind(),
        ErrorKind::TrailingData
    );
}

#[test]
fn gzip_headers_and_errors() {
    // A member with every optional field: FEXTRA, FNAME, FCOMMENT, FHCRC.
    let body = forgo_lib_deflate::compress(b"hello", Level::DEFAULT);
    let mut m = vec![0x1F, 0x8B, 8, 0x1E, 1, 2, 3, 4, 0, 3];
    m.extend_from_slice(&[3, 0, b'x', b'y', b'z']);
    m.extend_from_slice(b"name.txt\0a comment\0");
    let hcrc = forgo_lib_deflate::crc32(&m) as u16;
    m.extend_from_slice(&hcrc.to_le_bytes());
    m.extend_from_slice(&body);
    m.extend_from_slice(&forgo_lib_deflate::crc32(b"hello").to_le_bytes());
    m.extend_from_slice(&5u32.to_le_bytes());
    assert_eq!(gzip::decompress(&m).unwrap(), b"hello");

    // Two members: their data joined.
    let two = [m.clone(), gzip::compress(b" world", Level::BEST)].concat();
    assert_eq!(gzip::decompress(&two).unwrap(), b"hello world");

    let mut bad = m.clone();
    bad[20] ^= 1; // in the name: the header CRC fails
    assert_eq!(
        gzip::decompress(&bad).unwrap_err().kind(),
        ErrorKind::ChecksumMismatch
    );
    let mut bad = m.clone();
    bad[3] |= 0x80; // a reserved flag
    assert_eq!(
        gzip::decompress(&bad).unwrap_err().kind(),
        ErrorKind::InvalidHeader
    );
    let n = m.len();
    let mut bad = m.clone();
    bad[n - 1] ^= 1; // the length
    assert_eq!(
        gzip::decompress(&bad).unwrap_err().kind(),
        ErrorKind::LengthMismatch
    );
    let mut bad = m.clone();
    bad[n - 5] ^= 1; // the CRC
    assert_eq!(
        gzip::decompress(&bad).unwrap_err().kind(),
        ErrorKind::ChecksumMismatch
    );
    let mut bad = m.clone();
    bad.extend_from_slice(b"junk");
    assert_eq!(
        gzip::decompress(&bad).unwrap_err().kind(),
        ErrorKind::TrailingData
    );
    assert_eq!(
        gzip::decompress(&m[..9]).unwrap_err().kind(),
        ErrorKind::UnexpectedEnd
    );
}

#[test]
fn limits() {
    let data = vec![7u8; 1 << 20];
    for level in [0, 1, 9] {
        let packed = forgo_lib_deflate::compress(&data, Level::new(level).unwrap());
        for max in [0, 1, 1000, (1 << 20) - 1] {
            let e = decompress_with(&packed, Limits::new().max_output(max)).unwrap_err();
            assert_eq!(
                e.kind(),
                ErrorKind::OutputLimit,
                "level {level}, limit {max}"
            );
        }
        let d = decompress_with(&packed, Limits::new().max_output(1 << 20)).unwrap();
        assert_eq!(d.data.len(), 1 << 20);
    }
    // Mostly literals (random bytes, and text), with limits on either side
    // of the output's end and of the fast loop's checks, with and without
    // room made for the output at once.
    for data in [common::random_bytes(21, 3000), common::text(22, 3000)] {
        let n = data.len();
        for level in [0, 1, 6] {
            let packed = forgo_lib_deflate::compress(&data, Level::new(level).unwrap());
            for max in [0, 1, 2, 3, 17, 300, n - 300, n - 3, n - 2, n - 1, n, n + 1] {
                for expect in [0, max, n] {
                    let limits = Limits::new().max_output(max).expect_output(expect);
                    match decompress_with(&packed, limits) {
                        Ok(d) => {
                            assert!(max >= n, "level {level}, limit {max}");
                            assert_eq!(d.data, data);
                        }
                        Err(e) => {
                            assert!(max < n, "level {level}, limit {max}: {e}");
                            assert_eq!(e.kind(), ErrorKind::OutputLimit);
                        }
                    }
                }
            }
        }
    }
    // A limit of exactly the output's size, in streams whose trailer keeps
    // the fast loop going to the end-of-block code.
    for exact in [common::random_bytes(23, 50_000), common::text(24, 50_000)] {
        let n = exact.len();
        for level in [1, 6] {
            let l = Level::new(level).unwrap();
            let limits = Limits::new().max_output(n);
            let z = zlib::compress(&exact, l);
            assert_eq!(zlib::decompress_with(&z, limits).unwrap().data, exact);
            let g = gzip::compress(&exact, l);
            assert_eq!(gzip::decompress_with(&g, limits).unwrap().data, exact);
            let mut raw = forgo_lib_deflate::compress(&exact, l);
            raw.extend_from_slice(&[0; 16]);
            assert_eq!(decompress_with(&raw, limits).unwrap().data, exact);
            let e = gzip::decompress_with(&g, Limits::new().max_output(n - 1)).unwrap_err();
            assert_eq!(e.kind(), ErrorKind::OutputLimit);
        }
    }
    // gzip's limit counts every member's output.
    let two = [
        gzip::compress(&data, Level::BEST),
        gzip::compress(&data, Level::BEST),
    ]
    .concat();
    let e = gzip::decompress_with(&two, Limits::new().max_output(3 << 19)).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::OutputLimit);
}

/// Decompresses with every decoder; whatever happens, it mustn't panic.
fn try_all(bytes: &[u8]) {
    let limits = Limits::new().max_output(1 << 22);
    let _ = decompress_with(bytes, limits);
    let _ = zlib::decompress_with(bytes, limits);
    let _ = gzip::decompress_with(bytes, limits);
}

#[test]
fn no_panic_on_random_input() {
    let mut g = Lcg::new(77);
    for i in 0..200_000u32 {
        let n = (g.below(64) + if i.is_multiple_of(100) { 2000 } else { 0 }) as usize;
        let mut bytes: Vec<u8> = (0..n).map(|_| g.byte()).collect();
        // Make many of them look like valid starts.
        match i % 4 {
            0 if n > 0 => bytes[0] = bytes[0] & !6 | 4, // a dynamic block
            1 if n > 0 => bytes[0] = bytes[0] & !6 | 2, // a fixed block
            2 if n > 1 => bytes[..2].copy_from_slice(&[0x78, 0x9C]),
            _ => {}
        }
        try_all(&bytes);
    }
}

#[test]
fn no_panic_on_damaged_streams() {
    let mut g = Lcg::new(78);
    for s in streams().iter().filter(|s| s.bytes.len() < 9000) {
        // Every prefix of the small ones; flipped bits in all of them.
        if s.bytes.len() < 600 {
            for n in 0..s.bytes.len() {
                try_all(&s.bytes[..n]);
                assert!(
                    decode_strict(&s.format, &s.bytes[..n]).is_err(),
                    "{} cut to {n}",
                    s.file
                );
            }
        }
        for _ in 0..300 {
            let mut b = s.bytes.clone();
            let i = g.below(b.len().max(1) as u64) as usize;
            if let Some(x) = b.get_mut(i) {
                *x ^= 1 << g.below(8);
            }
            try_all(&b);
            // gzip's CRC-32 catches any change of up to 32 bits in a row,
            // so a flipped bit fails or leaves the data as it was (when it
            // only changes padding). zlib's Adler-32 is weaker: a match
            // moved to other bytes can change them by (-1, +2, -1), which
            // leaves both its sums as they were. zlib itself accepts such
            // a stream too.
            if let Ok(out) = decode_strict(&s.format, &b) {
                let data = input(&s.input);
                match s.format.as_str() {
                    "gz" => assert_eq!(out, data, "{}", s.file),
                    "zlib" => assert_eq!(adler32(&out), adler32(&data), "{}", s.file),
                    _ => {}
                }
            }
        }
    }
}

fn decode_strict(format: &str, b: &[u8]) -> Result<Vec<u8>, forgo_lib_deflate::Error> {
    match format {
        "raw" => decompress(b),
        "zlib" => zlib::decompress(b),
        _ => gzip::decompress(b),
    }
}

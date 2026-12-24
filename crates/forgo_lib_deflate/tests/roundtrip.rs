//! Our streams decode to their input, at every level and in every format,
//! including the edges of the format: the longest matches, the furthest
//! distance, many blocks, stored blocks of more than 65535 bytes.

mod common;

use common::{INPUTS, Lcg, input, random_bytes, text};
use forgo_lib_deflate::{Adler32, Crc32, Level, adler32, crc32, gzip, zlib};

fn all_levels(name: &str, data: &[u8]) {
    for level in 0..=10 {
        let l = Level::new(level).unwrap();
        let raw = forgo_lib_deflate::compress(data, l);
        assert_eq!(
            forgo_lib_deflate::decompress(&raw).unwrap(),
            data,
            "{name} raw {level}"
        );
        let z = zlib::compress(data, l);
        assert_eq!(zlib::decompress(&z).unwrap(), data, "{name} zlib {level}");
        let g = gzip::compress(data, l);
        assert_eq!(gzip::decompress(&g).unwrap(), data, "{name} gzip {level}");
    }
}

#[test]
fn script_inputs() {
    for name in INPUTS {
        all_levels(name, &input(name));
    }
}

#[test]
fn edges() {
    let block = random_bytes(5, 32768);
    all_levels("distance 32768", &[block.clone(), block].concat());
    all_levels("run of 100k", &vec![0xAB; 100_000]);
    all_levels("258-byte repeats", &b"xy".repeat(129 * 50));
    all_levels("many blocks", &text(6, 300_000));
    all_levels("stored chunks", &random_bytes(7, 150_000));
    all_levels("two bytes", b"ab");
    all_levels("three bytes", b"aaa");
    // Short matches far back: zlib's TOO_FAR rule.
    let mut far3 = random_bytes(8, 10_000);
    far3.extend_from_within(..3);
    all_levels("short far match", &far3);
}

#[test]
fn random_sizes_and_kinds() {
    let mut g = Lcg::new(99);
    for _ in 0..300 {
        let n = g.below(5000) as usize;
        let alphabet = 1 + g.below(256);
        let data: Vec<u8> = (0..n).map(|_| g.below(alphabet) as u8).collect();
        let level = Level::new(g.below(11) as u8).unwrap();
        let packed = forgo_lib_deflate::compress(&data, level);
        assert_eq!(forgo_lib_deflate::decompress(&packed).unwrap(), data);
    }
}

#[test]
fn levels_order_sizes() {
    let data = text(12, 200_000);
    let size = |l| forgo_lib_deflate::compress(&data, Level::new(l).unwrap()).len();
    assert!(size(0) > data.len());
    assert!(size(1) < data.len() / 2);
    assert!(size(10) <= size(9) && size(9) <= size(6) && size(6) <= size(1));
}

#[test]
fn deterministic() {
    let data = text(13, 50_000);
    for l in [Level::FASTEST, Level::DEFAULT, Level::BEST, Level::OPTIMAL] {
        assert_eq!(gzip::compress(&data, l), gzip::compress(&data, l));
    }
}

#[test]
fn checksums() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(
        crc32(b"The quick brown fox jumps over the lazy dog"),
        0x414F_A339
    );
    assert_eq!(adler32(b""), 1);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    // Adler-32 reduces its sums every 5552 bytes: 0xFF runs push them
    // hardest.
    let ff = vec![0xFFu8; 100_000];
    let (mut a, mut b) = (1u64, 0u64);
    for &x in &ff {
        a = (a + x as u64) % 65521;
        b = (b + a) % 65521;
    }
    assert_eq!(adler32(&ff), ((b << 16) | a) as u32);
    // Byte by byte, against the sixteen-lane sums: lengths around a row
    // (16 bytes) and a block (65,536), and data that starts mid-row.
    let naive = |d: &[u8]| {
        let (mut a, mut b) = (1u64, 0u64);
        for &x in d {
            a = (a + x as u64) % 65521;
            b = (b + a) % 65521;
        }
        ((b << 16) | a) as u32
    };
    let random = random_bytes(15, 200_003);
    for len in [
        1, 15, 16, 17, 31, 5552, 65_535, 65_536, 65_537, 131_089, 200_003,
    ] {
        assert_eq!(adler32(&random[..len]), naive(&random[..len]), "{len}");
        assert_eq!(
            adler32(&random[3..len.max(3)]),
            naive(&random[3..len.max(3)])
        );
        assert_eq!(
            adler32(&ff[..len.min(ff.len())]),
            naive(&ff[..len.min(ff.len())])
        );
    }
    // Bitwise CRC-32, against the eight-at-a-time tables.
    let data = random_bytes(14, 10_001);
    let mut crc = !0u32;
    for &x in &data {
        crc ^= x as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    assert_eq!(crc32(&data), !crc);
    // In pieces, and resumed.
    for split in [0, 1, 7, 8, 9, 5000, 10_001] {
        let (x, y) = data.split_at(split);
        let mut c = Crc32::resume(crc32(x));
        c.update(y);
        assert_eq!(c.finish(), crc32(&data));
        let mut a = Adler32::resume(adler32(x));
        a.update(y);
        assert_eq!(a.finish(), adler32(&data));
    }
}

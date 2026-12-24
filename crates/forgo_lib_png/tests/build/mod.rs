//! PNG files built byte by byte from the specification (W3C PNG, Third
//! Edition), with nothing from forgo_lib_png's encoder or from outside:
//! their own CRC-32, Adler-32, stored zlib blocks, filters, Adam7 passes
//! and sample packing, written here as the specification states them.
//! Shared by `spec.rs` and forgo_lib_png_bench's differential tests, which
//! each use some of it.

#![allow(dead_code)]

use forgo_lib_png::decode;

// --- The specification's pieces, written out ---------------------------

/// CRC-32 (ISO 3309), as PNG §5.5 gives it: bit by bit.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in bytes {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

/// Adler-32 (RFC 1950 §8).
pub fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in bytes {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}

/// A zlib stream (RFC 1950) of stored DEFLATE blocks (RFC 1951 §3.2.4).
pub fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = if data.is_empty() {
        vec![&[]]
    } else {
        data.chunks(65_535).collect()
    };
    for (i, block) in blocks.iter().enumerate() {
        out.push(u8::from(i + 1 == blocks.len()));
        let len = block.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

pub const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

pub fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

pub fn ihdr(width: u32, height: u32, depth: u8, color: u8, interlace: u8) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend_from_slice(&width.to_be_bytes());
    d.extend_from_slice(&height.to_be_bytes());
    d.extend_from_slice(&[depth, color, 0, 0, interlace]);
    d
}

/// Samples a pixel has for each color type (§6.1).
pub fn samples_per_pixel(color: u8) -> usize {
    match color {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        _ => 4,
    }
}

/// The Paeth predictor, as §9.4 writes it.
pub fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let pa = (p - i16::from(a)).abs();
    let pb = (p - i16::from(b)).abs();
    let pc = (p - i16::from(c)).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Filters one scanline (§9.2): `bpp` is the bytes in a complete pixel,
/// rounded up to 1.
pub fn filter(kind: u8, row: &[u8], prior: &[u8], bpp: usize) -> Vec<u8> {
    let mut out = vec![kind];
    for i in 0..row.len() {
        let a = if i >= bpp { row[i - bpp] } else { 0 };
        let b = prior[i];
        let c = if i >= bpp { prior[i - bpp] } else { 0 };
        let pred = match kind {
            0 => 0,
            1 => a,
            2 => b,
            3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
            _ => paeth(a, b, c),
        };
        out.push(row[i].wrapping_sub(pred));
    }
    out
}

/// Packs a row of samples (§7.2): under 8 bits, leftmost in the high bits;
/// 16 bits, most significant byte first.
pub fn pack(samples: &[u16], depth: u8) -> Vec<u8> {
    match depth {
        16 => samples.iter().flat_map(|s| s.to_be_bytes()).collect(),
        8 => samples.iter().map(|&s| s as u8).collect(),
        d => {
            let per = 8 / usize::from(d);
            samples
                .chunks(per)
                .map(|c| {
                    let mut byte = 0u8;
                    for (i, &s) in c.iter().enumerate() {
                        byte |= (s as u8) << (8 - usize::from(d) * (i + 1));
                    }
                    byte
                })
                .collect()
        }
    }
}

/// Adam7 (§8.2): each pass's first column and row, and steps.
pub const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

/// An image to write: its samples (one `Vec` a pixel, as stored), and how.
pub struct Spec {
    pub width: usize,
    pub height: usize,
    pub depth: u8,
    pub color: u8,
    pub interlaced: bool,
    pub pixels: Vec<Vec<u16>>,
}

impl Spec {
    /// The image data before compression: each pass's (or the image's)
    /// scanlines, filtered with filters chosen from `filters` in turn.
    pub fn data(&self, filters: &[u8]) -> Vec<u8> {
        let passes: Vec<(usize, usize, usize, usize)> = if self.interlaced {
            ADAM7.to_vec()
        } else {
            vec![(0, 0, 1, 1)]
        };
        let bits = usize::from(self.depth) * samples_per_pixel(self.color);
        let bpp = bits.div_ceil(8);
        let mut out = Vec::new();
        let mut f = 0;
        for (x0, y0, dx, dy) in passes {
            let cols: Vec<usize> = (x0..self.width).step_by(dx).collect();
            let rows: Vec<usize> = (y0..self.height).step_by(dy).collect();
            if cols.is_empty() || rows.is_empty() {
                // An empty pass has no scanlines, not even filter bytes.
                continue;
            }
            let row_len = (cols.len() * bits).div_ceil(8);
            let mut prior = vec![0u8; row_len];
            for &y in &rows {
                let samples: Vec<u16> = cols
                    .iter()
                    .flat_map(|&x| self.pixels[y * self.width + x].clone())
                    .collect();
                let row = pack(&samples, self.depth);
                out.extend(filter(filters[f % filters.len()], &row, &prior, bpp));
                f += 1;
                prior = row;
            }
        }
        out
    }
}

/// A file: signature, IHDR, `before` chunks, IDAT in pieces, IEND.
pub fn file(spec: &Spec, before: &[(&[u8; 4], Vec<u8>)], idat: &[u8], split: &[usize]) -> Vec<u8> {
    let mut out = SIGNATURE.to_vec();
    chunk(
        &mut out,
        b"IHDR",
        &ihdr(
            spec.width as u32,
            spec.height as u32,
            spec.depth,
            spec.color,
            u8::from(spec.interlaced),
        ),
    );
    for (kind, data) in before {
        chunk(&mut out, kind, data);
    }
    let mut rest = idat;
    let mut i = 0;
    while !rest.is_empty() {
        let n = split[i % split.len()].min(rest.len());
        chunk(&mut out, b"IDAT", &rest[..n]);
        rest = &rest[n..];
        i += 1;
    }
    chunk(&mut out, b"IEND", &[]);
    out
}

/// xorshift, for samples that are the same on every run.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// The color types and the depths §11.2.1 allows each.
pub const ALLOWED: [(u8, &[u8]); 5] = [
    (0, &[1, 2, 4, 8, 16]),
    (2, &[8, 16]),
    (3, &[1, 2, 4, 8]),
    (4, &[8, 16]),
    (6, &[8, 16]),
];

pub fn random_spec(
    width: usize,
    height: usize,
    depth: u8,
    color: u8,
    interlaced: bool,
    rng: &mut Rng,
) -> Spec {
    let max = if color == 3 {
        (1u64 << depth).min(256)
    } else {
        1u64 << depth
    };
    let n = samples_per_pixel(color);
    let pixels = (0..width * height)
        .map(|_| (0..n).map(|_| (rng.next() % max) as u16).collect())
        .collect();
    Spec {
        width,
        height,
        depth,
        color,
        interlaced,
        pixels,
    }
}

/// What the decoder must give for each pixel (forgo_lib_png's documented
/// output): gray under 8 bits scaled to 8; palette entries looked up, with
/// alpha when tRNS is present; everything else as stored.
pub fn expected(spec: &Spec, palette: &[[u8; 3]], alphas: Option<&[u8]>) -> Vec<Vec<u16>> {
    spec.pixels
        .iter()
        .map(|p| match (spec.color, spec.depth) {
            (0, d) if d < 8 => vec![p[0] * (255 / ((1 << d) - 1))],
            (3, _) => {
                let e = palette[usize::from(p[0])];
                let mut v: Vec<u16> = e.iter().map(|&c| u16::from(c)).collect();
                if let Some(a) = alphas {
                    v.push(u16::from(a.get(usize::from(p[0])).copied().unwrap_or(255)));
                }
                v
            }
            _ => p.clone(),
        })
        .collect()
}

pub fn check(name: &str, bytes: &[u8], spec: &Spec, want: &[Vec<u16>]) {
    let png = decode(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    let h = png.header;
    assert_eq!(
        (
            h.width as usize,
            h.height as usize,
            h.bit_depth,
            h.color_type.code(),
            h.interlaced
        ),
        (
            spec.width,
            spec.height,
            spec.depth,
            spec.color,
            spec.interlaced
        ),
        "{name}"
    );
    for y in 0..spec.height {
        for x in 0..spec.width {
            assert_eq!(
                png.image.pixel(x as u32, y as u32).to_vec(),
                want[y * spec.width + x],
                "{name}: pixel ({x}, {y})"
            );
        }
    }
}

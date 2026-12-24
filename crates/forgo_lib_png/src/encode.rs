//! Writing PNG files.

use alloc::vec;
use alloc::vec::Vec;

use forgo_lib_deflate::{Crc32, Level, zlib};
use forgo_lib_image::{Channels, Depth, Image, Samples};

use crate::SIGNATURE;
use crate::error::{Error, ErrorKind};
use crate::filter::filter;
use crate::interlace::{ADAM7, PASSES, pass_size};
use crate::types::{Chunk, ColorType, Place, Transparency};

/// IDAT chunks are this long (the last shorter), as libpng writes them.
const IDAT_LEN: usize = 8192;

/// How to write a PNG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// How hard to compress the image data.
    pub level: Level,
    /// Whether to store the rows in Adam7's seven passes.
    pub interlaced: bool,
    /// Ancillary chunks to write, each at its place, in this order
    /// within each place.
    pub chunks: Vec<Chunk>,
    /// A suggested palette (PLTE) for an RGB or RGBA image; ignored for
    /// gray ones, which mustn't have one.
    pub palette: Option<Vec<[u8; 3]>>,
    /// A transparent color (tRNS) for a gray or RGB image; ignored when it
    /// doesn't match the image's channels.
    pub transparency: Option<Transparency>,
}

impl Options {
    /// zlib's default level, no interlacing, no chunks.
    pub fn new() -> Options {
        Options {
            level: Level::DEFAULT,
            interlaced: false,
            chunks: Vec::new(),
            palette: None,
            transparency: None,
        }
    }
}

impl Default for Options {
    fn default() -> Options {
        Options::new()
    }
}

/// Appends a chunk: length, type, data, CRC.
fn put_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut c = Crc32::new();
    c.update(kind);
    c.update(data);
    out.extend_from_slice(&c.finish().to_be_bytes());
}

/// Writes `image` as a PNG file: its channels and depth become the color
/// type and bit depth (gray, gray and alpha, RGB or RGBA, at 8 or 16
/// bits), and each row gets the filter that leaves the smallest sum of
/// differences (libpng's heuristic).
///
/// [`ErrorKind::InvalidHeader`] if the image has no pixels, or a side over
/// 2³¹ − 1 (PNG's limits).
pub fn encode(image: &Image, options: &Options) -> Result<Vec<u8>, Error> {
    let (w, h) = (image.width(), image.height());
    if w == 0 || h == 0 || w > 0x7FFF_FFFF || h > 0x7FFF_FFFF {
        return Err(Error::new(ErrorKind::InvalidHeader, 0));
    }
    let color_type = match image.channels() {
        Channels::Gray => ColorType::Gray,
        Channels::GrayAlpha => ColorType::GrayAlpha,
        Channels::Rgb => ColorType::Rgb,
        Channels::Rgba => ColorType::Rgba,
    };
    let depth = image.depth().bits() as u8;

    let mut out = Vec::new();
    out.extend_from_slice(&SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[depth, color_type.code(), 0, 0, options.interlaced as u8]);
    put_chunk(&mut out, b"IHDR", &ihdr);

    let at = |place: Place| options.chunks.iter().filter(move |c| c.place == place);
    for c in at(Place::BeforePalette) {
        put_chunk(&mut out, &c.kind, &c.data);
    }
    if let Some(p) = options
        .palette
        .as_ref()
        .filter(|p| image.channels().is_color() && !p.is_empty() && p.len() <= 256)
    {
        let data: Vec<u8> = p.iter().flatten().copied().collect();
        put_chunk(&mut out, b"PLTE", &data);
    }
    // tRNS directly after PLTE, where libpng writes it.
    match (&options.transparency, image.channels()) {
        (Some(Transparency::Gray(v)), Channels::Gray) => {
            put_chunk(&mut out, b"tRNS", &v.to_be_bytes());
        }
        (Some(Transparency::Rgb(r, g, b)), Channels::Rgb) => {
            let mut d = Vec::with_capacity(6);
            for v in [r, g, b] {
                d.extend_from_slice(&v.to_be_bytes());
            }
            put_chunk(&mut out, b"tRNS", &d);
        }
        _ => {}
    }
    for c in at(Place::BeforeData) {
        put_chunk(&mut out, &c.kind, &c.data);
    }

    let raw = filtered(image, options.interlaced);
    let packed = zlib::compress(&raw, options.level);
    for part in packed.chunks(IDAT_LEN) {
        put_chunk(&mut out, b"IDAT", part);
    }
    for c in at(Place::AfterData) {
        put_chunk(&mut out, &c.kind, &c.data);
    }
    put_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

/// The image data before compression: each pass's rows, each a filter
/// byte and the filtered row.
fn filtered(image: &Image, interlaced: bool) -> Vec<u8> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let n = image.channels().count();
    let sample_bytes = match image.depth() {
        Depth::Eight => 1,
        Depth::Sixteen => 2,
    };
    let bpp = n * sample_bytes;
    let samples = image.samples();
    let passes: &[(usize, usize, usize, usize)] = if interlaced { &ADAM7 } else { &[(0, 0, 1, 1)] };
    let mut raw = Vec::new();
    for (pass, &(x0, y0, dx, dy)) in passes.iter().enumerate().take(PASSES) {
        let (pw, ph) = if interlaced {
            pass_size(pass, w, h)
        } else {
            (w, h)
        };
        if pw == 0 || ph == 0 {
            continue;
        }
        let rb = pw * bpp;
        let mut prev = vec![0u8; rb];
        let mut row = vec![0u8; rb];
        let mut trial = vec![0u8; rb];
        let mut best = vec![0u8; rb];
        for j in 0..ph {
            let y = y0 + j * dy;
            // The row's bytes: its pass's pixels, samples big-endian.
            for i in 0..pw {
                let src = (y * w + x0 + i * dx) * n;
                let dst = i * bpp;
                match samples {
                    Samples::Eight(s) => row[dst..dst + n].copy_from_slice(&s[src..src + n]),
                    Samples::Sixteen(s) => {
                        for c in 0..n {
                            row[dst + 2 * c..dst + 2 * c + 2]
                                .copy_from_slice(&s[src + c].to_be_bytes());
                        }
                    }
                }
            }
            let mut best_kind = 0;
            let mut best_sum = u64::MAX;
            for kind in 0..5u8 {
                filter(kind, &row, &prev, bpp, &mut trial);
                let sum: u64 = trial.iter().map(|&b| (b as i8).unsigned_abs() as u64).sum();
                if sum < best_sum {
                    best_sum = sum;
                    best_kind = kind;
                    best.copy_from_slice(&trial);
                }
            }
            raw.push(best_kind);
            raw.extend_from_slice(&best);
            core::mem::swap(&mut prev, &mut row);
        }
    }
    raw
}

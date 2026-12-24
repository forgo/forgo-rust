//! Inputs, contenders and measurements for the DEFLATE benchmarks.
//!
//! Every crate works in the zlib format (RFC 1950), the one PNG holds its
//! pixels in, and every crate supports.

pub mod agree;
pub mod measure;

use std::io::Write;
use std::path::PathBuf;

/// The benchmark inputs: name, and what it is.
pub const INPUTS: &[(&str, &str)] = &[
    (
        "dickens",
        "Charles Dickens's collected works: English text (Silesia)",
    ),
    ("xml", "XML files (Silesia)"),
    ("samba", "Samba's source code: a tar file (Silesia)"),
    (
        "ooffice",
        "a library of OpenOffice.org 1.01: x86 code (Silesia)",
    ),
    ("mr", "a magnetic resonance image, 16-bit (Silesia)"),
    ("x-ray", "an X-ray image, 12-bit (Silesia)"),
    (
        "png rows",
        "a photo-like 1600 × 1700 RGB image, its rows filtered as PNG encoders filter them (generated)",
    ),
];

/// The Silesia files the report uses, fetched by `scripts/fetch-inputs.sh`.
pub const SILESIA: &[&str] = &["dickens", "xml", "samba", "ooffice", "mr", "x-ray"];

/// The compression levels compared.
/// zlib's levels 1, 6 and 9, and 10: each crate's optimal parsing
/// (forgo_lib_deflate's `Level::OPTIMAL`, zopfli, libdeflate's level 12).
pub const LEVELS: &[u8] = &[1, 6, 9, 10];

/// Where the fetched inputs are.
pub fn inputs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("inputs")
}

/// An input's bytes, by name.
pub fn input(name: &str) -> Result<Vec<u8>, String> {
    if name == "png rows" {
        return Ok(png_rows(1600, 1700));
    }
    if !SILESIA.contains(&name) {
        return Err(format!("no input {name}"));
    }
    let path = inputs_dir().join(name);
    std::fs::read(&path)
        .map_err(|e| format!("{}: {e} (run scripts/fetch-inputs.sh)", path.display()))
}

/// Whether the Silesia files have been fetched.
pub fn have_silesia() -> bool {
    SILESIA.iter().all(|f| inputs_dir().join(f).is_file())
}

/// A 64-bit LCG (Knuth's MMIX constants).
pub struct Lcg(pub u64);

impl Lcg {
    pub fn step(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }
}

/// What a PNG encoder compresses for a photo-like RGB image: each row a
/// filter byte (4, Paeth) and the row's differences from its predictions.
/// The image is smooth gradients and soft shapes, with sensor-like noise.
pub fn png_rows(width: usize, height: usize) -> Vec<u8> {
    let mut g = Lcg(0x5EED);
    let mut img = vec![0u8; width * height * 3];
    for y in 0..height {
        for x in 0..width {
            for c in 0..3 {
                let (xf, yf) = (x as i64, y as i64);
                let base = match c {
                    0 => 40 + xf * 150 / width as i64 + yf * 30 / height as i64,
                    1 => 60 + yf * 120 / height as i64,
                    _ => 180 - xf * 90 / width as i64,
                };
                // Two soft discs.
                let d1 = (xf - 500).pow(2) + (yf - 600).pow(2);
                let d2 = (xf - 1200).pow(2) + (yf - 1100).pow(2);
                let shape = 60 * 90_000 / (90_000 + d1) - 40 * 120_000 / (120_000 + d2);
                let noise = (g.step() >> 61) as i64 - 3;
                img[(y * width + x) * 3 + c] = (base + shape + noise).clamp(0, 255) as u8;
            }
        }
    }
    let stride = width * 3;
    let mut out = Vec::with_capacity((stride + 1) * height);
    for y in 0..height {
        out.push(4);
        for i in 0..stride {
            let a = if i >= 3 { img[y * stride + i - 3] } else { 0 } as i16;
            let b = if y > 0 { img[(y - 1) * stride + i] } else { 0 } as i16;
            let c = if y > 0 && i >= 3 {
                img[(y - 1) * stride + i - 3]
            } else {
                0
            } as i16;
            let p = a + b - c;
            let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
            let pred = if pa <= pb && pa <= pc {
                a
            } else if pb <= pc {
                b
            } else {
                c
            };
            out.push(img[y * stride + i].wrapping_sub(pred as u8));
        }
    }
    out
}

/// A decoder: the data of a zlib stream, told the data's size.
pub type Decompress = fn(&[u8], usize) -> Result<Vec<u8>, String>;

/// One crate's zlib compression and decompression.
pub struct Contender {
    pub name: &'static str,
    pub version: &'static str,
    /// What it is.
    pub about: &'static str,
    /// The zlib stream of the data at a level, or `None` when the crate has
    /// no such level.
    pub compress: fn(&[u8], u8) -> Option<Vec<u8>>,
    /// Its decoder, told the output's size as a PNG decoder knows it (each
    /// crate takes it its own way), or `None` when it has none (zopfli).
    pub decompress: Option<Decompress>,
}

pub const FORGO: &str = "forgo_lib_deflate";

pub const CONTENDERS: &[Contender] = &[
    Contender {
        name: FORGO,
        version: "this repository",
        about: "safe Rust, no dependencies",
        compress: forgo_compress,
        decompress: Some(forgo_decompress),
    },
    Contender {
        name: "zlib (C)",
        version: "1.4, bundled by libz-sys 1.1.33, through flate2 1.1.11",
        about: "the reference implementation",
        compress: zlib_compress,
        decompress: Some(zlib_decompress),
    },
    Contender {
        name: "zlib-rs",
        version: "0.6.10",
        about: "zlib-ng ported to Rust (`unsafe`, SIMD)",
        compress: zlib_rs_compress,
        decompress: Some(zlib_rs_decompress),
    },
    Contender {
        name: "miniz_oxide",
        version: "0.9.1",
        about: "miniz ported to Rust; flate2's default backend",
        compress: miniz_compress,
        decompress: Some(miniz_decompress),
    },
    Contender {
        name: "libdeflate (C)",
        version: "1.27, through libdeflater 1.27.1",
        about: "whole buffers only; the fastest C implementation",
        compress: libdeflate_compress,
        decompress: Some(libdeflate_decompress),
    },
    Contender {
        name: "zopfli",
        version: "0.8.4",
        about: "Zopfli ported to Rust: optimal parsing only, no decoder",
        compress: zopfli_compress,
        decompress: None,
    },
    Contender {
        name: "fdeflate",
        version: "0.3.7",
        about: "the png crate's fast path: one fast compression setting",
        compress: fdeflate_compress,
        decompress: Some(fdeflate_decompress),
    },
];

pub fn contender(name: &str) -> Option<&'static Contender> {
    CONTENDERS.iter().find(|c| c.name == name)
}

fn forgo_compress(data: &[u8], level: u8) -> Option<Vec<u8>> {
    Some(forgo_lib_deflate::zlib::compress(
        data,
        forgo_lib_deflate::Level::new(level)?,
    ))
}

fn forgo_decompress(data: &[u8], len: usize) -> Result<Vec<u8>, String> {
    let limits = forgo_lib_deflate::Limits::new().expect_output(len);
    forgo_lib_deflate::zlib::decompress_with(data, limits)
        .map(|d| d.data)
        .map_err(|e| e.to_string())
}

fn zlib_compress(data: &[u8], level: u8) -> Option<Vec<u8>> {
    if level > 9 {
        return None;
    }
    let mut e = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 2),
        flate2::Compression::new(level as u32),
    );
    e.write_all(data).ok()?;
    e.finish().ok()
}

fn zlib_decompress(data: &[u8], len: usize) -> Result<Vec<u8>, String> {
    let mut d = flate2::Decompress::new(true);
    let mut out = Vec::with_capacity(len.max(64));
    loop {
        let consumed = d.total_in() as usize;
        let status = d
            .decompress_vec(&data[consumed..], &mut out, flate2::FlushDecompress::Finish)
            .map_err(|e| e.to_string())?;
        match status {
            flate2::Status::StreamEnd => break,
            _ if out.len() == out.capacity() => out.reserve(out.capacity()),
            _ if d.total_in() as usize == data.len() => {
                return Err("the input ends inside the stream".into());
            }
            _ => {}
        }
    }
    if d.total_in() as usize != data.len() {
        return Err("bytes follow the end of the stream".into());
    }
    Ok(out)
}

fn zlib_rs_compress(data: &[u8], level: u8) -> Option<Vec<u8>> {
    if level > 9 {
        return None;
    }
    let mut out = vec![0u8; zlib_rs::compress_bound(data.len())];
    let (packed, rc) =
        zlib_rs::compress_slice(&mut out, data, zlib_rs::DeflateConfig::new(level as i32));
    if rc != zlib_rs::ReturnCode::Ok {
        return None;
    }
    let n = packed.len();
    out.truncate(n);
    Some(out)
}

fn zlib_rs_decompress(data: &[u8], room: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; room];
    let (got, rc) = zlib_rs::decompress_slice(&mut out, data, zlib_rs::InflateConfig::default());
    if rc != zlib_rs::ReturnCode::Ok {
        return Err(format!("{rc:?}"));
    }
    let n = got.len();
    out.truncate(n);
    Ok(out)
}

fn miniz_compress(data: &[u8], level: u8) -> Option<Vec<u8>> {
    // Its level 10 ("uber") is a longer search, not optimal parsing.
    (level <= 9).then(|| miniz_oxide::deflate::compress_to_vec_zlib(data, level))
}

fn miniz_decompress(data: &[u8], len: usize) -> Result<Vec<u8>, String> {
    use miniz_oxide::inflate::TINFLStatus;
    use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};
    // Its one-call API, into a buffer of the output's size.
    let flags = inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER
        | inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let mut d = Box::<DecompressorOxide>::default();
    let mut out = vec![0u8; len];
    let (status, _, n) = decompress(&mut d, data, &mut out, 0, flags);
    match status {
        TINFLStatus::Done => {
            out.truncate(n);
            Ok(out)
        }
        s => Err(format!("{s:?}")),
    }
}

fn libdeflate_compress(data: &[u8], level: u8) -> Option<Vec<u8>> {
    // Level 10 here is its level 12, the last of its optimal-parsing ones.
    let level = if level == 10 { 12 } else { level };
    let lvl = libdeflater::CompressionLvl::new(level as i32).ok()?;
    let mut c = libdeflater::Compressor::new(lvl);
    let mut out = vec![0u8; c.zlib_compress_bound(data.len())];
    let n = c.zlib_compress(data, &mut out).ok()?;
    out.truncate(n);
    Some(out)
}

fn libdeflate_decompress(data: &[u8], room: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; room];
    let n = libdeflater::Decompressor::new()
        .zlib_decompress(data, &mut out)
        .map_err(|e| format!("{e:?}"))?;
    out.truncate(n);
    Ok(out)
}

fn zopfli_compress(data: &[u8], level: u8) -> Option<Vec<u8>> {
    if level != 10 {
        return None;
    }
    let mut out = Vec::new();
    zopfli::compress(
        zopfli::Options::default(),
        zopfli::Format::Zlib,
        data,
        &mut out,
    )
    .ok()?;
    Some(out)
}

fn fdeflate_compress(data: &[u8], level: u8) -> Option<Vec<u8>> {
    (level == 1).then(|| fdeflate::compress_to_vec(data))
}

fn fdeflate_decompress(data: &[u8], len: usize) -> Result<Vec<u8>, String> {
    // decompress_to_vec's loop, with room for the output made at once.
    let mut d = fdeflate::Decompressor::new();
    let mut out = vec![0u8; len.max(1)];
    let (mut used, mut made) = (0, 0);
    loop {
        let (u, m) = d
            .read(&data[used..], &mut out, made, true)
            .map_err(|e| format!("{e:?}"))?;
        used += u;
        made += m;
        if d.is_done() {
            out.truncate(made);
            return Ok(out);
        }
        if made < out.len() && u == 0 && m == 0 {
            return Err("no progress".into());
        }
        out.resize(made + 32 * 1024, 0);
    }
}

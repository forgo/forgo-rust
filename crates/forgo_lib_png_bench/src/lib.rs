//! Adapters that put forgo_lib_png and the png crate behind the same
//! calls, so tests and benchmarks can compare their pixels and files.

use forgo_lib_image::{Channels, Depth, Format, Image, Samples};
use forgo_lib_png::Transparency;

/// Decoded pixels in one form for both decoders: palettes and gray under
/// 8 bits expanded, a tRNS color applied as alpha, 16-bit samples as
/// numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Samples per pixel: 1 to 4.
    pub channels: u8,
    /// 8 or 16.
    pub depth: u8,
    /// Every sample, row by row.
    pub samples: Vec<u16>,
}

/// Decodes with forgo_lib_png, applying tRNS as the png crate's expansion
/// does.
pub fn ours(file: &[u8]) -> Result<Pixels, String> {
    let png = forgo_lib_png::decode(file).map_err(|e| e.to_string())?;
    let image = &png.image;
    let channels = image.channels().count();
    let depth = image.depth().bits() as u8;
    let samples = image.samples();
    let n = samples.len();
    // The key, at the image's depth: gray under 8 bits is scaled up.
    let scale = |v: u16| -> u16 {
        match png.header.bit_depth {
            1 => v * 255,
            2 => v * 85,
            4 => v * 17,
            _ => v,
        }
    };
    let key: Option<Vec<u16>> = match &png.transparency {
        Some(Transparency::Gray(g)) if channels == 1 => Some(vec![scale(*g)]),
        Some(Transparency::Rgb(r, g, b)) if channels == 3 => Some(vec![*r, *g, *b]),
        _ => None,
    };
    let mut out = Vec::with_capacity(n + n / channels);
    let max = image.depth().max();
    for px in 0..n / channels {
        let pixel: Vec<u16> = (0..channels)
            .map(|c| samples.get(px * channels + c))
            .collect();
        out.extend_from_slice(&pixel);
        if let Some(key) = &key {
            out.push(if pixel == *key { 0 } else { max });
        }
    }
    Ok(Pixels {
        width: image.width(),
        height: image.height(),
        channels: (channels + key.is_some() as usize) as u8,
        depth,
        samples: out,
    })
}

/// Decodes with the png crate, expanding palettes, low depths and tRNS.
pub fn theirs(file: &[u8]) -> Result<Pixels, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let size = reader.output_buffer_size().ok_or("too large")?;
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    let channels = info.color_type.samples() as u8;
    let (depth, samples) = match info.bit_depth {
        png::BitDepth::Sixteen => (
            16,
            buf.as_chunks::<2>()
                .0
                .iter()
                .map(|&b| u16::from_be_bytes(b))
                .collect(),
        ),
        png::BitDepth::Eight => (8, buf.iter().map(|&b| u16::from(b)).collect()),
        other => return Err(format!("not expanded: {other:?}")),
    };
    Ok(Pixels {
        width: info.width,
        height: info.height,
        channels,
        depth,
        samples,
    })
}

/// Decodes with the png crate into bytes, as a program using it would:
/// what the timings measure.
pub fn theirs_bytes(file: &[u8]) -> Vec<u8> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut buf).unwrap();
    buf
}

/// An image's samples as PNG stores them: bytes, 16-bit big-endian.
pub fn bytes(image: &Image) -> Vec<u8> {
    match image.samples() {
        Samples::Eight(v) => v.clone(),
        Samples::Sixteen(v) => v.iter().flat_map(|s| s.to_be_bytes()).collect(),
    }
}

/// Encodes with the png crate: adaptive filters, at its strongest
/// compression or its default.
pub fn theirs_encode(image: &Image, high: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width(), image.height());
    encoder.set_color(match image.channels() {
        Channels::Gray => png::ColorType::Grayscale,
        Channels::GrayAlpha => png::ColorType::GrayscaleAlpha,
        Channels::Rgb => png::ColorType::Rgb,
        Channels::Rgba => png::ColorType::Rgba,
    });
    encoder.set_depth(match image.depth() {
        Depth::Eight => png::BitDepth::Eight,
        Depth::Sixteen => png::BitDepth::Sixteen,
    });
    encoder.set_compression(if high {
        png::Compression::High
    } else {
        png::Compression::Balanced
    });
    encoder.set_filter(png::Filter::Adaptive);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&bytes(image)).unwrap();
    writer.finish().unwrap();
    out
}

/// Encodes with forgo_lib_png at a DEFLATE level.
pub fn ours_encode(image: &Image, level: u8) -> Vec<u8> {
    let options = forgo_lib_png::Options {
        level: forgo_lib_deflate::Level::new(level).unwrap(),
        ..forgo_lib_png::Options::new()
    };
    forgo_lib_png::encode(image, &options).unwrap()
}

/// A picture with the statistics of a photo, to time and compress: smooth
/// gradients and shapes, with a little noise.
pub fn photo(width: u32, height: u32, format: Format) -> Image {
    let mut image = Image::new(width, height, format).unwrap();
    let max = f64::from(format.depth.max());
    let channels = format.channels.count();
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut noise = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f64 / f64::from(1u32 << 24) - 0.5
    };
    let mut pixel = vec![0u16; channels];
    for y in 0..height {
        for x in 0..width {
            let (fx, fy) = (
                f64::from(x) / f64::from(width),
                f64::from(y) / f64::from(height),
            );
            let ring = ((fx - 0.4).hypot(fy - 0.6) * 18.0).sin() * 0.15;
            for (c, p) in pixel.iter_mut().enumerate() {
                let base = match c {
                    0 => 0.3 + 0.5 * fx + ring,
                    1 => 0.2 + 0.6 * fy - ring,
                    2 => 0.7 - 0.4 * fx * fy,
                    _ => 0.8 + 0.2 * fy,
                };
                let v = (base + noise() * 0.03).clamp(0.0, 1.0);
                *p = (v * max).round() as u16;
            }
            image.set_pixel(x, y, &pixel);
        }
    }
    image
}

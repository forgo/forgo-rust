//! Reading PNG files.

use alloc::vec;
use alloc::vec::Vec;

use forgo_lib_deflate::{Crc32, zlib};
use forgo_lib_image::{Channels, Image, Samples};

use crate::error::{Error, ErrorKind};
use crate::filter::unfilter;
use crate::interlace::{PASSES, pass_size};
use crate::types::{Chunk, ColorType, Header, Limits, Place, Transparency};
use crate::{Png, SIGNATURE};

/// One chunk of the file: where it starts, its type and its data.
struct Raw<'a> {
    start: usize,
    kind: [u8; 4],
    data: &'a [u8],
}

/// Reads the chunk at `at`, checking its length, type and CRC.
fn chunk(file: &[u8], at: usize) -> Result<Raw<'_>, Error> {
    let err = |kind| Error::new(kind, at);
    let head = file.get(at..at + 8).ok_or(err(ErrorKind::Truncated))?;
    let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if len > 0x7FFF_FFFF {
        return Err(err(ErrorKind::ChunkLength));
    }
    let kind = [head[4], head[5], head[6], head[7]];
    if !kind.iter().all(u8::is_ascii_alphabetic) {
        return Err(err(ErrorKind::ChunkType));
    }
    let data = file
        .get(at + 8..at + 8 + len)
        .ok_or(err(ErrorKind::Truncated))?;
    let crc = file
        .get(at + 8 + len..at + 12 + len)
        .ok_or(err(ErrorKind::Truncated))?;
    let mut c = Crc32::new();
    c.update(&kind);
    c.update(data);
    if c.finish() != u32::from_be_bytes([crc[0], crc[1], crc[2], crc[3]]) {
        return Err(err(ErrorKind::ChunkCrc));
    }
    Ok(Raw {
        start: at,
        kind,
        data,
    })
}

fn header(data: &[u8]) -> Option<Header> {
    let [
        w0,
        w1,
        w2,
        w3,
        h0,
        h1,
        h2,
        h3,
        depth,
        color,
        compression,
        filter,
        interlace,
    ] = *data
    else {
        return None;
    };
    let width = u32::from_be_bytes([w0, w1, w2, w3]);
    let height = u32::from_be_bytes([h0, h1, h2, h3]);
    let color_type = ColorType::from_code(color)?;
    let ok = (1..=0x7FFF_FFFF).contains(&width)
        && (1..=0x7FFF_FFFF).contains(&height)
        && color_type.allows(depth)
        && compression == 0
        && filter == 0
        && interlace <= 1;
    ok.then_some(Header {
        width,
        height,
        bit_depth: depth,
        color_type,
        interlaced: interlace == 1,
    })
}

/// The decoded image data's length: each pass's rows, each with its
/// filter byte.
fn data_len(h: &Header) -> Option<usize> {
    let (w, ht) = (h.width as usize, h.height as usize);
    if !h.interlaced {
        return ht.checked_mul(h.row_bytes(w).checked_add(1)?);
    }
    let mut total = 0usize;
    for pass in 0..PASSES {
        let (pw, ph) = pass_size(pass, w, ht);
        if pw > 0 && ph > 0 {
            total = total.checked_add(ph.checked_mul(h.row_bytes(pw) + 1)?)?;
        }
    }
    Some(total)
}

/// Reads a PNG file, within the default [`Limits`].
pub fn decode(file: &[u8]) -> Result<Png, Error> {
    decode_with(file, Limits::new())
}

/// Reads a PNG file, within `limits`.
pub fn decode_with(file: &[u8], limits: Limits) -> Result<Png, Error> {
    if file.get(..8) != Some(&SIGNATURE[..]) {
        return Err(Error::new(ErrorKind::Signature, 0));
    }
    let mut at = 8;
    let mut head: Option<Header> = None;
    let mut palette: Option<Vec<[u8; 3]>> = None;
    let mut trns: Option<Raw<'_>> = None;
    let mut chunks = Vec::new();
    // The IDAT chunks' data, joined; where the first one is; and whether
    // they have started, and ended (another chunk came after them).
    let mut idat = Vec::new();
    let mut idat_at = 0;
    let (mut in_data, mut after_data) = (false, false);
    loop {
        let c = chunk(file, at)?;
        let err = |kind| Error::new(kind, c.start);
        at += 12 + c.data.len();
        if head.is_none() && &c.kind != b"IHDR" {
            return Err(err(ErrorKind::ChunkOrder));
        }
        if &c.kind != b"IDAT" && in_data {
            in_data = false;
            after_data = true;
        }
        match &c.kind {
            b"IHDR" => {
                if head.is_some() {
                    return Err(err(ErrorKind::ChunkOrder));
                }
                head = Some(header(c.data).ok_or(err(ErrorKind::InvalidHeader))?);
            }
            b"PLTE" => {
                let h = head.as_ref().ok_or(err(ErrorKind::ChunkOrder))?;
                if palette.is_some() || in_data || after_data || trns.is_some() {
                    return Err(err(ErrorKind::ChunkOrder));
                }
                let entries = c.data.len() / 3;
                let most = match h.color_type {
                    ColorType::Palette => 1 << h.bit_depth,
                    _ => 256,
                };
                if c.data.len() % 3 != 0
                    || entries == 0
                    || entries > most
                    || matches!(h.color_type, ColorType::Gray | ColorType::GrayAlpha)
                {
                    return Err(err(ErrorKind::InvalidPalette));
                }
                palette = Some(c.data.as_chunks::<3>().0.to_vec());
            }
            b"IDAT" => {
                if after_data {
                    return Err(err(ErrorKind::ChunkOrder));
                }
                if !in_data {
                    in_data = true;
                    idat_at = c.start;
                }
                idat.extend_from_slice(c.data);
            }
            b"IEND" => break,
            b"tRNS" if trns.is_none() && !in_data && !after_data => trns = Some(c),
            _ => {
                if c.kind[0].is_ascii_uppercase() {
                    return Err(err(ErrorKind::UnknownCriticalChunk));
                }
                if &c.kind == b"tRNS" {
                    return Err(err(ErrorKind::ChunkOrder));
                }
                let place = if after_data {
                    Place::AfterData
                } else if palette.is_some() {
                    Place::BeforeData
                } else {
                    Place::BeforePalette
                };
                chunks.push(Chunk {
                    kind: c.kind,
                    data: c.data.to_vec(),
                    place,
                });
            }
        }
    }
    // The loop starts at IHDR, so there is a header.
    let h = head.ok_or(Error::new(ErrorKind::ChunkOrder, 8))?;
    if !in_data && !after_data {
        return Err(Error::new(ErrorKind::MissingData, at));
    }
    if h.color_type == ColorType::Palette && palette.is_none() {
        return Err(Error::new(ErrorKind::MissingPalette, at));
    }
    let transparency = match trns {
        None => None,
        Some(t) => transparency(&h, palette.as_deref(), t, &mut chunks)?,
    };

    // Room for the data and the pixels, within the limits.
    let len = data_len(&h).ok_or(Error::new(ErrorKind::TooLarge, idat_at))?;
    let out_channels = match (h.color_type, &transparency) {
        (ColorType::Palette, Some(_)) => Channels::Rgba,
        (ColorType::Palette, None) => Channels::Rgb,
        (ColorType::Gray, _) => Channels::Gray,
        (ColorType::GrayAlpha, _) => Channels::GrayAlpha,
        (ColorType::Rgb, _) => Channels::Rgb,
        (ColorType::Rgba, _) => Channels::Rgba,
    };
    let sample_bytes = if h.bit_depth == 16 { 2 } else { 1 };
    let pixel_bytes = (h.width as usize)
        .checked_mul(h.height as usize)
        .and_then(|n| n.checked_mul(out_channels.count() * sample_bytes));
    match pixel_bytes {
        Some(p) if p <= limits.max_bytes && len <= limits.max_bytes => {}
        _ => return Err(Error::new(ErrorKind::TooLarge, idat_at)),
    }

    let limits = forgo_lib_deflate::Limits::new()
        .max_output(len)
        .expect_output(len);
    let mut raw = zlib::decompress_with(&idat, limits)
        .map_err(|e| {
            let kind = match e.kind() {
                forgo_lib_deflate::ErrorKind::OutputLimit => ErrorKind::DataLength,
                k => ErrorKind::Compressed(k),
            };
            Error::new(kind, idat_at)
        })?
        .data;
    if raw.len() != len {
        return Err(Error::new(ErrorKind::DataLength, idat_at));
    }

    let image = pixels(
        &h,
        &mut raw,
        palette.as_deref(),
        &transparency,
        out_channels,
    )
    .map_err(|kind| Error::new(kind, idat_at))?;
    Ok(Png {
        header: h,
        image,
        palette,
        transparency,
        chunks,
    })
}

/// tRNS, checked against the color type. In an image with alpha it means
/// nothing: it's kept as an ordinary chunk, as libpng ignores it.
fn transparency(
    h: &Header,
    palette: Option<&[[u8; 3]]>,
    t: Raw<'_>,
    chunks: &mut Vec<Chunk>,
) -> Result<Option<Transparency>, Error> {
    let bad = Error::new(ErrorKind::InvalidTransparency, t.start);
    let d = t.data;
    let be = |i: usize| u16::from_be_bytes([d[i], d[i + 1]]);
    Ok(Some(match h.color_type {
        ColorType::Gray if d.len() == 2 => Transparency::Gray(be(0)),
        ColorType::Rgb if d.len() == 6 => Transparency::Rgb(be(0), be(2), be(4)),
        ColorType::Palette if d.len() <= palette.map_or(0, <[_]>::len) => {
            Transparency::Palette(d.to_vec())
        }
        ColorType::GrayAlpha | ColorType::Rgba => {
            let place = if palette.is_some() {
                Place::BeforeData
            } else {
                Place::BeforePalette
            };
            chunks.push(Chunk {
                kind: *b"tRNS",
                data: d.to_vec(),
                place,
            });
            return Ok(None);
        }
        _ => return Err(bad),
    }))
}

/// Unfilters `raw` (pass by pass, row by row) and lays its pixels out.
fn pixels(
    h: &Header,
    raw: &mut [u8],
    palette: Option<&[[u8; 3]]>,
    transparency: &Option<Transparency>,
    channels: Channels,
) -> Result<Image, ErrorKind> {
    let (w, ht) = (h.width as usize, h.height as usize);
    let oc = channels.count();
    let mut out = if h.bit_depth == 16 {
        Samples::Sixteen(vec![0; w * ht * oc])
    } else {
        Samples::Eight(vec![0; w * ht * oc])
    };
    let alphas: &[u8] = match transparency {
        Some(Transparency::Palette(a)) => a,
        _ => &[],
    };
    let palette = palette.unwrap_or(&[]);
    let bpp = h.pixel_bits().div_ceil(8);
    let passes: &[(usize, usize, usize, usize)] = if h.interlaced {
        &crate::interlace::ADAM7
    } else {
        &[(0, 0, 1, 1)]
    };
    let mut at = 0;
    for (pass, &(x0, y0, dx, dy)) in passes.iter().enumerate() {
        let (pw, ph) = if h.interlaced {
            pass_size(pass, w, ht)
        } else {
            (w, ht)
        };
        if pw == 0 || ph == 0 {
            continue;
        }
        let rb = h.row_bytes(pw);
        let mut prev = vec![0u8; rb];
        for j in 0..ph {
            let (kind, row) = raw[at..at + 1 + rb]
                .split_first_mut()
                .ok_or(ErrorKind::DataLength)?;
            if !unfilter(*kind, row, &prev, bpp) {
                return Err(ErrorKind::InvalidFilter);
            }
            place_row(
                h,
                row,
                &mut out,
                w,
                oc,
                (y0 + j * dy, x0, dx, pw),
                palette,
                alphas,
            )?;
            prev.copy_from_slice(row);
            at += 1 + rb;
        }
    }
    Image::from_samples(h.width, h.height, channels, out).map_err(|_| ErrorKind::TooLarge)
}

/// Lays one unfiltered row's `pw` pixels out at row `y`, from column `x0`
/// every `dx`.
#[allow(clippy::too_many_arguments)]
fn place_row(
    h: &Header,
    row: &[u8],
    out: &mut Samples,
    width: usize,
    oc: usize,
    (y, x0, dx, pw): (usize, usize, usize, usize),
    palette: &[[u8; 3]],
    alphas: &[u8],
) -> Result<(), ErrorKind> {
    let d = h.bit_depth as usize;
    let s = h.color_type.samples();
    let base = y * width;
    let bits = |i: usize| -> usize {
        let bit = i * d;
        ((row[bit / 8] >> (8 - d - bit % 8)) & ((1u16 << d) - 1) as u8) as usize
    };
    match out {
        Samples::Sixteen(o) if dx == 1 => {
            let dst = (base + x0) * oc;
            let (pairs, _) = row[..pw * s * 2].as_chunks::<2>();
            for (o, &b) in o[dst..dst + pw * s].iter_mut().zip(pairs) {
                *o = u16::from_be_bytes(b);
            }
        }
        Samples::Sixteen(o) => {
            for i in 0..pw {
                let dst = (base + x0 + i * dx) * oc;
                for c in 0..s {
                    let k = (i * s + c) * 2;
                    o[dst + c] = u16::from_be_bytes([row[k], row[k + 1]]);
                }
            }
        }
        Samples::Eight(o) => {
            if h.color_type == ColorType::Palette {
                // Under 8 bits the row is packed, shorter than `pw`.
                #[allow(clippy::needless_range_loop)]
                for i in 0..pw {
                    let idx = if d == 8 { row[i] as usize } else { bits(i) };
                    let e = palette.get(idx).ok_or(ErrorKind::InvalidIndex)?;
                    let dst = (base + x0 + i * dx) * oc;
                    o[dst..dst + 3].copy_from_slice(e);
                    if oc == 4 {
                        o[dst + 3] = alphas.get(idx).copied().unwrap_or(255);
                    }
                }
            } else if d < 8 {
                // Gray at 1, 2 or 4 bits, scaled to 8: × 255, 85 or 17.
                let scale = (255 / ((1 << d) - 1)) as u8;
                for i in 0..pw {
                    o[base + x0 + i * dx] = bits(i) as u8 * scale;
                }
            } else if dx == 1 {
                let dst = (base + x0) * oc;
                o[dst..dst + pw * s].copy_from_slice(&row[..pw * s]);
            } else {
                for i in 0..pw {
                    let dst = (base + x0 + i * dx) * oc;
                    o[dst..dst + s].copy_from_slice(&row[i * s..i * s + s]);
                }
            }
        }
    }
    Ok(())
}

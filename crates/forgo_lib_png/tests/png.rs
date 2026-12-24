//! Decoding and encoding beyond PngSuite: limits, chunks kept in place,
//! the encoder's options, and damaged files.

use forgo_lib_image::{Format, Image};
use forgo_lib_png::{
    Chunk, ColorType, ErrorKind, Limits, Options, Place, SIGNATURE, Transparency, decode,
    decode_with, encode,
};

fn picture(width: u32, height: u32, format: Format) -> Image {
    let mut image = Image::new(width, height, format).unwrap();
    let max = u32::from(format.depth.max());
    let channels = format.channels.count();
    let mut pixel = vec![0u16; channels];
    for y in 0..height {
        for x in 0..width {
            for (c, p) in pixel.iter_mut().enumerate() {
                let v = u64::from(x * 7 + y * 13 + c as u32 * 31) * 2_654_435_761;
                *p = (v % u64::from(max + 1)) as u16;
            }
            image.set_pixel(x, y, &pixel);
        }
    }
    image
}

const FORMATS: [Format; 8] = [
    Format::GRAY8,
    Format::GRAY_ALPHA8,
    Format::RGB8,
    Format::RGBA8,
    Format::GRAY16,
    Format::GRAY_ALPHA16,
    Format::RGB16,
    Format::RGBA16,
];

#[test]
fn every_format_size_level_and_interlacing_round_trips() {
    for format in FORMATS {
        for (w, h) in [(1, 1), (1, 9), (9, 1), (5, 5), (8, 8), (33, 17)] {
            let image = picture(w, h, format);
            for level in [0, 1, 6, 10] {
                for interlaced in [false, true] {
                    let options = Options {
                        level: forgo_lib_deflate::Level::new(level).unwrap(),
                        interlaced,
                        ..Options::new()
                    };
                    let png = decode(&encode(&image, &options).unwrap()).unwrap();
                    assert_eq!(png.image, image, "{format:?} {w}x{h} {level} {interlaced}");
                    assert_eq!(png.header.interlaced, interlaced);
                    assert_eq!(png.header.bit_depth as u32, format.depth.bits());
                }
            }
        }
    }
}

#[test]
fn large_images_are_split_into_idat_chunks() {
    let image = picture(300, 300, Format::RGB8);
    let options = Options {
        level: forgo_lib_deflate::Level::new(0).unwrap(),
        ..Options::new()
    };
    let file = encode(&image, &options).unwrap();
    let idats = file.windows(4).filter(|w| w == b"IDAT").count();
    assert!(idats > 10, "{idats} IDAT chunks");
    assert_eq!(decode(&file).unwrap().image, image);
}

#[test]
fn chunks_are_kept_where_they_were() {
    let chunk = |kind: &[u8; 4], data: &[u8], place| Chunk {
        kind: *kind,
        data: data.to_vec(),
        place,
    };
    let chunks = vec![
        chunk(b"gAMA", &45455u32.to_be_bytes(), Place::BeforePalette),
        chunk(b"tEXt", b"Title\0A test", Place::BeforeData),
        chunk(b"pHYs", &[0, 0, 11, 19, 0, 0, 11, 19, 1], Place::BeforeData),
        chunk(b"tIME", &[7, 234, 12, 24, 6, 0, 0], Place::AfterData),
        chunk(b"zzZz", b"private, safe to copy", Place::AfterData),
    ];
    let image = picture(4, 4, Format::RGB8);
    let options = Options {
        chunks: chunks.clone(),
        palette: Some(vec![[1, 2, 3], [4, 5, 6]]),
        transparency: Some(Transparency::Rgb(1, 2, 3)),
        ..Options::new()
    };
    let file = encode(&image, &options).unwrap();
    let png = decode(&file).unwrap();
    assert_eq!(png.chunks, chunks);
    assert_eq!(png.palette, Some(vec![[1, 2, 3], [4, 5, 6]]));
    assert_eq!(png.transparency, Some(Transparency::Rgb(1, 2, 3)));
    // The order in the file: gAMA, PLTE, tRNS, tEXt, pHYs, IDAT, tIME.
    let at = |kind: &[u8]| file.windows(4).position(|w| w == kind).unwrap();
    let order = [
        b"gAMA", b"PLTE", b"tRNS", b"tEXt", b"pHYs", b"IDAT", b"tIME", b"zzZz", b"IEND",
    ];
    assert!(order.windows(2).all(|p| at(p[0]) < at(p[1])));
}

#[test]
fn transparency_that_doesnt_fit_the_image_isnt_written() {
    let image = picture(2, 2, Format::RGBA8);
    let options = Options {
        transparency: Some(Transparency::Gray(3)),
        palette: Some(vec![[0, 0, 0]]),
        ..Options::new()
    };
    let png = decode(&encode(&image, &options).unwrap()).unwrap();
    assert_eq!(png.transparency, None);
    assert_eq!(png.header.color_type, ColorType::Rgba);

    // PLTE in a gray image isn't allowed.
    let image = picture(2, 2, Format::GRAY8);
    let png = decode(&encode(&image, &options).unwrap()).unwrap();
    assert_eq!(png.palette, None);
}

#[test]
fn limits_refuse_large_images_before_decoding_them() {
    let image = picture(64, 64, Format::RGBA16);
    let file = encode(&image, &Options::new()).unwrap();
    assert!(decode_with(&file, Limits::new().max_bytes(64 * (1 + 64 * 8))).is_ok());
    let err = decode_with(&file, Limits::new().max_bytes(64 * 64 * 4)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::TooLarge);

    // A header claiming 2^31 × 2^31 pixels, with no data to back it.
    let mut file = SIGNATURE.to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(1u32 << 31).to_be_bytes());
    ihdr.extend_from_slice(&(1u32 << 31).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_chunk(&mut file, b"IHDR", &ihdr);
    push_chunk(&mut file, b"IEND", &[]);
    assert!(decode(&file).is_err());
}

fn push_chunk(file: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    file.extend_from_slice(&(data.len() as u32).to_be_bytes());
    file.extend_from_slice(kind);
    file.extend_from_slice(data);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(data);
    file.extend_from_slice(&forgo_lib_deflate::crc32(&crc_input).to_be_bytes());
}

/// A file's chunks: type and data.
type Chunks = Vec<([u8; 4], Vec<u8>)>;

/// The chunks of a file, re-assembled with fresh CRCs.
fn rebuild(chunks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut file = SIGNATURE.to_vec();
    for (kind, data) in chunks {
        push_chunk(&mut file, kind, data);
    }
    file
}

fn split(file: &[u8]) -> Chunks {
    let mut chunks = Vec::new();
    let mut p = 8;
    while p < file.len() {
        let n = u32::from_be_bytes(file[p..p + 4].try_into().unwrap()) as usize;
        chunks.push((
            file[p + 4..p + 8].try_into().unwrap(),
            file[p + 8..p + 8 + n].to_vec(),
        ));
        p += 12 + n;
    }
    chunks
}

#[test]
fn malformed_files_are_rejected_for_their_reason() {
    let image = picture(4, 4, Format::RGB8);
    let good = split(&encode(&image, &Options::new()).unwrap());
    let with = |f: &dyn Fn(&mut Chunks)| {
        let mut chunks = good.clone();
        f(&mut chunks);
        decode(&rebuild(&chunks)).map(|_| ()).map_err(|e| e.kind())
    };
    assert_eq!(with(&|_| {}), Ok(()));
    // No IEND.
    assert_eq!(
        with(&|c| {
            c.pop();
        }),
        Err(ErrorKind::Truncated)
    );
    // An unknown critical chunk.
    assert_eq!(
        with(&|c| c.insert(1, (*b"ABCD", vec![]))),
        Err(ErrorKind::UnknownCriticalChunk)
    );
    // An unknown ancillary chunk is fine.
    assert_eq!(with(&|c| c.insert(1, (*b"abcd", vec![1]))), Ok(()));
    // A second IHDR.
    assert_eq!(
        with(&|c| {
            let ihdr = c[0].clone();
            c.insert(1, ihdr);
        }),
        Err(ErrorKind::ChunkOrder)
    );
    // A filter type past 4.
    assert_eq!(
        with(&|c| {
            let idat = c.iter_mut().find(|(k, _)| k == b"IDAT").unwrap();
            let mut raw = forgo_lib_deflate::zlib::decompress(&idat.1).unwrap();
            raw[0] = 5;
            idat.1 = forgo_lib_deflate::zlib::compress(&raw, forgo_lib_deflate::Level::DEFAULT);
        }),
        Err(ErrorKind::InvalidFilter)
    );
    // Too little data, and too much.
    for extra in [-1i32, 1] {
        assert_eq!(
            with(&|c| {
                let idat = c.iter_mut().find(|(k, _)| k == b"IDAT").unwrap();
                let mut raw = forgo_lib_deflate::zlib::decompress(&idat.1).unwrap();
                if extra < 0 {
                    raw.pop();
                } else {
                    raw.push(0);
                }
                idat.1 = forgo_lib_deflate::zlib::compress(&raw, forgo_lib_deflate::Level::DEFAULT);
            }),
            Err(ErrorKind::DataLength),
            "{extra}"
        );
    }
    // Data after IEND is ignored.
    let mut file = rebuild(&good);
    file.extend_from_slice(b"trailing bytes");
    assert!(decode(&file).is_ok());
}

#[test]
fn palette_indices_past_the_palette_are_rejected() {
    // A 2×1 palette image whose second pixel names entry 1 of a
    // one-entry palette.
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&2u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 3, 0, 0, 0]);
    let raw = [0u8, 0, 1];
    let file = rebuild(&[
        (*b"IHDR", ihdr),
        (*b"PLTE", vec![10, 20, 30]),
        (
            *b"IDAT",
            forgo_lib_deflate::zlib::compress(&raw, forgo_lib_deflate::Level::DEFAULT),
        ),
        (*b"IEND", vec![]),
    ]);
    assert_eq!(decode(&file).unwrap_err().kind(), ErrorKind::InvalidIndex);
}

/// xorshift, for damage that is the same on every run.
struct Rng(u64);

impl Rng {
    fn step(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn damaged_files_never_panic() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for format in FORMATS {
        for interlaced in [false, true] {
            let options = Options {
                interlaced,
                ..Options::new()
            };
            let file = encode(&picture(13, 11, format), &options).unwrap();
            for n in 0..file.len() {
                let _ = decode(&file[..n]);
            }
            for _ in 0..300 {
                let mut bad = file.clone();
                let bit = rng.step() as usize % (bad.len() * 8);
                bad[bit / 8] ^= 1 << (bit % 8);
                let _ = decode(&bad);
            }
            // Damage that keeps the CRCs right, so the chunk's contents
            // are what is tested.
            let chunks = split(&file);
            for _ in 0..300 {
                let mut chunks = chunks.clone();
                let i = rng.step() as usize % chunks.len();
                if chunks[i].1.is_empty() {
                    continue;
                }
                let j = rng.step() as usize % chunks[i].1.len();
                chunks[i].1[j] = rng.step() as u8;
                let _ = decode(&rebuild(&chunks));
            }
        }
    }
    for _ in 0..2000 {
        let len = rng.step() as usize % 200;
        let mut file = SIGNATURE.to_vec();
        file.extend((0..len).map(|_| rng.step() as u8));
        let _ = decode(&file);
    }
}

//! PNG files built byte by byte from the specification (W3C PNG, Third
//! Edition) by `build/`, with nothing from this crate's encoder or from
//! outside. The pixels each must decode to come straight from the samples
//! written.
//!
//! - Every color type and bit depth the specification allows, interlaced
//!   and not, at sizes that leave Adam7's passes empty or ragged, under
//!   each of the five filters, with IDAT split every way (one-byte and
//!   empty chunks included).
//! - Palettes with and without tRNS; gray and RGB tRNS colors.
//! - Every way a file can be malformed that the specification names, each
//!   rejected for its reason.

mod build;

use build::*;
use forgo_lib_png::{ColorType, ErrorKind, Transparency, decode};

// --- What decodes -------------------------------------------------------

#[test]
fn every_color_type_depth_size_interlace_and_filter() {
    let mut rng = XorShift64(0x1234_5678_9abc_def1);
    // Sizes that leave some passes empty (1×1 has only pass 1), ragged
    // ones, and ones past a whole 8×8 block.
    let sizes = [
        (1, 1),
        (1, 7),
        (7, 1),
        (2, 2),
        (3, 5),
        (5, 3),
        (8, 8),
        (9, 9),
        (13, 4),
        (33, 17),
    ];
    let mut files = 0;
    for (color, depths) in ALLOWED {
        for &depth in depths {
            for (w, h) in sizes {
                for interlaced in [false, true] {
                    let spec = random_spec(w, h, depth, color, interlaced, &mut rng);
                    let palette: Vec<[u8; 3]> = (0..256)
                        .map(|_| {
                            [
                                rng.next_u64() as u8,
                                rng.next_u64() as u8,
                                rng.next_u64() as u8,
                            ]
                        })
                        .collect();
                    let palette = &palette[..(1usize << depth).min(256)];
                    let mut before = Vec::new();
                    if color == 3 {
                        before.push((b"PLTE", palette.iter().flatten().copied().collect()));
                    }
                    let want = expected(&spec, palette, None);
                    // Each filter alone, and all five in turn.
                    for filters in [&[0u8][..], &[1], &[2], &[3], &[4], &[0, 1, 2, 3, 4]] {
                        let idat = zlib_stored(&spec.data(filters));
                        let name = format!(
                            "color {color}, depth {depth}, {w}×{h}, interlaced {interlaced}, filters {filters:?}"
                        );
                        check(
                            &name,
                            &file(&spec, &before, &idat, &[1 << 20]),
                            &spec,
                            &want,
                        );
                        files += 1;
                    }
                }
            }
        }
    }
    assert_eq!(files, 15 * 10 * 2 * 6);
}

#[test]
fn idat_split_every_way() {
    let mut rng = XorShift64(77);
    let spec = random_spec(17, 11, 8, 2, true, &mut rng);
    let want = expected(&spec, &[], None);
    let idat = zlib_stored(&spec.data(&[4, 1, 0]));
    for split in [
        &[1usize][..],
        &[2],
        &[3, 1],
        &[7, 0, 5],
        &[100],
        &[idat.len()],
    ] {
        // A zero in `split` writes an empty IDAT chunk, which is allowed.
        let mut bytes = SIGNATURE.to_vec();
        chunk(&mut bytes, b"IHDR", &ihdr(17, 11, 8, 2, 1));
        let mut rest = &idat[..];
        let mut i = 0;
        while !rest.is_empty() {
            let n = split[i % split.len()].min(rest.len());
            chunk(&mut bytes, b"IDAT", &rest[..n]);
            rest = &rest[n..];
            i += 1;
        }
        chunk(&mut bytes, b"IEND", &[]);
        check(&format!("split {split:?}"), &bytes, &spec, &want);
    }
    // Compressed by this repository's DEFLATE at every level, not stored.
    let raw = spec.data(&[4, 1, 0]);
    for level in 0..=10 {
        let idat =
            forgo_lib_deflate::zlib::compress(&raw, forgo_lib_deflate::Level::new(level).unwrap());
        check(
            &format!("level {level}"),
            &file(&spec, &[], &idat, &[1000]),
            &spec,
            &want,
        );
    }
}

#[test]
fn palettes_and_transparency() {
    let mut rng = XorShift64(5);
    // A palette of 5 entries with alpha for the first 3: the others are
    // opaque.
    let palette = [
        [10, 20, 30],
        [40, 50, 60],
        [70, 80, 90],
        [100, 110, 120],
        [130, 140, 150],
    ];
    let alphas = [0u8, 128, 255];
    let mut spec = random_spec(6, 6, 4, 3, false, &mut rng);
    for p in &mut spec.pixels {
        p[0] %= 5;
    }
    let before = vec![
        (
            b"PLTE",
            palette.iter().flatten().copied().collect::<Vec<u8>>(),
        ),
        (b"tRNS", alphas.to_vec()),
    ];
    let idat = zlib_stored(&spec.data(&[0]));
    let bytes = file(&spec, &before, &idat, &[1 << 20]);
    check(
        "palette with tRNS",
        &bytes,
        &spec,
        &expected(&spec, &palette, Some(&alphas)),
    );
    let png = decode(&bytes).unwrap();
    assert_eq!(png.palette.as_deref(), Some(&palette[..]));
    assert_eq!(
        png.transparency,
        Some(Transparency::Palette(alphas.to_vec()))
    );

    // A gray key and an RGB key are reported, not applied.
    let spec = random_spec(4, 4, 16, 0, false, &mut rng);
    let bytes = file(
        &spec,
        &[(b"tRNS", vec![0x12, 0x34])],
        &zlib_stored(&spec.data(&[2])),
        &[1 << 20],
    );
    let png = decode(&bytes).unwrap();
    assert_eq!(png.transparency, Some(Transparency::Gray(0x1234)));
    check("gray with tRNS", &bytes, &spec, &expected(&spec, &[], None));
    let spec = random_spec(4, 4, 8, 2, false, &mut rng);
    let bytes = file(
        &spec,
        &[(b"tRNS", vec![0, 1, 0, 2, 0, 3])],
        &zlib_stored(&spec.data(&[3])),
        &[1 << 20],
    );
    assert_eq!(
        decode(&bytes).unwrap().transparency,
        Some(Transparency::Rgb(1, 2, 3))
    );

    // A suggested palette in an RGB image is kept, and changes nothing.
    let bytes = file(
        &spec,
        &[(b"PLTE", vec![1, 2, 3, 4, 5, 6])],
        &zlib_stored(&spec.data(&[0])),
        &[1 << 20],
    );
    let png = decode(&bytes).unwrap();
    assert_eq!(png.palette, Some(vec![[1, 2, 3], [4, 5, 6]]));
    assert_eq!(png.header.color_type, ColorType::Rgb);
    check(
        "RGB with a suggested palette",
        &bytes,
        &spec,
        &expected(&spec, &[], None),
    );
}

#[test]
fn ancillary_chunks_are_kept_and_data_after_iend_ignored() {
    let mut rng = XorShift64(9);
    let spec = random_spec(3, 3, 8, 0, false, &mut rng);
    let mut bytes = file(
        &spec,
        &[
            (b"tEXt", b"Comment\0made by the test".to_vec()),
            (b"prVt", vec![1, 2, 3]),
        ],
        &zlib_stored(&spec.data(&[0])),
        &[1 << 20],
    );
    bytes.extend_from_slice(b"anything at all");
    let png = decode(&bytes).unwrap();
    let kinds: Vec<&[u8; 4]> = png.chunks.iter().map(|c| &c.kind).collect();
    assert_eq!(kinds, [b"tEXt", b"prVt"]);
}

// --- What is rejected ---------------------------------------------------

/// A valid 4×4 RGB file's chunks, to break one way at a time.
/// A file's chunks, in order: each one's type and data.
type Chunks = Vec<([u8; 4], Vec<u8>)>;

fn good() -> Chunks {
    let mut rng = XorShift64(3);
    let spec = random_spec(4, 4, 8, 2, false, &mut rng);
    vec![
        (*b"IHDR", ihdr(4, 4, 8, 2, 0)),
        (*b"IDAT", zlib_stored(&spec.data(&[0]))),
        (*b"IEND", vec![]),
    ]
}

fn build(chunks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = SIGNATURE.to_vec();
    for (kind, data) in chunks {
        chunk(&mut out, kind, data);
    }
    out
}

fn kind(bytes: &[u8]) -> Result<(), ErrorKind> {
    decode(bytes).map(|_| ()).map_err(|e| e.kind())
}

#[test]
fn signatures() {
    let ok = build(&good());
    assert_eq!(kind(&ok), Ok(()));
    for i in 0..8 {
        let mut bad = ok.clone();
        bad[i] ^= 0x20;
        assert_eq!(kind(&bad), Err(ErrorKind::Signature), "byte {i}");
    }
    // What text-mode transfers do (§12.12): CR-LF to LF, LF to CR-LF, and
    // the high bit stripped.
    for sig in [
        &b"\x89PNG\n\x1a\n"[..],
        b"\x89PNG\r\r\n\x1a\r\n",
        b"\x09PNG\r\n\x1a\n",
    ] {
        let mut bad = sig.to_vec();
        bad.extend_from_slice(&ok[8..]);
        assert_eq!(kind(&bad), Err(ErrorKind::Signature));
    }
    assert_eq!(kind(&[]), Err(ErrorKind::Signature));
}

#[test]
fn headers() {
    let with_ihdr = |data: Vec<u8>| {
        let mut c = good();
        c[0].1 = data;
        kind(&build(&c))
    };
    let invalid = Err(ErrorKind::InvalidHeader);
    // Color types the specification doesn't define.
    for color in [1, 5, 7, 8, 9, 255] {
        assert_eq!(with_ihdr(ihdr(4, 4, 8, color, 0)), invalid, "color {color}");
    }
    // Depths a color type doesn't allow.
    for (color, depth) in [
        (0, 0),
        (0, 3),
        (0, 32),
        (2, 1),
        (2, 4),
        (3, 16),
        (4, 4),
        (6, 2),
        (2, 99),
    ] {
        assert_eq!(
            with_ihdr(ihdr(4, 4, depth, color, 0)),
            invalid,
            "color {color} depth {depth}"
        );
    }
    // Zero, and past 2³¹ − 1.
    for (w, h) in [(0, 4), (4, 0), (0x8000_0000, 4), (4, 0xFFFF_FFFF)] {
        assert_eq!(with_ihdr(ihdr(w, h, 8, 2, 0)), invalid, "{w}×{h}");
    }
    // Compression, filter and interlace methods past those defined.
    let mut h = ihdr(4, 4, 8, 2, 0);
    h[10] = 1;
    assert_eq!(with_ihdr(h.clone()), invalid);
    h[10] = 0;
    h[11] = 1;
    assert_eq!(with_ihdr(h.clone()), invalid);
    h[11] = 0;
    h[12] = 2;
    assert_eq!(with_ihdr(h), invalid);
    // The wrong length.
    assert_eq!(with_ihdr(ihdr(4, 4, 8, 2, 0)[..12].to_vec()), invalid);
    let mut long = ihdr(4, 4, 8, 2, 0);
    long.push(0);
    assert_eq!(with_ihdr(long), invalid);
}

#[test]
fn chunks_and_their_order() {
    let edit = |f: &dyn Fn(&mut Chunks)| {
        let mut c = good();
        f(&mut c);
        kind(&build(&c))
    };
    // A wrong CRC, in each chunk.
    for i in 0..3 {
        let mut bytes = build(&good());
        let mut at = 8;
        for _ in 0..i {
            at += 12 + u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        }
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        bytes[at + 8 + len] ^= 1;
        assert_eq!(kind(&bytes), Err(ErrorKind::ChunkCrc), "chunk {i}");
    }
    // A type that isn't four letters.
    assert_eq!(
        edit(&|c| c.insert(1, (*b"a1cd", vec![]))),
        Err(ErrorKind::ChunkType)
    );
    // An unknown critical chunk; an unknown ancillary one is fine.
    assert_eq!(
        edit(&|c| c.insert(1, (*b"CRIT", vec![]))),
        Err(ErrorKind::UnknownCriticalChunk)
    );
    assert_eq!(edit(&|c| c.insert(1, (*b"anci", vec![]))), Ok(()));
    // IHDR not first, or twice.
    assert_eq!(edit(&|c| c.swap(0, 1)), Err(ErrorKind::ChunkOrder));
    assert_eq!(
        edit(&|c| c.insert(1, c[0].clone())),
        Err(ErrorKind::ChunkOrder)
    );
    // IDAT chunks not in a row.
    assert_eq!(
        edit(&|c| {
            let data = c[1].1.clone();
            let (a, b) = data.split_at(5);
            c[1].1 = a.to_vec();
            c.insert(2, (*b"tEXt", b"k\0v".to_vec()));
            c.insert(3, (*b"IDAT", b.to_vec()));
        }),
        Err(ErrorKind::ChunkOrder)
    );
    // No IDAT; no IEND; a length past 2³¹ − 1.
    assert_eq!(
        edit(&|c| {
            c.remove(1);
        }),
        Err(ErrorKind::MissingData)
    );
    assert_eq!(
        edit(&|c| {
            c.pop();
        }),
        Err(ErrorKind::Truncated)
    );
    let mut bytes = build(&good());
    bytes[33..37].copy_from_slice(&0x8000_0000u32.to_be_bytes());
    assert_eq!(kind(&bytes), Err(ErrorKind::ChunkLength));
    // Every prefix of a file is rejected.
    let bytes = build(&good());
    for n in 0..bytes.len() {
        assert!(kind(&bytes[..n]).is_err(), "{n} bytes");
    }
}

#[test]
fn palettes_that_break_the_rules() {
    let palette_file = |depth: u8, before: Chunks, indices: &[u16]| {
        let spec = Spec {
            width: indices.len(),
            height: 1,
            depth,
            color: 3,
            interlaced: false,
            pixels: indices.iter().map(|&i| vec![i]).collect(),
        };
        let mut c = vec![(*b"IHDR", ihdr(indices.len() as u32, 1, depth, 3, 0))];
        c.extend(before);
        c.push((*b"IDAT", zlib_stored(&spec.data(&[0]))));
        c.push((*b"IEND", vec![]));
        kind(&build(&c))
    };
    let plte = |n: usize| (*b"PLTE", vec![7u8; n * 3]);
    assert_eq!(palette_file(8, vec![plte(2)], &[0, 1]), Ok(()));
    // No PLTE in a palette image.
    assert_eq!(
        palette_file(8, vec![], &[0]),
        Err(ErrorKind::MissingPalette)
    );
    // No entries; not whole entries; more than the depth can index.
    assert_eq!(
        palette_file(8, vec![(*b"PLTE", vec![])], &[0]),
        Err(ErrorKind::InvalidPalette)
    );
    assert_eq!(
        palette_file(8, vec![(*b"PLTE", vec![1, 2, 3, 4])], &[0]),
        Err(ErrorKind::InvalidPalette)
    );
    assert_eq!(
        palette_file(2, vec![plte(5)], &[0]),
        Err(ErrorKind::InvalidPalette)
    );
    assert_eq!(
        palette_file(8, vec![plte(257)], &[0]),
        Err(ErrorKind::InvalidPalette)
    );
    // Two PLTEs.
    assert_eq!(
        palette_file(8, vec![plte(2), plte(2)], &[0]),
        Err(ErrorKind::ChunkOrder)
    );
    // An index past the palette.
    assert_eq!(
        palette_file(8, vec![plte(2)], &[0, 2]),
        Err(ErrorKind::InvalidIndex)
    );
    assert_eq!(
        palette_file(1, vec![plte(1)], &[1]),
        Err(ErrorKind::InvalidIndex)
    );
    // tRNS: more entries than the palette; before PLTE.
    assert_eq!(
        palette_file(8, vec![plte(2), (*b"tRNS", vec![0, 0, 0])], &[0]),
        Err(ErrorKind::InvalidTransparency)
    );
    assert_eq!(
        palette_file(8, vec![(*b"tRNS", vec![0]), plte(2)], &[0]),
        Err(ErrorKind::ChunkOrder)
    );
    // PLTE in a gray image.
    let mut c = good();
    c[0].1 = ihdr(4, 4, 8, 0, 0);
    let mut rng = XorShift64(1);
    c[1].1 = zlib_stored(&random_spec(4, 4, 8, 0, false, &mut rng).data(&[0]));
    c.insert(1, plte(2));
    assert_eq!(kind(&build(&c)), Err(ErrorKind::InvalidPalette));
}

#[test]
fn transparency_of_the_wrong_size() {
    let mut rng = XorShift64(2);
    for (color, len) in [(0, 1), (0, 6), (2, 2), (2, 5)] {
        let spec = random_spec(2, 2, 8, color, false, &mut rng);
        let bytes = file(
            &spec,
            &[(b"tRNS", vec![0; len])],
            &zlib_stored(&spec.data(&[0])),
            &[1 << 20],
        );
        assert_eq!(
            kind(&bytes),
            Err(ErrorKind::InvalidTransparency),
            "color {color}, {len} bytes"
        );
    }
}

#[test]
fn image_data_that_breaks_the_rules() {
    let mut rng = XorShift64(4);
    let spec = random_spec(5, 5, 8, 2, true, &mut rng);
    let data = spec.data(&[0]);
    let with = |raw: &[u8]| kind(&file(&spec, &[], &zlib_stored(raw), &[1 << 20]));
    assert_eq!(with(&data), Ok(()));
    // A byte short, a byte over, and nothing.
    assert_eq!(with(&data[..data.len() - 1]), Err(ErrorKind::DataLength));
    let mut long = data.clone();
    long.push(0);
    assert_eq!(with(&long), Err(ErrorKind::DataLength));
    assert_eq!(with(&[]), Err(ErrorKind::DataLength));
    // A filter type past 4, in the first scanline and in a later pass.
    for at in [0, data.len() / 2] {
        let mut bad = data.clone();
        // The filter bytes are where scanlines start; find one at or
        // after `at`.
        let mut starts = Vec::new();
        let mut p = 0;
        for &(x0, y0, dx, dy) in &ADAM7 {
            let cols = (x0..5).step_by(dx).count();
            let rows = (y0..5).step_by(dy).count();
            if cols == 0 || rows == 0 {
                continue;
            }
            for _ in 0..rows {
                starts.push(p);
                p += 1 + cols * 3;
            }
        }
        let s = *starts
            .iter()
            .find(|&&s| s >= at)
            .unwrap_or(starts.last().unwrap());
        bad[s] = 5;
        assert_eq!(with(&bad), Err(ErrorKind::InvalidFilter), "at {s}");
    }
    // A zlib stream that is damaged.
    let mut idat = zlib_stored(&data);
    let n = idat.len();
    idat[n - 1] ^= 1;
    assert!(matches!(
        kind(&file(&spec, &[], &idat, &[1 << 20])),
        Err(ErrorKind::Compressed(_))
    ));
}

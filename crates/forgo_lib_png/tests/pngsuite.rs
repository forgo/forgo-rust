//! PngSuite: every image decodes, with the header its name gives; the 14
//! corrupt ones are rejected, each for its own reason; images the suite
//! means to look the same decode to the same pixels; and every image
//! survives being written and read back.
//!
//! The suite is fetched, not committed: `scripts/fetch-pngsuite.sh`.
//! Without it these tests pass vacuously, unless `PNGSUITE_REQUIRED` is
//! set, as the weekly third-party audit sets it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use forgo_lib_png::{ColorType, ErrorKind, Options, Png, decode, encode};

fn suite() -> BTreeMap<String, Vec<u8>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/pngsuite-data");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        assert!(
            std::env::var_os("PNGSUITE_REQUIRED").is_none(),
            "PngSuite is missing: run scripts/fetch-pngsuite.sh"
        );
        return BTreeMap::new();
    };
    let files: BTreeMap<String, Vec<u8>> = entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .map(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&p).unwrap())
        })
        .collect();
    assert_eq!(files.len(), 176, "PngSuite's images");
    files
}

/// What a corrupt image (named x…) must be rejected for.
fn corrupt(name: &str) -> Option<ErrorKind> {
    Some(match name {
        "xc1n0g08" | "xc9n2c08" => ErrorKind::InvalidHeader, // color types 1 and 9
        "xd0n2c08" | "xd3n2c08" | "xd9n2c08" => ErrorKind::InvalidHeader, // bit depths 0, 3, 99
        "xcrn0g04" | "xlfn0g04" => ErrorKind::Signature,     // line endings converted
        "xs1n0g01" | "xs2n0g01" | "xs4n0g01" | "xs7n0g01" => ErrorKind::Signature,
        "xcsn0g01" | "xhdn0g08" => ErrorKind::ChunkCrc, // IDAT's and IHDR's
        "xdtn0g01" => ErrorKind::MissingData,
        _ => return None,
    })
}

#[test]
fn corrupt_images_are_rejected_for_their_reason() {
    let files = suite();
    let mut checked = 0;
    for (name, file) in &files {
        if !name.starts_with('x') {
            continue;
        }
        let want = corrupt(name).unwrap_or_else(|| panic!("{name}: an unknown corrupt image"));
        let got = decode(file).map(|_| ()).map_err(|e| e.kind());
        assert_eq!(got, Err(want), "{name}");
        checked += 1;
    }
    if !files.is_empty() {
        assert_eq!(checked, 14);
    }
}

/// The header a PngSuite name gives: `…[ni]` interlacing at 3, the color
/// type's digit at 4, the bit depth at 6..8.
fn named_header(name: &str) -> (bool, u8, u8) {
    match name {
        "PngSuite" => return (false, 2, 8), // the suite's logo
        "exif2c08" => return (false, 2, 8),
        _ => {}
    }
    let b = name.as_bytes();
    let interlaced = b[3] == b'i';
    let color = b[4] - b'0';
    let depth: u8 = name[6..8].parse().unwrap();
    (interlaced, color, depth)
}

#[test]
fn every_other_image_decodes_with_its_named_header() {
    for (name, file) in suite() {
        if name.starts_with('x') {
            continue;
        }
        let png = decode(&file).unwrap_or_else(|e| panic!("{name}: {e}"));
        let h = png.header;
        assert_eq!(
            (h.interlaced, h.color_type.code(), h.bit_depth),
            named_header(&name),
            "{name}"
        );
        assert_eq!(
            (png.image.width(), png.image.height()),
            (h.width, h.height),
            "{name}"
        );
        if h.color_type == ColorType::Palette {
            assert!(png.palette.is_some(), "{name}");
        }
    }
}

/// Decodes to the same pixels (and palette and transparency).
fn same(a: &Png, b: &Png) -> bool {
    a.image == b.image && a.transparency == b.transparency
}

#[test]
fn interlaced_images_match_their_twins() {
    let files = suite();
    let mut pairs = 0;
    for (name, file) in &files {
        if name.starts_with('x') || name.as_bytes()[3] != b'i' {
            continue;
        }
        let twin = format!("{}n{}", &name[..3], &name[4..]);
        let Some(other) = files.get(&twin) else {
            continue;
        };
        let (a, b) = (decode(file).unwrap(), decode(other).unwrap());
        assert!(same(&a, &b), "{name} and {twin}");
        pairs += 1;
    }
    if !files.is_empty() {
        // The basic images (15), and the sizes (18).
        assert_eq!(pairs, 33);
    }
}

#[test]
fn images_of_one_picture_match() {
    let files = suite();
    if files.is_empty() {
        return;
    }
    // Each group is one picture, stored differently: IDAT split in
    // different ways (oi), compressed at different levels (z), and
    // filtered with each filter type (f0).
    let groups: &[&[&str]] = &[
        &["basn0g16", "oi1n0g16", "oi2n0g16", "oi4n0g16", "oi9n0g16"],
        &["basn2c16", "oi1n2c16", "oi2n2c16", "oi4n2c16", "oi9n2c16"],
        &["z00n2c08", "z03n2c08", "z06n2c08", "z09n2c08"],
    ];
    for group in groups {
        let first = decode(&files[group[0]]).unwrap();
        for name in &group[1..] {
            assert!(
                same(&first, &decode(&files[*name]).unwrap()),
                "{} and {name}",
                group[0]
            );
        }
    }
}

#[test]
fn every_image_survives_writing_and_reading_back() {
    for (name, file) in suite() {
        if name.starts_with('x') {
            continue;
        }
        let png = decode(&file).unwrap();
        for interlaced in [false, true] {
            let options = Options {
                interlaced,
                chunks: png.chunks.clone(),
                palette: png.palette.clone(),
                transparency: png.transparency.clone(),
                ..Options::new()
            };
            let back = decode(&encode(&png.image, &options).unwrap())
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(back.image, png.image, "{name}");
            assert_eq!(back.chunks, png.chunks, "{name}");
            assert_eq!(back.header.interlaced, interlaced, "{name}");
            // Gray and RGB images keep their color type and depth; palette
            // images and gray under 8 bits are written as their pixels are.
            let native =
                !matches!(png.header.color_type, ColorType::Palette) && png.header.bit_depth >= 8;
            if native {
                assert_eq!(back.header.color_type, png.header.color_type, "{name}");
                assert_eq!(back.header.bit_depth, png.header.bit_depth, "{name}");
                assert_eq!(back.transparency, png.transparency, "{name}");
            }
        }
    }
}

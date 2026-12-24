//! forgo_lib_png and the png crate agree: on the pixels of files built
//! from the specification (forgo_lib_png's `tests/build/`) in every color
//! type, bit depth, interlacing and filter, and each reads the other's
//! files. And on PngSuite, when it's been fetched (by
//! `crates/forgo_lib_png/scripts/fetch-pngsuite.sh`): every image's
//! pixels, and which are broken. Without it those tests pass vacuously,
//! unless `PNGSUITE_REQUIRED` is set, as the scheduled audit sets it.

#[path = "../../forgo_lib_png/tests/build/mod.rs"]
mod build;

use std::path::PathBuf;

use build::{ALLOWED, Rng, XorShift64, file, random_spec, zlib_stored};

use forgo_lib_image::Format;
use forgo_lib_png_bench::{ours, ours_encode, photo, theirs, theirs_encode};

fn suite() -> Vec<(String, Vec<u8>)> {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../forgo_lib_png/tests/pngsuite-data");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        assert!(
            std::env::var_os("PNGSUITE_REQUIRED").is_none(),
            "PngSuite is missing: run crates/forgo_lib_png/scripts/fetch-pngsuite.sh"
        );
        return Vec::new();
    };
    let mut files: Vec<(String, Vec<u8>)> = entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .map(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&p).unwrap())
        })
        .collect();
    files.sort();
    files
}

/// Every color type and depth, at sizes that leave Adam7's passes empty or
/// ragged, interlaced and not, under each filter.
fn spec_files() -> Vec<(String, Vec<u8>)> {
    let mut rng = XorShift64(0x5eed);
    let mut files = Vec::new();
    for (color, depths) in ALLOWED {
        for &depth in depths {
            for (w, h) in [(1, 1), (3, 5), (8, 8), (13, 4), (33, 17)] {
                for interlaced in [false, true] {
                    let spec = random_spec(w, h, depth, color, interlaced, &mut rng);
                    let mut before = Vec::new();
                    if color == 3 {
                        let entries = (1usize << depth).min(256);
                        before.push((
                            b"PLTE",
                            (0..entries * 3).map(|_| rng.next_u64() as u8).collect(),
                        ));
                        // And transparency for some entries, half the time.
                        if rng.next_u64() % 2 == 0 {
                            before.push((
                                b"tRNS",
                                (0..entries / 2 + 1).map(|_| rng.next_u64() as u8).collect(),
                            ));
                        }
                    }
                    for filters in [&[0u8][..], &[1], &[2], &[3], &[4], &[0, 1, 2, 3, 4]] {
                        let idat = zlib_stored(&spec.data(filters));
                        files.push((
                            format!("color {color}, depth {depth}, {w}×{h}, interlaced {interlaced}, filters {filters:?}"),
                            file(&spec, &before, &idat, &[1 << 20]),
                        ));
                    }
                }
            }
        }
    }
    files
}

#[test]
fn every_spec_file_decodes_to_the_same_pixels() {
    let files = spec_files();
    assert_eq!(files.len(), 15 * 5 * 2 * 6);
    for (name, file) in files {
        let (a, b) = (ours(&file).unwrap(), theirs(&file).unwrap());
        assert_eq!(
            (a.width, a.height, a.channels, a.depth),
            (b.width, b.height, b.channels, b.depth),
            "{name}"
        );
        assert!(a.samples == b.samples, "{name}: the pixels differ");
    }
}

#[test]
fn each_reads_the_others_reencodings_of_spec_files() {
    for (name, file) in spec_files() {
        let image = forgo_lib_png::decode(&file).unwrap().image;
        let mine = ours_encode(&image, 6);
        assert_eq!(theirs(&mine).unwrap(), ours(&mine).unwrap(), "{name}");
        let other = theirs_encode(&image, false);
        assert_eq!(
            forgo_lib_png::decode(&other).unwrap().image,
            image,
            "{name}"
        );
    }
}

#[test]
fn every_pngsuite_image_decodes_to_the_same_pixels() {
    let mut same = 0;
    for (name, file) in suite() {
        if name.starts_with('x') {
            continue;
        }
        let (a, b) = (ours(&file).unwrap(), theirs(&file).unwrap());
        assert_eq!(
            (a.width, a.height, a.channels, a.depth),
            (b.width, b.height, b.channels, b.depth),
            "{name}"
        );
        assert!(a.samples == b.samples, "{name}: the pixels differ");
        same += 1;
    }
    if same > 0 {
        assert_eq!(same, 162);
    }
}

#[test]
fn both_reject_the_broken_images() {
    for (name, file) in suite() {
        if !name.starts_with('x') {
            continue;
        }
        assert!(ours(&file).is_err(), "{name}: we read it");
        assert!(theirs(&file).is_err(), "{name}: the png crate reads it");
    }
}

#[test]
fn each_reads_the_others_files() {
    for format in [
        Format::GRAY8,
        Format::GRAY16,
        Format::GRAY_ALPHA8,
        Format::GRAY_ALPHA16,
        Format::RGB8,
        Format::RGB16,
        Format::RGBA8,
        Format::RGBA16,
    ] {
        for (w, h) in [(1, 1), (3, 7), (64, 33), (257, 50)] {
            let image = photo(w, h, format);
            for level in [0, 1, 6, 9] {
                let file = ours_encode(&image, level);
                assert_eq!(
                    theirs(&file).unwrap(),
                    ours(&file).unwrap(),
                    "{format:?} {w}x{h} {level}"
                );
            }
            let file = theirs_encode(&image, true);
            assert_eq!(
                forgo_lib_png::decode(&file).unwrap().image,
                image,
                "{format:?} {w}x{h}"
            );
        }
    }
}

#[test]
fn each_reads_the_others_pngsuite_reencodings() {
    for (name, file) in suite() {
        if name.starts_with('x') {
            continue;
        }
        let image = forgo_lib_png::decode(&file).unwrap().image;
        let mine = ours_encode(&image, 6);
        assert_eq!(theirs(&mine).unwrap(), ours(&mine).unwrap(), "{name}");
        let other = theirs_encode(&image, false);
        assert_eq!(
            forgo_lib_png::decode(&other).unwrap().image,
            image,
            "{name}"
        );
    }
}

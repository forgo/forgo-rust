//! forgo_lib_png and the png crate agree: on every PngSuite image's
//! pixels, on which of its images are broken, and each reads the other's
//! files.
//!
//! The suite is fetched by `crates/forgo_lib_png/scripts/fetch-pngsuite.sh`.
//! Without it the PngSuite tests pass vacuously, unless `PNGSUITE_REQUIRED`
//! is set (as CI sets it).

use std::path::PathBuf;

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

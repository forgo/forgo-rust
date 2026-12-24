//! The detectors' checks (`common/`) on the 24 Kodak photographs: an
//! audit against real photos, beside the simulated ones `detect.rs` gates
//! on. The photos are fetched by `scripts/fetch-kodak.sh`; without them
//! these tests pass vacuously, unless `KODAK_REQUIRED` is set, as the
//! scheduled audit workflow sets it.
//!
//! `cargo test --test kodak -- --nocapture` prints the table
//! COMPLIANCE.md reports.

mod common;

use std::path::PathBuf;
use std::sync::OnceLock;

use forgo_lib_image::Image;

fn covers() -> &'static [(String, Image)] {
    static COVERS: OnceLock<Vec<(String, Image)>> = OnceLock::new();
    COVERS.get_or_init(load)
}

fn load() -> Vec<(String, Image)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/kodak-data");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        assert!(
            std::env::var_os("KODAK_REQUIRED").is_none(),
            "the Kodak photos are missing: run scripts/fetch-kodak.sh"
        );
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    paths.sort();
    let covers: Vec<(String, Image)> = paths
        .iter()
        .map(|p| {
            let png = forgo_lib_png::decode(&std::fs::read(p).unwrap()).unwrap();
            (
                p.file_stem().unwrap().to_string_lossy().into_owned(),
                png.image,
            )
        })
        .collect();
    assert_eq!(covers.len(), 24);
    covers
}

#[test]
fn embedding_at_the_default_rate_is_not_detected_and_replacement_is() {
    common::embedding_at_the_default_rate_is_not_detected_and_replacement_is(covers());
}

#[test]
fn chi_square_finds_full_replacement_only() {
    common::chi_square_finds_full_replacement_only(covers());
}

#[test]
fn every_photo_is_a_good_cover() {
    common::every_photo_is_a_good_cover(covers());
}

#[test]
fn former_jpegs_are_found() {
    common::former_jpegs_are_found(covers());
}

//! The detectors, on photographs simulated at test time (`camera/`):
//! clean, with LSB replacement (the control: it must be detected), and
//! with this crate's embedding at its default rate (it must not be). And
//! the cover checks: every photo passes; JPEG'd, flat and palette images
//! don't. `kodak.rs` runs the same checks on real photographs, when
//! they've been fetched.
//!
//! `cargo test --test detect -- --nocapture` prints the table
//! COMPLIANCE.md reports.

mod camera;
mod common;

use std::sync::OnceLock;

use common::XorShift64Star;
use forgo_lib_image::{Format, Image};
use forgo_lib_stego::Rng;
use forgo_lib_stego::analysis::{self, Problem};

fn covers() -> &'static [(String, Image)] {
    static COVERS: OnceLock<Vec<(String, Image)>> = OnceLock::new();
    COVERS.get_or_init(camera::covers)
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

#[test]
fn the_simulated_photos_are_like_real_ones() {
    for (name, cover) in covers() {
        // Noise in the range the Kodak photos span (1.8 to 8.8).
        let noise = analysis::noise(cover);
        assert!((1.5..10.0).contains(&noise), "{name}: noise {noise}");
        assert!(analysis::distinct_colors(cover, 10_001) > 10_000, "{name}");
        // A full, smooth histogram: no value missing between the darkest
        // and brightest percentile, and the highlights kept.
        let s = cover.samples();
        let mut hist = [0usize; 256];
        for i in 0..s.len() {
            hist[usize::from(s.get(i))] += 1;
        }
        let at = |q: f64| {
            let mut sum = 0;
            hist.iter()
                .position(|&n| {
                    sum += n;
                    sum as f64 >= q * s.len() as f64
                })
                .unwrap()
        };
        let (lo, hi) = (at(0.01), at(0.99));
        assert!(hi - lo > 100, "{name}: {lo}..{hi}");
        assert!(hist[lo..=hi].iter().all(|&n| n > 0), "{name}: gaps");
        assert!(
            (hist[255] as f64) < 0.002 * s.len() as f64,
            "{name}: clipped"
        );
    }
}

#[test]
fn flat_and_palette_images_are_poor_covers() {
    // A smooth gradient: many colors, no noise.
    let mut flat = Image::new(256, 256, Format::RGB8).unwrap();
    for y in 0..256 {
        for x in 0..256 {
            flat.set_pixel(x, y, &[x as u16, y as u16, ((x + y) / 2) as u16]);
        }
    }
    let problems = analysis::check_cover(&flat);
    assert!(
        matches!(problems[..], [Problem::Flat { .. }]),
        "{problems:?}"
    );

    // Noise, but in 16 colors: a palette image's.
    let mut palette = Image::new(128, 128, Format::RGB8).unwrap();
    let mut r = XorShift64Star(5);
    for y in 0..128 {
        for x in 0..128 {
            let c = (r.next_u64() % 16) as u16;
            palette.set_pixel(x, y, &[c * 16, 255 - c * 8, c * 3]);
        }
    }
    let problems = analysis::check_cover(&palette);
    assert!(
        problems.contains(&Problem::FewColors { colors: 16 }),
        "{problems:?}"
    );
}

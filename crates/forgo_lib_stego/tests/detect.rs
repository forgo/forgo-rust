//! The detectors, on the 24 Kodak photographs: clean, with LSB replacement
//! (the control: it must be detected), and with this crate's embedding at
//! its default rate (it must not be). And the cover checks: every Kodak
//! photo passes; JPEG'd, flat and palette images don't.
//!
//! The photos are fetched by `scripts/fetch-kodak.sh`. Without them these
//! tests pass vacuously, unless `KODAK_REQUIRED` is set (as CI sets it).
//! `cargo test --release --test detect -- --nocapture` prints the table
//! COMPLIANCE.md reports.

use std::path::PathBuf;

use forgo_lib_image::{Format, Image};
use forgo_lib_stego::analysis::{self, Problem};
use forgo_lib_stego::{Capacity, Source, embed};

/// The default rate: bits of message per pixel.
const RATE: f64 = 0.15;

struct Rng(u64);

impl Source for Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

fn covers() -> Vec<(String, Image)> {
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

/// LSB replacement of `bits` random bits into random samples: the
/// embedding the detectors were built for.
fn replace(image: &Image, bits: u64, seed: u64) -> Image {
    let mut out = image.clone();
    let mut r = Rng(seed);
    let n = out.samples().len() as u64;
    let mut chosen = std::collections::HashSet::new();
    while (chosen.len() as u64) < bits {
        chosen.insert(r.next_u64() % n);
    }
    for &i in &chosen {
        let v = out.samples().get(i as usize);
        out.samples_mut()
            .set(i as usize, (v & !1) | (r.next_u64() & 1) as u16);
    }
    out
}

fn message(bytes: usize, seed: u64) -> Vec<u8> {
    let mut r = Rng(seed);
    (0..bytes).map(|_| r.next_u64() as u8).collect()
}

#[test]
fn embedding_at_the_default_rate_is_not_detected_and_replacement_is() {
    let covers = covers();
    if covers.is_empty() {
        return;
    }
    eprintln!(
        "image     |  clean RS    SPA |  replacement ΔRS   ΔSPA |  ours (k)  ΔRS    ΔSPA   χ²"
    );
    let (mut ours_rs, mut ours_spa) = (0.0, 0.0);
    for (i, (name, cover)) in covers.iter().enumerate() {
        let cap = Capacity::of(cover);
        let bytes = (RATE * cap.pixels as f64 / 8.0) as usize;
        let msg = message(bytes, i as u64);
        let k = cap.code_for(bytes).unwrap();
        let mut stego = cover.clone();
        embed(&mut stego, &mut Rng(11 + i as u64), &mut Rng(99), k, &msg).unwrap();
        let control = replace(cover, bytes as u64 * 8, i as u64 + 1);

        let (rs0, spa0) = (analysis::rs(cover), analysis::spa(cover));
        let (d_rs_c, d_spa_c) = (analysis::rs(&control) - rs0, analysis::spa(&control) - spa0);
        let (d_rs, d_spa) = (analysis::rs(&stego) - rs0, analysis::spa(&stego) - spa0);
        let chi = analysis::chi_square(&stego);
        eprintln!(
            "{name:9} | {rs0:7.4} {spa0:7.4} |      {d_rs_c:7.4} {d_spa_c:7.4} |  ({k:2}) {d_rs:7.4} {d_spa:7.4} {chi:5.3}"
        );
        // The control is found: both estimates rise by most of the rate of
        // samples it changed the LSB of (bits / samples).
        assert!(
            d_rs_c > 0.03 && d_spa_c > 0.03,
            "{name}: replacement not detected"
        );
        // Ours moves them by under half as much, and by little.
        assert!(
            d_rs.abs() < 0.02 && d_spa.abs() < 0.02,
            "{name}: ΔRS {d_rs}, ΔSPA {d_spa}"
        );
        assert!(
            d_rs.abs() < d_rs_c / 2.0 && d_spa.abs() < d_spa_c / 2.0,
            "{name}"
        );
        assert!(chi < 0.01, "{name}: χ² {chi}");
        ours_rs += d_rs.abs();
        ours_spa += d_spa.abs();
    }
    let n = covers.len() as f64;
    assert!(
        ours_rs / n < 0.01 && ours_spa / n < 0.01,
        "mean ΔRS {}, ΔSPA {}",
        ours_rs / n,
        ours_spa / n
    );
}

#[test]
fn chi_square_finds_full_replacement_only() {
    for (name, cover) in covers().iter().take(6) {
        assert!(analysis::chi_square(cover) < 0.01, "{name}");
        // Every sample's LSB replaced, as the attack assumes.
        let mut full = cover.clone();
        let mut r = Rng(5);
        for i in 0..full.samples().len() {
            let v = full.samples().get(i);
            full.samples_mut()
                .set(i, (v & !1) | (r.next_u64() & 1) as u16);
        }
        assert!(analysis::chi_square(&full) > 0.95, "{name}");
        // ±1 at one bit in every sample: the histogram's pairs stay apart.
        let cap = Capacity::of(cover);
        let mut stego = cover.clone();
        embed(
            &mut stego,
            &mut Rng(1),
            &mut Rng(2),
            1,
            &message((cap.bits(1) / 8) as usize, 3),
        )
        .unwrap();
        assert!(analysis::chi_square(&stego) < 0.01, "{name}");
    }
}

#[test]
fn every_kodak_photo_is_a_good_cover() {
    for (name, cover) in covers() {
        assert_eq!(analysis::check_cover(&cover), [], "{name}");
        assert!(analysis::noise(&cover) > 1.0, "{name}");
    }
}

#[test]
fn former_jpegs_are_found() {
    for (name, cover) in covers().iter().step_by(4) {
        for quality in [75, 90] {
            let jpeg = jpeg_like(cover, quality);
            let problems = analysis::check_cover(&jpeg);
            assert!(
                problems
                    .iter()
                    .any(|p| matches!(p, Problem::JpegHistory { .. })),
                "{name} at quality {quality}: {problems:?}"
            );
        }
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
    let mut r = Rng(5);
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

/// A JPEG round trip as a baseline encoder makes one: RGB to YCbCr
/// (JFIF), 8×8 DCT, quantization by the standard luma and chroma tables at
/// `quality` (no subsampling), inverse DCT, back to RGB, rounded.
fn jpeg_like(img: &forgo_lib_image::Image, quality: u32) -> forgo_lib_image::Image {
    const QL: [u32; 64] = [
        16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69,
        56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81,
        104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
    ];
    const QC: [u32; 64] = [
        17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99,
        99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
        99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    ];
    let scale = if quality < 50 {
        5000 / quality
    } else {
        200 - 2 * quality
    };
    let tab = |t: &[u32; 64]| -> Vec<f64> {
        t.iter()
            .map(|&v| ((v * scale + 50) / 100).clamp(1, 255) as f64)
            .collect()
    };
    let (ql, qc) = (tab(&QL), tab(&QC));
    let (w, h) = (img.width() as usize, img.height() as usize);
    let s = img.samples();
    let mut planes = vec![vec![0f64; w * h]; 3];
    for p in 0..w * h {
        let (r, g, b) = (
            s.get(p * 3) as f64,
            s.get(p * 3 + 1) as f64,
            s.get(p * 3 + 2) as f64,
        );
        planes[0][p] = 0.299 * r + 0.587 * g + 0.114 * b;
        planes[1][p] = -0.168736 * r - 0.331264 * g + 0.5 * b + 128.0;
        planes[2][p] = 0.5 * r - 0.418688 * g - 0.081312 * b + 128.0;
    }
    let c = |u: usize| if u == 0 { (0.125f64).sqrt() } else { 0.5 };
    let cosv = |x: usize, u: usize| (((2 * x + 1) * u) as f64 * std::f64::consts::PI / 16.0).cos();
    for (pi, plane) in planes.iter_mut().enumerate() {
        let q = if pi == 0 { &ql } else { &qc };
        for by in (0..h).step_by(8) {
            for bx in (0..w).step_by(8) {
                let mut blk = [0f64; 64];
                for y in 0..8 {
                    for x in 0..8 {
                        // JPEG stores whole samples: round to 8 bits first.
                        blk[y * 8 + x] = plane[(by + y).min(h - 1) * w + (bx + x).min(w - 1)]
                            .round()
                            .clamp(0.0, 255.0)
                            - 128.0;
                    }
                }
                let mut coef = [0f64; 64];
                for v in 0..8 {
                    for u in 0..8 {
                        let mut sum = 0.0;
                        for y in 0..8 {
                            for x in 0..8 {
                                sum += blk[y * 8 + x] * cosv(x, u) * cosv(y, v);
                            }
                        }
                        let k = v * 8 + u;
                        coef[k] = (c(u) * c(v) * sum / q[k]).round() * q[k];
                    }
                }
                for y in 0..8 {
                    for x in 0..8 {
                        if by + y >= h || bx + x >= w {
                            continue;
                        }
                        let mut sum = 0.0;
                        for v in 0..8 {
                            for u in 0..8 {
                                sum += c(u) * c(v) * coef[v * 8 + u] * cosv(x, u) * cosv(y, v);
                            }
                        }
                        plane[(by + y) * w + bx + x] = sum + 128.0;
                    }
                }
            }
        }
    }
    let mut out = img.clone();
    for p in 0..w * h {
        let (y, cb, cr) = (planes[0][p], planes[1][p] - 128.0, planes[2][p] - 128.0);
        let rgb = [
            y + 1.402 * cr,
            y - 0.344136 * cb - 0.714136 * cr,
            y + 1.772 * cb,
        ];
        for (i, v) in rgb.iter().enumerate() {
            out.samples_mut()
                .set(p * 3 + i, v.round().clamp(0.0, 255.0) as u16);
        }
    }
    out
}

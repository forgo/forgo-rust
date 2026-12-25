//! The v2 format: round trips through every kind of cover, what the
//! output keeps of the cover, what's refused, what tampering does, and
//! that the default rate goes undetected.

#[allow(dead_code)]
#[path = "../../forgo_lib_stego/tests/camera/mod.rs"]
mod camera;

use forgo_lib_crypto::Key;
use forgo_lib_image::{Format, Image};
use forgo_lib_png::{Chunk, ColorType, Place};
use forgo_lib_rand::Rng;
use forgo_lib_stego::analysis::{self, Problem};
use forgo_pngcrypt::{DEFAULT_RATE, Error, Options, hide, reveal, room};
use std::sync::OnceLock;

fn key(n: u8) -> Key {
    Key::from_bytes([n; 32])
}

fn png(image: &Image) -> Vec<u8> {
    forgo_lib_png::encode(image, &forgo_lib_png::Options::new()).unwrap()
}

/// Two camera photos, made once: 768×512 and 512×384.
fn photos() -> &'static [Image; 2] {
    static P: OnceLock<[Image; 2]> = OnceLock::new();
    P.get_or_init(|| [camera::photo(0), camera::photo(1)])
}

fn random(len: usize, seed: u64) -> Vec<u8> {
    let mut r = camera::rng(seed);
    (0..len).map(|_| r.next_u64() as u8).collect()
}

fn named(name: &str) -> Options {
    Options {
        name: Some(name.into()),
        ..Options::default()
    }
}

#[test]
fn round_trips() {
    let cover = png(&photos()[1]);
    let text = b"The quick brown fox jumps over the lazy dog. ".repeat(40);
    let max = room(&photos()[1], DEFAULT_RATE).at_rate as usize;
    let long = "n".repeat(255);
    let cases: Vec<(&str, Vec<u8>, Option<&str>)> = vec![
        ("empty", Vec::new(), None),
        ("one byte", vec![7], Some("a")),
        ("text, compressed", text.clone(), Some("fox.txt")),
        ("random, stored", random(1000, 1), Some("noise.bin")),
        ("the most at the rate", random(max, 2), None),
        ("a long name", vec![1, 2, 3], Some(long.as_str())),
        ("a Unicode name", vec![4], Some("über café.txt")),
    ];
    for (what, data, name) in cases {
        let options = Options {
            name: name.map(Into::into),
            ..Options::default()
        };
        let hidden =
            hide(&cover, &data, &key(1), &options).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(hidden.rate <= DEFAULT_RATE, "{what}");
        let found = reveal(&hidden.png, &key(1)).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(found.data, data, "{what}");
        assert_eq!(found.name.as_deref(), name, "{what}");
    }
    let compressed = hide(&cover, &text, &key(1), &Options::default()).unwrap();
    assert!(compressed.compressed && compressed.frame < text.len() / 4);
    assert!(
        !hide(&cover, &random(1000, 3), &key(1), &Options::default())
            .unwrap()
            .compressed
    );
    // One byte past the room is too large.
    let e = hide(&cover, &random(max + 1, 4), &key(1), &Options::default()).unwrap_err();
    assert!(matches!(e, Error::TooLarge { .. }), "{e}");
    assert!(e.to_string().starts_with("too large: it needs 0.15"), "{e}");
}

/// Every kind of PNG a photo can be, and what the output keeps.
#[test]
fn every_kind_of_cover() {
    let photo = &photos()[1];
    let mut rgba = photo.convert(Format::RGBA8);
    // A transparent corner: those pixels never change.
    for y in 0..40 {
        for x in 0..40 {
            rgba.set_pixel(x, y, &[0, 0, 0, 0]);
        }
    }
    let kinds = [
        ("RGB", photo.clone()),
        ("gray", photo.convert(Format::GRAY8)),
        ("RGB, 16 bits", photo.convert(Format::RGB16)),
        (
            "gray and alpha, 16 bits",
            photo.convert(Format::GRAY_ALPHA16),
        ),
        ("RGBA, partly transparent", rgba),
    ];
    let message = random(500, 5);
    for (what, image) in kinds {
        let mut options = forgo_lib_png::Options::new();
        options.interlaced = true;
        options.chunks = vec![
            Chunk {
                kind: *b"gAMA",
                data: 45455u32.to_be_bytes().to_vec(),
                place: Place::BeforePalette,
            },
            Chunk {
                kind: *b"tEXt",
                data: b"Comment\0a holiday".to_vec(),
                place: Place::AfterData,
            },
        ];
        let cover = forgo_lib_png::encode(&image, &options).unwrap();
        let hidden = hide(
            &cover,
            &message,
            &key(2),
            &Options {
                force: true,
                ..Options::default()
            },
        )
        .unwrap();
        let before = forgo_lib_png::decode(&cover).unwrap();
        let after = forgo_lib_png::decode(&hidden.png).unwrap();
        // Looks like a re-save: the same kind of image, the same chunks in
        // the same places.
        assert_eq!(after.header, before.header, "{what}");
        assert_eq!(after.chunks, before.chunks, "{what}");
        // Every sample within one of the cover's; alpha untouched.
        let (a, b) = (before.image.samples(), after.image.samples());
        let mut changed = 0;
        for i in 0..a.len() {
            let d = a.get(i).abs_diff(b.get(i));
            assert!(d <= 1, "{what}: sample {i} moved {d}");
            changed += usize::from(d > 0);
        }
        assert_eq!(changed as u64, hidden.changed, "{what}");
        if image.channels().count() % 2 == 0 {
            let n = image.channels().count();
            for p in 0..a.len() / n {
                assert_eq!(a.get(p * n + n - 1), b.get(p * n + n - 1), "{what}: alpha");
            }
        }
        assert_eq!(
            reveal(&hidden.png, &key(2)).unwrap().data,
            message,
            "{what}"
        );
    }
}

#[test]
fn only_the_key_finds_it() {
    let cover = png(&photos()[1]);
    let hidden = hide(&cover, b"secret", &key(3), &Options::default()).unwrap();
    assert!(matches!(reveal(&hidden.png, &key(4)), Err(Error::NotFound)));
    assert!(matches!(reveal(&cover, &key(3)), Err(Error::NotFound)));
    // The same file, key and cover twice: different pictures (a fresh
    // nonce, fresh ±1 directions), both readable.
    let again = hide(&cover, b"secret", &key(3), &Options::default()).unwrap();
    assert_ne!(again.png, hidden.png);
    assert_eq!(reveal(&again.png, &key(3)).unwrap().data, b"secret");
    assert!(matches!(reveal(b"not a png", &key(3)), Err(Error::Png(_))));
}

/// Changing the picture where the message is breaks it, as an error, never
/// a wrong file.
#[test]
fn tampering_is_found() {
    let cover = png(&photos()[1]);
    let data = random(2000, 6);
    let hidden = hide(&cover, &data, &key(5), &Options::default()).unwrap();
    let original = forgo_lib_png::decode(&hidden.png).unwrap().image;
    let mut r = camera::rng(9);
    let mut failures = 0;
    for _ in 0..40 {
        let mut image = original.clone();
        // Flip the low bit of 200 random samples.
        for _ in 0..200 {
            let i = r.below(image.samples().len() as u64) as usize;
            let v = image.samples().get(i);
            image.samples_mut().set(i, v ^ 1);
        }
        match reveal(&png(&image), &key(5)) {
            Ok(found) => assert_eq!(found.data, data, "a changed picture gave a different file"),
            Err(Error::NotFound | Error::Invalid(_)) => failures += 1,
            Err(e) => panic!("{e}"),
        }
    }
    assert!(failures > 30, "only {failures} of 40 noticed");
}

#[test]
fn poor_covers_and_high_rates_are_refused() {
    let flat = Image::new(300, 300, Format::RGB8).unwrap();
    let e = hide(&png(&flat), b"x", &key(6), &Options::default()).unwrap_err();
    let Error::Cover(problems) = &e else {
        panic!("{e}")
    };
    assert!(
        problems
            .iter()
            .any(|p| matches!(p, Problem::FewColors { .. }))
    );
    assert!(
        e.to_string()
            .starts_with("the cover is a poor hiding place: only 1 colors"),
        "{e}"
    );
    // Forced, it works, and says what was wrong.
    let forced = hide(
        &png(&flat),
        b"x",
        &key(6),
        &Options {
            force: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(!forced.problems.is_empty());
    assert_eq!(reveal(&forced.png, &key(6)).unwrap().data, b"x");

    let cover = png(&photos()[1]);
    let e = hide(
        &cover,
        b"x",
        &key(6),
        &Options {
            rate: 0.6,
            ..Options::default()
        },
    )
    .unwrap_err();
    assert!(matches!(e, Error::Rate(_)), "{e}");
    assert!(
        hide(
            &cover,
            b"x",
            &key(6),
            &Options {
                rate: 0.6,
                force: true,
                ..Options::default()
            }
        )
        .is_ok()
    );
    for bad in [0.0, -1.0, f64::NAN] {
        assert!(matches!(
            hide(
                &cover,
                b"x",
                &key(6),
                &Options {
                    rate: bad,
                    force: true,
                    ..Options::default()
                }
            ),
            Err(Error::Rate(_))
        ));
    }
    // Names that aren't just names.
    for bad in ["a/b", "..", "a\\b", "line\nbreak"] {
        assert!(
            matches!(hide(&cover, b"x", &key(6), &named(bad)), Err(Error::Length)),
            "{bad:?}"
        );
    }
    assert!(matches!(
        hide(&cover, b"x", &key(6), &named(&"n".repeat(256))),
        Err(Error::Length)
    ));
}

#[test]
fn palette_and_low_depth_covers() {
    // A palette PNG, written by hand: 2×1, two colors.
    let mut file = forgo_lib_png::SIGNATURE.to_vec();
    let chunk = |out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut c = forgo_lib_deflate::Crc32::new();
        c.update(kind);
        c.update(data);
        out.extend_from_slice(&c.finish().to_be_bytes());
    };
    chunk(
        &mut file,
        b"IHDR",
        &[
            0,
            0,
            0,
            2,
            0,
            0,
            0,
            1,
            8,
            ColorType::Palette.code(),
            0,
            0,
            0,
        ],
    );
    chunk(&mut file, b"PLTE", &[0, 0, 0, 255, 255, 255]);
    chunk(
        &mut file,
        b"IDAT",
        &forgo_lib_deflate::zlib::compress(&[0, 0, 1], forgo_lib_deflate::Level::DEFAULT),
    );
    chunk(&mut file, b"IEND", &[]);
    let e = hide(&file, b"", &key(7), &Options::default()).unwrap_err();
    assert!(matches!(e, Error::Kind("a palette image")), "{e}");
}

/// The default rate, on camera photos: the detectors move by no more than
/// natural photos differ.
#[test]
fn the_default_rate_goes_undetected() {
    for (i, photo) in photos().iter().enumerate() {
        let cover = png(photo);
        let bytes = room(photo, DEFAULT_RATE).at_rate as usize;
        let hidden = hide(
            &cover,
            &random(bytes, 10 + i as u64),
            &key(8),
            &Options::default(),
        )
        .unwrap();
        let stego = forgo_lib_png::decode(&hidden.png).unwrap().image;
        let (d_rs, d_spa) = (
            analysis::rs(&stego) - analysis::rs(photo),
            analysis::spa(&stego) - analysis::spa(photo),
        );
        let chi = analysis::chi_square(&stego);
        eprintln!(
            "photo {i}: k {} changed {} ΔRS {d_rs:.4} ΔSPA {d_spa:.4} χ² {chi:.3}",
            hidden.k, hidden.changed
        );
        assert!(
            d_rs.abs() < 0.02 && d_spa.abs() < 0.02,
            "photo {i}: ΔRS {d_rs}, ΔSPA {d_spa}"
        );
        assert!(chi < 0.01, "photo {i}: χ² {chi}");
        assert!(
            hidden.changed < hidden.frame as u64 * 8 / 4,
            "matrix embedding changes few samples"
        );
    }
}

#[test]
fn room_reports_what_fits() {
    let photo = &photos()[0];
    let r = room(photo, DEFAULT_RATE);
    assert_eq!(r.pixels, 768 * 512);
    // 0.15 bits per pixel, less the frame's 72 bytes.
    assert_eq!(r.at_rate, (0.15 * 768.0 * 512.0 / 8.0) as u64 - 72);
    assert_eq!(r.most, 768 * 512 * 3 / 8 - 72);
}

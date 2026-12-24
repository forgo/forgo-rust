//! Embedding and extracting: every format and code size, what changes and
//! by how much, alpha, capacity, and keys.

use forgo_lib_image::{Format, Image};
use forgo_lib_stego::{Capacity, Error, MAX_K, Source, embed, extract};

/// xorshift64*, keyed by its seed.
struct Rng(u64);

impl Source for Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

fn rng(seed: u64) -> Rng {
    Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
}

/// A noisy picture, as a photo's samples are.
fn cover(width: u32, height: u32, format: Format, seed: u64) -> Image {
    let mut image = Image::new(width, height, format).unwrap();
    let mut r = rng(seed);
    let max = u64::from(format.depth.max());
    let mut pixel = vec![0u16; format.channels.count()];
    for y in 0..height {
        for x in 0..width {
            for p in pixel.iter_mut() {
                let base = (u64::from(x + y) * max) / u64::from(width + height);
                *p = (base + r.next_u64() % 9).min(max) as u16;
            }
            image.set_pixel(x, y, &pixel);
        }
    }
    image
}

fn random_bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut r = rng(seed);
    (0..len).map(|_| r.next_u64() as u8).collect()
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
fn every_format_and_code_round_trips() {
    for format in FORMATS {
        let image = cover(48, 40, format, 1);
        let cap = Capacity::of(&image);
        for k in 1..=10 {
            let bytes = (cap.bits(k) / 8) as usize;
            for len in [0, 1, bytes / 2, bytes] {
                let message = random_bytes(len, u64::from(k));
                let mut stego = image.clone();
                embed(&mut stego, &mut rng(5), &mut rng(6), k, &message).unwrap();
                assert_eq!(
                    extract(&stego, &mut rng(5), k, len).unwrap(),
                    message,
                    "{format:?} k={k} {len} bytes"
                );
            }
        }
    }
}

#[test]
fn changes_are_one_per_block_at_most_and_each_by_one() {
    for format in FORMATS {
        let image = cover(64, 64, format, 2);
        let cap = Capacity::of(&image);
        for k in [1, 2, 4, 7] {
            let message = random_bytes((cap.bits(k) / 8) as usize, 3);
            let mut stego = image.clone();
            let done = embed(&mut stego, &mut rng(8), &mut rng(9), k, &message).unwrap();
            let blocks = (message.len() as u64 * 8).div_ceil(u64::from(k));
            assert!(done.changed <= blocks);
            let (a, b) = (image.samples(), stego.samples());
            let mut changed = 0;
            for i in 0..a.len() {
                let d = i32::from(a.get(i)) - i32::from(b.get(i));
                assert!(d.abs() <= 1, "{format:?}: sample {i} moved by {d}");
                changed += u64::from(d != 0);
            }
            assert_eq!(changed, done.changed, "{format:?} k={k}");
        }
    }
}

#[test]
fn changes_match_the_codes_efficiency() {
    // Random bits need a change in a block with probability 1 − 2^−k.
    let image = cover(256, 256, Format::RGB8, 4);
    let cap = Capacity::of(&image);
    for k in [1u8, 3, 5, 8] {
        let len = (cap.bits(k) / 8) as usize;
        let message = random_bytes(len, 11);
        let mut stego = image.clone();
        let done = embed(&mut stego, &mut rng(1), &mut rng(2), k, &message).unwrap();
        let want = cap.expected_changes(len, k);
        let err = (done.changed as f64 - want).abs() / want;
        assert!(
            err < 0.05,
            "k={k}: {} changes, {want:.0} expected",
            done.changed
        );
    }
}

#[test]
fn up_and_down_are_equally_likely() {
    let image = cover(256, 256, Format::GRAY8, 5);
    let message = random_bytes(4000, 12);
    let mut stego = image.clone();
    embed(&mut stego, &mut rng(1), &mut rng(2), 1, &message).unwrap();
    let (mut up, mut down) = (0i64, 0i64);
    for i in 0..image.samples().len() {
        match i32::from(stego.samples().get(i)) - i32::from(image.samples().get(i)) {
            1 => up += 1,
            -1 => down += 1,
            _ => {}
        }
    }
    let total = up + down;
    assert!((up - down).abs() * 20 < total, "{up} up, {down} down");
}

#[test]
fn samples_at_the_ends_move_inward() {
    for (value, format) in [
        (0u16, Format::GRAY8),
        (255, Format::GRAY8),
        (65535, Format::GRAY16),
    ] {
        let mut image = Image::new(32, 32, format).unwrap();
        for y in 0..32 {
            for x in 0..32 {
                image.set_pixel(x, y, &[value]);
            }
        }
        let message = random_bytes(100, 13);
        let mut stego = image.clone();
        embed(&mut stego, &mut rng(1), &mut rng(2), 1, &message).unwrap();
        for i in 0..stego.samples().len() {
            let v = stego.samples().get(i);
            assert!(v == value || v.abs_diff(value) == 1, "{v}");
        }
        assert_eq!(extract(&stego, &mut rng(1), 1, 100).unwrap(), message);
    }
}

#[test]
fn alpha_and_transparent_pixels_never_change() {
    let mut image = cover(40, 40, Format::RGBA8, 6);
    // Half the pixels fully transparent, the rest at varied alpha.
    for y in 0..40 {
        for x in 0..40 {
            let mut p: Vec<u16> = image.pixel(x, y).to_vec();
            p[3] = if (x + y) % 2 == 0 {
                0
            } else {
                1 + (x * 6) as u16
            };
            image.set_pixel(x, y, &p);
        }
    }
    let cap = Capacity::of(&image);
    assert_eq!(cap.samples, 800 * 3);
    let message = random_bytes((cap.bits(1) / 8) as usize, 14);
    let mut stego = image.clone();
    embed(&mut stego, &mut rng(1), &mut rng(2), 1, &message).unwrap();
    for y in 0..40 {
        for x in 0..40 {
            let (a, b) = (image.pixel(x, y), stego.pixel(x, y));
            assert_eq!(a[3], b[3]);
            if a[3] == 0 {
                assert_eq!(a, b, "a transparent pixel changed");
            }
        }
    }
    assert_eq!(
        extract(&stego, &mut rng(1), 1, message.len()).unwrap(),
        message
    );
}

#[test]
fn a_prefix_reads_back_alone() {
    let image = cover(64, 64, Format::RGB8, 7);
    let message = random_bytes(300, 15);
    let mut stego = image.clone();
    embed(&mut stego, &mut rng(1), &mut rng(2), 3, &message).unwrap();
    for len in [1, 7, 40, 299] {
        assert_eq!(
            extract(&stego, &mut rng(1), 3, len).unwrap(),
            message[..len]
        );
    }
}

#[test]
fn the_wrong_key_or_code_reads_noise() {
    let image = cover(64, 64, Format::RGB8, 8);
    let message = random_bytes(200, 16);
    let mut stego = image.clone();
    embed(&mut stego, &mut rng(1), &mut rng(2), 4, &message).unwrap();
    assert_ne!(extract(&stego, &mut rng(3), 4, 200).unwrap(), message);
    assert_ne!(extract(&stego, &mut rng(1), 5, 200).unwrap(), message);
}

#[test]
fn changes_are_scattered_over_the_image() {
    // A message using a tenth of the capacity at k = 1 changes samples in
    // every quarter of the image, not only its start.
    let image = cover(128, 128, Format::GRAY8, 9);
    let message = random_bytes(128 * 128 / 80, 17);
    let mut stego = image.clone();
    embed(&mut stego, &mut rng(1), &mut rng(2), 1, &message).unwrap();
    let mut per_quarter = [0; 4];
    for i in 0..image.samples().len() {
        if image.samples().get(i) != stego.samples().get(i) {
            per_quarter[i * 4 / image.samples().len()] += 1;
        }
    }
    let total: i32 = per_quarter.iter().sum();
    assert!(
        per_quarter.iter().all(|&q| q * 6 > total),
        "{per_quarter:?}"
    );
}

#[test]
fn capacity_and_codes() {
    let image = Image::new(100, 100, Format::RGB8).unwrap();
    let cap = Capacity::of(&image);
    assert_eq!((cap.pixels, cap.samples), (10_000, 30_000));
    assert_eq!(cap.bits(1), 30_000);
    assert_eq!(cap.bits(3), 30_000 / 7 * 3);
    assert_eq!(cap.bits(0), 0);
    assert_eq!(cap.bits(MAX_K + 1), 0);
    // Smaller messages get larger codes.
    assert_eq!(cap.code_for(30_000 / 8), Some(1));
    assert!(cap.code_for(100).unwrap() > cap.code_for(1000).unwrap());
    assert_eq!(cap.code_for(30_000 / 8 + 1), None);
    let mut img = image.clone();
    let big = vec![0u8; 30_000 / 8 + 1];
    assert_eq!(
        embed(&mut img, &mut rng(1), &mut rng(2), 1, &big),
        Err(Error::TooLarge {
            needed: 30_008,
            available: 30_000
        })
    );
    assert_eq!(
        embed(&mut img, &mut rng(1), &mut rng(2), 0, b"x"),
        Err(Error::InvalidCode)
    );
    assert_eq!(img, image, "nothing changed on errors");
}

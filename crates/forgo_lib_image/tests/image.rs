//! Images: making them, reading and writing pixels, converting.

use forgo_lib_image::{Channels, Depth, Error, Format, Image, Samples};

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

/// An image with every sample different (as far as the depth allows).
fn pattern(format: Format, width: u32, height: u32) -> Image {
    let mut img = Image::new(width, height, format).unwrap();
    let max = format.depth.max() as u32;
    let n = img.samples().len();
    for i in 0..n {
        img.samples_mut()
            .set(i, ((i as u32 * 7919) % (max + 1)) as u16);
    }
    img
}

#[test]
fn new_and_from_samples() {
    for f in FORMATS {
        let img = Image::new(3, 2, f).unwrap();
        assert_eq!(img.format(), f);
        assert_eq!(img.samples().len(), 6 * f.channels.count());
        assert!((0..img.samples().len()).all(|i| img.samples().get(i) == 0));
    }
    let img = Image::from_samples(2, 2, Channels::Rgb, Samples::Eight(vec![1; 12])).unwrap();
    assert_eq!(img.pixel(1, 1), [1, 1, 1]);
    assert_eq!(
        Image::from_samples(2, 2, Channels::Rgb, Samples::Eight(vec![0; 11])),
        Err(Error::WrongLength {
            expected: 12,
            found: 11
        })
    );
    assert_eq!(
        Image::new(u32::MAX, u32::MAX, Format::RGBA16),
        Err(Error::TooLarge)
    );
    let empty = Image::new(0, 5, Format::GRAY8).unwrap();
    assert!(empty.samples().is_empty());
}

#[test]
fn pixels() {
    let mut img = Image::new(4, 3, Format::RGBA16).unwrap();
    img.set_pixel(3, 2, &[1, 2, 3, 65535]);
    assert_eq!(img.pixel(3, 2), [1, 2, 3, 65535]);
    assert_eq!(img.pixel(2, 2), [0, 0, 0, 0]);
    // Row-major: (3, 2) is the last pixel.
    assert_eq!(img.samples().get(img.samples().len() - 1), 65535);
}

#[test]
#[should_panic(expected = "outside")]
fn pixel_outside_panics() {
    Image::new(2, 2, Format::GRAY8).unwrap().pixel(2, 0);
}

#[test]
#[should_panic(expected = "over 255")]
fn eight_bit_sample_over_255_panics() {
    Image::new(1, 1, Format::GRAY8)
        .unwrap()
        .set_pixel(0, 0, &[256]);
}

#[test]
fn depth_conversion_is_png_scaling() {
    // 8 → 16 is × 257, and back is exact.
    let img = pattern(Format::RGBA8, 16, 16);
    let deep = img.convert(Format::RGBA16);
    for i in 0..img.samples().len() {
        assert_eq!(deep.samples().get(i), img.samples().get(i) * 257);
    }
    assert_eq!(deep.convert(Format::RGBA8), img);
    // 16 → 8 rounds to the nearest: v·255/65535.
    let mut wide = Image::new(65536, 1, Format::GRAY16).unwrap();
    for v in 0..=65535u16 {
        wide.set_pixel(v as u32, 0, &[v]);
    }
    let narrow = wide.convert(Format::GRAY8);
    for v in 0..=65535u32 {
        let want = (v as f64 * 255.0 / 65535.0).round() as u16;
        assert_eq!(narrow.pixel(v, 0), [want], "{v}");
    }
}

#[test]
fn channel_conversions() {
    let mut rgb = Image::new(3, 1, Format::RGB8).unwrap();
    rgb.set_pixel(0, 0, &[255, 0, 0]);
    rgb.set_pixel(1, 0, &[0, 255, 0]);
    rgb.set_pixel(2, 0, &[10, 20, 30]);
    let gray = rgb.convert(Format::GRAY8);
    // BT.601: 0.299, 0.587, 0.114, rounded.
    assert_eq!(gray.pixel(0, 0), [76]);
    assert_eq!(gray.pixel(1, 0), [150]);
    assert_eq!(gray.pixel(2, 0), [18]);
    // Gray to color repeats the sample; adding alpha makes it opaque.
    let back = gray.convert(Format::RGBA8);
    assert_eq!(back.pixel(0, 0), [76, 76, 76, 255]);
    assert_eq!(
        gray.convert(Format::GRAY_ALPHA16).pixel(1, 0),
        [150 * 257, 65535]
    );
    // Dropping alpha keeps the rest.
    let mut rgba = Image::new(1, 1, Format::RGBA16).unwrap();
    rgba.set_pixel(0, 0, &[1, 2, 3, 4]);
    assert_eq!(rgba.convert(Format::RGB16).pixel(0, 0), [1, 2, 3]);
    assert_eq!(rgba.convert(Format::GRAY_ALPHA16).pixel(0, 0), [2, 4]);
}

#[test]
fn every_conversion_keeps_size_and_is_lossless_where_it_can_be() {
    for from in FORMATS {
        let img = pattern(from, 5, 3);
        for to in FORMATS {
            let out = img.convert(to);
            assert_eq!((out.width(), out.height(), out.format()), (5, 3, to));
            // Same channels, same or more depth: lossless both ways.
            if from.channels == to.channels
                && (from.depth == to.depth || to.depth == Depth::Sixteen)
            {
                assert_eq!(out.convert(from), img, "{from:?} → {to:?}");
            }
        }
        assert_eq!(img.convert(from), img);
    }
}

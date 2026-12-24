# forgo_lib_image

Images in memory for Rust: a width, a height, and pixels of gray, gray and
alpha, RGB or RGBA samples at 8 or 16 bits, with conversions between them.
No dependencies, no `unsafe`, `no_std` (with `alloc`).

This crate only holds pixels. Formats read and write them elsewhere
([forgo_lib_png](../forgo_lib_png)), so they all share one type for
images.

- **Eight formats.** `Format` pairs `Channels` (gray, gray and alpha, RGB,
  RGBA) with a `Depth` (8 or 16 bits). Samples are stored as `u8` or `u16`.
- **Conversions that are exact where they can be.** Converting 8 to 16 bits
  multiplies by 257, and 16 to 8 rounds to the nearest value, so a round trip
  from 8 bits gives back every sample. Color becomes gray by the BT.601
  weights, rounded. Alpha is dropped, or added as opaque.

## Install

```sh
cargo add forgo_lib_image
```

## Quick start

```rust
use forgo_lib_image::{Format, Image};

let mut img = Image::new(320, 200, Format::RGBA8)?;
img.set_pixel(10, 20, &[255, 128, 0, 255]);
assert_eq!(img.pixel(10, 20), [255, 128, 0, 255]);

// To 16 bits and back: the same samples.
let deep = img.convert(Format::RGBA16);
assert_eq!(deep.pixel(10, 20), [65535, 32896, 0, 65535]);
assert_eq!(deep.convert(Format::RGBA8), img);

// To gray: 0.299 R + 0.587 G + 0.114 B.
assert_eq!(img.convert(Format::GRAY8).pixel(10, 20), [151]);
# Ok::<(), forgo_lib_image::Error>(())
```

## Not yet

- Operations: crop, resize, blend.
- Color spaces: samples are numbers, and gamma and ICC profiles are left to
  the formats that carry them.

## MSRV and license

Rust 1.88 or newer. MIT license.

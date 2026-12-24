# forgo_lib_png

PNG images for Rust: decoding every kind of image the
[specification](https://www.w3.org/TR/png-3/) allows, and encoding them,
keeping the chunks a file carries. Built on
[forgo_lib_deflate](../forgo_lib_deflate) and
[forgo_lib_image](../forgo_lib_image). No dependencies outside this
repository, no `unsafe`, `no_std` (with `alloc`).

- **Decodes every image the specification allows.** Every color type and
  bit depth, palettes and tRNS, Adam7 interlacing: tested on 1,800 files
  built byte by byte from the specification, which decode to the samples
  written (and to the `png` crate's pixels), and on all of PngSuite. Each malformed
  file is rejected for its own reason ([COMPLIANCE.md](COMPLIANCE.md)).
- **Safe on untrusted input.** It never panics on damaged input. `Limits`
  caps how much image data it makes room for, and the cap is checked before
  anything is decompressed.
- **Keeps what a file carries.** Every ancillary chunk (gAMA, iCCP, pHYs,
  tEXt, eXIf, private chunks and the rest) comes back in the file's order,
  with where it was: before PLTE, before the data, or after it. `encode`
  writes them back in the same places, so a decoded and re-encoded file
  looks like a re-save of the original.
- **Encodes small.** Each row gets the adaptive filter libpng chooses, and
  the result is compressed at any of forgo_lib_deflate's levels, including
  optimal parsing (`Level::OPTIMAL`).

## Install

```sh
cargo add forgo_lib_png
```

## Quick start

```rust
use forgo_lib_image::{Format, Image};
use forgo_lib_png::{Limits, Options, decode, decode_with, encode};

let mut img = Image::new(64, 48, Format::RGB8)?;
img.set_pixel(3, 4, &[200, 100, 50]);
let file = encode(&img, &Options::new())?;

let png = decode(&file)?;
assert_eq!(png.image, img);
assert_eq!(png.header.width, 64);

// Files from others: at most 64 MiB of image data.
let png = decode_with(&file, Limits::new().max_bytes(64 << 20))?;

// Re-encode, interlaced, keeping the chunks.
let options = Options {
    interlaced: true,
    chunks: png.chunks.clone(),
    palette: png.palette.clone(),
    transparency: png.transparency.clone(),
    ..Options::new()
};
let again = encode(&png.image, &options)?;
assert_eq!(decode(&again)?.image, img);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Decoded pixels keep the file's channels and, at 8 or 16 bits, its depth.
Gray at 1, 2 or 4 bits is scaled to 8 bits. Palette images become RGB, or
RGBA when tRNS gives the entries alpha. The palette itself is in
`Png::palette`. A tRNS color in a gray or RGB image is reported in
`Png::transparency` and isn't applied to the pixels.

## Not yet

- Writing palette images, or depths under 8: `encode` writes the image's own
  channels at 8 or 16 bits.
- Streaming: files are whole buffers.
- APNG (animation).
- Applying gamma or color profiles. Their chunks are kept, not interpreted.

## MSRV and license

Rust 1.88 or newer. MIT license.

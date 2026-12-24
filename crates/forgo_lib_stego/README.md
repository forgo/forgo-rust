# forgo_lib_stego

Steganography in image samples, made hard to detect. A message hides in
the least significant bits of an image's pixels. It is scattered by a key,
changes as few samples as it can, and moves each one by ±1. Alongside it
are the classic detectors, used to check both the embedding and the
covers. Built on [forgo_lib_image](../forgo_lib_image). No dependencies
outside this repository, no `unsafe`.

- **±1 embedding** (LSB matching). When a sample's bit must change, it moves
  up or down by one at random. It never overwrites the LSB, which would
  leave the pattern that chi-square, RS and sample pair analysis look for.
- **Matrix embedding.** Hamming codes carry `k` bits in `2^k − 1` samples
  with at most one change. `Capacity::code_for` picks the largest `k` the
  message fits, which changes the fewest samples. At 0.15 bits per pixel
  in an RGB photo, that is `k = 7`: about one sample in 140 changes.
- **Scattered by a key.** Samples are visited in a keyed order (a Feistel
  permutation, in constant memory) that covers the whole image.
- **Alpha is left alone.** Alpha samples, and every sample of a fully
  transparent pixel, never change.
- **Detectors and cover checks** ([`analysis`](src/analysis.rs)): chi-square,
  RS analysis and sample pair analysis. Also a noise estimate, a JPEG
  history test, and a color count that flags palette images.

The crate doesn't depend on cryptography: the caller supplies the keyed
order and the random choice of direction as `Source`s. Encrypt the message
first, as forgo_pngcrypt does with [forgo_lib_crypto](../forgo_lib_crypto),
so the embedded bits are indistinguishable from random.

## Install

```sh
cargo add forgo_lib_stego
```

## Quick start

```rust
use forgo_lib_image::{Format, Image};
use forgo_lib_stego::{Capacity, Source, analysis, embed, extract};

// A keyed random stream: forgo_lib_crypto's `Stream` in real use.
struct Toy(u64);
impl Source for Toy {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 ^ (self.0 >> 29)
    }
}

let mut image = Image::new(256, 256, Format::RGB8)?;
// … a photo, in practice; check it first.
let problems = analysis::check_cover(&image);
assert!(!problems.is_empty(), "a blank image is a poor cover");

// At most 0.15 bits per pixel.
let message = vec![0x5a; (0.15 * 256.0 * 256.0 / 8.0) as usize];
let capacity = Capacity::of(&image);
let k = capacity.code_for(message.len()).unwrap();
let done = embed(&mut image, &mut Toy(7), &mut Toy(99), k, &message)?;
assert!(done.changed < done.covered / 50);
assert_eq!(extract(&image, &mut Toy(7), k, message.len())?, message);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Guidance

- **Never publish the cover, or reuse it.** Anyone holding both images can
  compare them, which shows every change.
- **Prefer photographs from cameras.** They have natural noise. Avoid
  screenshots, drawings, flat images, former JPEGs and palette images
  (`analysis::check_cover` finds those).
- **Keep the rate low.** At the default 0.15 bits per pixel, the
  detectors here find nothing ([COMPLIANCE.md](COMPLIANCE.md)). At one bit
  in every sample, even ±1 embedding moves sample pair analysis a long
  way.
- **No LSB method is provably undetectable.** Detectors trained by machine
  learning on many images do better than the ones here, especially at high
  rates. Even when they suspect a message, though, the encryption keeps it
  unreadable, and nothing shows how long it is.

## Not yet

- Content-adaptive embedding (syndrome-trellis codes with HILL or
  S-UNIWARD costs), which puts changes in textured regions.
- Detecting JPEG history at quality 95 and above, or in images cropped off
  the 8×8 grid.

## MSRV and license

Rust 1.88 or newer. MIT license.

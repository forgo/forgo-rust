# forgo_lib_png_bench

Compares forgo_lib_png with the [`png`](https://crates.io/crates/png)
crate (0.18.1), the decoder and encoder the `image` crate uses. This crate
isn't part of the root workspace. It has its own `[workspace]`,
`Cargo.lock` and pinned toolchain (`rust-toolchain.toml`), so `png` never
enters the main lockfile.

```bash
crates/forgo_lib_png/scripts/fetch-pngsuite.sh   # PngSuite, once (optional)
cd crates/forgo_lib_png_bench
cargo test --release                             # agreement with png
cargo run --release --bin quick                  # decode and encode, speed and size
```

## What the tests check

- 900 files built byte by byte from the PNG specification (forgo_lib_png's
  `tests/build/`: every color type and depth, interlaced and not, under
  each filter, palettes with and without tRNS) decode to the same pixels
  in both crates. Palettes, depths under 8 and tRNS are expanded as
  `png`'s `EXPAND` does.
- `png` reads every file forgo_lib_png writes (8 formats × 4 sizes × levels
  0, 1, 6 and 9, and each of those 900 images re-encoded) to the same
  pixels, and forgo_lib_png reads every file `png` writes.
- With PngSuite fetched: every valid image decodes to the same pixels in
  both crates, both reject all 14 broken ones, and the re-encodings agree.
  CI runs these without PngSuite; the weekly third-party audit
  (`.github/workflows/suites.yaml`) runs them with it.

## Quick numbers

`quick` times decoding, and encoding at forgo's level 6 against `png`'s
default (`Balanced`) and at level 9 against `High`, all with adaptive
filters. It uses synthetic photos (`--size WxH`, 2048×1536 by default) and
any PNGs in `inputs/`. The timings are the best of a few runs, and are only
a quick look. Anything published needs a quiet machine.

From one quick run at 1024×768, on a busy machine:

| Image | Decode, MB/s (forgo / png) | Encode, MB/s (forgo 6 / png default) | Size, bytes (forgo 6 / png default) |
|---|---|---|---|
| photo RGB8 | 356 / 462 | 44 / 29 | 1,161,346 / 1,180,131 |
| photo RGBA16 | 284 / 429 | 54 / 48 | 5,267,437 / 5,292,649 |

Inflating is about three quarters of forgo_lib_png's decoding time. `png`
inflates with fdeflate, which is built for the literal-heavy streams photos
compress to.

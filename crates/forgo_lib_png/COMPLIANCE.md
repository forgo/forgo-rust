# Compliance

PNG's specification is the W3C's [PNG (Third
Edition)](https://www.w3.org/TR/png-3/). Its test images are Willem van
Schaik's [PngSuite](http://www.schaik.com/pngsuite/) (the 2017 release, 176
images), fetched by `scripts/fetch-pngsuite.sh`. CI fails if the suite is
missing (`PNGSUITE_REQUIRED`).

| Check | Against | Result |
|---|---|---|
| Decoding | PngSuite's 162 valid images: every color type and bit depth, interlaced and not, palettes, tRNS, odd sizes, chunk orderings, compression levels, filters and IDAT splits | all decode with the header their names give; interlaced images match their twins, and IDAT-split and compression-level variants match their originals |
| Pixels | the `png` crate (0.18.1) on the same 162 images, with palettes, low depths and tRNS expanded (`forgo_lib_png_bench`) | identical, sample for sample |
| Rejection | PngSuite's 14 broken images (`x*`) | each rejected, for its own reason (below) |
| Encoding | the `png` crate decoding our files: 8 formats × 4 sizes × 4 levels, and every PngSuite image re-encoded | the same pixels as we decode |
| Round trip | every PngSuite image, re-encoded interlaced and not, keeping its chunks | the same pixels, chunks and places |
| Robustness | every prefix of 16 files (8 formats, interlaced and not), 4,800 flipped bits, 4,800 bytes changed under valid CRCs, 2,000 random files | no panic |

## The broken images

| Image | Damage | Rejected as |
|---|---|---|
| xs1n0g01, xs2n0g01, xs4n0g01, xs7n0g01 | the signature's first byte changed | `Signature` |
| xcrn0g04, xlfn0g04 | the signature's line endings converted (CR-LF, LF) | `Signature` |
| xc1n0g08, xc9n2c08 | color types 1 and 9 | `InvalidHeader` |
| xd0n2c08, xd3n2c08, xd9n2c08 | bit depths 0, 3 and 99 | `InvalidHeader` |
| xcsn0g01 | IDAT's CRC wrong | `ChunkCrc` |
| xhdn0g08 | IHDR's CRC wrong | `ChunkCrc` |
| xdtn0g01 | no IDAT | `MissingData` |

## Decoding

- **Chunks.** Each chunk's CRC is checked. IHDR must come first, PLTE at most
  once and before tRNS and IDAT, IDAT chunks in a row, and IEND last. Data after IEND
  is ignored, as libpng ignores it. An unknown critical chunk is an error;
  unknown ancillary chunks are kept.
- **Header.** The width and height must be 1 to 2³¹−1. The color type and
  bit depth must be a pair the specification allows, compression and filter
  method 0, and interlace method 0 or 1.
- **Palettes.** PLTE must have 1 to 256 entries, and no more than the bit
  depth can index, and none in a gray image. A palette image without PLTE is
  rejected. An index past
  the palette is an error (`InvalidIndex`), as the specification calls it.
- **tRNS** must fit its image: one gray value, one RGB color, or at most one
  alpha for each palette entry. In images that already have alpha, tRNS
  means nothing. It is kept as an ordinary ancillary chunk.
- **Image data.** Its exact length follows from the header. That length is
  checked against `Limits` before inflating, and inflating stops at it.
  Data that is shorter or longer is rejected (`DataLength`). A filter type
  past 4 is an error.

## Encoding

Each row is filtered with whichever of the five filters gives the smallest
sum of its bytes taken as signed values, libpng's heuristic. The data is
written as zlib at the chosen level, in IDAT chunks of 8,192 bytes. Chunks
come in the order libpng writes them: IHDR, the chunks before PLTE, PLTE,
tRNS, the chunks before the data, IDAT, the chunks after it, IEND. PLTE is
written only for color images and tRNS only when it fits the image, so
every file `encode` writes is valid.

## Speed

`crates/forgo_lib_png_bench` compares decoding and encoding with the `png`
crate. On synthetic photos (quick runs on a busy machine): encoding at
level 6 is 10–50% faster than `png`'s default and about 0.5–2% smaller.
Decoding is 1.3–1.5× slower, and inflating is most of that time: the `png`
crate inflates with fdeflate, which is made for the literal-heavy streams
photos compress to. Speeding up forgo_lib_deflate on such streams is the
open work.

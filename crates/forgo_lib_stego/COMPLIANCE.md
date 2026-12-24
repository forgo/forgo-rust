# Compliance

Steganography has no specification to comply with. What it has is
detectors, and this crate is held to them. The covers are the 24 photos of
the Kodak Lossless True Color Image Suite (768×512 RGB, fetched by
`scripts/fetch-kodak.sh`; `KODAK_REQUIRED` in CI). The detectors are in
`src/analysis.rs`, and `tests/detect.rs` runs them.

## Undetected at the default rate

At 0.15 bits per pixel (7,372 bytes in each photo, at Hamming code
`k = 7`), compared with LSB replacement of the same bits into random
samples as the control:

| Detector | Clean covers | Replacement (control) | This crate |
|---|---|---|---|
| RS analysis (Fridrich, Goljan, Du), change in the estimate | −0.044 to 0.25 (natural bias) | +0.038 to +0.058 on every photo | −0.0024 to +0.011; mean of absolute changes 0.0019 |
| Sample pair analysis (Dumitrescu, Wu, Wang), change in the estimate | −0.026 to 0.025 | +0.045 to +0.053 on every photo | −0.0008 to +0.013; mean of absolute changes 0.0027 |
| Chi-square attack (Westfeld, Pfitzmann), p of embedding | 0.000 | 0.000 at this rate; over 0.998 at full replacement | 0.000 |

The tests assert, for each photo:
- the control is found: both estimates rise by over 0.03;
- this crate's changes to them are under 0.02, and under half the
  control's;
- chi-square stays under 0.01, even at one bit in every sample.

On average across the photos, this crate's changes are under 0.01.

Two things make this work. Matrix embedding changes one sample in about
140 (8,400 of 1.18 million), and ±1 changes don't produce the pairs of
values the detectors measure.

## Limits

- **Rate.** At full capacity (one bit in every sample, `k = 1`), ±1
  embedding moves the sample pair estimate by as much as 0.85 on these photos.
  It disturbs the pair statistics even without replacement's signature.
  The rate is what keeps the embedding quiet, so the default is low and
  forgo_pngcrypt warns above it.
- **Detectors not run here.** Detectors trained by machine learning (SRM
  features with ensemble classifiers, and deep networks) are stronger than
  these, especially at high rates.

## Cover checks

| Check | Measure | Threshold | On the Kodak photos | On poor covers |
|---|---|---|---|---|
| Flat or synthetic | noise standard deviation (Immerkær), in 8-bit levels | under 1.0 | 1.76 to 8.8 | a smooth gradient: under 1 |
| JPEG history | how strongly the low-frequency DCT coefficients of the 8×8 luma blocks sit on multiples of one quantization step, 0 to 1 | over 0.1 | 0.000 to 0.003 | the photos through a JPEG round trip (JFIF YCbCr, the standard tables, no subsampling): 0.23 to 0.28 at quality 90; 0.79 to 0.98 at quality 75 |
| Palette | distinct colors | 256 or fewer | thousands | a 16-color image |

All 24 photos pass, and every poor cover is flagged. The JPEG round trip is
done by the test itself, so no JPEG files are needed. Quality 95 and above
(steps under 3) isn't detected.

## Embedding

`tests/embed.rs` checks, in all eight formats (gray, gray and alpha, RGB,
RGBA, at 8 and 16 bits):

- every code size from 1 to 10 at every fill, and prefixes read alone;
- every sample moves by at most one, and no block more than once;
- the number of changes is within 5% of `(bits / k)(1 − 2^−k)`;
- up and down are equally likely, and samples at 0 or the maximum move
  inward;
- alpha and fully transparent pixels never change;
- the changes are spread over the whole image;
- the wrong key or code reads noise.

The keyed order is checked to be a permutation at sizes from 1 to 5,000.

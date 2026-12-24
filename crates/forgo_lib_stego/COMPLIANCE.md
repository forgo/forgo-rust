# Compliance

Steganography has no specification to comply with. What it has is
detectors, and this crate is held to them. The detectors are in
`src/analysis.rs`.

The covers are photographs of two kinds:

- **Simulated camera photos**, made at test time by `tests/camera/`. Each
  is a scene rendered in linear light, sampled through a Bayer filter with
  a sensor's shot and read noise, digitized at 12 bits, demosaiced,
  reduced to half the sensor's resolution, gamma-encoded, lightly
  sharpened and rounded to 8 bits. There are 16, at 768×512 and 512×384,
  from bright, clean exposures to dim ones at high gain. `tests/detect.rs`
  runs on them, and CI gates on it. They need nothing from anyone else.
- **The Kodak Lossless True Color Image Suite**, 24 scanned photographs
  at 768×512, fetched by `scripts/fetch-kodak.sh`. `tests/kodak.rs` runs
  the same checks on them. It passes vacuously without them, and the
  weekly third-party audit (`.github/workflows/suites.yaml`) sets
  `KODAK_REQUIRED`. They're a check against real photos, not a
  dependency.

## Undetected at the default rate

At 0.15 bits per pixel (Hamming code `k = 7`), compared with LSB
replacement of the same bits into random samples as the control. The
change is in each detector's estimate of the fraction of samples
replaced:

| Detector | Covers | Clean (natural bias) | Replacement (control) | This crate | Mean change |
|---|---|---|---|---|---|
| RS analysis (Fridrich, Goljan, Du) | simulated | −0.033 to +0.042 | +0.041 to +0.066 | −0.0051 to +0.0030 | 0.0020 |
| | Kodak | −0.044 to +0.25 | +0.040 to +0.061 | −0.0024 to +0.011 | 0.0019 |
| Sample pair analysis (Dumitrescu, Wu, Wang) | simulated | −0.042 to +0.020 | +0.044 to +0.055 | −0.0038 to +0.0036 | 0.0014 |
| | Kodak | −0.024 to +0.15 | +0.042 to +0.053 | −0.0015 to +0.012 | 0.0018 |
| Chi-square attack (Westfeld, Pfitzmann), p of embedding | both | 0.000 | 0.000 at this rate; over 0.95 at full replacement | 0.000 | |

The mean change is the mean of the absolute changes. The control's bits
are 5% of the samples, which is what both estimates rise by. Its samples
are the first of a keyed `forgo_lib_rand::Permutation`, so the control
is the same on every run.

The tests assert, for each photo:
- the control is found: both estimates rise by over 0.03;
- this crate's changes to them are under 0.02, and under half the
  control's;
- chi-square stays under 0.01, even at one bit in every sample.

On average across the photos, this crate's changes are under 0.01.

Two things make this work. Matrix embedding changes about one sample in
140. And ±1 changes don't produce the pairs of values the detectors
measure.

### Sample pair analysis in full

SPA sums Dumitrescu, Wu and Wang's equations over every difference of a
pair, which gives

(2C₀ − C_{j+1})p²/4 − (2D₀ − D_{2j+2} + 2S)p/2 + S = 0, where S = Σ (Y₂ₘ₊₁ − X₂ₘ₊₁).

The equation for pairs differing by one alone, which this crate first
used, carries almost no information on noisy images. There C₁ ≈ 2C₀ and
X₁ ≈ Y₃, so its quadratic degenerates. On simulated photos with noise 4
to 6, that form read clean covers as 0.2 to 0.45 and missed the control.
Kodak's photos never showed it.

## Limits

- **Rate.** At full capacity (one bit in every sample, `k = 1`), ±1
  embedding moves the sample pair estimate by as much as 0.70 on the Kodak photos (0.055 on the simulated ones).
  It disturbs the pair statistics even without replacement's signature.
  The rate is what keeps the embedding quiet, so the default is low and
  forgo_pngcrypt warns above it.
- **Detectors not run here.** Detectors trained by machine learning (SRM
  features with ensemble classifiers, and deep networks) are stronger than
  these, especially at high rates.

## Cover checks

| Check | Measure | Threshold | Simulated photos | Kodak photos | Poor covers |
|---|---|---|---|---|---|
| Flat or synthetic | noise standard deviation (Immerkær), in 8-bit levels | under 1.0 | 2.1 to 5.9 | 1.76 to 8.8 | a smooth gradient: under 1 |
| JPEG history | how strongly the low-frequency DCT coefficients of the 8×8 luma blocks sit on multiples of one quantization step, 0 to 1 | over 0.1 | 0.005 to 0.026 | 0.004 to 0.011 | the photos through a JPEG round trip (JFIF YCbCr, the standard tables, no subsampling): 0.23 to 0.28 at quality 90; 0.84 to 1.0 at quality 75 |
| Palette | distinct colors | 256 or fewer | over 10,000 | thousands | a 16-color image |

Every photo of both kinds passes, and every poor cover is flagged. The
JPEG round trip is run on every fourth photo, by the test itself, so no
JPEG files are needed. Quality 95 and above (steps under 3) isn't
detected.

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

The keyed order is `forgo_lib_rand::Permutation`, which that crate checks
to be a permutation at every size from 0 to 300 and at 1,000, 4,096, 4,097
and 5,000.

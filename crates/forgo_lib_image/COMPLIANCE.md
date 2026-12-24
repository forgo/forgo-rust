# Compliance

An image buffer has no specification of its own. What this crate does
follow are the conversions other formats define, and the tests check those:

| Check | Rule | Result |
|---|---|---|
| 8 bits to 16 | PNG §12.4: scale by 65535 / 255, so multiply by 257 | every value |
| 16 bits to 8 | the nearest 8-bit value, `(v × 255 + 32767) / 65535` | every value; 8 → 16 → 8 gives each sample back |
| Color to gray | ITU-R BT.601 luma, `0.299 R + 0.587 G + 0.114 B`, rounded | red, green and a mixed color, to the exact value |
| Alpha | dropped, or added at the depth's maximum (opaque) | every conversion between the eight formats keeps the size and is lossless wherever it can be |
| Bounds | `pixel` and `set_pixel` outside the image, and an 8-bit sample over 255, panic; `from_samples` with the wrong length is an error | checked |

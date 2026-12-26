# forgo-pngcrypt

Hides a file in a PNG picture, encrypted, so that the picture still looks
like an ordinary photo, to people and to the classic detectors. It's a
forgo plugin (`forgo pngcrypt …`) and a program of its own.

- **Encrypted and authenticated:** XChaCha20-Poly1305 with a 256-bit key
  ([forgo_lib_crypto](../forgo_lib_crypto)). A changed picture is an
  error, never a wrong file.
- **Hard to detect:** ±1 embedding with Hamming codes, scattered over the
  whole picture in an order only the key knows
  ([forgo_lib_stego](../forgo_lib_stego)). At the default rate of 0.15
  bits per pixel, about one sample in 140 changes, by one. Chi-square, RS
  and sample pair analysis find nothing ([COMPLIANCE.md](COMPLIANCE.md)).
- **Nothing to find in the clear.** No magic number, version or length:
  only a random nonce. Everything else is sealed.
- **It looks like a re-save.** The new picture keeps the cover's kind of
  image, bit depth, interlacing and chunks, in their places.
- **Small payloads:** the file is compressed first (DEFLATE, optimal
  parsing), which means fewer changes.

## Install

As a forgo plugin, built from this repository at forgo's own commit:

```sh
forgo plugin install pngcrypt
```

Or as a program of its own, from a checkout (forgo-rust ships source):

```sh
cargo install --locked --path crates/forgo_pngcrypt
```

## Use

The key is 64 hex digits on standard input, never typed (so it's not
echoed, or kept in your shell's history):

```sh
forgo-pngcrypt keygen > key.hex           # keep it safe, share it safely
forgo-pngcrypt capacity cat.png           # how much fits, and is it a good cover?
forgo-pngcrypt encrypt notes.txt cat.png holiday.png < key.hex
forgo-pngcrypt decrypt holiday.png < key.hex        # writes notes.txt
forgo-pngcrypt decrypt holiday.png - < key.hex      # to standard output
forgo-pngcrypt analyze holiday.png        # what the detectors see
```

With a secrets manager, pipe it straight in: `doppler secrets get KEY
--plain | forgo-pngcrypt decrypt holiday.png`.

| Command | Does |
|---|---|
| `encrypt FILE COVER OUT` (`hide`) | hides FILE in a copy of COVER, written to OUT. `--rate BITS` (default 0.15), `--no-name` (don't store FILE's name), `--force` (a poor cover, or over 0.5 bits per pixel), `--overwrite` |
| `decrypt PICTURE [OUT]` (`reveal`) | writes the file to OUT, `-` for standard output, or by default its stored name in the current directory. `--overwrite` |
| `capacity COVER` | the picture's size, what fits at the rate and at most, and the cover's problems |
| `analyze PICTURE` | noise, JPEG history, colors, chi-square, RS and sample pair analysis |
| `keygen` | a new random key |

Under forgo, the rate can be set in forgo's config file:

```toml
[plugins.pngcrypt]
rate = 0.1
```

or in `FORGO_PNGCRYPT_RATE`. Exit codes: 0, 1 for an error, 2 for a
mistake in the command.

## Choosing a cover

- **A photo from a camera,** at full size, never published: camera noise
  is where the changes hide.
- **Never use the same cover twice, and never publish it.** Anyone with
  the cover and the picture can compare them, and see every change.
- **Not** screenshots, drawings, flat images, former JPEGs or palette
  images. `encrypt` refuses them (`--force` to insist), and `capacity`
  says why.
- **Keep the rate low.** Smaller files, or larger covers, change fewer
  samples.

## Limits

No LSB method is provably undetectable. Detectors trained by machine
learning on many images do better than the classic ones, especially at
high rates. Even when they suspect a message, the encryption keeps it
unreadable, and nothing shows how long it is.

## Library

The format is a library too, `forgo_pngcrypt`:
`hide(cover, file, key, options)` and `reveal(picture, key)`. Its docs
describe the format byte by byte.

## The old pngcrypt

This replaces the Deno proof of concept. Its format (AES-CBC, then gzip,
in the blue channel's top rows) isn't read: decrypt old pictures with the
old tool and encrypt them again.

## MSRV and license

Rust 1.88 or newer. MIT license.

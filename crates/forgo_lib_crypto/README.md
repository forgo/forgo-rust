# forgo_lib_crypto

Encryption for forgo's tools, built from audited implementations: this crate
writes no cryptography of its own. It is a small facade over the crates
bowline already vets, at the versions bowline locks: RustCrypto's
[`chacha20poly1305`](https://crates.io/crates/chacha20poly1305) and
`chacha20`, [`getrandom`](https://crates.io/crates/getrandom), and
[`zeroize`](https://crates.io/crates/zeroize). They are pure Rust, so the
crate builds for every target Rust supports, with no C toolchain. It is the
only crate in this repository with third-party dependencies
([why](../../README.md#no-required-third-party-dependencies)).

- **XChaCha20-Poly1305** (draft-irtf-cfrg-xchacha): authenticated
  encryption whose 192-bit nonces are safe to choose at random. With a
  256-bit key it keeps about 128 bits of security even against a quantum
  computer, since Grover's algorithm only halves the key length.
- **Nothing decrypted before it is checked.** `open` checks the tag first,
  and on failure says only that the message doesn't open.
- **Keys clear themselves** when dropped, and `Debug` never prints them.
- **Subkeys** for separate purposes, from one key, by HChaCha20.
- **Keyed streams** (ChaCha20, RFC 8439): random numbers both sides draw
  alike from a shared key, such as where in an image a message goes.

## Install

```sh
cargo add forgo_lib_crypto
```

## Quick start

```rust
use forgo_lib_crypto::{Key, Nonce, Stream, open, seal};

// A key, as a tool would read it from stdin.
let key = Key::from_hex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f")?;

// Seal: the nonce is stored beside the message; the associated data is
// authenticated but not encrypted.
let nonce = Nonce::generate()?;
let sealed = seal(&key, &nonce, b"v2", b"the payload");
assert_eq!(open(&key, &nonce, b"v2", &sealed)?, b"the payload");

// One key, independent keys for each purpose.
let order = key.subkey(b"pngcrypt:order..");
let mut stream = Stream::new(&order);
let slot = stream.below(1_000_000); // the same for everyone with the key
assert!(slot < 1_000_000);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Not yet

- Keys from passphrases (Argon2id). That would be one more deliberate
  dependency.
- A FIPS-validated suite (AES-256-GCM on aws-lc-rs): its C build would
  cost the portability this crate is for.
- `wasm32-unknown-unknown`: `getrandom` needs its `wasm_js` backend there.

## MSRV and license

Rust 1.88 or newer. MIT license.

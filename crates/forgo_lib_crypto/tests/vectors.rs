//! The specifications' own test vectors, and the facade's promises.

use forgo_lib_crypto::{
    Key, KeyError, NONCE_LEN, Nonce, OpenError, Stream, TAG_LEN, fill_random, open, open_in_place,
    seal, seal_in_place,
};

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn key(s: &str) -> Key {
    Key::from_bytes(hex(s).try_into().unwrap())
}

#[test]
fn hchacha20_is_the_drafts() {
    // draft-irtf-cfrg-xchacha-03 §2.2.1.
    let k = key("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f");
    let domain: [u8; 16] = hex("000000090000004a0000000031415927").try_into().unwrap();
    assert_eq!(
        k.subkey(&domain).as_bytes().to_vec(),
        hex("82413b4227b27bfed30e42508a877d73a0f9e4d58a74a853c12ec41326d3ecdc")
    );
}

#[test]
fn xchacha20_poly1305_is_the_drafts() {
    // draft-irtf-cfrg-xchacha-03 §A.3.1.
    let k = key("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f");
    let nonce =
        Nonce::from_slice(&hex("404142434445464748494a4b4c4d4e4f5051525354555657")).unwrap();
    let aad = hex("50515253c0c1c2c3c4c5c6c7");
    let message = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
    let want = hex(
        "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb
         731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b452
         2f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff9
         21f9664c97637da9768812f615c68b13b52e
         c0875924c1c7987947deafd8780acf49",
    );
    assert_eq!(seal(&k, &nonce, &aad, message), want);
    assert_eq!(open(&k, &nonce, &aad, &want).unwrap(), message);
}

#[test]
fn stream_is_chacha20s_keystream() {
    // RFC 8439 §A.1, test vectors 1 and 2: the zero key's blocks 0 and 1.
    let mut s = Stream::new(&Key::from_bytes([0; 32]));
    let mut out = [0u8; 128];
    // In uneven pieces, across the block boundary.
    let (a, rest) = out.split_at_mut(5);
    s.fill(a);
    let (b, c) = rest.split_at_mut(70);
    s.fill(b);
    s.fill(c);
    assert_eq!(
        out.to_vec(),
        hex(
            "76b8e0ada0f13d90405d6ae55386bd28bdd219b8a08ded1aa836efcc8b770dc7
             da41597c5157488d7724e03fb8d84a376a43b8f41518a11cc387b669b2ee6586
             9f07e7be5551387a98ba977c732d080dcb0f29a048e3656912c6533e32ee7aed
             29b721769ce64e43d57133b074d839d531ed1f28510afb45ace10a1f4b794d6f"
        )
    );
}

#[test]
fn every_change_is_caught() {
    let k = Key::generate().unwrap();
    let nonce = Nonce::generate().unwrap();
    let sealed = seal(&k, &nonce, b"aad", b"a message of some length");
    assert_eq!(sealed.len(), 24 + TAG_LEN);
    for bit in 0..sealed.len() * 8 {
        let mut bad = sealed.clone();
        bad[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(open(&k, &nonce, b"aad", &bad), Err(OpenError), "bit {bit}");
    }
    for n in 0..sealed.len() {
        assert_eq!(
            open(&k, &nonce, b"aad", &sealed[..n]),
            Err(OpenError),
            "{n} bytes"
        );
    }
    assert_eq!(open(&k, &nonce, b"aaD", &sealed), Err(OpenError));
    let mut other = nonce;
    other.0[NONCE_LEN - 1] ^= 1;
    assert_eq!(open(&k, &other, b"aad", &sealed), Err(OpenError));
    assert_eq!(
        open(&k.subkey(&[0; 16]), &nonce, b"aad", &sealed),
        Err(OpenError)
    );
}

#[test]
fn a_failed_open_decrypts_nothing() {
    let k = Key::generate().unwrap();
    let nonce = Nonce::generate().unwrap();
    let mut buf = *b"secret";
    let tag = seal_in_place(&k, &nonce, b"", &mut buf);
    let sealed = buf;
    let mut bad_tag = tag;
    bad_tag[0] ^= 1;
    assert_eq!(
        open_in_place(&k, &nonce, b"", &mut buf, &bad_tag),
        Err(OpenError)
    );
    assert_eq!(buf, sealed, "the ciphertext, untouched");
    open_in_place(&k, &nonce, b"", &mut buf, &tag).unwrap();
    assert_eq!(&buf, b"secret");
    // Empty messages are authenticated too.
    let empty = seal(&k, &nonce, b"x", b"");
    assert_eq!(empty.len(), TAG_LEN);
    assert_eq!(open(&k, &nonce, b"x", &empty).unwrap(), b"");
    assert_eq!(open(&k, &nonce, b"y", &empty), Err(OpenError));
}

#[test]
fn keys_in_hex() {
    let text = "000102030405060708090A0B0C0D0E0F101112131415161718191a1b1c1d1e1f";
    let k = Key::from_hex(&format!("  {text}\n")).unwrap();
    assert_eq!(k.as_bytes()[..4], [0, 1, 2, 3]);
    assert_eq!(k.to_hex(), text.to_lowercase());
    assert_eq!(Key::from_hex(&k.to_hex()).unwrap().as_bytes(), k.as_bytes());
    for bad in [
        "",
        &text[1..],
        &format!("{text}0"),
        &text.replace('A', "g"),
        &text.replacen("00", "0 ", 1),
    ] {
        assert_eq!(Key::from_hex(bad).err(), Some(KeyError), "{bad:?}");
    }
    // Debug never shows a key.
    assert_eq!(format!("{k:?}"), "Key(..)");
}

#[test]
fn subkeys_are_independent() {
    let k = Key::generate().unwrap();
    let a = k.subkey(b"forgo:test:a....");
    let b = k.subkey(b"forgo:test:b....");
    assert_ne!(a.as_bytes(), b.as_bytes());
    assert_ne!(a.as_bytes(), k.as_bytes());
    assert_eq!(a.as_bytes(), k.subkey(b"forgo:test:a....").as_bytes());
}

#[test]
fn random_bytes_and_keys_differ() {
    let (a, b) = (Key::generate().unwrap(), Key::generate().unwrap());
    assert_ne!(a.as_bytes(), b.as_bytes());
    let mut buf = [0u8; 4096];
    fill_random(&mut buf).unwrap();
    // 4,096 random bytes have every value: P(miss) < 256·e⁻¹⁶.
    let mut seen = [false; 256];
    for &x in &buf {
        seen[usize::from(x)] = true;
    }
    assert!(seen.iter().all(|&s| s));
    fill_random(&mut []).unwrap();
}

#[test]
fn below_is_uniform_and_in_range() {
    let mut s = Stream::new(&Key::from_bytes([7; 32]));
    for n in [1u64, 2, 3, 7, 1000, u64::MAX] {
        for _ in 0..1000 {
            assert!(s.below(n) < n);
        }
    }
    // Six buckets, 60,000 draws: each within 5% of 10,000 (about 6.5σ).
    let mut counts = [0u32; 6];
    for _ in 0..60_000 {
        counts[s.below(6) as usize] += 1;
    }
    assert!(
        counts.iter().all(|&c| (9_500..=10_500).contains(&c)),
        "{counts:?}"
    );
    let ones = (0..10_000).filter(|_| s.bit()).count();
    assert!((4_700..=5_300).contains(&ones), "{ones}");
    // The same key draws the same numbers.
    let mut x = Stream::new(&Key::from_bytes([9; 32]));
    let mut y = Stream::new(&Key::from_bytes([9; 32]));
    assert_eq!(
        (x.u32(), x.u64(), x.below(10)),
        (y.u32(), y.u64(), y.below(10))
    );
}

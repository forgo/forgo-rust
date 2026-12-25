//! Wycheproof's XChaCha20-Poly1305 vectors (315 tests): every valid one
//! seals to its ciphertext and opens; every invalid one fails to open, or
//! has a nonce this API can't be given.
//!
//! The vectors are fetched by `scripts/fetch-wycheproof.sh`. Without them
//! this test passes vacuously, unless `WYCHEPROOF_REQUIRED` is set (as the
//! weekly third-party audit sets it).

use std::path::PathBuf;

use forgo_lib_crypto::{Key, Nonce, open, seal};
use forgo_lib_json::Document;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn xchacha20_poly1305() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/wycheproof-data/xchacha20_poly1305_test.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        assert!(
            std::env::var_os("WYCHEPROOF_REQUIRED").is_none(),
            "Wycheproof is missing: run scripts/fetch-wycheproof.sh"
        );
        return;
    };
    let doc = Document::parse(&text).unwrap();
    let (mut valid, mut invalid) = (0, 0);
    for (_, t) in doc.select("testGroups[*].tests[*]") {
        let field = |k: &str| hex(t.get_as::<&str>(k).unwrap());
        let id: u32 = t.get_as("tcId").unwrap();
        let key = Key::from_bytes(field("key").try_into().unwrap());
        let (aad, msg) = (field("aad"), field("msg"));
        let mut sealed = field("ct");
        sealed.extend(field("tag"));
        let result: &str = t.get_as("result").unwrap();
        let Some(nonce) = Nonce::from_slice(&field("iv")) else {
            assert_eq!(result, "invalid", "{id}: a nonce that isn't 24 bytes");
            invalid += 1;
            continue;
        };
        match result {
            "valid" => {
                assert_eq!(seal(&key, &nonce, &aad, &msg), sealed, "{id}");
                assert_eq!(open(&key, &nonce, &aad, &sealed).unwrap(), msg, "{id}");
                valid += 1;
            }
            _ => {
                assert!(open(&key, &nonce, &aad, &sealed).is_err(), "{id}");
                invalid += 1;
            }
        }
    }
    assert_eq!((valid, invalid), (246, 69));
}

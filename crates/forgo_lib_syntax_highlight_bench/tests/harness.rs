//! The benchmark itself works: every highlighter writes every input it has
//! the language of, and the measurements run.

use forgo_lib_syntax_highlight_bench::{CONTENDERS, FORGO, INPUTS, RUST_1K, input_text};

#[test]
fn every_highlighter_writes_every_input_it_has() {
    let mut checked = 0;
    for (name, language, _) in INPUTS {
        let Ok(text) = input_text(name) else {
            // The real files are fetched by scripts/fetch-inputs.sh.
            continue;
        };
        for c in CONTENDERS {
            let Some(html) = (c.html)(language, &text) else {
                // forgo has every language.
                assert!(!c.name.starts_with(FORGO), "{}: {name}", c.name);
                continue;
            };
            assert!(html.len() > text.len(), "{}: {name}", c.name);
            checked += 1;
        }
    }
    assert!(checked == 0 || checked >= 2 * INPUTS.len());
}

#[test]
fn the_small_input_is_what_it_says() {
    assert!((900..1300).contains(&RUST_1K.len()), "{}", RUST_1K.len());
    for c in CONTENDERS {
        assert!((c.html)("rust", RUST_1K).is_some(), "{}", c.name);
    }
}

#[test]
fn both_forgo_backends_write_the_same() {
    let fast = (CONTENDERS[0].html)("rust", RUST_1K).unwrap();
    let textmate = (CONTENDERS[1].html)("rust", RUST_1K).unwrap();
    assert_eq!(fast, textmate);
}

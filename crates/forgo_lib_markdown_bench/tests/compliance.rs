//! The spec examples through every crate: forgo_lib_markdown writes all of
//! them exactly (as its own tests check), and the counting the report
//! does works for the others.

use forgo_lib_markdown_bench::{CONTENDERS, FORGO, commonmark_examples, gfm_examples};

fn required(var: &str) -> bool {
    std::env::var_os(var).is_some()
}

#[test]
fn spec_examples() {
    let commonmark = commonmark_examples();
    let gfm = gfm_examples();
    if commonmark.is_empty() {
        assert!(
            !required("COMMONMARK_SPEC_REQUIRED"),
            "the CommonMark spec is required: crates/forgo_lib_markdown/scripts/fetch-commonmark-spec.sh"
        );
        return;
    }
    assert_eq!(commonmark.len(), 652);
    if gfm.is_empty() {
        assert!(
            !required("GFM_SPEC_REQUIRED"),
            "the GFM spec is required: crates/forgo_lib_markdown/scripts/fetch-gfm-spec.sh"
        );
    } else {
        assert_eq!(gfm.len(), 52);
    }
    for c in CONTENDERS {
        let exact = commonmark
            .iter()
            .filter(|e| e.matches(&(c.html)(&e.markdown), false))
            .count();
        let loose = commonmark
            .iter()
            .filter(|e| e.matches(&(c.html)(&e.markdown), true))
            .count();
        let gfm_exact = gfm
            .iter()
            .filter(|e| e.matches(&(c.gfm)(&e.markdown), false))
            .count();
        eprintln!(
            "{}: CommonMark {exact} exact, {loose} but for line breaks; GFM {gfm_exact} / {}",
            c.name,
            gfm.len()
        );
        assert!(exact <= loose);
        if c.name == FORGO {
            assert_eq!(exact, 652);
            assert_eq!(gfm_exact, gfm.len());
        } else {
            // Each implements CommonMark: most examples pass.
            assert!(loose > 500, "{}: {loose}", c.name);
        }
    }
}

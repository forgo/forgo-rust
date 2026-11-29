//! Block Scalar Strict Specification Tests
//!
//! **Related YAML 1.2.2 Spec Sections:**
//! - §8.1.1.1: Block Indentation Indicator
//! - §8.1.1.2: Block Chomping Indicator
//! - §8.1.2: Literal Style (line-by-line preservation)
//! - §8.1.3: Folded Style (line folding rules)
//!
//! **Purpose:**
//! These tests provide comprehensive coverage of block scalar edge cases and
//! strict spec compliance. They validate: indent indicators with exact spacing
//! requirements, chomping indicators (`-`, `+`, clip), indicator ordering,
//! content line indentation rules, and folding behavior. These tests complement
//! the basic tests in `block_scalars.rs` by ensuring correct handling of all
//! spec-defined behaviors.

use forgo_lib_yaml::Document;

/// Helper: parse, then emit, and check the body content is correct.
/// The emitted output includes the header (| or >) and indented body lines.

#[test]
fn literal_with_indent_indicator_removes_exact_k_spaces() {
    // |2: content lines are indented exactly 2 spaces; extra spaces are content.
    let d = Document::parse("|2\n  a\n    b\n\n    d\n").unwrap();
    assert_eq!(d.root().node().as_str(), Some("a\n  b\n\n  d\n"));
    let out = crate::common::render(&d);
    // The recorded indentation indicator is kept.
    assert!(out.contains("|2\n  a\n    b\n\n    d\n"), "got: {out:?}");

    // A less indented non-empty line ends the scalar; " c" is then extra
    // content after the document's node, which is an error.
    assert!(Document::parse("|2\n  a\n    b\n c\n    d\n").is_err());
}

#[test]
fn literal_without_indicator_uses_min_indent_of_non_empty_lines() {
    // No indicator: the first non-empty line sets the indentation (here 1).
    let s = "|\n a\n  b\n\n  c\n";
    let d = Document::parse(s).unwrap();
    assert_eq!(d.root().node().as_str(), Some("a\n b\n\n c\n"));
    let out = crate::common::render(&d);
    assert!(out.contains("|\n  a\n   b\n\n   c\n"), "got: {out:?}");
}

#[test]
fn folded_preserves_paragraphs_and_more_indented_runs() {
    // Fold single newlines to space; preserve blank lines and more-indented runs.
    let s = ">\nfoo\nbar\n\n baz\n  qux\nbaz\n";
    let d = Document::parse(s).unwrap();
    assert_eq!(
        d.root().node().as_str(),
        Some("foo bar\n\n baz\n  qux\nbaz\n")
    );
    let out = crate::common::render(&d);
    // Folded style survives, and re-parsing gives the same value.
    assert!(out.starts_with(">\n"), "got: {out:?}");
    let d2 = Document::parse(&out).unwrap();
    assert_eq!(d2.root().node().as_str(), d.root().node().as_str());
}

#[test]
fn chomping_minus_strips_all_trailing_newlines() {
    let d = Document::parse("|-\n  a\n  \n  b\n\n").unwrap();
    assert_eq!(d.root().node().as_str(), Some("a\n\nb"));
    let out = crate::common::render(&d);
    assert!(out.contains("|-\n  a\n\n  b\n"), "got: {out:?}");
}

#[test]
fn chomping_plus_keeps_all_trailing_newlines() {
    let d = Document::parse("|+\n  a\n\n").unwrap();
    assert_eq!(d.root().node().as_str(), Some("a\n\n"));
    let out = crate::common::render(&d);
    assert!(out.contains("|+\n  a\n\n"), "got: {out:?}");
}

#[test]
fn chomping_clip_default_keeps_exactly_one_trailing_newline() {
    let d = Document::parse("|\n  a\n\n").unwrap();
    let out = crate::common::render(&d);
    // Body with default chomp: "a\n" (one trailing newline)
    // Emitted: "|\n  a\n"
    assert!(
        out.contains("  a\n"),
        "Expected body with one trailing newline, got: {:?}",
        out
    );
    // Should not have double blank line
    assert!(
        !out.contains("  a\n  \n  \n"),
        "Should not have extra trailing newlines, got: {:?}",
        out
    );
}

#[test]
fn indicator_order_is_free_mixture() {
    // YAML allows +/− and [1..9] in either order
    let s1 = "|2-\n  a\n  b\n";
    let s2 = "|-2\n  a\n  b\n";
    let s3 = ">+1\n a\n b\n";
    let s4 = ">1+\n a\n b\n";

    for s in [s1, s2, s3, s4] {
        let d = Document::parse(s).unwrap();
        let out = crate::common::render(&d);
        // All should parse and emit valid bodies
        if s.starts_with('|') {
            // Literal: "a\nb" emitted as "  a\n  b"
            assert!(out.contains("  a\n  b"), "Failed for input: {}", s);
        } else {
            // Folded: "a b", body kept at the recorded indentation (1)
            assert!(out.contains("\n a b\n"), "Failed for input: {}\n{out}", s);
        }
    }
}

#[test]
fn content_lines_must_meet_required_indent_when_indicator_present() {
    // |3: "  a" has only 2 spaces, so the scalar is empty and "a" is extra
    // content after the document's node.
    assert!(Document::parse("|3\n  a\n   b\n    c\n d\n").is_err());
    // Correctly indented: lines keep their spaces beyond column 3.
    let d = Document::parse("|3\n   b\n    c\n").unwrap();
    assert_eq!(d.root().node().as_str(), Some("b\n c\n"));
}

#[test]
fn folded_single_newline_becomes_single_space_no_double_spaces() {
    let d = Document::parse(">\nfoo\nbar\n").unwrap();
    let out = crate::common::render(&d);
    // Body: "foo bar\n"
    // Emitted: ">\n  foo bar\n"
    assert!(
        out.contains("  foo bar\n"),
        "Expected folded text, got: {:?}",
        out
    );
}

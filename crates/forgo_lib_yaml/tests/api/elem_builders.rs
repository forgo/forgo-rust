//! Tests for Elem construction and fluent builders
//!
//! Covers:
//! - Elem::new(), map(), seq(), string(), int(), float(), boolean(), null()
//! - Elem::with_trailing_comment(), with_leading_comment(), with_anchor()
//! - Elem::prefer_block(), prefer_quoted()

use crate::api::*;
use forgo_lib_yaml::{Elem, Node, Scalar};

// ============================================================================
// Elem Constructors Tests
// ============================================================================

#[test]
fn test_elem_new_wraps_node() {
    let node = Node::string("test");
    let elem = Elem::new(node.clone());
    assert_eq!(elem.node(), &node);
}

#[test]
fn test_elem_map_creates_empty_map() {
    let elem = Elem::map();
    assert!(elem.node().is_map());
    assert_eq!(elem.node().as_map().unwrap().len(), 0);
}

#[test]
fn test_elem_seq_creates_empty_sequence() {
    let elem = Elem::seq();
    assert!(elem.node().is_seq());
    assert_eq!(elem.node().as_seq().unwrap().len(), 0);
}

#[test]
fn test_elem_string_creates_string_scalar() {
    let elem = Elem::string("hello");
    assert_eq!(elem.node().as_str(), Some("hello"));
}

#[test]
fn test_elem_string_accepts_string_type() {
    let s = String::from("world");
    let elem = Elem::string(s);
    assert_eq!(elem.node().as_str(), Some("world"));
}

#[test]
fn test_elem_number_creates_number_scalar() {
    let elem = Elem::int(42);
    assert_eq!(elem.node().as_i64(), Some(42));
}

#[test]
fn test_elem_number_accepts_float() {
    let elem = Elem::float(2.5);
    assert_eq!(elem.node().as_f64(), Some(2.5));
}

#[test]
fn test_elem_number_accepts_string() {
    // Number text as written: a `Num` scalar built directly.
    let elem = Elem::new(Node::Scalar(Scalar::Num {
        text: "0x42".into(),
    }));
    if let Node::Scalar(Scalar::Num { text }) = elem.node() {
        assert_eq!(text, "0x42");
    } else {
        panic!("Expected Num scalar");
    }
}

#[test]
fn test_elem_boolean_true() {
    let elem = Elem::boolean(true);
    assert_eq!(elem.node().as_bool(), Some(true));
}

#[test]
fn test_elem_boolean_false() {
    let elem = Elem::boolean(false);
    assert_eq!(elem.node().as_bool(), Some(false));
}

#[test]
fn test_elem_null_creates_null_scalar() {
    let elem = Elem::null();
    assert!(elem.node().is_null());
}

// ============================================================================
// Fluent Builder Tests - with_trailing_comment
// ============================================================================

#[test]
fn test_with_comment_sets_trailing_comment() {
    let elem = Elem::string("value").with_trailing_comment("This is a comment");
    assert_eq!(elem.meta().trailing_comment(), Some("This is a comment"));
}

#[test]
fn test_with_comment_chainable() {
    let elem = Elem::string("test").with_trailing_comment("comment");

    assert_eq!(elem.node().as_str(), Some("test"));
    assert_eq!(elem.meta().trailing_comment(), Some("comment"));
}

#[test]
fn test_with_comment_accepts_string() {
    let comment = String::from("dynamic comment");
    let elem = Elem::int(42).with_trailing_comment(comment);
    assert_eq!(elem.meta().trailing_comment(), Some("dynamic comment"));
}

#[test]
fn test_with_comment_on_map() {
    let elem = Elem::map().with_trailing_comment("map comment");
    assert!(elem.node().is_map());
    assert_eq!(elem.meta().trailing_comment(), Some("map comment"));
}

// ============================================================================
// Fluent Builder Tests - with_leading_comment (one call per line)
// ============================================================================

#[test]
fn test_with_leading_comments_sets_comments() {
    let comments: Vec<String> = vec!["Line 1".into(), "Line 2".into()];
    let elem = Elem::string("value")
        .with_leading_comment("Line 1")
        .with_leading_comment("Line 2");
    assert_eq!(elem.meta().leading_comments(), comments);
}

#[test]
fn test_with_leading_comments_chainable() {
    let elem = Elem::int(42)
        .with_leading_comment("First line")
        .with_trailing_comment("trailing");

    assert_eq!(
        elem.meta().leading_comments(),
        vec!["First line".to_string()]
    );
    assert_eq!(elem.meta().trailing_comment(), Some("trailing"));
}

#[test]
fn test_with_leading_comments_empty_vec() {
    // Setting the whole list at once is `Meta::set_leading_comments`.
    let mut elem = Elem::boolean(true);
    elem.meta_mut().set_leading_comments(vec![]);
    assert_eq!(elem.meta().leading_comments().len(), 0);
}

#[test]
fn test_with_leading_comments_multiple_lines() {
    let comments: Vec<String> = vec![
        "This is a header comment".into(),
        "It spans multiple lines".into(),
        "And provides context".into(),
    ];
    let elem = Elem::seq()
        .with_leading_comment("This is a header comment")
        .with_leading_comment("It spans multiple lines")
        .with_leading_comment("And provides context");
    assert_eq!(elem.meta().leading_comments(), comments);
}

// ============================================================================
// Fluent Builder Tests - with_anchor
// ============================================================================

#[test]
fn test_with_anchor_sets_anchor() {
    let elem = Elem::string("value").with_anchor("my_anchor");
    assert_eq!(elem.meta().anchor(), Some("my_anchor"));
}

#[test]
fn test_with_anchor_chainable() {
    let elem = Elem::map()
        .with_anchor("config")
        .with_trailing_comment("Configuration map");

    assert_eq!(elem.meta().anchor(), Some("config"));
    assert_eq!(elem.meta().trailing_comment(), Some("Configuration map"));
}

#[test]
fn test_with_anchor_accepts_string() {
    let anchor_name = String::from("dynamic_anchor");
    let elem = Elem::seq().with_anchor(anchor_name);
    assert_eq!(elem.meta().anchor(), Some("dynamic_anchor"));
}

// ============================================================================
// Fluent Builder Tests - prefer_block
// ============================================================================

#[test]
fn test_prefer_block_sets_flag() {
    let elem = Elem::map().prefer_block();
    assert!(elem.meta().is_block());
}

#[test]
fn test_prefer_block_chainable() {
    let elem = Elem::seq()
        .prefer_block()
        .with_trailing_comment("block style");

    assert!(elem.meta().is_block());
    assert_eq!(elem.meta().trailing_comment(), Some("block style"));
}

#[test]
fn test_prefer_block_on_scalar() {
    let elem = Elem::string("multiline\nstring").prefer_block();
    assert!(elem.meta().is_block());
}

// ============================================================================
// Fluent Builder Tests - prefer_quoted
// ============================================================================

#[test]
fn test_prefer_quoted_sets_flag() {
    let elem = Elem::string("needs quotes").prefer_quoted();
    assert!(elem.meta().is_quoted());
}

#[test]
fn test_prefer_quoted_chainable() {
    let elem = Elem::string("test")
        .prefer_quoted()
        .with_trailing_comment("quoted string");

    assert!(elem.meta().is_quoted());
    assert_eq!(elem.meta().trailing_comment(), Some("quoted string"));
}

// ============================================================================
// Complex Chaining Tests
// ============================================================================

#[test]
fn test_full_chain_all_metadata() {
    let elem = Elem::string("important value")
        .with_leading_comment("This is important")
        .with_leading_comment("Handle with care")
        .with_trailing_comment("inline note")
        .with_anchor("important_value")
        .prefer_quoted();

    assert_eq!(elem.node().as_str(), Some("important value"));
    assert_eq!(elem.meta().leading_comments().len(), 2);
    assert_eq!(elem.meta().trailing_comment(), Some("inline note"));
    assert_eq!(elem.meta().anchor(), Some("important_value"));
    assert!(elem.meta().is_quoted());
}

#[test]
fn test_chain_order_independence() {
    // Different order should produce same result
    let elem1 = Elem::int(42)
        .with_anchor("num")
        .with_trailing_comment("comment");

    let elem2 = Elem::int(42)
        .with_trailing_comment("comment")
        .with_anchor("num");

    assert_eq!(elem1.meta().anchor(), elem2.meta().anchor());
    assert_eq!(
        elem1.meta().trailing_comment(),
        elem2.meta().trailing_comment()
    );
}

#[test]
fn test_build_map_with_metadata() {
    let elem = Elem::map()
        .with_leading_comment("Configuration section")
        .with_anchor("config")
        .prefer_block();

    assert!(elem.node().is_map());
    assert_eq!(elem.meta().leading_comments()[0], "Configuration section");
    assert_eq!(elem.meta().anchor(), Some("config"));
    assert!(elem.meta().is_block());
}

#[test]
fn test_build_sequence_with_metadata() {
    let elem = Elem::seq()
        .with_leading_comment("List of items")
        .with_trailing_comment("todo items");

    assert!(elem.node().is_seq());
    assert_eq!(elem.meta().leading_comments()[0], "List of items");
    assert_eq!(elem.meta().trailing_comment(), Some("todo items"));
}

// ============================================================================
// Integration Tests - Building Complex Structures
// ============================================================================

#[test]
fn test_build_documented_config() {
    let config = Elem::map()
        .with_leading_comment("Application Configuration")
        .with_leading_comment("Version 1.0")
        .with_anchor("app_config");

    assert!(config.node().is_map());
    assert_eq!(config.meta().leading_comments().len(), 2);
    assert_eq!(config.meta().anchor(), Some("app_config"));
}

#[test]
fn test_constructors_produce_default_metadata() {
    let elem = Elem::string("test");
    assert!(elem.meta().leading_comments().is_empty());
    assert!(elem.meta().trailing_comment().is_none());
    assert!(elem.meta().anchor().is_none());
    assert!(elem.meta().style().is_none());
}

#[test]
fn test_metadata_preserved_after_chaining() {
    let elem = Elem::int(100)
        .with_trailing_comment("first")
        .with_anchor("num");

    // Metadata should be preserved
    assert_eq!(elem.meta().trailing_comment(), Some("first"));
    assert_eq!(elem.meta().anchor(), Some("num"));

    // Node value should be correct
    assert_eq!(elem.node().as_i64(), Some(100));
}

// ============================================================================
// Edge Cases
// ============================================================================

#[test]
fn test_with_comment_empty_string() {
    let elem = Elem::string("value").with_trailing_comment("");
    assert_eq!(elem.meta().trailing_comment(), Some(""));
}

#[test]
fn test_with_anchor_empty_string() {
    let elem = Elem::string("value").with_anchor("");
    assert_eq!(elem.meta().anchor(), Some(""));
}

#[test]
fn test_multiple_flags_combined() {
    // A node has one style: the last builder call wins.
    let elem = Elem::string("test").prefer_block().prefer_quoted();

    assert!(!elem.meta().is_block());
    assert!(elem.meta().is_quoted());
}

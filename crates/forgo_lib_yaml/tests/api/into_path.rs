//! Tests for IntoPath trait and path handling
//!
//! Covers:
//! - IntoPath trait implementations
//! - Path strings: "jobs.build.steps", "jobs.*.steps"
//! - Keys as they are: [&str; N], &[&str] (slices of an array or a Vec)
//! - Wildcards: `*` in a path string, or Seg::Wildcard (in an array of
//!   keys, "*" is a literal key)
//! - Seg arrays

use crate::api::*;
use forgo_lib_yaml::{Document, Elem, ErrorKind, Seg};

// ============================================================================
// IntoPath Trait Tests - Array Literals
// ============================================================================

#[test]
fn test_path_from_str_array_literal() {
    let mut doc = sample_jobs_doc();

    // Should work with array literal syntax
    let modified = doc
        .edit_array(["jobs", "build", "steps"], |steps| {
            steps.push(str_elem("new step"));
        })
        .unwrap();

    assert!(modified);
}

#[test]
fn test_path_with_wildcard_from_str_array() {
    let doc = sample_jobs_doc();

    // In an array of keys, "*" is a key like any other, not a wildcard:
    // no job is named "*".
    assert_eq!(doc.select(["jobs", "*", "steps"]).count(), 0);

    // The wildcard is `*` in a path string.
    let count = doc
        .select("jobs.*.steps")
        .filter(|(_, steps)| steps.node().is_seq())
        .count();

    // Should visit both "build" and "deploy" jobs
    assert_eq!(count, 2);
}

#[test]
fn test_path_single_element_array() {
    let yaml = "key: value\n";
    let mut doc = Document::parse(yaml).unwrap();

    let mut modified = false;
    if let Some(elem) = doc.get_mut(["key"]) {
        *elem = Elem::string("modified");
        modified = true;
    }

    assert!(modified);
    assert_eq!(
        doc.root().node().as_map().unwrap()[0].1.node().as_str(),
        Some("modified")
    );
}

#[test]
fn test_path_empty_array() {
    let mut doc = sample_doc();

    // Empty path should target root
    let mut modified = false;
    if let Some(root) = doc.get_mut(&[] as &[&str]) {
        // Root is a map
        assert!(root.node().is_map());
        modified = true;
    }

    assert!(modified);
}

// ============================================================================
// IntoPath Trait Tests - Slice Syntax
// ============================================================================

#[test]
fn test_path_from_slice() {
    let mut doc = sample_jobs_doc();
    let path_vec = vec!["jobs", "build", "steps"];

    let modified = doc
        .edit_array(path_vec.as_slice(), |steps| {
            steps.push(str_elem("from slice"));
        })
        .unwrap();

    assert!(modified);
}

#[test]
fn test_path_from_vec() {
    let mut doc = sample_jobs_doc();
    let path = ["jobs", "build", "steps"];

    let modified = doc
        .edit_array(&path[..], |steps| {
            steps.push(str_elem("from vec"));
        })
        .unwrap();

    assert!(modified);
}

// ============================================================================
// IntoPath Trait Tests - Seg Types
// ============================================================================

#[test]
fn test_path_from_seg_array() {
    let mut doc = sample_jobs_doc();

    // Should still work with explicit Seg types
    let path = &[
        Seg::Key("jobs".into()),
        Seg::Key("build".into()),
        Seg::Key("steps".into()),
    ];

    let modified = doc
        .edit_array(path, |steps| {
            steps.push(str_elem("from seg"));
        })
        .unwrap();

    assert!(modified);
}

#[test]
fn test_path_mixed_key_and_wildcard() {
    let mut doc = sample_jobs_doc();

    // Mix of keys and wildcards, as steps (in an array of keys, "*" would
    // be a literal key)
    let path = [Seg::key("jobs"), Seg::Wildcard, Seg::key("steps")];
    let mut modified = false;
    for (_, steps) in doc.select_mut(path) {
        // Just access to verify it's a sequence
        assert!(steps.as_seq_mut().is_some());
        modified = true;
    }

    assert!(modified);
}

// ============================================================================
// Wildcard Behavior Tests
// ============================================================================

#[test]
fn test_wildcard_matches_all_keys() {
    let yaml = r#"
a:
  value: 1
b:
  value: 2
c:
  value: 3
"#;
    let doc = Document::parse(yaml).unwrap();

    let mut visited = vec![];
    for (_, elem) in doc.select("*.value") {
        if let Some(n) = elem.node().as_i64() {
            visited.push(n);
        }
    }

    assert_eq!(visited.len(), 3);
    assert!(visited.contains(&1));
    assert!(visited.contains(&2));
    assert!(visited.contains(&3));
}

#[test]
fn test_multiple_wildcards_in_path() {
    let yaml = r#"
outer1:
  inner1:
    value: a
  inner2:
    value: b
outer2:
  inner3:
    value: c
"#;
    let doc = Document::parse(yaml).unwrap();

    let mut visited = vec![];
    for (_, elem) in doc.select("*.*.value") {
        if let Some(s) = elem.node().as_str() {
            visited.push(s.to_string());
        }
    }

    assert_eq!(visited.len(), 3);
    assert!(visited.contains(&"a".to_string()));
    assert!(visited.contains(&"b".to_string()));
    assert!(visited.contains(&"c".to_string()));
}

#[test]
fn test_wildcard_at_different_positions() {
    let doc = sample_jobs_doc();

    // Wildcard in middle
    let count1 = doc.select("jobs.*.runs-on").count();

    // Should match both jobs
    assert_eq!(count1, 2);
}

// ============================================================================
// Integration Tests with Real Documents
// ============================================================================

#[test]
fn test_modify_all_jobs_with_wildcard() {
    let mut doc = sample_jobs_doc();

    // Add timeout to all jobs
    for (_, job) in doc.select_mut("jobs.*") {
        if let Some(job_map) = job.as_map_mut() {
            job_map.push("timeout-minutes", Elem::int(30));
        }
    }

    // Verify both jobs have timeout
    let jobs = doc.root().node().as_map().unwrap()[0]
        .1
        .node()
        .as_map()
        .unwrap();

    for (job_name, job) in jobs {
        if job_name == "build" || job_name == "deploy" {
            let job_map = job.node().as_map().unwrap();
            let has_timeout = job_map.iter().any(|(k, _)| k == "timeout-minutes");
            assert!(has_timeout, "Job {} should have timeout", job_name);
        }
    }
}

#[test]
fn test_add_step_to_all_jobs() {
    let mut doc = sample_jobs_doc();

    // Add a step to all jobs
    doc.edit_array("jobs.*.steps", |steps| {
        steps.push(Elem::string("run: echo done").with_trailing_comment("Completion step"));
    })
    .unwrap();

    // Verify step was added to both jobs
    let jobs = doc.root().node().as_map().unwrap()[0]
        .1
        .node()
        .as_map()
        .unwrap();

    for (job_name, job) in jobs {
        if job_name == "build" || job_name == "deploy" {
            let job_map = job.node().as_map().unwrap();
            let steps = job_map
                .iter()
                .find(|(k, _)| k == "steps")
                .unwrap()
                .1
                .node()
                .as_seq()
                .unwrap();

            // build: 2 original + 1 new = 3 steps
            // deploy: 1 original + 1 new = 2 steps
            if job_name == "build" {
                assert_eq!(steps.len(), 3, "Job build should have 3 steps");
            } else if job_name == "deploy" {
                assert_eq!(steps.len(), 2, "Job deploy should have 2 steps");
            }
        }
    }
}

// ============================================================================
// Path Syntax Comparison Tests
// ============================================================================

#[test]
fn test_all_path_syntaxes_equivalent() {
    // These should all be equivalent:

    // 1. Array literal
    let mut doc1 = sample_doc();
    doc1.set(["version"], Elem::string("2.0")).unwrap();

    // 2. Slice from vec
    let mut doc2 = sample_doc();
    let path = ["version"];
    doc2.set(&path[..], Elem::string("2.0")).unwrap();

    // 3. Seg array
    let mut doc3 = sample_doc();
    doc3.set(&[Seg::Key("version".into())], Elem::string("2.0"))
        .unwrap();

    // 4. Path string
    let mut doc4 = sample_doc();
    doc4.set("version", Elem::string("2.0")).unwrap();

    // All should produce same result
    assert_eq!(doc1.get_as::<&str>("version").unwrap(), "2.0");
    assert_eq!(doc1, doc2);
    assert_eq!(doc2, doc3);
    assert_eq!(doc3, doc4);
}

// ============================================================================
// Error Cases / Edge Cases
// ============================================================================

#[test]
fn test_nonexistent_path_does_not_panic() {
    let mut doc = sample_doc();

    // Path that doesn't exist should return false (not found)
    let modified = doc.get_mut(["nonexistent", "path"]).is_some();

    assert!(!modified);
    // Reading it as a value says why.
    let err = doc.get_as::<&Elem>(["nonexistent", "path"]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound);
}

#[test]
fn test_type_mismatch_in_path_does_not_panic() {
    let mut doc = sample_doc();

    // Trying to traverse a scalar as a map should not panic
    let modified = doc.get_mut(["version", "nested"]).is_some();

    assert!(!modified);
    // Reading it as a value says why: `version` isn't a mapping.
    let err = doc.get_as::<&Elem>(["version", "nested"]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Type);
}

#[test]
fn test_wildcard_on_non_map_does_not_panic() {
    let yaml = "- item1\n- item2\n";
    let doc = Document::parse(yaml).unwrap();

    // Wildcard on a sequence should not panic: `*` matches every item
    let items: Vec<_> = doc.select("*").map(|(_, e)| e.as_str()).collect();
    assert_eq!(items, [Some("item1"), Some("item2")]);

    // In an array of keys, "*" is a literal key, and a sequence has no keys
    assert_eq!(doc.select(["*"]).count(), 0);
}

// ============================================================================
// Documentation Examples
// ============================================================================

#[test]
fn test_path_api_example_from_docs() {
    let mut doc = sample_jobs_doc();

    // Clean syntax as advertised
    doc.edit_array("jobs.*.steps", |steps| {
        steps.push(Elem::string("run: cleanup"));
    })
    .unwrap();

    // Verify it worked
    let jobs = doc.root().node().as_map().unwrap()[0]
        .1
        .node()
        .as_map()
        .unwrap();
    assert!(jobs.len() >= 2);
    // Both jobs got the new step (`[*]` crosses the sequence)
    let cleanups = doc
        .select("jobs.*.steps[*]")
        .filter(|(_, step)| step.as_str() == Some("run: cleanup"))
        .count();
    assert_eq!(cleanups, 2);
}

//! Common test utilities for spec-driven testing without third-party dependencies.

use forgo_lib_yaml::{Document, Stream};
use std::fs;
use std::path::Path;

/// Test fixture representing a YAML test case.
#[allow(dead_code)]
pub struct Fixture {
    /// Spec section reference (e.g., "8.1")
    pub section: &'static str,
    /// Test case number within section
    pub case: usize,
    /// Human-readable description
    pub description: &'static str,
    /// Input YAML content
    pub input: &'static str,
    /// Expected output after round-trip (parse → emit)
    pub expected_output: Option<&'static str>,
    /// Expected parse error message substring (if this should fail to parse)
    pub expected_error: Option<&'static str>,
    /// Whether round-trip should be stable (parse → emit → parse → emit gives same result)
    pub round_trip_stable: bool,
}

#[allow(dead_code)]
impl Fixture {
    /// Create a new test fixture for successful parsing.
    pub fn new(
        section: &'static str,
        case: usize,
        description: &'static str,
        input: &'static str,
    ) -> Self {
        Self {
            section,
            case,
            description,
            input,
            expected_output: None,
            expected_error: None,
            round_trip_stable: true,
        }
    }

    /// Set expected output for round-trip test.
    pub fn expect_output(mut self, output: &'static str) -> Self {
        self.expected_output = Some(output);
        self
    }

    /// Set expected error for parse failure test.
    pub fn expect_error(mut self, error: &'static str) -> Self {
        self.expected_error = Some(error);
        self.round_trip_stable = false;
        self
    }

    /// Disable round-trip stability check.
    pub fn no_round_trip(mut self) -> Self {
        self.round_trip_stable = false;
        self
    }

    /// Run the test fixture.
    pub fn run(&self) {
        println!(
            "\n[Spec §{}.{:02}] {}",
            self.section, self.case, self.description
        );

        if let Some(expected_err) = self.expected_error {
            // This test should fail to parse
            match Stream::parse(self.input) {
                Ok(stream) => {
                    panic!(
                        "Expected parse error containing '{}', but parsing succeeded.\nStream: {:?}",
                        expected_err, stream
                    );
                }
                Err(e) => {
                    let err_msg = e.to_string();
                    assert!(
                        err_msg.contains(expected_err),
                        "Parse error '{}' does not contain expected substring '{}'",
                        err_msg,
                        expected_err
                    );
                    println!("✓ Parse failed as expected: {}", err_msg);
                }
            }
            return;
        }

        // Parse input (every document of it).
        let stream = Stream::parse(self.input).unwrap_or_else(|e| {
            panic!("Failed to parse input:\n{}\nError: {:?}", self.input, e);
        });

        // Untouched, the stream writes back as its source text.
        assert_eq!(
            stream.to_string(),
            self.input,
            "untouched documents should write back their source"
        );

        // The emitter's rendering (source layout dropped).
        let output = render_stream(&stream);

        println!("Input:\n{}", self.input);
        println!("Output:\n{}", output);

        // Check expected output if provided
        if let Some(expected) = self.expected_output {
            assert_eq!(
                output.trim(),
                expected.trim(),
                "Output does not match expected"
            );
            println!("✓ Output matches expected");
        }

        // Round-trip stability test
        if self.round_trip_stable {
            let stream2 = Stream::parse(&output).unwrap_or_else(|e| {
                panic!(
                    "Failed to parse emitted output:\n{}\nError: {:?}",
                    output, e
                );
            });

            let output2 = render_stream(&stream2);

            assert_eq!(
                output.trim(),
                output2.trim(),
                "Round-trip not stable: parse → emit → parse → emit changed output"
            );
            // Presentation: re-parsing the output gives equal documents
            // (comments, styles and spellings included).
            assert!(
                stream2 == stream,
                "Re-parsed stream differs from the original.\nOutput:\n{output}\nOriginal: {stream:#?}\nRe-parsed: {stream2:#?}"
            );
            println!("✓ Round-trip stable");
        }
    }
}

/// The emitter's rendering of a document: everything rewritten in the
/// standard layout, ignoring the source text (see `Document::reformat`).
#[allow(dead_code)]
pub fn render(doc: &Document) -> String {
    let mut d = doc.clone();
    d.reformat();
    d.to_string()
}

/// The emitter's rendering of every document of a stream.
#[allow(dead_code)]
pub fn render_stream(stream: &Stream) -> String {
    let mut s = stream.clone();
    for d in s.iter_mut() {
        d.reformat();
    }
    s.to_string()
}

/// Load a test fixture file from disk.
#[allow(dead_code)]
pub fn load_fixture(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path.as_ref()).unwrap_or_else(|e| {
        panic!("Failed to read fixture file {:?}: {}", path.as_ref(), e);
    })
}

/// Helper to create a test with expected output.
#[allow(dead_code)]
pub fn test_parse_emit_expect(
    section: &'static str,
    case: usize,
    desc: &'static str,
    input: &'static str,
    expected: &'static str,
) {
    Fixture::new(section, case, desc, input)
        .expect_output(expected)
        .run();
}

/// Helper to create a test expecting parse error.
#[allow(dead_code)]
pub fn test_parse_error(
    section: &'static str,
    case: usize,
    desc: &'static str,
    input: &'static str,
    error_substring: &'static str,
) {
    Fixture::new(section, case, desc, input)
        .expect_error(error_substring)
        .run();
}

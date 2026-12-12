# Compliance

forgo_lib_json implements JSON as [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259)
(and ECMA-404, which defines the same grammar) specifies it.

| Check | Inputs | Result |
|---|---|---|
| JSONTestSuite, must accept (`y_`) | 95 documents | all accepted |
| JSONTestSuite, must reject (`n_`) | 188 documents | all rejected |
| JSONTestSuite, either (`i_`) | 35 documents | 12 accepted, 23 rejected ([below](#what-the-specification-leaves-to-implementations)) |
| Values | the 95 accepted documents | forgo_lib_yaml, a separate parser, reads the same values from each; each writes compact JSON that reads back equal |
| Robustness | 200,000 truncated and edited documents | no panics or hangs; every error points into the text; every accepted one round-trips |

## JSONTestSuite

[JSONTestSuite](https://github.com/nst/JSONTestSuite) is the standard
conformance suite for JSON parsers. `tests/json_test_suite.rs` runs every
case of its `test_parsing/` directory at commit `1ef36fa` (pinned in
`scripts/fetch-json-test-suite.sh`), reading each file as bytes with
`Document::from_slice`.

| Cases | Must | Result |
|---|---|---:|
| `y_` | be accepted | 95 / 95 |
| `n_` | be rejected | 188 / 188 |
| `i_` | either | as listed below |

The suite only says whether a document is accepted. To check the values
too, the test reads every accepted document with forgo_lib_yaml as well
(JSON is YAML 1.2): both must give the same tree, with the same strings,
numbers as written, keys in order and items in order. They agree on all
95. Each document must also write compact JSON (`to_string`) that parses
back to an equal document and writes the same text again.

## What the specification leaves to implementations

RFC 8259 lets parsers set limits and choose what to do with text it
calls valid but unwise. The suite's `i_` cases test those choices;
`tests/json_test_suite.rs` checks this crate's outcome for each.

| Cases | Outcome | Why |
|---|---|---|
| Huge exponents and integers: `i_number_double_huge_neg_exp`, `i_number_huge_exp`, `i_number_neg_int_huge_exp`, `i_number_pos_double_huge_exp`, `i_number_real_neg_overflow`, `i_number_real_pos_overflow`, `i_number_real_underflow`, `i_number_too_big_neg_int`, `i_number_too_big_pos_int`, `i_number_very_big_negative_int` (10) | accepted | Numbers are kept as written. Reading one as an integer type checks its range; as `f64`, it rounds to the nearest value (infinite or zero past the ends). |
| `i_structure_500_nested_arrays` | accepted | The nesting limit is 512 (`ParseOptions::with_max_depth`). |
| `i_structure_UTF-8_BOM_empty_object` | accepted | A UTF-8 byte order mark before the text is skipped, as RFC 8259 allows. |
| Lone surrogates in `\u` escapes: `i_object_key_lone_2nd_surrogate`, `i_string_1st_surrogate_but_2nd_missing`, `i_string_1st_valid_surrogate_2nd_invalid`, `i_string_incomplete_surrogate_and_escape_valid`, `i_string_incomplete_surrogate_pair`, `i_string_incomplete_surrogates_escape_valid`, `i_string_invalid_lonely_surrogate`, `i_string_invalid_surrogate`, `i_string_inverted_surrogates_U+1D11E`, `i_string_lone_second_surrogate` (10) | rejected | Strings are UTF-8 (`&str`), which can't hold a lone surrogate. Replacing it with U+FFFD would change the data without saying so. |
| Bytes that aren't UTF-8: `i_string_UTF-8_invalid_sequence`, `i_string_UTF8_surrogate_U+D800`, `i_string_invalid_utf-8`, `i_string_iso_latin_1`, `i_string_lone_utf8_continuation_byte`, `i_string_not_in_unicode_range`, `i_string_overlong_sequence_2_bytes`, `i_string_overlong_sequence_6_bytes`, `i_string_overlong_sequence_6_bytes_null`, `i_string_truncated-utf-8` (10) | rejected | RFC 8259 requires UTF-8 between systems. The error says where the first bad byte is. |
| UTF-16: `i_string_UTF-16LE_with_BOM`, `i_string_utf16BE_no_BOM`, `i_string_utf16LE_no_BOM` (3) | rejected | The same; the error says the text looks like UTF-16. |

Other choices, which the suite doesn't test:

- **Repeated keys** (`{"a": 1, "a": 2}`) are accepted and all kept, in
  order. Reading the key finds the last one, as JavaScript does.
- **Whitespace** is only what RFC 8259 allows: space, tab, line feed
  and carriage return. A form feed or a non-breaking space is an error.
- **Size**: a document must be smaller than 2 GiB (positions are 31-bit).

## Beyond JSONTestSuite

- **Robustness** (`tests/json_robustness.rs`): every truncation of every
  suite case and of a few documents of our own, and at up to 64 places in
  each, a deletion and 32 edits (quotes, brackets, escapes, digits,
  control characters, invalid UTF-8, a byte order mark), both replacing
  the byte there and inserted before it: 200,000 inputs. None panics or
  takes more than a fraction of a millisecond. Every error has a line and
  column inside the text. Every document that parses writes compact JSON
  that reads back equal, and every path `select("*")` gives leads back to
  its value.
- **Depth**: 100,000 nested arrays or objects are an error, closed or
  not; with the limit lifted, a million nested arrays parse, write and
  compare without recursion.

## Reproducing

```bash
crates/forgo_lib_json/scripts/fetch-json-test-suite.sh
JSON_TEST_SUITE_REQUIRED=1 cargo test -p forgo_lib_json -- --nocapture
```

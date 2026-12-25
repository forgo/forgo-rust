# Compliance

forgo_lib_json implements JSON as [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259)
(and ECMA-404, which defines the same grammar) specifies it, JSONC as VS
Code reads it, and JSON Lines as [jsonlines.org](https://jsonlines.org)
and the [NDJSON spec](https://github.com/ndjson/ndjson-spec) describe
it.

| Check | Inputs | Result |
|---|---|---|
| JSONTestSuite, must accept (`y_`) | 95 documents | all accepted |
| JSONTestSuite, must reject (`n_`) | 188 documents | all rejected |
| JSONTestSuite, either (`i_`) | 35 documents | 12 accepted, 23 rejected ([below](#what-the-specification-leaves-to-implementations)) |
| Values | the 95 accepted documents | forgo_lib_yaml, a separate parser, reads the same values from each; each writes compact JSON that reads back equal |
| Robustness | 440,000 truncated and edited documents, each parsed as JSON and as JSONC | no panics or hangs; every error points into the text; every accepted one round-trips |
| Editing | 12,400 edits at every path of every `y_` document, written three ways | 6,400 made, each checked by reading the text back; the rest refused cleanly, none wrong |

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

Numbers read as `f64` are correctly rounded: the nearest float to the
number as written. Most are exact in one operation (Clinger's fast path);
the rest go through the Eisel-Lemire algorithm, as Rust's core parses
them, and the few it can't decide (and numbers of more than 19 digits) go
to std's parser. That code is [forgo_lib_num](../forgo_lib_num)'s, whose
tests check every result against std's, bit for bit, on more than 2
million numbers and the known hard cases (see its
[COMPLIANCE.md](../forgo_lib_num/COMPLIANCE.md)). `src/num.rs`'s tests
check that the serde deserializer's one-pass reader agrees with checking,
measuring and reading a number apart.

Other choices, which the suite doesn't test:

- **Repeated keys** (`{"a": 1, "a": 2}`) are accepted and all kept, in
  order. Reading the key finds the last one, as JavaScript does.
- **Whitespace** is only what RFC 8259 allows: space, tab, line feed
  and carriage return. A form feed or a non-breaking space is an error.
- **Size**: a document must be smaller than 2 GiB (positions are 31-bit).

## JSONC

JSONC has no specification or official suite. forgo_lib_json follows
VS Code's reading of `settings.json` and `tsconfig.json`:

- `//` comments to the end of the line (a line feed or a carriage
  return), and `/* */` comments, which don't nest, wherever whitespace
  may be. Comment-like text inside strings is text.
- A trailing comma after the last item of an array or member of an
  object; not two, and not in an empty one (`[,]`).
- An unclosed `/*` is an error at its start.

Comments and trailing commas can each be allowed alone
(`ParseOptions::with_comments`, `with_trailing_commas`).
`tests/jsonc.rs` checks each rule, and an edited `tsconfig.json`.

## JSON Lines

JSON Lines (JSONL) and NDJSON are the same format: UTF-8 text with one
JSON value per line.

- **Line breaks.** A line ends at `\n`. A `\r` before it is whitespace
  (so `\r\n` works). The last line break is optional.
- **Values.** Each value is a JSON text on one line: whitespace around
  it, but no line break inside it. A pretty-printed value spanning lines
  is an error.
- **Blank lines.** Lines of only whitespace are skipped. jsonlines.org
  doesn't allow them, and most readers skip them; skipping loses
  nothing.
- **Encoding.** A byte order mark may start the text, as in a
  document.
- **JSONC.** With `ParseOptions::jsonc`, each line may hold comments
  (closed on the same line) and trailing commas, and a line holding
  only a comment is blank.

`tests/lines.rs` builds a JSON Lines text from every `y_` document (one
per line, some with `\r\n`), truncates and edits it at 400 places with
17 edits each (line breaks, brackets, quotes, invalid UTF-8, a byte order
mark), and checks that three readers agree on all 20,916 results:
`Lines::parse` on one thread, on three threads in small pieces, and
`Lines::reader` line by line. Each gives the same values, or the same
first error (line, column, message and kind).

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

## serde

`from_str` reads JSON with its own scanner, not the parser, so
`tests/serde.rs` checks the two against each other on every
JSONTestSuite case and on truncations and one-byte edits of the shorter
ones: 26,158 inputs, read three ways (the parser; `from_str` into an
`Item`; `from_str` skipping everything, as unknown fields are). All
three accept the same inputs; every rejection is the parser's error,
exactly; and every `Item` is exactly the document's value.

## Editing

Each edit parses the edited text again, and compares the result with
the document before: it must hold exactly the change asked for (the
value set, the member or item gone, the array's new items) and nothing
else may differ, to the text of every number and the order of every
member. An edit that fails the check returns `ErrorKind::Verify` and
leaves the document as it was.

`tests/edit_robustness.rs` makes every kind of edit at every path of
every `y_` document, and of all of them in one object, each written as
it is, pretty, and pretty as JSONC with a comment on every line and
trailing commas: setting a number, a string, an object or an empty
array; removing; inserting under it; setting two levels under it; and
adding, removing and reordering array items. Of 12,420 edits, 6,417
are made and 6,003 refused (a key under a string, an array edit on an
object, replacing the root), and none fails its check. Chains of edits
on one document match the same edits made to an `Item`.
`tests/editing.rs` checks the exact text after each kind of edit in
each style.

## Reproducing

```bash
crates/forgo_lib_json/scripts/fetch-json-test-suite.sh
JSON_TEST_SUITE_REQUIRED=1 cargo test -p forgo_lib_json -- --nocapture
```

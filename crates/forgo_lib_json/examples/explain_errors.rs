//! What the parser says about common mistakes in hand-written JSON:
//! trailing commas, unquoted keys, single quotes, comments, Python and
//! JavaScript spellings.
//!
//! ```sh
//! cargo run -p forgo_lib_json --example explain_errors
//! ```

use forgo_lib_json::Document;

fn main() {
    let mistakes = [
        (
            "trailing comma",
            "{\n  \"a\": 1,\n}",
            "expected a key (a string), found `}` (a trailing comma isn't allowed) at line 3, column 1",
        ),
        (
            "unquoted key",
            "{name: \"demo\"}",
            "expected a key (a string), found `name` (keys are quoted: `\"name\"`) at line 1, column 2",
        ),
        (
            "single quotes",
            "['a', 'b']",
            "expected a value, found `'` (JSON strings are in double quotes) at line 1, column 2",
        ),
        (
            "Python's None",
            "{\"a\": None}",
            "expected a value, found `None` (JSON's is `null`) at line 1, column 7",
        ),
        (
            "capital True",
            "[True]",
            "expected a value, found `True` (JSON writes it `true`) at line 1, column 2",
        ),
        (
            "missing comma",
            "[1 2]",
            "expected `,` or `]`, found `2` at line 1, column 4",
        ),
        (
            "a comment",
            "{\"a\": 1} // why",
            "expected the end of the text, found `/` (JSON has no comments: for JSONC, use `Document::parse_jsonc`) at line 1, column 10",
        ),
        (
            "unclosed",
            "{\"a\": [1, 2}",
            "expected `,` or `]`, found `}` at line 1, column 12",
        ),
        (
            "leading zero",
            "{\"zip\": 02134}",
            "a number can't start with a zero followed by digits at line 1, column 9",
        ),
        (
            "raw line break",
            "[\"one\ntwo\"]",
            "a line break in a string must be escaped (as `\\n`); is the string missing its closing quote? at line 1, column 6",
        ),
    ];
    for (what, text, expected) in mistakes {
        let err = Document::parse(text).unwrap_err();
        println!("{what:>15}: {err}");
        assert_eq!(err.to_string(), expected, "{what}");
    }
}

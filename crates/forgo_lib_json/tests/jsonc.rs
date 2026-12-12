//! JSONC: JSON with comments and trailing commas, as VS Code reads its
//! settings and `tsconfig.json`. Cases of our own, since JSONC has no
//! official suite.

use forgo_lib_json::{Document, ErrorKind, ParseOptions};

fn jsonc(s: &str) -> Document {
    Document::parse_jsonc(s).unwrap_or_else(|e| panic!("{s:?}: {e}"))
}

#[test]
fn comments_go_wherever_whitespace_does() {
    let text = "/* head */ // line\n{ // after brace\n  /* before key */ \"a\" /* before colon */ : /* before value */ [ /* in array */ 1 /* after item */ , 2 // after item\n ] /* before comma */ , \"b\": {} // end\n} // after root\n/* last */";
    let doc = jsonc(text);
    assert_eq!(doc.root().to_string(), r#"{"a":[1,2],"b":{}}"#);
    // A line comment can end the text, with or without a line break.
    assert!(Document::parse_jsonc("[1] // no newline").is_ok());
    assert!(Document::parse_jsonc("[1]\r\n// crlf\r\n").is_ok());
    assert!(Document::parse_jsonc("[1, // c\r2]").is_ok());
}

#[test]
fn comment_text_is_only_a_comment_outside_strings() {
    let doc = jsonc(r#"{"url": "http://example.com/*x*/", /* "fake": 1, */ "n": 1}"#);
    assert_eq!(
        doc.get_as::<&str>("url").unwrap(),
        "http://example.com/*x*/"
    );
    assert!(!doc.contains("fake"));
    // Block comments don't nest: the first `*/` ends one.
    assert!(Document::parse_jsonc("[1 /* a /* b */, 2]").is_ok());
    assert!(Document::parse_jsonc("[1 /* a /* b */ */, 2]").is_err());
    // Stars and slashes inside.
    assert!(Document::parse_jsonc("[1 /** doc **/, 2 /*/ x */]").is_ok());
}

#[test]
fn trailing_commas_after_the_last_item_or_member() {
    let doc = jsonc("{\"a\": [1, 2,], \"b\": {\"c\": 3,},}");
    assert_eq!(doc.root().to_string(), r#"{"a":[1,2],"b":{"c":3}}"#);
    assert!(Document::parse_jsonc("[1, // c\n]").is_ok());
    for bad in ["[,]", "{,}", "[1,,]", "{\"a\": 1,,}", "[1 2,]"] {
        let err = Document::parse_jsonc(bad).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Syntax, "{bad}");
    }
}

#[test]
fn errors_in_jsonc() {
    let cases: &[(&str, usize, usize, &str)] = &[
        ("[1 /* open", 1, 4, "a comment without its closing `*/`"),
        ("[1] /* open", 1, 5, "a comment without its closing `*/`"),
        ("[1 / 2]", 1, 4, "expected `,` or `]`, found `/`"),
        (
            "// only a comment",
            1,
            18,
            "expected a value, found the end of the text",
        ),
        (
            "{\"a\": 1 # hash\n}",
            1,
            9,
            "expected `,` or `}`, found `#`",
        ),
    ];
    for &(text, line, column, message) in cases {
        let err = Document::parse_jsonc(text).unwrap_err();
        assert_eq!(err.message(), message, "{text:?}");
        assert_eq!(
            (err.line(), err.column()),
            (Some(line), Some(column)),
            "{text:?}"
        );
    }
}

#[test]
fn options_allow_comments_and_trailing_commas_separately() {
    let comments = ParseOptions::default().with_comments(true);
    let commas = ParseOptions::default().with_trailing_commas(true);
    assert!(Document::parse_with("[1] // c", &comments).is_ok());
    assert!(Document::parse_with("[1,]", &comments).is_err());
    assert!(Document::parse_with("[1,]", &commas).is_ok());
    assert!(Document::parse_with("[1] // c", &commas).is_err());
    assert_eq!(ParseOptions::jsonc(), comments.with_trailing_commas(true));
    // Plain JSON says where to go.
    let err = Document::parse("{\"a\": 1} // c").unwrap_err();
    assert_eq!(
        err.message(),
        "expected the end of the text, found `/` (JSON has no comments: for JSONC, use `Document::parse_jsonc`)"
    );
}

#[test]
fn a_tsconfig_reads_and_edits() {
    let text = r#"{
  // Visit https://aka.ms/tsconfig to read more about this file.
  "compilerOptions": {
    /* Language and Environment */
    "target": "es2022",                  /* Set the JavaScript language version. */
    // "lib": [],                        /* Library files to include. */
    "module": "commonjs",                /* Specify what module code is generated. */
    "strict": true,                      /* Enable all strict type-checking options. */
    "skipLibCheck": true,                /* Skip type checking all .d.ts files. */
  },
}
"#;
    let mut doc = jsonc(text);
    assert_eq!(
        doc.get_as::<&str>("compilerOptions.target").unwrap(),
        "es2022"
    );
    assert!(!doc.contains("compilerOptions.lib"));
    doc.set("compilerOptions.module", "nodenext").unwrap();
    doc.remove("compilerOptions.skipLibCheck").unwrap();
    doc.set("compilerOptions.outDir", "dist").unwrap();
    assert_eq!(
        doc.to_string(),
        r#"{
  // Visit https://aka.ms/tsconfig to read more about this file.
  "compilerOptions": {
    /* Language and Environment */
    "target": "es2022",                  /* Set the JavaScript language version. */
    // "lib": [],                        /* Library files to include. */
    "module": "nodenext",                /* Specify what module code is generated. */
    "strict": true,                      /* Enable all strict type-checking options. */
    "outDir": "dist",
  },
}
"#
    );
}

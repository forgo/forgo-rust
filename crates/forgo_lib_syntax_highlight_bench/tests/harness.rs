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

/// The text inside some HTML: tags taken out, entities read.
fn text_of(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i + rest[i..].find('>').expect("a tag's end") + 1..];
    }
    out.push_str(rest);
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&")
}

/// Every editing session paints exactly its text, before and after
/// keystrokes, whole and a screen at a time.
#[test]
fn editing_sessions_paint_their_text() {
    use forgo_lib_syntax_highlight_bench::editing::{Keys, open, screen};
    use forgo_lib_syntax_highlight_bench::measure::head;
    for (input, language, _) in INPUTS {
        let Ok(text) = input_text(input) else {
            continue;
        };
        let text = head(&text);
        for c in CONTENDERS {
            let Some(mut s) = open(c.name, language, text) else {
                continue;
            };
            let all = |s: &mut dyn forgo_lib_syntax_highlight_bench::editing::Session| {
                let n = s.line_count();
                text_of(&s.paint(0..n))
            };
            assert_eq!(all(&mut *s), text, "{} on {input}", c.name);
            let mut now = text.to_string();
            let mut keys = Keys::new();
            for _ in 0..20 {
                let (line, column) = keys.place(&*s);
                let lines = screen(line, s.line_count());
                s.type_at(line, column, "x");
                let at: usize = now.split_inclusive('\n').take(line).map(str::len).sum();
                now.insert(at + column, 'x');
                let painted = text_of(&s.paint(lines.clone()));
                let expected: String = now
                    .split_inclusive('\n')
                    .skip(lines.start)
                    .take(lines.len())
                    .collect();
                assert_eq!(painted, expected, "{} on {input}", c.name);
                s.finish();
            }
            assert_eq!(all(&mut *s), now, "{} on {input}", c.name);
        }
    }
}

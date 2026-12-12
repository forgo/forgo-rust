//! Filter a JSON Lines log: parse it whole (on every core), or stream it
//! line by line; copy the matching lines through unchanged, and report
//! bad lines by number.
//!
//! ```sh
//! cargo run -p forgo_lib_json --example filter_logs
//! ```

use forgo_lib_json::{Item, Lines, ParseOptions};
use std::io::Write as _;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A log as an app writes it: one JSON object per line.
    let mut log = String::new();
    for i in 0..10_000 {
        let level = if i % 1000 == 999 { "error" } else { "info" };
        let entry = Item::object([
            (
                "ts",
                Item::from(format!("2026-12-12T10:{:02}:{:02}Z", i / 60 % 60, i % 60)),
            ),
            ("level", level.into()),
            ("msg", format!("request {i}").into()),
            ("ms", (i % 250).into()),
        ]);
        // Compact JSON is one line.
        log.push_str(&entry.to_string());
        log.push('\n');
    }

    // Whole, on every core: the values are read in place.
    let lines = Lines::parse_with(&log, &ParseOptions::default().with_threads(0))?;
    assert_eq!(lines.len(), 10_000);
    let mut errors = Vec::new();
    for (i, entry) in lines.iter().enumerate() {
        if entry.get("level").and_then(|v| v.as_str()) == Some("error") {
            // The line as written.
            writeln!(errors, "{}", lines.text(i).unwrap())?;
        }
    }
    let errors = String::from_utf8(errors)?;
    print!("{errors}");
    assert_eq!(errors.lines().count(), 10);

    // Line by line, for logs too large to hold: a bad line is an error
    // with its line number, and reading goes on.
    let damaged = log.replacen("\"ms\":17}", "\"ms\":17", 1);
    let mut slow = 0;
    let mut bad = Vec::new();
    for line in Lines::reader(damaged.as_bytes()) {
        match line {
            Ok(entry) => {
                if entry.get_as::<u32>("ms")? > 200 {
                    slow += 1;
                }
            }
            Err(e) => bad.push(e.to_string()),
        }
    }
    println!("{slow} slow requests; bad lines: {bad:?}");
    assert_eq!(slow, 10_000 / 250 * 49);
    assert_eq!(
        bad,
        [
            "expected `,` or `}`, found the end of the line (the object at column 1 isn't closed) at line 18, column 71"
        ]
    );
    Ok(())
}

//! Number formats for the reports.

/// A whole number with thousands separators.
pub fn int(n: f64) -> String {
    let s = format!("{:.0}", n.abs());
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0.0 { format!("-{out}") } else { out }
}

/// Three significant digits, with separators from 1,000 up.
pub fn sig(x: f64) -> String {
    if !x.is_finite() {
        return "—".into();
    }
    let a = x.abs();
    if a >= 100.0 {
        int(x)
    } else if a >= 10.0 {
        format!("{x:.1}")
    } else if a >= 1.0 {
        format!("{x:.2}")
    } else {
        format!("{x:.3}")
    }
}

/// A byte count: B, KB, MB (decimal units).
pub fn bytes(n: f64) -> String {
    if n >= 1e6 {
        format!("{:.2} MB", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.1} KB", n / 1e3)
    } else {
        format!("{n:.0} B")
    }
}

/// Seconds as µs.
pub fn micros(secs: f64) -> String {
    sig(secs * 1e6)
}

/// Seconds, as "12.3 s".
pub fn seconds(secs: f64) -> String {
    format!("{} s", sig(secs))
}

//! Apple's XML property lists, as old TextMate grammars (`.tmLanguage`) are
//! written: just enough XML for them (elements, entities, comments, CDATA).

/// A property list value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PValue {
    Dict(Vec<(String, PValue)>),
    Array(Vec<PValue>),
    String(String),
    Integer(i64),
    Real(f64),
    Bool(bool),
}

impl PValue {
    /// The value as JSON.
    pub(crate) fn write_json(&self, out: &mut String) {
        match self {
            PValue::Dict(d) => {
                out.push('{');
                for (i, (k, v)) in d.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    json_string(k, out);
                    out.push(':');
                    v.write_json(out);
                }
                out.push('}');
            }
            PValue::Array(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write_json(out);
                }
                out.push(']');
            }
            PValue::String(s) => json_string(s, out),
            PValue::Integer(n) => out.push_str(&n.to_string()),
            PValue::Real(f) if f.is_finite() => out.push_str(&f.to_string()),
            PValue::Real(_) => out.push_str("null"),
            PValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        }
    }
}

fn json_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Parses a property list document.
pub(crate) fn parse(text: &str) -> Result<PValue, String> {
    let mut p = Parser { s: text, pos: 0 };
    p.skip_misc()?;
    match p.tag()? {
        Some(Tag::Open(name)) if name == "plist" => {}
        Some(t) => return Err(format!("expected <plist>, found {t:?}")),
        None => return Err("no <plist>".into()),
    }
    p.skip_misc()?;
    let value = p.value()?;
    Ok(value)
}

#[derive(Debug, PartialEq)]
enum Tag {
    Open(String),
    Close(String),
    Empty(String),
}

struct Parser<'a> {
    s: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.pos..]
    }

    /// Skips white space, comments, `<?...?>` and `<!DOCTYPE ...>`.
    fn skip_misc(&mut self) -> Result<(), String> {
        loop {
            let t = self.rest().trim_start();
            self.pos = self.s.len() - t.len();
            if t.starts_with("<!--") {
                let end = t.find("-->").ok_or("unclosed comment")?;
                self.pos += end + 3;
            } else if t.starts_with("<?") {
                let end = t.find("?>").ok_or("unclosed <?")?;
                self.pos += end + 2;
            } else if t.starts_with("<!DOCTYPE") || t.starts_with("<!doctype") {
                let end = t.find('>').ok_or("unclosed <!DOCTYPE")?;
                self.pos += end + 1;
            } else {
                return Ok(());
            }
        }
    }

    /// The next tag, after any white space and comments.
    fn tag(&mut self) -> Result<Option<Tag>, String> {
        self.skip_misc()?;
        let t = self.rest();
        if t.is_empty() {
            return Ok(None);
        }
        if !t.starts_with('<') {
            return Err(format!("expected a tag at {}", self.pos));
        }
        let end = t.find('>').ok_or("unclosed tag")?;
        let inner = &t[1..end];
        self.pos += end + 1;
        if let Some(name) = inner.strip_prefix('/') {
            return Ok(Some(Tag::Close(name.trim().to_string())));
        }
        let (inner, empty) = match inner.strip_suffix('/') {
            Some(i) => (i, true),
            None => (inner, false),
        };
        let name = inner.split_whitespace().next().unwrap_or("").to_string();
        Ok(Some(if empty {
            Tag::Empty(name)
        } else {
            Tag::Open(name)
        }))
    }

    /// Text up to `</name>`, entities decoded.
    fn text(&mut self, name: &str) -> Result<String, String> {
        let close = format!("</{name}>");
        let mut out = String::new();
        loop {
            let t = self.rest();
            if let Some(after) = t.strip_prefix("<![CDATA[") {
                let end = after.find("]]>").ok_or("unclosed CDATA")?;
                out.push_str(&after[..end]);
                self.pos += 9 + end + 3;
                continue;
            }
            if t.starts_with(&close) {
                self.pos += close.len();
                return Ok(out);
            }
            if t.starts_with("<!--") {
                let end = t.find("-->").ok_or("unclosed comment")?;
                self.pos += end + 3;
                continue;
            }
            let Some(c) = t.chars().next() else {
                return Err(format!("unclosed <{name}>"));
            };
            if c == '<' {
                return Err(format!("unexpected tag in <{name}>"));
            }
            if c == '&' {
                let end = t.find(';').ok_or("unclosed entity")?;
                let entity = &t[1..end];
                let decoded = match entity {
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "amp" => Some('&'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    e if e.starts_with("#x") || e.starts_with("#X") => {
                        u32::from_str_radix(&e[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                    }
                    e if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
                    _ => None,
                };
                let ch = decoded.ok_or_else(|| format!("unknown entity &{entity};"))?;
                out.push(ch);
                self.pos += end + 1;
                continue;
            }
            out.push(c);
            self.pos += c.len_utf8();
        }
    }

    fn value(&mut self) -> Result<PValue, String> {
        match self.tag()? {
            Some(tag) => self.value_from(tag),
            None => Err("expected a value".into()),
        }
    }

    fn value_from(&mut self, tag: Tag) -> Result<PValue, String> {
        match tag {
            Tag::Empty(n) if n == "true" => Ok(PValue::Bool(true)),
            Tag::Empty(n) if n == "false" => Ok(PValue::Bool(false)),
            Tag::Empty(n) if n == "dict" => Ok(PValue::Dict(Vec::new())),
            Tag::Empty(n) if n == "array" => Ok(PValue::Array(Vec::new())),
            Tag::Empty(n) if n == "string" => Ok(PValue::String(String::new())),
            Tag::Open(n) if n == "dict" => {
                let mut d = Vec::new();
                loop {
                    match self.tag()? {
                        Some(Tag::Close(c)) if c == "dict" => return Ok(PValue::Dict(d)),
                        Some(Tag::Open(k)) if k == "key" => {
                            let key = self.text("key")?;
                            let v = self.value()?;
                            d.push((key, v));
                        }
                        Some(Tag::Empty(k)) if k == "key" => {
                            let v = self.value()?;
                            d.push((String::new(), v));
                        }
                        other => return Err(format!("expected <key> in <dict>, found {other:?}")),
                    }
                }
            }
            Tag::Open(n) if n == "array" => {
                let mut a = Vec::new();
                loop {
                    match self.tag()? {
                        Some(Tag::Close(c)) if c == "array" => return Ok(PValue::Array(a)),
                        Some(t) => a.push(self.value_from(t)?),
                        None => return Err("unclosed <array>".into()),
                    }
                }
            }
            Tag::Open(n) if n == "string" || n == "date" || n == "data" => {
                Ok(PValue::String(self.text(&n)?))
            }
            Tag::Open(n) if n == "integer" => {
                let t = self.text("integer")?;
                t.trim()
                    .parse()
                    .map(PValue::Integer)
                    .map_err(|_| format!("bad integer {t}"))
            }
            Tag::Open(n) if n == "real" => {
                let t = self.text("real")?;
                t.trim()
                    .parse()
                    .map(PValue::Real)
                    .map_err(|_| format!("bad real {t}"))
            }
            other => Err(format!("unexpected {other:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist() {
        let v = parse(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <!-- a comment -->
  <key>scopeName</key><string>source.x</string>
  <key>patterns</key>
  <array><dict><key>match</key><string>a&lt;b&amp;&#x41;</string></dict></array>
  <key>n</key><integer>3</integer>
  <key>t</key><true/>
</dict>
</plist>"#,
        )
        .unwrap();
        let mut json = String::new();
        v.write_json(&mut json);
        assert_eq!(
            json,
            r#"{"scopeName":"source.x","patterns":[{"match":"a<b&A"}],"n":3,"t":true}"#
        );
    }
}

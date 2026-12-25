//! Reading a secret (a key, a token) from standard input, never from a
//! terminal: typed secrets end up in shell history and over shoulders, so
//! they are piped in instead (`prog decrypt < key.txt`).

use std::fmt;
use std::io::{IsTerminal, Read};

/// The most a secret can be: anything larger is a mistake, not a key.
pub const MAX: usize = 64 * 1024;

/// A secret's bytes, overwritten with zeros when dropped (as far as the
/// compiler allows without `unsafe`), and never printed.
pub struct Secret(Vec<u8>);

impl Secret {
    /// The bytes.
    pub fn expose(&self) -> &[u8] {
        &self.0
    }

    /// The bytes as text.
    pub fn as_str(&self) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(&self.0)
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.fill(0);
        std::hint::black_box(&self.0);
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Reads `what` (`the key`) from `input`, refusing a terminal: one line,
/// its line break taken off, not empty, at most [`MAX`] bytes.
pub fn read(mut input: impl Read, is_terminal: bool, what: &str) -> Result<Secret, String> {
    if is_terminal {
        return Err(format!(
            "{what} is read from standard input, not typed: pipe it in or redirect a file (< file)"
        ));
    }
    let mut buf = Vec::new();
    input
        .by_ref()
        .take(MAX as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("reading {what}: {e}"))?;
    if buf.len() > MAX {
        buf.fill(0);
        return Err(format!(
            "{what} is over {MAX} bytes: is that the right input?"
        ));
    }
    let secret = Secret(buf);
    let mut end = secret.0.len();
    if secret.0[..end].ends_with(b"\n") {
        end -= 1;
        if secret.0[..end].ends_with(b"\r") {
            end -= 1;
        }
    }
    if end == 0 {
        return Err(format!("{what} is empty"));
    }
    let mut v = secret.0.clone();
    v.truncate(end);
    Ok(Secret(v))
}

/// Reads `what` from standard input (see [`read`]).
pub fn from_stdin(what: &str) -> Result<Secret, String> {
    let stdin = std::io::stdin();
    let tty = stdin.is_terminal();
    read(stdin.lock(), tty, what)
}

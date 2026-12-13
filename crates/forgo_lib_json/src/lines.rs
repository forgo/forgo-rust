//! [`Lines`]: JSON Lines (JSONL, also called NDJSON), one JSON value per
//! line, parsed on several threads or read line by line.

use crate::Document;
use crate::doc::{MAX_LEN, Value};
use crate::error::{Error, ErrorKind, Result};
use crate::parse::{ParseOptions, parse_lines, utf8};
use std::fmt;
use std::io::BufRead;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Texts shorter than this are parsed on one thread (by default).
pub(crate) const PARALLEL_FROM: usize = 256 * 1024;

/// How many pieces per thread: a few, so threads that finish early take
/// more.
const PIECES_PER_THREAD: usize = 4;

/// A JSON Lines text (JSONL, NDJSON): one JSON value on each line, as
/// logs, exports and data sets write them.
///
/// Each line holds one value, written on that line; blank lines are
/// skipped, a line may end with `\r\n`, and the last line break is
/// optional. The values are read in place, as [`Value`]s, and large texts
/// parse on several threads ([`ParseOptions::with_threads`]). For files
/// too large to hold, [`Lines::reader`] reads one line at a time.
///
/// ```
/// use forgo_lib_json::Lines;
///
/// let lines = Lines::parse(r#"{"level": "info", "msg": "started", "ms": 3}
/// {"level": "warn", "msg": "slow request", "ms": 812}
/// {"level": "info", "msg": "done", "ms": 4}
/// "#)?;
/// assert_eq!(lines.len(), 3);
/// let slow: Vec<&str> = lines
///     .iter()
///     .filter(|line| line.get("ms").and_then(|v| v.as_u64()) > Some(100))
///     .filter_map(|line| line.get("msg").and_then(|v| v.as_str()))
///     .collect();
/// assert_eq!(slow, ["slow request"]);
///
/// // Errors say which line.
/// let err = Lines::parse("{\"a\": 1}\n{\"a\": 2\n{\"a\": 3}\n").unwrap_err();
/// assert_eq!(err.line(), Some(2));
/// # Ok::<(), forgo_lib_json::Error>(())
/// ```
///
/// To write JSON Lines, write each value or [`Item`](crate::Item) with
/// `to_string()` and a line break: compact JSON is always one line.
#[derive(Clone)]
pub struct Lines {
    text: Arc<str>,
    /// The parsed pieces of the text, in order.
    parts: Vec<Part>,
    /// How many values the parts before each one hold.
    before: Vec<usize>,
    len: usize,
    file: Option<Arc<Path>>,
}

/// A piece of the text, parsed on its own: one arena for all its lines.
#[derive(Clone)]
struct Part {
    doc: Document,
    roots: Vec<u32>,
    /// Where each value's line is (without its line break).
    ranges: Vec<(u32, u32)>,
}

impl Lines {
    /// Parse a JSON Lines text.
    ///
    /// # Errors
    ///
    /// When a line isn't one JSON value: the [`Error`] says what is wrong
    /// and where (its line and column).
    pub fn parse(text: &str) -> Result<Lines> {
        Lines::parse_with(text, &ParseOptions::default())
    }

    /// Parse with options: on several threads ([`ParseOptions::with_threads`]),
    /// each line as JSONC, the nesting limit.
    ///
    /// # Errors
    ///
    /// As [`Lines::parse`]. On several threads, the error is the one a
    /// parse on one thread gives: the first line that is wrong.
    pub fn parse_with(text: &str, options: &ParseOptions) -> Result<Lines> {
        if text.len() >= MAX_LEN {
            return Err(Error::at(
                text,
                0,
                ErrorKind::TooLarge,
                "a JSON Lines text must be smaller than 2 GiB (read larger ones with `Lines::reader`)",
            ));
        }
        let shared: Arc<str> = Arc::from(text);
        let text: &str = &shared;
        let threads = match options.threads {
            0 => std::thread::available_parallelism().map_or(1, usize::from),
            n => n,
        };
        let cuts = if threads > 1 && text.len() >= options.parallel_from {
            cuts(text.as_bytes(), threads * PIECES_PER_THREAD)
        } else {
            Vec::new()
        };
        let starts: Vec<usize> = std::iter::once(0).chain(cuts.iter().copied()).collect();
        let ends: Vec<usize> = cuts
            .iter()
            .copied()
            .chain(std::iter::once(text.len()))
            .collect();
        let piece = |i: usize| {
            parse_lines(text, &shared, (starts[i], ends[i]), i == 0, options)
                .map(|(doc, roots, ranges)| Part { doc, roots, ranges })
        };
        let parts: Vec<Result<Part>> = if starts.len() == 1 {
            vec![piece(0)]
        } else {
            let next = AtomicUsize::new(0);
            let mut done: Vec<(usize, Result<Part>)> = std::thread::scope(|s| {
                let workers: Vec<_> = (0..threads.min(starts.len()))
                    .map(|_| {
                        s.spawn(|| {
                            let mut done = Vec::new();
                            loop {
                                let i = next.fetch_add(1, Ordering::Relaxed);
                                if i >= starts.len() {
                                    return done;
                                }
                                done.push((i, piece(i)));
                            }
                        })
                    })
                    .collect();
                workers
                    .into_iter()
                    .flat_map(|w| w.join().expect("a parsing thread panicked"))
                    .collect()
            });
            done.sort_by_key(|(i, _)| *i);
            done.into_iter().map(|(_, p)| p).collect()
        };
        // The first piece that fails holds the first line that does: the
        // error one thread gives.
        let parts = parts.into_iter().collect::<Result<Vec<Part>>>()?;
        let mut before = Vec::with_capacity(parts.len());
        let mut len = 0;
        for p in &parts {
            before.push(len);
            len += p.roots.len();
        }
        Ok(Lines {
            text: shared.clone(),
            parts,
            before,
            len,
            file: None,
        })
    }

    /// Parse bytes: UTF-8, with or without a byte order mark.
    ///
    /// # Errors
    ///
    /// As [`Lines::parse`], and [`ErrorKind::Encoding`] for bytes that
    /// aren't UTF-8.
    pub fn from_slice(bytes: &[u8]) -> Result<Lines> {
        Lines::from_slice_with(bytes, &ParseOptions::default())
    }

    /// Parse bytes with options.
    ///
    /// # Errors
    ///
    /// As [`Lines::from_slice`].
    pub fn from_slice_with(bytes: &[u8], options: &ParseOptions) -> Result<Lines> {
        Lines::parse_with(utf8(bytes)?, options)
    }

    /// Read and parse a file. Errors, then and later, name it.
    ///
    /// ```no_run
    /// use forgo_lib_json::{Lines, ParseOptions};
    ///
    /// let events = Lines::read_with("events.jsonl", &ParseOptions::default().with_threads(0))?;
    /// println!("{} events", events.len());
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Io`] when the file can't be read, and as
    /// [`Lines::from_slice`]; with the file.
    pub fn read(path: impl AsRef<Path>) -> Result<Lines> {
        Lines::read_with(path, &ParseOptions::default())
    }

    /// Read and parse a file with options.
    ///
    /// # Errors
    ///
    /// As [`Lines::read`].
    pub fn read_with(path: impl AsRef<Path>, options: &ParseOptions) -> Result<Lines> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|e| Error::from(e).with_file(path))?;
        let mut lines = Lines::from_slice_with(&bytes, options).map_err(|e| e.with_file(path))?;
        let file: Arc<Path> = Arc::from(path);
        for p in &mut lines.parts {
            p.doc.file = Some(file.clone());
        }
        lines.file = Some(file);
        Ok(lines)
    }

    /// Read values from `reader` one line at a time, without holding the
    /// whole text: each line that holds a value is parsed into its own
    /// [`Document`], whose errors say the line and column in the whole
    /// text. For files of any size, and for streams.
    ///
    /// ```
    /// use forgo_lib_json::Lines;
    ///
    /// let log = "{\"n\": 1}\n{\"n\": 2}\nnot json\n{\"n\": 4}\n";
    /// let mut total = 0;
    /// let mut bad = Vec::new();
    /// for line in Lines::reader(log.as_bytes()) {
    ///     match line {
    ///         Ok(doc) => total += doc.get_as::<u64>("n")?,
    ///         Err(e) => bad.push(e.line()),
    ///     }
    /// }
    /// assert_eq!((total, bad), (7, vec![Some(3)]));
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    pub fn reader<R: BufRead>(reader: R) -> LineReader<R> {
        Lines::reader_with(reader, &ParseOptions::default())
    }

    /// [`Lines::reader`] with options (each line as JSONC, the nesting
    /// limit).
    pub fn reader_with<R: BufRead>(reader: R, options: &ParseOptions) -> LineReader<R> {
        LineReader {
            reader,
            buf: Vec::new(),
            lines: 0,
            bytes: 0,
            options: *options,
            done: false,
        }
    }

    /// How many values (lines that hold one).
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether there are none.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The part holding value `i`, and its index there.
    #[inline]
    fn locate(&self, i: usize) -> Option<(&Part, usize)> {
        if i >= self.len {
            return None;
        }
        let p = self.before.partition_point(|&b| b <= i) - 1;
        Some((&self.parts[p], i - self.before[p]))
    }

    /// Value `i` (the `i`th line that holds one).
    #[inline]
    pub fn get(&self, i: usize) -> Option<Value<'_>> {
        self.locate(i).map(|(p, j)| p.doc.value(p.roots[j]))
    }

    /// The line of value `i`, as written (without its line break): to
    /// copy lines through unchanged.
    ///
    /// ```
    /// use forgo_lib_json::Lines;
    ///
    /// let lines = Lines::parse("{\"id\": 1, \"keep\": true}\r\n{\"id\": 2}\n")?;
    /// assert_eq!(lines.text(0), Some(r#"{"id": 1, "keep": true}"#));
    /// # Ok::<(), forgo_lib_json::Error>(())
    /// ```
    pub fn text(&self, i: usize) -> Option<&str> {
        self.locate(i).map(|(p, j)| {
            let (s, e) = p.ranges[j];
            &self.text[s as usize..e as usize]
        })
    }

    /// The values, in order. (`for value in &lines` does the same.)
    #[inline]
    pub fn iter(&self) -> LinesIter<'_> {
        LinesIter {
            lines: self,
            front: 0,
            back: self.len,
        }
    }

    /// The text, as parsed.
    #[inline]
    pub fn source(&self) -> &str {
        &self.text
    }

    /// The file the text was read from ([`Lines::read`]).
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }
}

/// Where to cut `b` into about `pieces` pieces: after line breaks, the
/// first at or after each even target.
fn cuts(b: &[u8], pieces: usize) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for k in 1..pieces {
        let target = (b.len() * k / pieces).max(out.last().copied().unwrap_or(0));
        match b[target..].iter().position(|&c| c == b'\n') {
            Some(at) if target + at + 1 < b.len() => {
                if out.last() != Some(&(target + at + 1)) {
                    out.push(target + at + 1);
                }
            }
            _ => break,
        }
    }
    out
}

impl PartialEq for Lines {
    /// Equal values, in order (see [`Value`]'s `==`).
    fn eq(&self, other: &Lines) -> bool {
        self.len == other.len && self.iter().zip(other.iter()).all(|(a, b)| a == b)
    }
}

impl fmt::Debug for Lines {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl fmt::Display for Lines {
    /// The text, as parsed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::str::FromStr for Lines {
    type Err = Error;

    /// [`Lines::parse`].
    fn from_str(text: &str) -> Result<Lines> {
        Lines::parse(text)
    }
}

impl<'a> IntoIterator for &'a Lines {
    type Item = Value<'a>;
    type IntoIter = LinesIter<'a>;

    fn into_iter(self) -> LinesIter<'a> {
        self.iter()
    }
}

/// The values of [`Lines`].
#[derive(Clone)]
pub struct LinesIter<'a> {
    lines: &'a Lines,
    front: usize,
    back: usize,
}

impl<'a> Iterator for LinesIter<'a> {
    type Item = Value<'a>;

    #[inline]
    fn next(&mut self) -> Option<Value<'a>> {
        if self.front == self.back {
            return None;
        }
        self.front += 1;
        self.lines.get(self.front - 1)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.back - self.front;
        (n, Some(n))
    }
}

impl DoubleEndedIterator for LinesIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front == self.back {
            return None;
        }
        self.back -= 1;
        self.lines.get(self.back)
    }
}

impl ExactSizeIterator for LinesIter<'_> {}

/// Values read one line at a time: see [`Lines::reader`]. Each item is
/// the document of a line that holds a value (its text is the line, with
/// its line break), or the error in a line (reading goes on after it), or
/// an I/O error (reading stops).
#[derive(Debug)]
pub struct LineReader<R> {
    reader: R,
    buf: Vec<u8>,
    /// The lines and bytes read so far.
    lines: usize,
    bytes: usize,
    options: ParseOptions,
    done: bool,
}

impl<R> LineReader<R> {
    /// How many lines have been read so far (blank ones included).
    pub fn line_count(&self) -> usize {
        self.lines
    }

    /// The reader.
    pub fn into_inner(self) -> R {
        self.reader
    }
}

impl<R: BufRead> Iterator for LineReader<R> {
    type Item = Result<Document>;

    fn next(&mut self) -> Option<Result<Document>> {
        while !self.done {
            self.buf.clear();
            let n = match self.reader.read_until(b'\n', &mut self.buf) {
                Ok(0) => {
                    self.done = true;
                    return None;
                }
                Ok(n) => n,
                Err(e) => {
                    self.done = true;
                    return Some(Err(e.into()));
                }
            };
            let base = (self.lines, self.bytes, 0);
            self.lines += 1;
            self.bytes += n;
            // With its line break, as a parse of the whole text sees it.
            let parsed = utf8(&self.buf).and_then(|text| {
                let shared: Arc<str> = Arc::from(text);
                parse_lines(text, &shared, (0, text.len()), base.0 == 0, &self.options)
            });
            match parsed {
                // A blank line (or only a comment).
                Ok((_, roots, _)) if roots.is_empty() => continue,
                Ok((mut doc, roots, _)) => {
                    doc.root = roots[0];
                    doc.base = base;
                    return Some(Ok(doc));
                }
                Err(e) => return Some(Err(e.shifted(base))),
            }
        }
        None
    }
}

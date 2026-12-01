//! Parsing a large stream's documents on several threads.
//!
//! A line that starts with `---` followed by a space, a tab, a line break
//! or the end can't be inside any node (YAML 1.2.2 §9.1.4, the forbidden
//! content): it starts a document, or the text is invalid. So a stream can
//! be cut before such lines and its pieces parsed at the same time, each
//! on its own. A cut is skipped where the line above (past blank lines) is
//! a comment or a directive, whose document could depend on where the cut
//! is, or holds a lone carriage return; a skipped cut only costs speed.
//!
//! The pieces' documents are then the stream's: they share its text, and
//! their positions are moved to where the piece starts. If any piece fails,
//! the whole stream is parsed again on one thread, so errors are exactly
//! those of a sequential parse.

use crate::ParseOptions;
use crate::ast::{Document, Elem, MapKey, Node};
use crate::compose::{Piece, compose_in, compose_stream_with};
use crate::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Streams shorter than this are parsed on one thread (by default).
pub(crate) const PARALLEL_FROM: usize = 256 * 1024;

/// How many pieces per thread: a few, so threads that finish early take
/// more.
const PIECES_PER_THREAD: usize = 4;

/// Every document of `text`, on up to `options.threads` threads.
pub(crate) fn parse(text: &str, options: &ParseOptions) -> Result<Vec<Document>, Error> {
    let threads = match options.threads {
        0 => std::thread::available_parallelism().map_or(1, usize::from),
        n => n,
    };
    if threads <= 1 || text.len() < options.parallel_from {
        return compose_stream_with(text, options);
    }
    let cuts = cuts(text.as_bytes(), threads * PIECES_PER_THREAD);
    if cuts.is_empty() {
        return compose_stream_with(text, options);
    }
    let starts: Vec<usize> = std::iter::once(0).chain(cuts.iter().copied()).collect();
    let ends: Vec<usize> = cuts
        .iter()
        .copied()
        .chain(std::iter::once(text.len()))
        .collect();
    let source: Arc<str> = Arc::from(text);
    let text: &str = &source;
    let saw_cr = text.contains('\r');
    let next = AtomicUsize::new(0);
    let piece = |i: usize| {
        let (start, end) = (starts[i], ends[i]);
        let first = i == 0;
        let leading_blank = first
            && text
                .trim_start_matches('\u{FEFF}')
                .starts_with(['\n', '\r']);
        // The piece's strings share the stream's text through an `Arc` of
        // their own: one count touched by every thread would stall them.
        let docs = compose_in(
            &text[start..end],
            &Arc::new(crate::text::Source(source.clone())),
            options,
            Piece {
                source: Some(source.clone()),
                base: start,
                saw_cr,
                leading_blank,
            },
        );
        docs.map(|mut docs| {
            for d in &mut docs {
                shift(d, start);
            }
            // A document runs to the next document's marker, which starts
            // the next piece (alone, it would end where its parse ended).
            if end < text.len()
                && let Some(last) = docs.last_mut()
            {
                last.origin.range.1 = end;
            }
            docs
        })
    };
    let mut results: Vec<(usize, Result<Vec<Document>, Error>)> = std::thread::scope(|s| {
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
    results.sort_by_key(|(i, _)| *i);
    let mut docs = Vec::new();
    for (_, r) in results {
        match r {
            Ok(d) => docs.extend(d),
            // The same error a sequential parse gives.
            Err(_) => return compose_stream_with(text, options),
        }
    }
    Ok(docs)
}

/// Where the text can be cut: before `---` lines that can only start a
/// document, the first at or after each of `pieces - 1` even targets.
fn cuts(b: &[u8], pieces: usize) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for k in 1..pieces {
        let target = b.len() * k / pieces;
        if out.last().is_some_and(|&last| last >= target) {
            continue;
        }
        if let Some(at) = marker_from(b, target) {
            if out.last() != Some(&at) {
                out.push(at);
            }
        } else {
            break;
        }
    }
    out
}

/// Whether the line at `at` starts with a document marker that can only
/// start a document (`---` and then a space, a tab, a line break or the
/// end), and the text can be cut before it: what comes before can't
/// change how what comes after reads.
pub(crate) fn cut_before(b: &[u8], at: usize) -> bool {
    b[at..].starts_with(b"---")
        && matches!(b.get(at + 3), None | Some(b' ' | b'\t' | b'\n' | b'\r'))
        && cuttable(b, at)
}

/// The first line at or after `from` that starts with a document marker
/// the text can be cut before.
fn marker_from(b: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    if i > 0 && b[i - 1] != b'\n' {
        i += b[i..].iter().position(|&c| c == b'\n')? + 1;
    }
    while i < b.len() {
        if cut_before(b, i) {
            return Some(i);
        }
        i += b[i..].iter().position(|&c| c == b'\n')? + 1;
    }
    None
}

/// Whether the text can be cut before the line at `at`: the line above it,
/// past blank lines, holds content that isn't a comment, a directive or a
/// document end (`...`, after which the lines up to the marker would
/// belong to the next document), and no lone carriage return is in
/// between.
pub(crate) fn cuttable(b: &[u8], at: usize) -> bool {
    let mut end = at;
    loop {
        // Nothing above: nothing to cut.
        if end == 0 {
            return false;
        }
        let nl = end - 1;
        if b[nl] != b'\n' {
            return false;
        }
        let start = b[..nl]
            .iter()
            .rposition(|&c| c == b'\n')
            .map_or(0, |p| p + 1);
        let line = &b[start..nl];
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.contains(&b'\r') || line.starts_with("\u{FEFF}".as_bytes()) {
            return false;
        }
        let content = line
            .iter()
            .position(|&c| c != b' ' && c != b'\t')
            .map(|p| &line[p..]);
        match content {
            None => end = start,
            Some(c) => {
                let end_marker =
                    line.starts_with(b"...") && matches!(line.get(3), None | Some(b' ' | b'\t'));
                return c[0] != b'#' && line[0] != b'%' && !end_marker;
            }
        }
    }
}

/// Move a piece's document to where the piece starts in the stream:
/// every node's span, by `base` bytes.
fn shift(doc: &mut Document, base: usize) {
    if base == 0 {
        return;
    }
    let Ok(base) = u32::try_from(base) else {
        return;
    };
    let mut work: Vec<&mut Elem> = vec![&mut doc.root];
    while let Some(e) = work.pop() {
        e.meta.span.shift(base);
        match &mut e.node {
            Node::Seq(items) => work.extend(items.iter_mut()),
            Node::Map(entries) => {
                for (k, v) in entries.iter_mut() {
                    if let MapKey::Complex(ke) = k {
                        work.push(ke);
                    }
                    work.push(v);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_are_before_markers_that_only_start_documents() {
        let text = "a: 1\n---\nb: 2\n# c\n---\nc: |\n  ---x\n---\n\n--- d\n%YAML 1.2\n---\ne\n";
        let b = text.as_bytes();
        let at = |s: &str| text.find(s).unwrap();
        assert_eq!(marker_from(b, 0), Some(at("---\nb")));
        // After a comment, a directive or text: skipped.
        assert_eq!(
            marker_from(b, at("b: 2")),
            Some(text.find("---\n\n--- d").unwrap())
        );
        assert!(cuttable(b, at("--- d")), "past a blank line");
        assert!(
            !cuttable(b, text.rfind("---\ne").unwrap()),
            "after a directive"
        );
        assert!(!cuttable(b, 0));
        assert!(marker_from("a: 1\n---x\n".as_bytes(), 0).is_none());
        assert_eq!(marker_from("a\r\n---\r\nb\r\n".as_bytes(), 0), Some(3));
        assert!(
            marker_from("a\r---\nb\n".as_bytes(), 0).is_none(),
            "a lone CR"
        );
    }
}

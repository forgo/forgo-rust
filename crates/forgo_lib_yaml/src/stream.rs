//! [`Stream`]: every document of a YAML text, read and written together.

use crate::ParseOptions;
use crate::ast::Document;
use crate::error::{Error, ErrorKind, Result};
use std::fmt;
use std::path::Path;
use std::sync::Arc;

/// Every document of a YAML text (documents separated by `---`), read and
/// written together: editing one document and writing the stream back
/// keeps the others byte for byte.
///
/// A `Stream` is a slice of [`Document`]s (it dereferences to one:
/// `stream[0]`, `stream.len()`, `stream.iter_mut()`), with methods to add
/// and remove documents.
///
/// ```
/// use forgo_lib_yaml::Stream;
///
/// let mut stream = Stream::parse("\
/// ## web
/// kind: Deployment
/// spec:
///   replicas: 2
/// ---
/// ## db
/// kind: Service
/// ")?;
/// assert_eq!(stream.len(), 2);
/// stream[0].set("spec.replicas", 3)?;
/// assert_eq!(stream.to_string(), "\
/// ## web
/// kind: Deployment
/// spec:
///   replicas: 3
/// ---
/// ## db
/// kind: Service
/// ");
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
#[derive(Clone, Debug, Default)]
pub struct Stream {
    docs: Vec<Document>,
    file: Option<Arc<Path>>,
}

impl PartialEq for Stream {
    /// Equal documents (where the stream was read from doesn't matter).
    fn eq(&self, other: &Stream) -> bool {
        self.docs == other.docs
    }
}

impl Stream {
    /// An empty stream.
    pub fn new() -> Stream {
        Stream::default()
    }

    /// Parse every document of a YAML text. Text with only comments (or
    /// `...`) gives one [placeholder](Document::is_placeholder) document
    /// that keeps them; empty text gives no documents.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Syntax`] when the text isn't valid YAML (with its line and
    /// column), and [`ErrorKind::Depth`] when collections nest deeper than
    /// the limit.
    pub fn parse(text: &str) -> Result<Stream> {
        Stream::parse_with(text, &ParseOptions::default())
    }

    /// [`Stream::parse`] with options: the nesting limit, and how many
    /// threads may parse a large stream's documents
    /// ([`ParseOptions::with_threads`]).
    ///
    /// # Errors
    ///
    /// As [`Stream::parse`].
    pub fn parse_with(text: &str, options: &ParseOptions) -> Result<Stream> {
        let mut docs = crate::stream_parallel::parse(text, options)?;
        docs.shrink_to_fit();
        Ok(Stream { docs, file: None })
    }

    /// Decode bytes (UTF-8, UTF-16 or UTF-32, with or without a byte order
    /// mark) and parse every document.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Encoding`] for bytes in none of those encodings, and as
    /// [`Stream::parse`].
    pub fn from_slice(bytes: &[u8]) -> Result<Stream> {
        Stream::from_slice_with(bytes, &ParseOptions::default())
    }

    /// [`Stream::from_slice`] with options.
    ///
    /// # Errors
    ///
    /// As [`Stream::from_slice`].
    pub fn from_slice_with(bytes: &[u8], options: &ParseOptions) -> Result<Stream> {
        let text = crate::syntax::input::decode(bytes)?;
        Stream::parse_with(&text, options)
    }

    /// Read and parse a file. The stream remembers the file, and so does
    /// each document: errors name it.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Io`] when the file can't be read (with the I/O error as
    /// its source), and as [`Stream::from_slice`]; with the file.
    pub fn read(path: impl AsRef<Path>) -> Result<Stream> {
        Stream::read_with(path, &ParseOptions::default())
    }

    /// [`Stream::read`] with options.
    ///
    /// # Errors
    ///
    /// As [`Stream::read`].
    pub fn read_with(path: impl AsRef<Path>, options: &ParseOptions) -> Result<Stream> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|e| Error::from(e).with_file(path))?;
        let mut stream = Stream::from_slice_with(&bytes, options).map_err(|e| e.with_file(path))?;
        let file: Arc<Path> = Arc::from(path);
        for d in &mut stream.docs {
            d.file = Some(file.clone());
        }
        stream.file = Some(file);
        Ok(stream)
    }

    /// The file the stream was read from ([`Stream::read`]).
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Add a document at the end.
    pub fn push(&mut self, doc: Document) {
        self.docs.push(doc);
    }

    /// Add a document at `index`, moving the documents after it.
    ///
    /// # Panics
    ///
    /// When `index` is past the end.
    pub fn insert(&mut self, index: usize, doc: Document) {
        self.docs.insert(index, doc);
    }

    /// Remove the document at `index` and return it.
    ///
    /// # Panics
    ///
    /// When `index` is out of bounds.
    pub fn remove(&mut self, index: usize) -> Document {
        self.docs.remove(index)
    }

    /// Keep only the documents for which `keep` returns `true`.
    pub fn retain(&mut self, keep: impl FnMut(&Document) -> bool) {
        self.docs.retain(keep);
    }

    /// The documents, taken out of the stream.
    pub fn into_documents(self) -> Vec<Document> {
        self.docs
    }

    /// The stream as YAML, for tools that must never rewrite a whole file:
    /// parsed documents come back as their source text with only the
    /// edited parts changed, or the call fails instead of rendering them.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Unsupported`] when an edit can't keep the source layout,
    /// and [`ErrorKind::Depth`] for a tree too deep to write.
    pub fn to_string_preserving(&self) -> Result<String> {
        for d in &self.docs {
            if crate::preserve::untouched(d).is_none() {
                d.check_emit_depth()?;
            }
        }
        match crate::preserve::stream_text(&self.docs, true) {
            Ok(Some(text)) => Ok(text),
            Ok(None) => Ok(Document::render_stream(&self.docs)),
            Err(why) => Err(Error::new(ErrorKind::Unsupported, why)),
        }
    }
}

impl fmt::Display for Stream {
    /// The documents as YAML, separated by `---` (and `...` where
    /// directives need it). Parsed documents keep their source text as
    /// [`Document`]'s `Display` does.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Ok(Some(text)) = crate::preserve::stream_text(&self.docs, false) {
            return f.write_str(&text);
        }
        f.write_str(&Document::render_stream(&self.docs))
    }
}

impl std::str::FromStr for Stream {
    type Err = Error;

    /// [`Stream::parse`].
    fn from_str(text: &str) -> Result<Stream> {
        Stream::parse(text)
    }
}

impl From<Vec<Document>> for Stream {
    fn from(docs: Vec<Document>) -> Stream {
        Stream { docs, file: None }
    }
}

impl From<Document> for Stream {
    fn from(doc: Document) -> Stream {
        Stream {
            docs: vec![doc],
            file: None,
        }
    }
}

impl FromIterator<Document> for Stream {
    fn from_iter<I: IntoIterator<Item = Document>>(iter: I) -> Stream {
        Stream {
            docs: iter.into_iter().collect(),
            file: None,
        }
    }
}

impl IntoIterator for Stream {
    type Item = Document;
    type IntoIter = std::vec::IntoIter<Document>;

    fn into_iter(self) -> Self::IntoIter {
        self.docs.into_iter()
    }
}

impl<'a> IntoIterator for &'a Stream {
    type Item = &'a Document;
    type IntoIter = std::slice::Iter<'a, Document>;

    fn into_iter(self) -> Self::IntoIter {
        self.docs.iter()
    }
}

impl<'a> IntoIterator for &'a mut Stream {
    type Item = &'a mut Document;
    type IntoIter = std::slice::IterMut<'a, Document>;

    fn into_iter(self) -> Self::IntoIter {
        self.docs.iter_mut()
    }
}

impl std::ops::Deref for Stream {
    type Target = [Document];

    fn deref(&self) -> &[Document] {
        &self.docs
    }
}

impl std::ops::DerefMut for Stream {
    fn deref_mut(&mut self) -> &mut [Document] {
        &mut self.docs
    }
}

//! [`Text`]: the text of a string, number, key or alias, shared with the
//! source it was parsed from.

use std::borrow::{Borrow, Cow};
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::Arc;

/// The text parsed strings share, with its reference count on a cache
/// line of its own: making or dropping a string changes the count, and
/// another thread's data on the same line would make each change wait.
#[repr(align(128))]
pub(crate) struct Source(pub(crate) Arc<str>);

/// The text of a string, a number, a key or an alias: a `str` that is
/// cheap to clone.
///
/// Text parsed from a document is a range of the document's source, so
/// parsing copies the source once instead of once per value. Text built in
/// code, and parsed text that reads otherwise than it is written (escapes,
/// folded lines, block scalars), holds its own copy. Either way a `Text`
/// reads as a `&str` (it dereferences to one), compares, orders and hashes
/// as one, and displays as one. A `Text` keeps the source it shares alive.
///
/// ```
/// use forgo_lib_yaml::{Document, Text};
///
/// let doc = Document::parse("name: web\nport: 8080\n")?;
/// let name: Text = doc.get_as("name")?;
/// assert_eq!(name, "web");
/// assert_eq!(name.to_uppercase(), "WEB");
/// assert_eq!(Text::from("web"), name);
/// # Ok::<(), forgo_lib_yaml::Error>(())
/// ```
#[derive(Clone)]
pub struct Text(Repr);

#[derive(Clone)]
enum Repr {
    /// `len` bytes from `start` of a parsed source.
    Shared {
        buf: Arc<Source>,
        start: u32,
        len: u32,
    },
    /// A text of its own.
    Own(Arc<str>),
}

impl Text {
    /// The text, as a `&str`.
    #[inline]
    pub fn as_str(&self) -> &str {
        match &self.0 {
            Repr::Own(s) => s,
            Repr::Shared { buf, start, len } => {
                let start = *start as usize;
                buf.0.get(start..start + *len as usize).unwrap_or_default()
            }
        }
    }

    /// The text `buf[start..start + len]`, sharing `buf` (a copy past what a
    /// text can address, 4 GiB).
    #[inline]
    pub(crate) fn shared(buf: &Arc<Source>, start: usize, len: usize) -> Text {
        match (u32::try_from(start), u32::try_from(len)) {
            (Ok(start), Ok(len)) => Text(Repr::Shared {
                buf: Arc::clone(buf),
                start,
                len,
            }),
            _ => Text::from(buf.0.get(start..start + len).unwrap_or_default()),
        }
    }

    /// The text `s`, sharing `buf` when `s` lies in it (a copy otherwise).
    #[inline]
    pub(crate) fn within(buf: &Arc<Source>, s: &str) -> Text {
        let src: &str = &buf.0;
        let at = s.as_ptr().addr().wrapping_sub(src.as_ptr().addr());
        if at <= src.len() && s.len() <= src.len() - at {
            Text::shared(buf, at, s.len())
        } else if s.is_empty() {
            Text::shared(buf, 0, 0)
        } else {
            Text::from(s)
        }
    }

    /// A text of its own.
    #[inline]
    fn own(s: Arc<str>) -> Text {
        Text(Repr::Own(s))
    }
}

impl Deref for Text {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for Text {
    #[inline]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<[u8]> for Text {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self.as_str().as_bytes()
    }
}

impl Borrow<str> for Text {
    #[inline]
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl Default for Text {
    /// An empty text.
    fn default() -> Text {
        Text::from("")
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_str(), f)
    }
}

impl fmt::Debug for Text {
    /// As the `str`: `"web"`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl PartialEq for Text {
    #[inline]
    fn eq(&self, other: &Text) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Text {}

impl PartialOrd for Text {
    #[inline]
    fn partial_cmp(&self, other: &Text) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Text {
    #[inline]
    fn cmp(&self, other: &Text) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl Hash for Text {
    /// As the `str`, so maps keyed by `Text` can be looked up by `&str`.
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

macro_rules! eq_str {
    ($($t:ty),*) => {$(
        impl PartialEq<$t> for Text {
            #[inline]
            fn eq(&self, other: &$t) -> bool {
                self.as_str() == &other[..]
            }
        }

        impl PartialEq<Text> for $t {
            #[inline]
            fn eq(&self, other: &Text) -> bool {
                &self[..] == other.as_str()
            }
        }
    )*};
}

eq_str!(str, &str, String, Cow<'_, str>);

impl From<&str> for Text {
    #[inline]
    fn from(s: &str) -> Text {
        Text::own(Arc::from(s))
    }
}

impl From<&String> for Text {
    #[inline]
    fn from(s: &String) -> Text {
        Text::from(s.as_str())
    }
}

impl From<String> for Text {
    #[inline]
    fn from(s: String) -> Text {
        Text::own(Arc::from(s))
    }
}

impl From<Box<str>> for Text {
    #[inline]
    fn from(s: Box<str>) -> Text {
        Text::own(Arc::from(s))
    }
}

impl From<Arc<str>> for Text {
    /// The text, sharing the `Arc`.
    #[inline]
    fn from(s: Arc<str>) -> Text {
        Text::own(s)
    }
}

impl From<Cow<'_, str>> for Text {
    #[inline]
    fn from(s: Cow<'_, str>) -> Text {
        match s {
            Cow::Borrowed(s) => Text::from(s),
            Cow::Owned(s) => Text::from(s),
        }
    }
}

impl From<char> for Text {
    #[inline]
    fn from(c: char) -> Text {
        Text::from(c.encode_utf8(&mut [0; 4]) as &str)
    }
}

impl From<Text> for String {
    #[inline]
    fn from(t: Text) -> String {
        t.as_str().to_owned()
    }
}

impl From<&Text> for String {
    #[inline]
    fn from(t: &Text) -> String {
        t.as_str().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_its_source() {
        let src = Arc::new(Source(Arc::from("name: web\n")));
        let t = Text::within(&src, &src.0[6..9]);
        assert_eq!(t, "web");
        assert_eq!(Arc::strong_count(&src), 2);
        // Text that isn't in the buffer is copied; empty text needn't be.
        assert_eq!(Text::within(&src, "elsewhere"), "elsewhere");
        assert_eq!(Arc::strong_count(&src), 2);
        assert_eq!(Text::within(&src, ""), "");
        assert_eq!(Text::within(&src, &src.0[10..]), "");
    }

    #[test]
    fn reads_compares_and_hashes_as_a_str() {
        use std::collections::HashMap;
        let t = Text::from("web");
        assert_eq!(&*t, "web");
        assert_eq!(t.len(), 3);
        assert_eq!(format!("{t}|{t:>5}|{t:?}"), "web|  web|\"web\"");
        let owned = String::from("web");
        assert!(t == "web" && "web" == t && t == *"web" && t == owned && owned == t);
        let (a, b) = (Text::from("a"), Text::from("b"));
        assert!(a < b);
        let map: HashMap<Text, i32> = [(t.clone(), 1)].into();
        assert_eq!(map.get("web"), Some(&1));
        assert_eq!(String::from(t), "web");
        assert_eq!(Text::from('é'), "é");
        assert_eq!(Text::default(), "");
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn is_small() {
        use std::mem::size_of;
        assert_eq!(size_of::<Text>(), 24);
        assert_eq!(size_of::<Option<Text>>(), 24);
        assert_eq!(size_of::<crate::MapKey>(), 24);
        assert_eq!(size_of::<crate::Meta>(), 24);
        assert_eq!(size_of::<crate::Elem>(), 56);
    }
}

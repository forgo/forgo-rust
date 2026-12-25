//! [`Path`]: where a value is in a document, written the way TOML writes
//! keys: `package.version`, `dependencies."my.crate".features[0]`,
//! `target.*.dependencies`.

pub use forgo_lib_data::{IntoPath, Path, PathError, Seg};

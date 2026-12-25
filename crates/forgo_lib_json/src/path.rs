//! [`Path`]: where a value is in a document: `compilerOptions.paths`,
//! `dependencies."@types/node"`, `items[0].*`. The same syntax as
//! forgo_lib_json and forgo_lib_yaml.

pub use forgo_lib_data::{IntoPath, Path, PathError, Seg};

//! Writing files atomically.

use forgo_lib_data::fs::{create_atomically, write_atomically};
use std::path::PathBuf;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("forgo-data-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn left_over(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".tmp"))
        .collect()
}

#[test]
fn replacing_and_creating() {
    let dir = temp("replace");
    let file = dir.join("a.toml");
    // Replacing needs the file.
    let e = write_atomically(&file, b"x").unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::NotFound);
    create_atomically(&file, b"one").unwrap();
    write_atomically(&file, b"two").unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"two");
    create_atomically(&file, b"three").unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"three");
    // Directories made as needed.
    let deep = dir.join("x/y/z.json");
    create_atomically(&deep, b"{}").unwrap();
    assert_eq!(std::fs::read(&deep).unwrap(), b"{}");
    assert!(left_over(&dir).is_empty());
    // A directory in the way: an error, and nothing left behind.
    assert!(create_atomically(&dir.join("x"), b"no").is_err());
    assert!(left_over(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn permissions_and_links_are_kept() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp("unix");
    let file = dir.join("secret.yaml");
    std::fs::write(&file, "a").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let link = dir.join("link.yaml");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    write_atomically(&link, b"b").unwrap();
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link stays"
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"b");
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let _ = std::fs::remove_dir_all(&dir);
}

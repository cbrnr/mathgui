//! Saving a file: the one saved before is replaced whole or not at all.

use mathgui::document::write_data;

use crate::ui::scratch;

fn files(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("a folder")
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_file_is_created_and_replaced() {
    let dir = scratch("save-replaced");
    let path = dir.join("sheet.mgw");
    for text in ["a longer first text", "second"] {
        write_data(&path, text.as_bytes()).expect("saved");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), text);
        assert_eq!(files(&dir), ["sheet.mgw"]);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_write_protected_file_is_not_replaced() {
    let dir = scratch("save-protected");
    let path = dir.join("sheet.mgw");
    std::fs::write(&path, "precious").expect("written");
    let writable = std::fs::metadata(&path).expect("a file").permissions();
    let mut protected = writable.clone();
    protected.set_readonly(true);
    std::fs::set_permissions(&path, protected).expect("protected");
    assert!(write_data(&path, b"new").is_err());
    assert_eq!(std::fs::read_to_string(&path).expect("read"), "precious");
    assert_eq!(files(&dir), ["sheet.mgw"]);
    // Windows doesn't delete write-protected files, which cleaning up needs.
    std::fs::set_permissions(&path, writable).expect("writable");
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn links_and_permissions_stay() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    let dir = scratch("save-link");
    let (file, link) = (dir.join("file.mgw"), dir.join("link.mgw"));
    std::fs::write(&file, "old").expect("written");
    let private = std::fs::Permissions::from_mode(0o640);
    std::fs::set_permissions(&file, private).expect("private");
    symlink(&file, &link).expect("linked");
    write_data(&link, b"new").expect("saved");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "new");
    assert!(link.symlink_metadata().expect("a link").is_symlink());
    let mode = std::fs::metadata(&file).expect("a file").permissions();
    assert_eq!(mode.mode() & 0o777, 0o640);
    let _ = std::fs::remove_dir_all(dir);
}

/// A folder that allows no new files: the file is written in place.
#[cfg(unix)]
#[test]
fn a_file_in_a_write_protected_folder_is_saved() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = scratch("save-folder");
    let path = dir.join("sheet.mgw");
    std::fs::write(&path, "a longer old text").expect("written");
    let mode = std::fs::Permissions::from_mode;
    std::fs::set_permissions(&dir, mode(0o555)).expect("protected");
    let saved = write_data(&path, b"new");
    std::fs::set_permissions(&dir, mode(0o755)).expect("writable");
    saved.expect("saved");
    assert_eq!(std::fs::read_to_string(&path).expect("read"), "new");
    let _ = std::fs::remove_dir_all(dir);
}

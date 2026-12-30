//! Saving files without ever losing the one saved before.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// Writes `data` to the file at `path`. An existing file is replaced only once the new one is
/// complete and on the disk; on error it stays as it was.
///
/// The new file is written beside it and renamed. Where that isn't possible (the folder
/// doesn't allow new files, or `path` is a device), it is written in place.
pub fn write_file(path: &Path, data: &[u8]) -> io::Result<()> {
    // Through a link, so the file it points to is replaced and not the link.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let existing = fs::metadata(&path).ok();
    if existing.is_some() {
        // A rename would also replace a file that is write-protected.
        OpenOptions::new().write(true).open(&path)?;
    }
    let replaceable = existing.as_ref().is_none_or(fs::Metadata::is_file);
    let Some((mut file, temporary)) = replaceable.then(|| create_beside(&path)).flatten() else {
        return File::create(&path)?.write_all(data);
    };
    let written = file.write_all(data).and_then(|()| {
        if let Some(meta) = existing {
            // Some file systems have no permissions to set.
            let _ = file.set_permissions(meta.permissions());
        }
        file.sync_all()
    });
    // Closed first: Windows may refuse to rename an open file.
    drop(file);
    let saved = written.and_then(|()| fs::rename(&temporary, &path));
    if saved.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    saved
}

/// A new hidden file in the folder of `path`, or `None` if there can't be one.
fn create_beside(path: &Path) -> Option<(File, PathBuf)> {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name()?);
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .ok()?;
    Some((file, temporary))
}

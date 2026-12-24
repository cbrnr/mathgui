//! The worksheet files last opened or saved, for the Recent Files menu, kept between runs in
//! eframe's storage.

use std::path::{Path, PathBuf};

use eframe::Storage;

use crate::document;

const RECENT_KEY: &str = "mathgui.recent_files";

/// How many files are kept.
pub const MOST: usize = 10;

/// The files last opened or saved, the latest first, each once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentFiles {
    paths: Vec<PathBuf>,
}

impl RecentFiles {
    /// The files kept in `storage`.
    pub fn load(storage: Option<&dyn Storage>) -> RecentFiles {
        let text = storage
            .and_then(|s| s.get_string(RECENT_KEY))
            .unwrap_or_default();
        RecentFiles {
            paths: text
                .lines()
                .filter(|line| !line.is_empty())
                .take(MOST)
                .map(PathBuf::from)
                .collect(),
        }
    }

    /// Keeps the files in `storage`, a path a line; a path that isn't Unicode, or has a line
    /// break in it, is left out.
    pub fn save(&self, storage: &mut dyn Storage) {
        let lines: Vec<&str> = self
            .paths
            .iter()
            .filter_map(|path| path.to_str())
            .filter(|path| !path.contains(['\n', '\r']))
            .collect();
        storage.set_string(RECENT_KEY, lines.join("\n"));
    }

    /// Puts the file at `path` first.
    pub fn add(&mut self, path: &Path) {
        // The next run may start in another directory.
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        self.paths.retain(|p| *p != path);
        self.paths.insert(0, path);
        self.paths.truncate(MOST);
    }

    /// Takes the file at `path` off the list.
    pub fn remove(&mut self, path: &Path) {
        self.paths.retain(|p| p != path);
    }

    pub fn clear(&mut self) {
        self.paths.clear();
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// What the menu calls the files: their names, with the folder where several have the
    /// same.
    pub fn labels(&self) -> Vec<String> {
        let names: Vec<String> = self
            .paths
            .iter()
            .map(|path| document::name(Some(path)))
            .collect();
        names
            .iter()
            .zip(&self.paths)
            .map(|(name, path)| {
                let shared = names.iter().filter(|n| *n == name).count() > 1;
                match path.parent() {
                    Some(folder) if shared => format!("{name} — {}", folder.display()),
                    _ => name.clone(),
                }
            })
            .collect()
    }
}

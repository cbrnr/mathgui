//! Copies of worksheets with unsaved changes, to restore after the program or the system
//! stopped without saving them. Each window keeps one in the recovery directory while its
//! worksheet has such changes, and removes it once they are saved or let go. A lock beside it,
//! which the system releases however the program ends, tells the copies of windows still open
//! from those left behind.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::SystemTime;

use mathgui_core::worksheet::Worksheet;

use crate::document;

/// How long after a change the copy is written, in seconds: as much work as can be lost.
const DELAY: f64 = 3.0;

const COPY: &str = "recovery";
const LOCK: &str = "lock";

/// The copy one window keeps.
pub struct Recovery {
    /// Its file, which is there while there are unsaved changes.
    copy: PathBuf,
    /// Held while the window is open; `None` until there is something to keep.
    lock: Option<File>,
    /// The worksheet and its file as they were last kept.
    kept: Option<(Option<PathBuf>, Worksheet)>,
    /// Since when there are changes not kept, by egui's time.
    since: Option<f64>,
    writer: Option<(Sender<Task>, JoinHandle<()>)>,
}

/// What the writer's thread does, one after the other.
enum Task {
    Keep(PathBuf, Option<PathBuf>, Worksheet),
    Remove(PathBuf),
}

/// A copy a window left behind that is no longer open. It is this window's until it is dropped.
pub struct Found {
    copy: PathBuf,
    lock: File,
    /// The worksheet's file, if it had one.
    pub path: Option<PathBuf>,
    pub worksheet: Worksheet,
    /// When it was kept.
    pub time: SystemTime,
}

impl Recovery {
    /// Keeps copies in `directory`, which is made when it is needed.
    pub fn new(directory: &Path) -> Recovery {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let now = now.map_or(0, |since| since.as_nanos());
        let name = format!("{now}-{}.{COPY}", std::process::id());
        Recovery {
            copy: directory.join(name),
            lock: None,
            kept: None,
            since: None,
            writer: None,
        }
    }

    /// Looks after `worksheet`, whose file is `path` and which has unsaved changes if
    /// `modified`, at `time`. How long until it is to be called again, in seconds, if it is
    /// waiting to keep them.
    pub fn follow(
        &mut self,
        path: Option<&Path>,
        worksheet: &Worksheet,
        modified: bool,
        time: f64,
    ) -> Option<f64> {
        if !modified {
            self.forget();
            return None;
        }
        let kept = self.kept.as_ref();
        if kept.is_some_and(|(p, w)| p.as_deref() == path && w == worksheet) {
            self.since = None;
            return None;
        }
        let waited = time - *self.since.get_or_insert(time);
        if waited < DELAY {
            return Some(DELAY - waited);
        }
        self.keep(path, worksheet);
        None
    }

    /// Writes the copy now. One that can't be written is tried again with the next change.
    pub fn keep(&mut self, path: Option<&Path>, worksheet: &Worksheet) {
        self.since = None;
        // The next run may start in another directory.
        let absolute =
            path.map(|path| std::path::absolute(path).unwrap_or_else(|_| path.to_owned()));
        self.kept = Some((path.map(Path::to_owned), worksheet.clone()));
        if self.lock.is_none() {
            // Before the copy is there, so that no other window takes it for one left behind.
            self.lock = lock(&self.copy);
        }
        self.send(Task::Keep(self.copy.clone(), absolute, worksheet.clone()));
    }

    /// Removes the copy, as there is nothing to restore.
    pub fn forget(&mut self) {
        self.since = None;
        if self.kept.take().is_some() {
            self.send(Task::Remove(self.copy.clone()));
        }
    }

    /// Goes on with the copy `found`, whose worksheet the window shows now.
    pub fn take_over(&mut self, found: Found) {
        self.forget();
        self.release();
        self.copy = found.copy;
        self.lock = Some(found.lock);
        self.kept = Some((found.path, found.worksheet));
    }

    fn send(&mut self, task: Task) {
        let (sender, _) = self.writer.get_or_insert_with(|| {
            let (sender, tasks) = channel();
            (sender, std::thread::spawn(move || write(&tasks)))
        });
        // Its thread ends only with the sender.
        let _ = sender.send(task);
    }

    /// Waits for what is to be written, and gives up the lock.
    fn release(&mut self) {
        if let Some((sender, thread)) = self.writer.take() {
            drop(sender);
            let _ = thread.join();
        }
        if let Some(lock) = self.lock.take() {
            drop(lock);
            // A copy that stays is found by its own file; the lock is made again.
            let _ = std::fs::remove_file(self.copy.with_extension(LOCK));
        }
    }
}

/// What was to be written is written; the copy stays unless it was removed.
impl Drop for Recovery {
    fn drop(&mut self) {
        self.release();
    }
}

impl Found {
    /// Whether the worksheet's file was written after the copy was.
    pub fn is_older_than_file(&self) -> bool {
        let written = self.path.as_ref().and_then(|p| p.metadata().ok());
        let written = written.and_then(|file| file.modified().ok());
        written.is_some_and(|written| written > self.time)
    }

    /// Removes the copy for good.
    pub fn discard(self) {
        let _ = std::fs::remove_file(&self.copy);
        drop(self.lock);
        let _ = std::fs::remove_file(self.copy.with_extension(LOCK));
    }
}

/// The copies in `directory` of windows no longer open, the latest first. Those whose changes
/// were saved after all are removed; what can't be read stays where it is.
pub fn left_behind(directory: &Path) -> Vec<Found> {
    let Ok(files) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let copies = files
        .filter_map(|file| Some(file.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == COPY));
    let mut found: Vec<Found> = copies.filter_map(find).collect();
    found.sort_by_key(|found| std::cmp::Reverse(found.time));
    found
}

fn find(copy: PathBuf) -> Option<Found> {
    let lock = lock(&copy)?;
    // Once it is locked: until then its window may have gone on writing.
    let time = copy.metadata().and_then(|file| file.modified()).ok()?;
    let text = std::fs::read_to_string(&copy).ok()?;
    let (path, text) = text.split_once('\n')?;
    let worksheet = Worksheet::read(text).ok()?;
    let path = (!path.is_empty()).then(|| PathBuf::from(path));
    let found = Found {
        copy,
        lock,
        path,
        worksheet,
        time,
    };
    let saved = found.path.as_ref().and_then(|p| document::read(p).ok());
    if saved.as_ref() == Some(&found.worksheet) {
        found.discard();
        return None;
    }
    Some(found)
}

/// The lock of `copy`, unless a window holds it.
fn lock(copy: &Path) -> Option<File> {
    std::fs::create_dir_all(copy.parent()?).ok()?;
    let file = File::create(copy.with_extension(LOCK)).ok()?;
    match file.try_lock() {
        Ok(()) => Some(file),
        Err(TryLockError::WouldBlock | TryLockError::Error(_)) => None,
    }
}

/// Does `tasks` until the window lets go of its end.
fn write(tasks: &Receiver<Task>) {
    while let Ok(task) = tasks.recv() {
        // There is nothing better to do if it fails: the worksheet itself is unharmed.
        let _ = match task {
            Task::Keep(copy, path, worksheet) => {
                // The first line is the worksheet's file, empty for one without.
                let path = path.as_deref().and_then(Path::to_str);
                let path = path.filter(|p| !p.contains(['\n', '\r'])).unwrap_or("");
                let text = format!("{path}\n{}", worksheet.write());
                document::write_data(&copy, text.as_bytes()).ok()
            }
            Task::Remove(copy) => std::fs::remove_file(copy).ok(),
        };
    }
}

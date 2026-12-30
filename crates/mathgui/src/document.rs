//! Worksheet files: reading and writing them, their names, and the dialogs that pick one.

use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use mathgui_core::mcdx::{self, Import};
use mathgui_core::worksheet::Worksheet;

use crate::ui::picture;

/// The extension of worksheet files.
pub const EXTENSION: &str = "mgw";

/// The extension of the MathCAD files imported.
pub const IMPORT_EXTENSION: &str = "mcdx";

/// The kinds of files worksheets are exported to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Pdf,
    Svg,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Pdf => "pdf",
            ExportFormat::Svg => "svg",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Pdf => "PDF",
            ExportFormat::Svg => "SVG",
        }
    }
}

/// The dialogs that ask for a file to open or a place to save to. The system's in the
/// window ([`SystemDialogs`]); tests answer them themselves.
pub trait FileDialogs {
    /// The worksheet file to open; `None` if the dialog was canceled.
    fn open(&mut self) -> Option<PathBuf>;
    /// Where to save a worksheet, `name` the name suggested; `None` if canceled.
    fn save(&mut self, name: &str) -> Option<PathBuf>;
    /// The `.mcdx` file to import; `None` if the dialog was canceled.
    fn import(&mut self) -> Option<PathBuf>;
    /// Where to export a file of `format`, `name` the name suggested; `None` if canceled.
    fn export(&mut self, name: &str, format: ExportFormat) -> Option<PathBuf>;
    /// The picture file to put on the page; `None` if the dialog was canceled.
    fn picture(&mut self) -> Option<PathBuf>;
}

/// The system's file dialogs.
pub struct SystemDialogs;

impl FileDialogs for SystemDialogs {
    fn open(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter("MathGUI Worksheet", &[EXTENSION])
            .pick_file()
    }

    fn save(&mut self, name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter("MathGUI Worksheet", &[EXTENSION])
            .set_file_name(name)
            .save_file()
    }

    fn import(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter("MathCAD Worksheet", &[IMPORT_EXTENSION])
            .pick_file()
    }

    fn export(&mut self, name: &str, format: ExportFormat) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter(format.label(), &[format.extension()])
            .set_file_name(name)
            .save_file()
    }

    fn picture(&mut self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter("Picture", PICTURE_EXTENSIONS)
            .pick_file()
    }
}

/// The extensions of the picture files a worksheet takes; a file's format is told by its
/// contents (`Format::sniff`), not by its name.
pub const PICTURE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "svg"];

/// The tour and the guide, part of the program.
const TOUR: &str = include_str!("../../../examples/tour.mgw");
const GUIDE: &str = include_str!("../../../examples/guide.mgw");

/// The worksheet with the tour, which shows the basics to begin with.
pub fn tour() -> Result<Worksheet> {
    Worksheet::read(TOUR).context("cannot open the tour")
}

/// The worksheet with the guide to all MathGUI can do.
pub fn guide() -> Result<Worksheet> {
    Worksheet::read(GUIDE).context("cannot open the guide")
}

/// Reads the `.mcdx` file at `path`, its regions not yet placed.
pub fn read_mcdx(path: &Path) -> Result<Import> {
    let data = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    mcdx::read(&data, &picture::png_of).with_context(|| format!("cannot import {}", path.display()))
}

/// Whether the file at `path` is opened as a worksheet, by its extension: one of MathGUI's, or
/// one it imports.
pub fn is_worksheet(path: &Path) -> bool {
    let extension = path.extension();
    is_mcdx(path) || extension.is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// Whether the file at `path` is a `.mcdx` file, by its name.
pub fn is_mcdx(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(IMPORT_EXTENSION))
}

/// Whether `a` and `b` are the same file, however their paths are written; not if one is gone.
pub fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Reads the worksheet in the file at `path`.
pub fn read(path: &Path) -> Result<Worksheet> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    Worksheet::read(&text).with_context(|| format!("cannot open {}", path.display()))
}

/// Writes `worksheet` to the file at `path`.
pub fn write(path: &Path, worksheet: &Worksheet) -> Result<()> {
    write_data(path, worksheet.write().as_bytes())
}

/// Writes `data` to the file at `path`: to a file beside it first, which then takes its
/// place, so a failed write leaves the old file whole. It is on the disk before that, for the
/// file to be whole after a power cut too.
pub fn write_data(path: &Path, data: &[u8]) -> Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".saving");
    let temporary = PathBuf::from(temporary);
    let written = File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(data)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written.with_context(|| format!("cannot save {}", path.display()))
}

/// `path` with `extension`, if it has none.
pub fn with_extension(path: PathBuf, extension: &str) -> PathBuf {
    if path.extension().is_some() {
        path
    } else {
        path.with_extension(extension)
    }
}

/// What a worksheet is called in the title and dialogs: its file's name, or Untitled.
pub fn name(path: Option<&Path>) -> String {
    path.and_then(Path::file_name).map_or_else(
        || "Untitled".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

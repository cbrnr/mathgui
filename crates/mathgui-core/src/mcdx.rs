//! The import of MathCAD `.mcdx` files, as far as MathGUI supports what they hold.
//!
//! A `.mcdx` file is a zip of XML: the regions of the page with their places, formulas as
//! expression trees, texts and pictures as parts of their own. [`read`] translates them
//! into a [`Worksheet`] of MathGUI's language: names with subscripts and commas become
//! names with `_`, indexes count from 1, definitions by range variable become vectors made
//! with `for`, programs of `if` become piecewise definitions, equations only shown become
//! text with inline math, and formulas inside a text become regions of their own below it.
//! What isn't supported leaves a note in its place and is counted in [`Import::skipped`].
//!
//! The regions are placed by [`place`], which needs their sizes as they are shown.

mod math;
mod package;
mod place;
mod plot;
mod text;

use std::collections::BTreeMap;

use crate::worksheet::Worksheet;

pub use place::{Measured, place};

/// The grid regions and the sizes of plots are on.
const GRID: f32 = 8.0;

/// Why a file can't be imported at all.
#[derive(Debug, thiserror::Error)]
pub enum McdxError {
    #[error("not a MathCAD worksheet: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("not a MathCAD worksheet: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("not a MathCAD worksheet: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0} in the file is too large")]
    TooLarge(String),
}

/// A worksheet read from a `.mcdx` file, its regions not yet placed.
#[derive(Debug)]
pub struct Import {
    /// The regions where the file has them, from top to bottom; [`place`] places them.
    pub worksheet: Worksheet,
    /// What wasn't imported: why, and how often.
    skipped: BTreeMap<String, usize>,
}

impl Import {
    /// What wasn't imported, a line for each reason; none if all was.
    pub fn summary(&self) -> Option<String> {
        let lines: Vec<String> = self
            .skipped
            .iter()
            .map(|(why, count)| match count {
                1 => format!("\u{2022} {why}"),
                _ => format!("\u{2022} {why} ({count} times)"),
            })
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

/// Reads the `.mcdx` file whose bytes are `data`. A picture in a format MathGUI can't show
/// (a `.mcdx` file may hold Windows bitmaps) is given to `convert`, which makes a PNG of it
/// if it can.
pub fn read(data: &[u8], convert: &dyn Fn(&[u8]) -> Option<Vec<u8>>) -> Result<Import, McdxError> {
    package::read(data, convert)
}

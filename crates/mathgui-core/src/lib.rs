//! MathGUI's model without GUI: the math language (syntax tree, parser, printer, units, values,
//! and evaluator), the worksheet with its file format, pages, and undo history, the editing tree
//! of formulas with the structural editor that changes it, plots, the Markdown subset of text
//! regions, and the import of MathCAD `.mcdx` files.

pub mod arrange;
pub mod ast;
pub mod builtins;
pub mod commands;
pub mod definitions;
pub mod editor;
pub mod eval;
pub mod evaluator;
pub mod headers;
pub mod history;
pub mod look;
pub mod markdown;
pub mod marks;
pub mod matrix;
pub mod mcdx;
pub mod numerics;
pub mod pages;
pub mod parse;
pub mod parts;
pub mod plot;
pub mod print;
pub mod reference;
pub mod rows;
pub mod space;
pub mod typeset;
pub mod units;
pub mod value;
pub mod worksheet;

/// The version of MathGUI, as Cargo has it.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

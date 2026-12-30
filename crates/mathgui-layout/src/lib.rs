//! Typesetting of formulas and text: a formula's editing tree laid out with an OpenType math font's
//! measures, as positioned glyphs, rules and placeholders, and where the caret can be; a plot's
//! axes, curves, arrows and legend; and a text region's Markdown laid out in lines, with its inline
//! math.

pub mod font;
pub mod layout;
pub mod plot;
pub mod text;

pub use font::{Face, Fonts, MathFont, STIX_TWO_MATH};
pub use layout::{
    CaretStop, Formula, Item, Rect, RowBox, layout, layout_as, layout_unit, layout_with_insets,
};
pub use plot::{Graphic, Ink, layout_plot};
pub use text::{Link, Text, layout_text};

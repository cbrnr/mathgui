//! A text region's Markdown laid out: a line for each line of the text, in the faces of
//! STIX Two Text (code in a monospaced font), headings larger and bold, list items indented
//! after their bullet or number, inline math typeset as formulas are, and links underlined.
//!
//! Coordinates are in points: x from the text's left edge, y downward from its top.

use std::ops::Range;

use mathgui_core::look::Notation;
use mathgui_core::markdown::{Block, Inline, Marker};
use mathgui_core::typeset;

use crate::font::{Face, Fonts};
use crate::layout::{Formula, Item, Rect, layout_as};

/// A link in laid out text: where it is, where it leads, and its items (its glyphs and its
/// underline), to draw them in a link's color.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub rect: Rect,
    pub url: String,
    pub items: Range<usize>,
}

/// Laid out text: its size, its first line's baseline, what to draw and its links.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub width: f32,
    pub height: f32,
    /// How far the first line's baseline lies below the top; an empty line's, without
    /// lines.
    pub baseline: f32,
    pub items: Vec<Item>,
    pub links: Vec<Link>,
}

impl Text {
    /// The link at `x`, `y`, if there is one.
    pub fn link_at(&self, x: f32, y: f32) -> Option<&Link> {
        self.links.iter().find(|link| link.rect.contains(x, y))
    }
}

/// The size of headings of level 1, 2 and 3, as a multiple of the text's.
const HEADINGS: [f32; 3] = [1.5, 1.25, 1.1];

/// The space between lines, as a fraction of the text's size.
const LEADING: f32 = 0.25;

/// The size of code, as a fraction of the text's: monospaced letters are wider.
const CODE: f32 = 0.9;

/// Lays out `blocks` with `fonts`, text `size` points large, inline math
/// in `notation`.
pub fn layout_text(fonts: &Fonts, blocks: &[Block], size: f32, notation: Notation) -> Text {
    let new_line = |size: f32, bold: bool| Line::new(fonts, size, bold, notation);
    let mut text = Text::default();
    let mut first = None;
    let mut y = 0.0;
    for (index, block) in blocks.iter().enumerate() {
        let line = match block {
            Block::Blank => {
                y += 0.5 * size;
                continue;
            }
            Block::Heading { level, line } => {
                let scale = HEADINGS[usize::from(level.clamp(&1, &3) - 1)];
                if index > 0 {
                    y += 0.3 * size * scale;
                }
                new_line(size * scale, true).inlines(line, 0.0)
            }
            Block::Item { marker, line } => {
                let marker = match marker {
                    Marker::Bullet => "\u{2022}".to_owned(),
                    Marker::Number(number) => number.clone(),
                };
                let mut laid = new_line(size, false);
                laid.run(&marker, Face::Regular, size, 0.3 * size);
                let indent = (laid.x + 0.5 * size).max(1.5 * size);
                laid.inlines(line, indent)
            }
            Block::Line(line) => new_line(size, false).inlines(line, 0.0),
        };
        let baseline = y + line.formula.ascent;
        first.get_or_insert(baseline);
        let offset = text.items.len();
        text.items.extend(
            line.formula
                .items
                .into_iter()
                .map(|item| item.shifted(0.0, baseline)),
        );
        text.links.extend(line.links.into_iter().map(|link| Link {
            rect: Rect {
                top: link.rect.top + baseline,
                bottom: link.rect.bottom + baseline,
                ..link.rect
            },
            items: link.items.start + offset..link.items.end + offset,
            url: link.url,
        }));
        text.width = text.width.max(line.formula.width);
        text.height = baseline + line.formula.descent;
        y = text.height + LEADING * size;
    }
    text.baseline = first.unwrap_or_else(|| new_line(size, false).formula.ascent);
    text
}

/// A line being laid out, its baseline at 0.
struct Line<'f> {
    fonts: &'f Fonts,
    notation: Notation,
    size: f32,
    /// Whether all of it is bold: a heading.
    bold: bool,
    x: f32,
    formula: Formula,
    links: Vec<Link>,
}

impl<'f> Line<'f> {
    /// An empty line of text `size` large, as tall as its font's lines.
    fn new(fonts: &'f Fonts, size: f32, bold: bool, notation: Notation) -> Line<'f> {
        let face = fonts.text(Face::text(bold, false));
        Line {
            fonts,
            notation,
            size,
            bold,
            x: 0.0,
            formula: Formula {
                ascent: face.ascent() * size,
                descent: face.descent() * size,
                ..Formula::default()
            },
            links: Vec::new(),
        }
    }

    /// `line`'s parts, from `indent` on.
    fn inlines(mut self, line: &[Inline], indent: f32) -> Line<'f> {
        self.x = self.x.max(indent);
        let size = self.size;
        for inline in line {
            match inline {
                Inline::Text { text, bold, italic } => {
                    self.run(text, Face::text(*bold || self.bold, *italic), size, 0.0);
                }
                Inline::Code(code) => self.run(code, Face::Mono, CODE * size, 0.0),
                Inline::Math(math) => {
                    let formula = layout_as(
                        &self.fonts.math,
                        &typeset::formula(math, self.notation.imaginary),
                        size,
                        self.notation.decimal,
                    );
                    self.formula.ascent = self.formula.ascent.max(formula.ascent);
                    self.formula.descent = self.formula.descent.max(formula.descent);
                    let width = formula.width;
                    self.formula.place(formula, self.x, 0.0);
                    self.x += width;
                }
                Inline::Link { text, url } => {
                    let start = (self.formula.items.len(), self.x);
                    self.run(text, Face::text(self.bold, false), size, 0.0);
                    let rule = 0.05 * size;
                    let under = 0.12 * size;
                    self.formula.items.push(Item::Rule(Rect {
                        left: start.1,
                        top: under,
                        right: self.x,
                        bottom: under + rule,
                    }));
                    self.links.push(Link {
                        rect: Rect {
                            left: start.1,
                            top: -self.formula.ascent,
                            right: self.x,
                            bottom: self.formula.descent,
                        },
                        url: url.clone(),
                        items: start.0..self.formula.items.len(),
                    });
                }
            }
        }
        self.formula.carets.clear();
        self.formula.width = self.x;
        self
    }

    /// The glyphs of `text` in `face`, `size` large, from `from` on (or where the line got
    /// to, if further).
    fn run(&mut self, text: &str, face: Face, size: f32, from: f32) {
        self.x = self.x.max(from);
        for c in text.chars() {
            let advance = self.fonts.advance(face, c) * size;
            if !c.is_whitespace() {
                self.formula.items.push(Item::Glyph {
                    c,
                    x: self.x,
                    baseline: 0.0,
                    size,
                    face,
                });
            }
            self.x += advance;
        }
        self.formula.width = self.x;
    }
}

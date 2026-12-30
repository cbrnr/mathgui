//! Writes laid out items and pictures as an SVG file. Characters are written as their outlines,
//! so that the file looks the same where the fonts aren't installed. A character's outline is
//! there once, however often it is used.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use eframe::egui::{Color32, Pos2, Rect};
use mathgui_core::worksheet::{Format, Picture};
use mathgui_layout::font::glyph_outline;
use mathgui_layout::{Face, Item};

use crate::export_fonts;
use crate::pdf::Piece;

/// Writes `pieces`, from back to front, as an SVG file titled `title` that shows what is in
/// `view`, over a `background` if there is one.
pub fn write(title: &str, view: Rect, background: Option<Color32>, pieces: &[Piece<'_>]) -> String {
    let mut glyphs = Glyphs::default();
    let mut body = String::new();
    // Writing to a String can't fail.
    if let Some(color) = background {
        let _ = writeln!(body, "<rect {}{}/>", place(view), paint("fill", color));
    }
    for piece in pieces {
        match piece {
            Piece::Items(at, items, colors) => {
                for (item, &color) in items.iter().zip(colors) {
                    write_item(&mut body, &mut glyphs, *at, item, color);
                }
            }
            Piece::Box(rect, radius, color) => {
                let (place, radius) = (place(*rect), number(*radius));
                let _ = writeln!(
                    body,
                    "<rect {place} rx=\"{radius}\"{}/>",
                    paint("fill", *color)
                );
            }
            Piece::Picture(rect, picture) => write_picture(&mut body, *rect, picture),
            Piece::Link(rect, url) => {
                let _ = writeln!(
                    body,
                    "<a xlink:href=\"{}\"><rect {} fill=\"#000\" fill-opacity=\"0\"/></a>",
                    escaped(url),
                    place(*rect),
                );
            }
        }
    }
    let (width, height) = (number(view.width()), number(view.height()));
    let (left, top) = (number(view.left()), number(view.top()));
    let title = escaped(title);
    let defs = glyphs.defs;
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" \
         xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         width=\"{width}\" height=\"{height}\" viewBox=\"{left} {top} {width} {height}\">\n\
         <title>{title}</title>\n<defs>\n{defs}</defs>\n{body}</svg>\n"
    )
}

/// `text` as an attribute's value or an element's text, without the characters XML can't hold.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(' '),
            '\0'..='\x1F' | '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// `value` with at most three decimal places.
fn number(value: f32) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// A rectangle's attributes.
fn place(rect: Rect) -> String {
    format!(
        "x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
        number(rect.left()),
        number(rect.top()),
        number(rect.width()),
        number(rect.height()),
    )
}

/// The attributes that paint with `color`, as `property`: `fill` or `stroke`.
fn paint(property: &str, color: Color32) -> String {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let mut out = format!(" {property}=\"#{r:02x}{g:02x}{b:02x}\"");
    if a < 255 {
        let opacity = number(f32::from(a) / 255.0);
        let _ = write!(out, " {property}-opacity=\"{opacity}\"");
    }
    out
}

/// The outlines used so far.
#[derive(Default)]
struct Glyphs {
    /// The `path` elements that define them.
    defs: String,
    /// The id of each character's outline, and how many of its units there are to the font's
    /// size; `None` for one without ink.
    known: HashMap<(Face, char), Option<(String, f32)>>,
}

impl Glyphs {
    fn get(&mut self, face: Face, c: char) -> Option<(String, f32)> {
        if let Some(known) = self.known.get(&(face, c)) {
            return known.clone();
        }
        let outline = export_fonts::find(face, c)
            .and_then(|found| glyph_outline(&found.data, found.index, found.glyph))
            .filter(|(path, _)| !path.is_empty());
        let glyph = outline.map(|(path, units)| {
            // Named by what it is, so that nothing gets mixed up where several of these files
            // are put into one page.
            let mut hasher = DefaultHasher::new();
            path.hash(&mut hasher);
            let id = format!("g{:016x}", hasher.finish());
            // Characters may share a glyph.
            if !self.known.values().flatten().any(|(known, _)| *known == id) {
                let _ = writeln!(self.defs, "<path id=\"{id}\" d=\"{path}\"/>");
            }
            (id, units)
        });
        self.known.insert((face, c), glyph.clone());
        glyph
    }
}

/// Writes a laid out `item` from `origin` in `color`.
fn write_item(out: &mut String, glyphs: &mut Glyphs, origin: Pos2, item: &Item, color: Color32) {
    let rect = |r: &mathgui_layout::Rect| {
        Rect::from_min_max([r.left, r.top].into(), [r.right, r.bottom].into())
            .translate(origin.to_vec2())
    };
    let along = |points: &[[f32; 2]]| {
        let points = points
            .iter()
            .map(|[x, y]| format!("{},{}", number(origin.x + x), number(origin.y + y)));
        points.collect::<Vec<_>>().join(" ")
    };
    let _ = match item {
        Item::Glyph {
            c,
            x,
            baseline,
            size,
            face,
        } => {
            let Some((id, units)) = glyphs.get(*face, *c) else {
                return;
            };
            let scale = size / units;
            writeln!(
                out,
                "<use xlink:href=\"#{id}\" transform=\"matrix({scale:.6} 0 0 -{scale:.6} {} {})\"{}/>",
                number(origin.x + x),
                number(origin.y + baseline),
                paint("fill", color),
            )
        }
        Item::Rule(r) => writeln!(out, "<rect {}{}/>", place(rect(r)), paint("fill", color)),
        Item::Placeholder(r) => writeln!(
            out,
            "<rect {} fill=\"none\"{}/>",
            place(rect(r).shrink(0.5)),
            paint("stroke", color.gamma_multiply(0.5)),
        ),
        Item::Shape(points) => writeln!(
            out,
            "<polygon points=\"{}\"{}/>",
            along(points),
            paint("fill", color),
        ),
        Item::Path { points, width } => writeln!(
            out,
            "<polyline points=\"{}\" fill=\"none\"{} stroke-width=\"{}\"/>",
            along(points),
            paint("stroke", color),
            number(*width),
        ),
    };
}

/// Writes `picture`, its file as it is, filling `rect`.
fn write_picture(out: &mut String, rect: Rect, picture: &Picture) {
    let kind = match picture.format {
        Format::Png => "png",
        Format::Jpeg => "jpeg",
        Format::Svg => "svg+xml",
    };
    let _ = writeln!(
        out,
        "<image {} preserveAspectRatio=\"none\" xlink:href=\"data:image/{kind};base64,{}\"/>",
        place(rect),
        BASE64.encode(&picture.data),
    );
}

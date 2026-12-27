//! Writes pages of laid out items and pictures as a PDF file: text as text in subsets of the
//! fonts it is laid out with, so it can be searched and copied, SVG pictures as vectors, and
//! links to click.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{Arc, LazyLock};

use eframe::egui::{Color32, FontDefinitions, FontFamily, Pos2, Rect, Vec2, pos2};
use krilla::action::LinkAction;
use krilla::annotation::{LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use krilla::{Data, Document};
use krilla_svg::{SurfaceExt as _, SvgSettings};
use mathgui_core::pages::PageSize;
use mathgui_core::worksheet::{Format, Picture};
use mathgui_layout::font::{self, glyph_index};
use mathgui_layout::{Face, Item};
use usvg::fontdb;

use crate::ui::picture::image_format;

/// PDF's points, 72 an inch, for one on the page, 96 an inch.
const SCALE: f32 = 0.75;

/// Something on a page, placed in points from its left top corner, 96 an inch.
pub enum Piece<'a> {
    /// Laid out items from an origin, each in the color given for it.
    Items(Pos2, &'a [Item], Vec<Color32>),
    /// A picture, filling a rectangle.
    Picture(Rect, &'a Picture),
    /// A link to an address, over a rectangle.
    Link(Rect, &'a str),
}

/// Writes `pages` of `size`, each with its pieces from back to front, as a PDF file titled
/// `title`. Why not, if it can't be written.
pub fn write(title: &str, size: PageSize, pages: &[Vec<Piece<'_>>]) -> Result<Vec<u8>, String> {
    let mut document = Document::new();
    document.set_metadata(
        Metadata::new()
            .title(title.to_owned())
            .creator(format!("MathGUI {}", mathgui_core::version())),
    );
    let (width, height) = size.paper();
    // Before any page is begun, as one can't be left half drawn.
    let mut pictures = HashMap::new();
    for piece in pages.iter().flatten() {
        if let Piece::Picture(_, picture) = piece
            && let Entry::Vacant(entry) = pictures.entry(picture.data.as_ptr())
        {
            let look = read_picture(picture);
            entry.insert(look.map_err(|reason| format!("a picture can't be read: {reason}"))?);
        }
    }
    let mut fonts = PdfFonts::default();
    for pieces in pages {
        let settings = PageSettings::from_wh(width, height).ok_or("the pages have no size")?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        surface.push_transform(&Transform::from_scale(SCALE, SCALE));
        for piece in pieces {
            match piece {
                Piece::Items(at, items, colors) => {
                    draw_items(&mut surface, &mut fonts, *at, items, colors);
                }
                Piece::Picture(rect, picture) => {
                    if let Some(look) = pictures.get(&picture.data.as_ptr()) {
                        draw_picture(&mut surface, *rect, look);
                    }
                }
                Piece::Link(..) => {}
            }
        }
        surface.pop();
        surface.finish();
        for piece in pieces {
            if let Piece::Link(rect, url) = piece
                && let Some(rect) = pdf_rect(*rect * SCALE)
            {
                let target = Target::Action(LinkAction::new((*url).to_owned()).into());
                page.add_annotation(LinkAnnotation::new(rect, target).into());
            }
        }
        page.finish();
    }
    document.finish().map_err(|error| format!("{error:?}"))
}

fn pdf_rect(rect: Rect) -> Option<krilla::geom::Rect> {
    krilla::geom::Rect::from_ltrb(rect.left(), rect.top(), rect.right(), rect.bottom())
}

fn fill(color: Color32) -> Fill {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Fill {
        paint: rgb::Color::new(r, g, b).into(),
        opacity: opacity(a),
        ..Fill::default()
    }
}

fn stroke(color: Color32, width: f32) -> Stroke {
    let Fill { paint, opacity, .. } = fill(color);
    Stroke {
        paint,
        opacity,
        width,
        ..Stroke::default()
    }
}

fn opacity(alpha: u8) -> NormalizedF32 {
    NormalizedF32::new(f32::from(alpha) / 255.0).unwrap_or(NormalizedF32::ONE)
}

/// Draws laid out `items` from `origin`, each in its color of `colors`.
fn draw_items(
    surface: &mut Surface<'_>,
    fonts: &mut PdfFonts,
    origin: Pos2,
    items: &[Item],
    colors: &[Color32],
) {
    let mut run: Option<Run> = None;
    for (item, &color) in items.iter().zip(colors) {
        if let Item::Glyph {
            c,
            x,
            baseline,
            size,
            face,
        } = item
        {
            let Some((font, glyph)) = fonts.glyph(*face, *c) else {
                continue;
            };
            let at = origin + Vec2::new(*x, *baseline);
            if run
                .as_ref()
                .is_none_or(|r| !r.takes(font, *size, color, at))
            {
                if let Some(run) = run.take() {
                    run.draw(surface, fonts);
                }
                run = Some(Run::new(font, *size, color, at.y));
            }
            if let Some(run) = &mut run {
                run.glyphs.push((*c, glyph, at.x));
            }
            continue;
        }
        if let Some(run) = run.take() {
            run.draw(surface, fonts);
        }
        let mut path = PathBuilder::new();
        let rect = |r: &mathgui_layout::Rect| {
            Rect::from_min_max(pos2(r.left, r.top), pos2(r.right, r.bottom))
                .translate(origin.to_vec2())
        };
        match item {
            Item::Glyph { .. } => {}
            Item::Rule(r) => {
                if let Some(rect) = pdf_rect(rect(r)) {
                    path.push_rect(rect);
                }
                surface.set_fill(Some(fill(color)));
                surface.set_stroke(None);
            }
            Item::Placeholder(r) => {
                if let Some(rect) = pdf_rect(rect(r).shrink(0.5)) {
                    path.push_rect(rect);
                }
                surface.set_fill(None);
                surface.set_stroke(Some(stroke(color.gamma_multiply(0.5), 1.0)));
            }
            Item::Shape(points) => {
                for (index, &[x, y]) in points.iter().enumerate() {
                    let at = origin + Vec2::new(x, y);
                    if index == 0 {
                        path.move_to(at.x, at.y);
                    } else {
                        path.line_to(at.x, at.y);
                    }
                }
                path.close();
                surface.set_fill(Some(fill(color)));
                surface.set_stroke(None);
            }
            Item::Path { points, width } => {
                for (index, &[x, y]) in points.iter().enumerate() {
                    let at = origin + Vec2::new(x, y);
                    if index == 0 {
                        path.move_to(at.x, at.y);
                    } else {
                        path.line_to(at.x, at.y);
                    }
                }
                surface.set_fill(None);
                surface.set_stroke(Some(stroke(color, *width)));
            }
        }
        if let Some(path) = path.finish() {
            surface.draw_path(&path);
        }
    }
    if let Some(run) = run {
        run.draw(surface, fonts);
    }
}

/// Glyphs on one baseline that are written together, so that readers take them as a text.
struct Run {
    /// The font's index in [`PdfFonts::loaded`].
    font: usize,
    size: f32,
    color: Color32,
    baseline: f32,
    /// Each character, its glyph, and where it is.
    glyphs: Vec<(char, u32, f32)>,
}

impl Run {
    fn new(font: usize, size: f32, color: Color32, baseline: f32) -> Run {
        Run {
            font,
            size,
            color,
            baseline,
            glyphs: Vec::new(),
        }
    }

    /// Whether a glyph so and at `at` goes on with the run.
    fn takes(&self, font: usize, size: f32, color: Color32, at: Pos2) -> bool {
        (self.font, self.size, self.color, self.baseline) == (font, size, color, at.y)
            && self.glyphs.last().is_some_and(|&(.., x)| at.x >= x)
    }

    fn draw(&self, surface: &mut Surface<'_>, fonts: &PdfFonts) {
        let (Some(font), Some(&(.., left))) = (fonts.loaded.get(self.font), self.glyphs.first())
        else {
            return;
        };
        let mut text = String::new();
        let mut glyphs = Vec::new();
        for (index, &(c, glyph, x)) in self.glyphs.iter().enumerate() {
            let start = text.len();
            text.push(c);
            // Up to the next glyph, whatever the font's own advance; the last one's ends
            // the run.
            let next = self.glyphs.get(index + 1).map_or(x, |&(.., next)| next);
            glyphs.push(KrillaGlyph {
                glyph_id: GlyphId::new(glyph),
                text_range: start..text.len(),
                x_advance: (next - x) / self.size,
                x_offset: 0.0,
                y_offset: 0.0,
                y_advance: 0.0,
                location: None,
            });
        }
        surface.set_fill(Some(fill(self.color)));
        surface.set_stroke(None);
        let start = Point::from_xy(left, self.baseline);
        surface.draw_glyphs(start, &glyphs, font.font.clone(), &text, self.size, false);
    }
}

/// The fonts glyphs are written in, loaded as they are needed: a face's own, then those the
/// screen falls back to, then the system's.
#[derive(Default)]
struct PdfFonts {
    loaded: Vec<Loaded>,
    /// The font (its index in `loaded`) and glyph of each character so far.
    glyphs: HashMap<(Face, char), Option<(usize, u32)>>,
}

struct Loaded {
    name: String,
    font: Font,
}

impl PdfFonts {
    fn glyph(&mut self, face: Face, c: char) -> Option<(usize, u32)> {
        if let Some(&known) = self.glyphs.get(&(face, c)) {
            return known;
        }
        let found = self.find(face, c);
        self.glyphs.insert((face, c), found);
        found
    }

    fn find(&mut self, face: Face, c: char) -> Option<(usize, u32)> {
        let own = match face {
            Face::Math => font::STIX_TWO_MATH,
            Face::Regular => font::STIX_TWO_TEXT,
            Face::Italic => font::STIX_TWO_TEXT_ITALIC,
            Face::Bold => font::STIX_TWO_TEXT_BOLD,
            Face::BoldItalic => font::STIX_TWO_TEXT_BOLD_ITALIC,
            Face::Mono => font::HACK,
        };
        for (name, data) in [
            (format!("{face:?}"), own),
            (format!("{:?}", Face::Math), font::STIX_TWO_MATH),
        ] {
            if let Some(glyph) = glyph_index(data, 0, c) {
                return Some((self.load(name, data.into(), 0)?, glyph));
            }
        }
        let fallbacks = &*FALLBACKS;
        for name in fallbacks
            .families
            .get(&FontFamily::Proportional)
            .into_iter()
            .flatten()
        {
            if let Some(data) = fallbacks.font_data.get(name)
                && let bytes = (*data.font).as_ref()
                && let Some(glyph) = glyph_index(bytes, data.index, c)
            {
                let bytes = bytes.to_vec().into();
                return Some((self.load(name.clone(), bytes, data.index)?, glyph));
            }
        }
        let (id, glyph) = SYSTEM_FONTS.faces().find_map(|info| {
            let glyph = |data: &[u8], index| glyph_index(data, index, c);
            Some((info.id, SYSTEM_FONTS.with_face_data(info.id, glyph)??))
        })?;
        let name = format!("{id}");
        let (bytes, index) =
            SYSTEM_FONTS.with_face_data(id, |data, index| (data.to_vec(), index))?;
        Some((self.load(name, bytes.into(), index)?, glyph))
    }

    /// The index in `loaded` of the font `name`, read from `data` if it isn't loaded yet.
    fn load(&mut self, name: String, data: Data, index: u32) -> Option<usize> {
        if let Some(known) = self.loaded.iter().position(|f| f.name == name) {
            return Some(known);
        }
        let font = Font::new(data, index)?;
        self.loaded.push(Loaded { name, font });
        Some(self.loaded.len() - 1)
    }
}

/// egui's fonts, which the screen shows characters in that the text's lack.
static FALLBACKS: LazyLock<FontDefinitions> = LazyLock::new(FontDefinitions::default);

/// The system's fonts, for SVG pictures' text and characters no other font has; loaded when
/// first needed.
static SYSTEM_FONTS: LazyLock<Arc<fontdb::Database>> = LazyLock::new(|| {
    let mut fonts = fontdb::Database::new();
    fonts.load_system_fonts();
    Arc::new(fonts)
});

/// A picture read for the PDF.
enum Look {
    Raster(Image),
    Svg(Box<usvg::Tree>),
}

fn read_picture(picture: &Picture) -> Result<Look, String> {
    match picture.format {
        Format::Png | Format::Jpeg => raster(picture).map(Look::Raster),
        Format::Svg => svg_tree(&picture.data)
            .map(|tree| Look::Svg(Box::new(tree)))
            .map_err(|e| e.to_string()),
    }
}

/// Draws a picture filling `rect`.
fn draw_picture(surface: &mut Surface<'_>, rect: Rect, look: &Look) {
    let Some(size) = Size::from_wh(rect.width(), rect.height()) else {
        return;
    };
    surface.push_transform(&Transform::from_translate(rect.left(), rect.top()));
    match look {
        Look::Raster(image) => surface.draw_image(image.clone(), size),
        Look::Svg(tree) => {
            surface.draw_svg(tree, size, SvgSettings::default());
        }
    }
    surface.pop();
}

/// A PNG or JPEG picture: its file's data where the PDF can hold it as it is, its pixels
/// otherwise.
fn raster(picture: &Picture) -> Result<Image, String> {
    let data = || Data::from(picture.data.to_vec());
    let image = match picture.format {
        Format::Jpeg => Image::from_jpeg(data(), true),
        _ => Image::from_png(data(), true),
    };
    image.or_else(|_| {
        let format = image_format(picture.format);
        let image = image::load_from_memory_with_format(&picture.data, format)
            .map_err(|e| e.to_string())?
            .to_rgba8();
        let (width, height) = image.dimensions();
        Ok(Image::from_rgba8(image.into_raw(), width, height))
    })
}

/// An SVG file parsed for the PDF. Pictures it refers to by path aren't loaded, as on the
/// screen.
fn svg_tree(data: &[u8]) -> Result<usvg::Tree, usvg::Error> {
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            ..usvg::ImageHrefResolver::default()
        },
        fontdb: SYSTEM_FONTS.clone(),
        ..usvg::Options::default()
    };
    usvg::Tree::from_data(data, &options)
}

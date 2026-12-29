//! Pictures on the page: read from a file's bytes at their natural size, and drawn at the
//! size shown. PNG and JPEG are decoded once into a texture; SVG is drawn again at each
//! size it is shown at, so it stays sharp when zoomed.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, LazyLock};

use eframe::egui::{self, ColorImage, Rect, TextureHandle, TextureOptions, Vec2, vec2};
use mathgui_core::worksheet::{Format, Picture};
use resvg::{tiny_skia, usvg};

/// Points per inch on the page: a pixel is a point at 96 pixels per inch.
const POINTS_PER_INCH: f32 = 96.0;

/// The fonts an SVG's text is set in: the system's, loaded when text first needs one.
static SVG_FONTS: LazyLock<usvg::FontdbResolver> = LazyLock::new(usvg::FontdbResolver::system);

/// The picture in a file's `data`, at its natural size in points: from a PNG's or JPEG's
/// resolution where it gives one (a pixel a point otherwise), an SVG's width and height.
/// Why not, if it is no PNG, JPEG or SVG, or can't be read.
pub fn read(data: Vec<u8>) -> Result<Picture, String> {
    let format = Format::sniff(&data).ok_or("it is no PNG, JPEG, or SVG picture")?;
    let size = natural_size(format, &data)?;
    Ok(Picture {
        width: size.x,
        height: size.y,
        format,
        data: data.into(),
    })
}

/// A picture pasted, as a PNG file, `pixels_per_point` pixels a point (as on the screen it
/// was likely taken from).
pub fn pasted(image: &ColorImage, pixels_per_point: f32) -> Result<Picture, String> {
    let [width, height] = image.resolution();
    let (w, h) = (u32::try_from(width), u32::try_from(height));
    let (Ok(w), Ok(h)) = (w, h) else {
        return Err("the picture is too large".into());
    };
    let pixels = image
        .pixels()
        .iter()
        .flat_map(|p| p.to_srgba_unmultiplied())
        .collect();
    let rgba = image::RgbaImage::from_raw(w, h, pixels)
        .ok_or("the picture's pixels don't fit its size")?;
    let mut png = Vec::new();
    rgba.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    let scale = pixels_per_point.max(0.1);
    Ok(Picture {
        width: width as f32 / scale,
        height: height as f32 / scale,
        format: Format::Png,
        data: png.into(),
    })
}

fn natural_size(format: Format, data: &[u8]) -> Result<Vec2, String> {
    match format {
        Format::Png | Format::Jpeg => {
            let (w, h) = image::ImageReader::with_format(Cursor::new(data), image_format(format))
                .into_dimensions()
                .map_err(|e| e.to_string())?;
            let dpi = match format {
                Format::Png => png_dpi(data),
                _ => jpeg_dpi(data),
            }
            .filter(|&dpi| dpi >= 10.0)
            .unwrap_or(POINTS_PER_INCH);
            Ok(vec2(w as f32, h as f32) * (POINTS_PER_INCH / dpi))
        }
        Format::Svg => {
            let size = svg_tree(data)?.size();
            Ok(vec2(size.width(), size.height()))
        }
    }
}

/// A PNG of the picture file `data`, in a format pictures aren't kept in (a bitmap);
/// `None` if it can't be read.
pub(crate) fn png_of(data: &[u8]) -> Option<Vec<u8>> {
    let picture = image::load_from_memory(data).ok()?;
    let mut png = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

pub(crate) fn image_format(format: Format) -> image::ImageFormat {
    match format {
        Format::Jpeg => image::ImageFormat::Jpeg,
        Format::Png | Format::Svg => image::ImageFormat::Png,
    }
}

/// A PNG's horizontal resolution in pixels per inch, from its `pHYs` chunk.
fn png_dpi(data: &[u8]) -> Option<f32> {
    let mut at = 8;
    while at + 8 <= data.len() {
        let length = u32::from_be_bytes(data[at..at + 4].try_into().ok()?) as usize;
        let kind = &data[at + 4..at + 8];
        let body = data.get(at + 8..at.checked_add(8 + length)?)?;
        match kind {
            b"pHYs" if body.len() >= 9 && body[8] == 1 => {
                let per_meter = u32::from_be_bytes(body[..4].try_into().ok()?);
                return Some(per_meter as f32 * 0.0254);
            }
            b"IDAT" | b"IEND" => return None,
            _ => {}
        }
        // The chunk, its type and length, and its checksum.
        at += 12 + length;
    }
    None
}

/// A JPEG's horizontal resolution in pixels per inch, from its JFIF header.
fn jpeg_dpi(data: &[u8]) -> Option<f32> {
    let app0 = data.get(2..18)?;
    if app0[..2] != [0xFF, 0xE0] || &app0[4..9] != b"JFIF\0" {
        return None;
    }
    let density = f32::from(u16::from_be_bytes([app0[12], app0[13]]));
    match app0[11] {
        1 => Some(density),
        2 => Some(density * 2.54),
        _ => None,
    }
}

/// An SVG file parsed. Pictures it refers to by path aren't loaded: a worksheet from
/// elsewhere can't show files from this computer.
fn svg_tree(data: &[u8]) -> Result<usvg::Tree, String> {
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            ..usvg::ImageHrefResolver::default()
        },
        font: &*SVG_FONTS,
    };
    usvg::Tree::from_data(data, &usvg::Options::default(), &resolvers).map_err(|e| e.to_string())
}

/// The pictures drawn, by region id: their textures, made when a picture is first shown
/// and, for an SVG, again at each new size.
#[derive(Default)]
pub struct Pictures {
    entries: HashMap<u64, Entry>,
}

struct Entry {
    /// The bytes the entry was made from: another picture in the same region (undo) makes
    /// a new one.
    data: Arc<[u8]>,
    look: Look,
    /// Whether it was drawn since the last [`Pictures::forget_unused`].
    used: bool,
}

enum Look {
    Raster(TextureHandle),
    Svg {
        tree: Box<usvg::Tree>,
        /// The texture last drawn and its size in pixels.
        drawn: Option<([usize; 2], TextureHandle)>,
    },
    /// Why the picture can't be shown.
    Failed(String),
}

impl Pictures {
    /// Paints `picture`, of the region `id`, filling `rect`. Why not, if it can't be read.
    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        id: u64,
        picture: &Picture,
        rect: Rect,
    ) -> Result<(), String> {
        let fresh = self
            .entries
            .get(&id)
            .is_none_or(|e| !Arc::ptr_eq(&e.data, &picture.data));
        if fresh {
            let look = decode(ctx, id, picture);
            self.entries.insert(
                id,
                Entry {
                    data: picture.data.clone(),
                    look,
                    used: true,
                },
            );
        }
        let Some(entry) = self.entries.get_mut(&id) else {
            return Ok(());
        };
        entry.used = true;
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        match &mut entry.look {
            Look::Raster(texture) => {
                painter.image(texture.id(), rect, uv, egui::Color32::WHITE);
                Ok(())
            }
            Look::Svg { tree, drawn } => {
                let max = ctx.input(|i| i.max_texture_side).min(8192) as f32;
                let pixels = (rect.size() * ctx.pixels_per_point())
                    .round()
                    .clamp(Vec2::splat(1.0), Vec2::splat(max));
                let size = [pixels.x as usize, pixels.y as usize];
                if drawn.as_ref().is_none_or(|(s, _)| *s != size) {
                    let image = render_svg(tree, size).ok_or("the picture is too large")?;
                    let name = format!("mathgui picture {id}");
                    *drawn = Some((size, ctx.load_texture(name, image, TextureOptions::LINEAR)));
                }
                if let Some((_, texture)) = drawn {
                    painter.image(texture.id(), rect, uv, egui::Color32::WHITE);
                }
                Ok(())
            }
            Look::Failed(reason) => Err(reason.clone()),
        }
    }

    /// Forgets the textures of pictures not drawn since the last call (regions removed).
    pub fn forget_unused(&mut self) {
        self.entries.retain(|_, e| std::mem::take(&mut e.used));
    }
}

/// The look of `picture`: a PNG's or JPEG's pixels in a texture (scaled down to the largest
/// texture the GPU takes), an SVG parsed, or why it can't be read.
fn decode(ctx: &egui::Context, id: u64, picture: &Picture) -> Look {
    let failed =
        |e: &dyn std::fmt::Display| Look::Failed(format!("the picture can't be read: {e}"));
    match picture.format {
        Format::Png | Format::Jpeg => {
            let format = image_format(picture.format);
            let image = match image::load_from_memory_with_format(&picture.data, format) {
                Ok(image) => image,
                Err(e) => return failed(&e),
            };
            let max = ctx.input(|i| i.max_texture_side) as u32;
            let image = if image.width() > max || image.height() > max {
                image.resize(max, max, image::imageops::FilterType::Triangle)
            } else {
                image
            };
            let rgba = image.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let pixels = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            let name = format!("mathgui picture {id}");
            Look::Raster(ctx.load_texture(name, pixels, TextureOptions::LINEAR))
        }
        Format::Svg => match svg_tree(&picture.data) {
            Ok(tree) => Look::Svg {
                tree: Box::new(tree),
                drawn: None,
            },
            Err(e) => failed(&e),
        },
    }
}

/// An SVG drawn into `size` pixels, stretched to fill them.
fn render_svg(tree: &usvg::Tree, size: [usize; 2]) -> Option<ColorImage> {
    let (w, h) = (u32::try_from(size[0]).ok()?, u32::try_from(size[1]).ok()?);
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    let natural = tree.size();
    let transform =
        tiny_skia::Transform::from_scale(w as f32 / natural.width(), h as f32 / natural.height());
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied(size, pixmap.data()))
}

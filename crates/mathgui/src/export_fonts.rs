//! The fonts exported files take their characters' glyphs from.

use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

use eframe::egui::{FontDefinitions, FontFamily};
use mathgui_layout::Face;
use mathgui_layout::font::{self, glyph_index};
use usvg::fontdb;

/// A character's glyph in a font.
pub struct Found {
    /// Tells the font from the others found.
    pub name: String,
    /// The font's file, and which font in it.
    pub data: Cow<'static, [u8]>,
    pub index: u32,
    pub glyph: u32,
}

/// The glyph of `c`, laid out in `face`: in the face's own font, then in those the screen falls
/// back to, then in the system's. `None` if no font has one.
pub fn find(face: Face, c: char) -> Option<Found> {
    let own = match face {
        Face::Math => font::STIX_TWO_MATH,
        Face::Regular => font::STIX_TWO_TEXT,
        Face::Italic => font::STIX_TWO_TEXT_ITALIC,
        Face::Bold => font::STIX_TWO_TEXT_BOLD,
        Face::BoldItalic => font::STIX_TWO_TEXT_BOLD_ITALIC,
        Face::Mono => font::HACK,
    };
    for (face, data) in [(face, own), (Face::Math, font::STIX_TWO_MATH)] {
        if let Some(glyph) = glyph_index(data, 0, c) {
            return Some(Found {
                name: format!("{face:?}"),
                data: data.into(),
                index: 0,
                glyph,
            });
        }
    }
    let fallbacks = &*FALLBACKS;
    let families = fallbacks.families.get(&FontFamily::Proportional);
    for name in families.into_iter().flatten() {
        if let Some(data) = fallbacks.font_data.get(name)
            && let bytes = (*data.font).as_ref()
            && let Some(glyph) = glyph_index(bytes, data.index, c)
        {
            return Some(Found {
                name: name.clone(),
                data: bytes.to_vec().into(),
                index: data.index,
                glyph,
            });
        }
    }
    SYSTEM_FONTS.faces().find_map(|info| {
        SYSTEM_FONTS.with_face_data(info.id, |data, index| {
            Some(Found {
                name: format!("{}", info.id),
                glyph: glyph_index(data, index, c)?,
                data: data.to_vec().into(),
                index,
            })
        })?
    })
}

/// egui's fonts, which the screen shows characters in that the text's lack.
static FALLBACKS: LazyLock<FontDefinitions> = LazyLock::new(FontDefinitions::default);

/// The system's fonts, for SVG pictures' text and characters no other font has; loaded when
/// first needed.
pub static SYSTEM_FONTS: LazyLock<Arc<fontdb::Database>> = LazyLock::new(|| {
    let mut fonts = fontdb::Database::new();
    fonts.load_system_fonts();
    Arc::new(fonts)
});

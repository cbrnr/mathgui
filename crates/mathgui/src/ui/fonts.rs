//! The interface's fonts: the system's where MathGUI can use it (macOS's and Windows's;
//! Linux has no one font file for it), egui's own elsewhere, with macOS's font for its
//! shortcut symbols as the last fallback; and the fonts formulas and text regions are set
//! in.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontTweak};
use eframe::epaint::text::VariationCoords;
use mathgui_layout::Face;

/// Sets the interface's fonts: egui's own, or with `system` the system's interface font
/// (SF Pro on macOS, Segoe UI on Windows) in front of them, egui's staying for glyphs it
/// lacks, and left out where there is none or it can't be read. egui puts them in use as
/// the next frame begins.
pub fn apply_fonts(ctx: &egui::Context, system: bool) {
    let mut fonts = FontDefinitions::default();
    if let Some(bytes) = system.then(system_font).flatten() {
        let name = "System".to_owned();
        fonts.font_data.insert(
            name.clone(),
            Arc::new(FontData::from_owned(bytes).tweak(text_cut())),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, name);
    }
    add_symbol_font(&mut fonts);
    add_math_font(&mut fonts);
    add_text_fonts(&mut fonts);
    ctx.set_fonts(fonts);
}

/// The family formulas are drawn in (see [`mathgui_layout`]).
pub fn math_family() -> FontFamily {
    FontFamily::Name("math".into())
}

/// Adds the math font as [`math_family`], with the interface's fonts as fallbacks for
/// characters it lacks, and as the last fallback of the interface's own: text mode and
/// messages show `∠`, which they may lack.
fn add_math_font(fonts: &mut FontDefinitions) {
    let name = "STIX Two Math".to_owned();
    fonts.font_data.insert(
        name.clone(),
        Arc::new(FontData::from_static(mathgui_layout::STIX_TWO_MATH)),
    );
    let fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fonts.families.insert(
        math_family(),
        std::iter::once(name.clone()).chain(fallbacks).collect(),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(family).or_default().push(name.clone());
    }
}

/// The family the glyphs of `face` are drawn in (see [`mathgui_layout::Face`]).
pub fn face_family(face: Face) -> FontFamily {
    let name = match face {
        Face::Math => return math_family(),
        Face::Mono => return FontFamily::Monospace,
        Face::Regular => "text",
        Face::Italic => "text italic",
        Face::Bold => "text bold",
        Face::BoldItalic => "text bold italic",
    };
    FontFamily::Name(name.into())
}

/// Adds the faces of STIX Two Text as the families of [`face_family`], with the math font
/// and then the interface's fonts as fallbacks, as the layout measures them.
fn add_text_fonts(fonts: &mut FontDefinitions) {
    let math = fonts
        .families
        .get(&math_family())
        .cloned()
        .unwrap_or_default();
    for (face, data) in [
        (Face::Regular, mathgui_layout::font::STIX_TWO_TEXT),
        (Face::Italic, mathgui_layout::font::STIX_TWO_TEXT_ITALIC),
        (Face::Bold, mathgui_layout::font::STIX_TWO_TEXT_BOLD),
        (
            Face::BoldItalic,
            mathgui_layout::font::STIX_TWO_TEXT_BOLD_ITALIC,
        ),
    ] {
        let family = face_family(face);
        let FontFamily::Name(name) = &family else {
            continue;
        };
        let name = format!("STIX Two {name}");
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_static(data)));
        fonts.families.insert(
            family,
            std::iter::once(name).chain(math.iter().cloned()).collect(),
        );
    }
}

/// SF Pro as macOS shows it at the interface's sizes. A variable font whose default
/// instance is the display cut (optical size 28), with tighter spacing and thinner strokes,
/// which looks cramped and light at 13 points: macOS uses optical size 17, the axis's
/// smallest, for every size up to 17 points, and all of MathGUI's interface text is that small. Its
/// grade is raised to 500, as Core Text's font smoothing makes strokes heavier than egui
/// draws them: with it, text has as much ink as Core Text gives it, and the edges stay as
/// soft (grade, unlike weight, keeps the widths; a steeper coverage curve gives the ink too
/// but hardens the edges, so strokes look jagged). Segoe UI is no variable font; the tweak
/// changes nothing there.
fn text_cut() -> FontTweak {
    FontTweak {
        coords: VariationCoords::new([(b"opsz", 17.0), (b"GRAD", 500.0)]),
        ..Default::default()
    }
}

/// The system's interface font file, if MathGUI uses one and it can be read. Monospaced
/// text stays in egui's Hack, which the layout measures code in, so the system's monospaced
/// font isn't needed.
fn system_font() -> Option<Vec<u8>> {
    let path = if cfg!(target_os = "macos") {
        PathBuf::from("/System/Library/Fonts/SFNS.ttf")
    } else if cfg!(windows) {
        let windows = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        PathBuf::from(windows).join("Fonts").join("segoeui.ttf")
    } else {
        return None;
    };
    std::fs::read(path).ok()
}

/// Adds macOS's font for its shortcut symbols (⌘ ⌥ ⇧ and arrows) as the last font of each
/// family. egui's own fonts lack them, and the system font fallback eframe installs only
/// searches generic families, which lack them too; Lucida Grande is what macOS itself falls
/// back to. Elsewhere shortcuts are written as words ("Ctrl+O"), so nothing is needed.
fn add_symbol_font(fonts: &mut FontDefinitions) {
    #[cfg(target_os = "macos")]
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/LucidaGrande.ttc") {
        let name = "Lucida Grande".to_owned();
        fonts.font_data.insert(
            name.clone(),
            Arc::new(FontData::from_owned(bytes).tweak(text_cut())),
        );
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = fonts;
}

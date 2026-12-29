//! The fonts formulas and text are set in: an OpenType math font, its glyphs' measures and
//! the constants of its MATH table, in font units; and the faces of text regions.

use skrifa::charmap::Charmap;
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::GlyphMetrics;
use skrifa::outline::DrawSettings;
use skrifa::outline::pen::SvgPen;
use skrifa::raw::TableProvider as _;
use skrifa::raw::tables::math::MathValueRecord;
use skrifa::{FontRef, GlyphId, MetadataProvider as _};

/// STIX Two Math (SIL Open Font License 1.1, `assets/STIXTwo-OFL.txt`), the font formulas
/// are set in.
pub const STIX_TWO_MATH: &[u8] = include_bytes!("../assets/STIXTwoMath-Regular.ttf");

/// STIX Two Text (SIL Open Font License 1.1, `assets/STIXTwo-OFL.txt`), regular: the text
/// of text regions, which matches the math font.
pub const STIX_TWO_TEXT: &[u8] = include_bytes!("../assets/STIXTwoText-Regular.ttf");
pub const STIX_TWO_TEXT_ITALIC: &[u8] = include_bytes!("../assets/STIXTwoText-Italic.ttf");
pub const STIX_TWO_TEXT_BOLD: &[u8] = include_bytes!("../assets/STIXTwoText-Bold.ttf");
pub const STIX_TWO_TEXT_BOLD_ITALIC: &[u8] = include_bytes!("../assets/STIXTwoText-BoldItalic.ttf");

/// Hack (MIT license), egui's monospaced font: inline code in text regions.
pub const HACK: &[u8] = epaint_default_fonts::HACK_REGULAR;

/// The index of `c`'s glyph in font `index` of the font file `data`; `None` if the font has
/// none for it, or is none.
pub fn glyph_index(data: &[u8], index: u32, c: char) -> Option<u32> {
    let font = FontRef::from_index(data, index).ok()?;
    Some(font.charmap().map(c)?.to_u32())
}

/// The outline of `glyph` in font `index` of the font file `data`, as the data of an SVG path
/// in font units, y upward, and how many of these there are to the font's size. The path is empty
/// for a glyph without ink; `None` if the font can't be read.
pub fn glyph_outline(data: &[u8], index: u32, glyph: u32) -> Option<(String, f32)> {
    let font = FontRef::from_index(data, index).ok()?;
    let units = font
        .metrics(Size::unscaled(), LocationRef::default())
        .units_per_em;
    let mut pen = SvgPen::with_precision(0);
    if let Some(outline) = font.outline_glyphs().get(GlyphId::new(glyph)) {
        let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
        outline.draw(settings, &mut pen).ok()?;
    }
    Some((pen.to_string(), units.into()))
}

#[derive(Debug, thiserror::Error)]
pub enum FontError {
    #[error("not a math font: {0}")]
    Read(#[from] skrifa::raw::ReadError),
}

/// The constants of the MATH table that the layout uses, in font units (OpenType's
/// MathConstants, display style where it has two).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Constants {
    /// The size of scripts, as a fraction of the size of what they are attached to.
    pub script_scale: f32,
    /// The height of the math axis (the middle of fraction bars) above the baseline.
    pub axis_height: f32,
    pub superscript_shift_up: f32,
    pub superscript_baseline_drop_max: f32,
    pub superscript_bottom_min: f32,
    pub subscript_shift_down: f32,
    pub subscript_top_max: f32,
    pub subscript_baseline_drop_min: f32,
    pub space_after_script: f32,
    pub fraction_rule_thickness: f32,
    pub fraction_numerator_shift_up: f32,
    pub fraction_numerator_gap_min: f32,
    pub fraction_denominator_shift_down: f32,
    pub fraction_denominator_gap_min: f32,
    pub radical_rule_thickness: f32,
    pub radical_vertical_gap: f32,
    pub radical_extra_ascender: f32,
}

/// A glyph's measures, in font units: its advance and its ink above and below the
/// baseline (positive both).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlyphBox {
    pub advance: f32,
    pub ascent: f32,
    pub descent: f32,
}

/// A math font, ready to measure glyphs.
#[derive(Clone)]
pub struct MathFont<'a> {
    charmap: Charmap<'a>,
    metrics: GlyphMetrics<'a>,
    units_per_em: f32,
    constants: Constants,
}

impl<'a> MathFont<'a> {
    /// The font in `data`, which must have a MATH table.
    pub fn new(data: &'a [u8]) -> Result<MathFont<'a>, FontError> {
        let font = FontRef::new(data)?;
        let math = font.math()?.math_constants()?;
        let value = |record: &MathValueRecord| f32::from(record.value().to_i16());
        let percent = f32::from(math.script_percent_scale_down());
        let constants = Constants {
            script_scale: if percent > 0.0 { percent / 100.0 } else { 0.7 },
            axis_height: value(math.axis_height()),
            superscript_shift_up: value(math.superscript_shift_up()),
            superscript_baseline_drop_max: value(math.superscript_baseline_drop_max()),
            superscript_bottom_min: value(math.superscript_bottom_min()),
            subscript_shift_down: value(math.subscript_shift_down()),
            subscript_top_max: value(math.subscript_top_max()),
            subscript_baseline_drop_min: value(math.subscript_baseline_drop_min()),
            space_after_script: value(math.space_after_script()),
            fraction_rule_thickness: value(math.fraction_rule_thickness()),
            fraction_numerator_shift_up: value(math.fraction_numerator_display_style_shift_up()),
            fraction_numerator_gap_min: value(math.fraction_num_display_style_gap_min()),
            fraction_denominator_shift_down: value(
                math.fraction_denominator_display_style_shift_down(),
            ),
            fraction_denominator_gap_min: value(math.fraction_denom_display_style_gap_min()),
            radical_rule_thickness: value(math.radical_rule_thickness()),
            radical_vertical_gap: value(math.radical_display_style_vertical_gap()),
            radical_extra_ascender: value(math.radical_extra_ascender()),
        };
        Ok(MathFont {
            charmap: font.charmap(),
            metrics: font.glyph_metrics(Size::unscaled(), LocationRef::default()),
            units_per_em: f32::from(font.head()?.units_per_em()),
            constants,
        })
    }

    /// STIX Two Math, embedded.
    pub fn stix() -> MathFont<'static> {
        // The embedded file is a math font, which the tests check.
        MathFont::new(STIX_TWO_MATH).expect("the embedded font is a math font")
    }

    pub fn units_per_em(&self) -> f32 {
        self.units_per_em
    }

    pub fn constants(&self) -> &Constants {
        &self.constants
    }

    /// The measures of `c`'s glyph; `None` if the font has none for it.
    pub fn glyph(&self, c: char) -> Option<GlyphBox> {
        let id = self.charmap.map(c)?;
        let advance = self.metrics.advance_width(id).unwrap_or_default();
        let (ascent, descent) = self
            .metrics
            .bounds(id)
            .map_or((0.0, 0.0), |b| (b.y_max, -b.y_min));
        Some(GlyphBox {
            advance,
            ascent,
            descent,
        })
    }
}

/// Which font a glyph is drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Face {
    /// The math font.
    #[default]
    Math,
    Regular,
    Italic,
    Bold,
    BoldItalic,
    /// Monospaced, for code.
    Mono,
}

impl Face {
    /// The text face with `bold` and `italic` as given.
    pub fn text(bold: bool, italic: bool) -> Face {
        match (bold, italic) {
            (false, false) => Face::Regular,
            (false, true) => Face::Italic,
            (true, false) => Face::Bold,
            (true, true) => Face::BoldItalic,
        }
    }
}

/// A font for text: its glyphs' measures and its lines' extent above and below the
/// baseline, in font units.
#[derive(Clone)]
pub struct TextFont<'a> {
    charmap: Charmap<'a>,
    metrics: GlyphMetrics<'a>,
    units_per_em: f32,
    ascent: f32,
    descent: f32,
}

impl<'a> TextFont<'a> {
    pub fn new(data: &'a [u8]) -> Result<TextFont<'a>, FontError> {
        let font = FontRef::new(data)?;
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        Ok(TextFont {
            charmap: font.charmap(),
            metrics: font.glyph_metrics(Size::unscaled(), LocationRef::default()),
            units_per_em: f32::from(metrics.units_per_em),
            ascent: metrics.ascent,
            descent: -metrics.descent,
        })
    }

    /// The advance of `c`'s glyph, in ems; `None` if the font has none for it.
    pub fn advance(&self, c: char) -> Option<f32> {
        let id = self.charmap.map(c)?;
        Some(self.metrics.advance_width(id).unwrap_or_default() / self.units_per_em)
    }

    /// How far a line reaches above the baseline, in ems.
    pub fn ascent(&self) -> f32 {
        self.ascent / self.units_per_em
    }

    /// How far a line reaches below the baseline, in ems.
    pub fn descent(&self) -> f32 {
        self.descent / self.units_per_em
    }
}

/// The math font and the faces of text, embedded.
#[derive(Clone)]
pub struct Fonts {
    pub math: MathFont<'static>,
    regular: TextFont<'static>,
    italic: TextFont<'static>,
    bold: TextFont<'static>,
    bold_italic: TextFont<'static>,
    mono: TextFont<'static>,
}

impl Fonts {
    /// STIX Two Math, STIX Two Text and Hack.
    pub fn embedded() -> Fonts {
        // The embedded files are fonts, which the tests check.
        let text = |data| TextFont::new(data).expect("the embedded fonts are fonts");
        Fonts {
            math: MathFont::stix(),
            regular: text(STIX_TWO_TEXT),
            italic: text(STIX_TWO_TEXT_ITALIC),
            bold: text(STIX_TWO_TEXT_BOLD),
            bold_italic: text(STIX_TWO_TEXT_BOLD_ITALIC),
            mono: text(HACK),
        }
    }

    /// The text font of `face`; the regular face for the math font.
    pub fn text(&self, face: Face) -> &TextFont<'static> {
        match face {
            Face::Math | Face::Regular => &self.regular,
            Face::Italic => &self.italic,
            Face::Bold => &self.bold,
            Face::BoldItalic => &self.bold_italic,
            Face::Mono => &self.mono,
        }
    }

    /// The advance of `c` in `face`, in ems: from the math font where the face lacks it (as
    /// the app falls back to it), half an em where both do.
    pub fn advance(&self, face: Face, c: char) -> f32 {
        self.text(face).advance(c).unwrap_or_else(|| {
            self.math
                .glyph(c)
                .map_or(0.5, |g| g.advance / self.math.units_per_em())
        })
    }
}

//! The embedded math font and its MATH constants.

use mathgui_layout::MathFont;
use mathgui_layout::font::{Face, Fonts};

#[test]
fn the_embedded_font_is_a_math_font() {
    let font = MathFont::stix();
    assert_eq!(font.units_per_em(), 1000.0);
    let constants = font.constants();
    // STIX Two Math's own values, as its MATH table has them.
    assert_eq!(constants.script_scale, 0.7);
    assert!(
        (200.0..=300.0).contains(&constants.axis_height),
        "axis height {}",
        constants.axis_height
    );
    assert!(
        (40.0..=80.0).contains(&constants.fraction_rule_thickness),
        "fraction rule {}",
        constants.fraction_rule_thickness
    );
}

#[test]
fn glyphs_have_measures() {
    let font = MathFont::stix();
    let x = font.glyph('\u{1D465}').expect("math italic x");
    assert!(x.advance > 0.0 && x.ascent > 0.0);
    let paren = font.glyph('(').expect("parenthesis");
    assert!(paren.ascent > x.ascent && paren.descent > 0.0);
}

#[test]
fn a_file_without_a_math_table_is_refused() {
    assert!(MathFont::new(b"not a font").is_err());
}

#[test]
fn the_text_faces_differ_and_fall_back_to_the_math_font() {
    let fonts = Fonts::embedded();
    let regular = fonts.advance(Face::Regular, 'm');
    assert!(regular > 0.5 && regular < 1.0, "{regular}");
    assert_ne!(fonts.advance(Face::Bold, 'm'), regular);
    // Monospaced: as wide as a period.
    assert_eq!(
        fonts.advance(Face::Mono, 'm'),
        fonts.advance(Face::Mono, '.')
    );
    // A math sign the text font lacks is measured in the math font.
    let integral = fonts.advance(Face::Regular, '\u{222B}');
    assert!(integral > 0.0 && integral != 0.5, "{integral}");
    let line = fonts.text(Face::Regular);
    assert!(line.ascent() > 0.5 && line.descent() > 0.1);
}

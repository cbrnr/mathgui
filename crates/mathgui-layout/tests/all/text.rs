//! Text regions laid out: lines, headings, emphasis, lists, inline math and links.

use mathgui_core::look::Notation;
use mathgui_core::markdown::parse;
use mathgui_layout::{Face, Fonts, Item, Text, layout_text};

const SIZE: f32 = 15.0;

fn text(markdown: &str) -> Text {
    layout_text(
        &Fonts::embedded(),
        &parse(markdown),
        SIZE,
        Notation::default(),
    )
}

/// Each glyph: its character, x, baseline, size and face.
fn glyphs(text: &Text) -> Vec<(char, f32, f32, f32, Face)> {
    text.items
        .iter()
        .filter_map(|item| match *item {
            Item::Glyph {
                c,
                x,
                baseline,
                size,
                face,
            } => Some((c, x, baseline, size, face)),
            _ => None,
        })
        .collect()
}

fn glyph(text: &Text, c: char) -> (f32, f32, f32, Face) {
    let (_, x, baseline, size, face) = glyphs(text)
        .into_iter()
        .find(|g| g.0 == c)
        .unwrap_or_else(|| panic!("no glyph {c}"));
    (x, baseline, size, face)
}

#[test]
fn each_line_goes_below_the_one_before() {
    let laid = text("ab\ncd\n\nef");
    let (a_x, a_line, _, face) = glyph(&laid, 'a');
    let (c_x, c_line, _, _) = glyph(&laid, 'c');
    let (_, e_line, _, _) = glyph(&laid, 'e');
    assert_eq!(face, Face::Regular);
    assert_eq!(a_x, c_x);
    assert!(c_line > a_line);
    // An empty line between paragraphs is more space.
    assert!(e_line - c_line > c_line - a_line);
    assert!(laid.height > e_line && laid.width > 0.0);
    // Spaces have width but no glyph.
    assert!(glyphs(&text("a b")).iter().all(|g| g.0 != ' '));
}

#[test]
fn the_baseline_is_the_first_lines() {
    let laid = text("ab\ncd");
    assert_eq!(laid.baseline, glyph(&laid, 'a').1);
    let heading = text("# H\nx");
    assert_eq!(heading.baseline, glyph(&heading, 'H').1);
    assert!(heading.baseline > laid.baseline);
    // Without lines, an empty line's.
    let empty = text("");
    assert!(empty.baseline > 0.0 && empty.baseline < SIZE);
}

#[test]
fn emphasis_and_code_have_their_faces() {
    let laid = text("a **b** *c* ***d*** `e`");
    assert_eq!(glyph(&laid, 'a').3, Face::Regular);
    assert_eq!(glyph(&laid, 'b').3, Face::Bold);
    assert_eq!(glyph(&laid, 'c').3, Face::Italic);
    assert_eq!(glyph(&laid, 'd').3, Face::BoldItalic);
    let (_, _, size, face) = glyph(&laid, 'e');
    assert_eq!(face, Face::Mono);
    assert!(size < SIZE);
}

#[test]
fn a_heading_is_larger_and_bold() {
    let laid = text("# H\n## I\nj");
    let (_, _, h_size, h_face) = glyph(&laid, 'H');
    let (_, _, i_size, _) = glyph(&laid, 'I');
    assert_eq!(h_face, Face::Bold);
    assert!(h_size > i_size && i_size > SIZE);
}

#[test]
fn list_items_are_indented_after_their_marker() {
    let laid = text("- a\n10. b\nc");
    let (bullet_x, ..) = glyph(&laid, '\u{2022}');
    let (a_x, ..) = glyph(&laid, 'a');
    let (b_x, ..) = glyph(&laid, 'b');
    let (c_x, ..) = glyph(&laid, 'c');
    assert!(bullet_x < a_x);
    assert_eq!(c_x, 0.0);
    // Items line up, unless a marker is too wide for the indent.
    assert!(b_x >= a_x);
}

#[test]
fn inline_math_is_typeset() {
    let laid = text("area $A = r^2$ here");
    // Math italic A, raised 2 in the math font.
    let (a_x, a_line, _, a_face) = glyph(&laid, '\u{1D434}');
    let (_, two_line, two_size, _) = glyph(&laid, '2');
    let (h_x, ..) = glyph(&laid, 'h');
    assert_eq!(a_face, Face::Math);
    assert!(two_line < a_line && two_size < SIZE);
    assert!(h_x > a_x);
}

#[test]
fn a_link_is_underlined_and_can_be_found() {
    let laid = text("see [docs](https://example.org) now");
    let [link] = laid.links.as_slice() else {
        panic!("one link: {:?}", laid.links);
    };
    assert_eq!(link.url, "https://example.org");
    let inside = &laid.items[link.items.clone()];
    assert!(inside.iter().any(|item| matches!(item, Item::Rule(_))));
    assert_eq!(
        inside
            .iter()
            .filter(|item| matches!(item, Item::Glyph { .. }))
            .count(),
        4
    );
    let (d_x, d_line, ..) = glyph(&laid, 'd');
    assert_eq!(
        laid.link_at(d_x + 1.0, d_line - 2.0).map(|l| &l.url),
        Some(&link.url)
    );
    let (n_x, n_line, ..) = glyph(&laid, 'n');
    assert!(laid.link_at(n_x + 1.0, n_line - 2.0).is_none());
}

//! Help while formulas are read and edited: where a name comes from, the partners of brackets,
//! and commands being typed.

use eframe::egui::{self, Color32, Key, Pos2, Rect, Shape, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mathgui::app::App;
use mathgui::settings::FormulaMode;
use mathgui_core::worksheet::{Content, Region};

use crate::ui::{
    calculate, click, click_page, command, press, press_command, shapes, type_formulas, type_text,
    window_in,
};

/// Whether a tooltip labeled `label` is shown, beside the regions with that text.
fn told(harness: &Harness<'_, App>, label: &str) -> bool {
    let regions = &harness.state().sheet().worksheet().regions;
    let named = |region: &&Region| matches!(&region.content, Content::Math(t) if t == label);
    harness.query_all_by_label(label).count() > regions.iter().filter(named).count()
}

fn rect(harness: &Harness<'_, App>, index: usize) -> Rect {
    harness.state().sheet().region_rect(index).expect("drawn")
}

/// Whether region `index` has an outline in the accent color.
fn outlined(harness: &Harness<'_, App>, index: usize) -> bool {
    let around = rect(harness, index);
    let colored = |color: Color32| color.r() != color.g();
    shapes(harness).into_iter().any(|shape| match shape {
        Shape::Rect(shape) => {
            shape.rect.contains_rect(around)
                && shape.rect.width() < around.width() + 40.0
                && colored(shape.stroke.color)
        }
        _ => false,
    })
}

/// Points at `at` and waits for a tooltip.
fn point_at(harness: &mut Harness<'_, App>, at: Pos2) {
    harness.hover_at(at - vec2(1.0, 0.0));
    harness.step();
    harness.hover_at(at);
    harness.run_steps(6);
}

fn picture(harness: &mut Harness<'_, App>, name: &str) {
    if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        for (look, theme) in [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)] {
            harness.ctx.set_theme(theme);
            harness.run_steps(3);
            let path = std::path::Path::new(&dir).join(format!("{name}-{look}.png"));
            harness
                .render()
                .expect("a picture")
                .save(path)
                .expect("written");
        }
        harness.ctx.set_theme(egui::Theme::Light);
        harness.run_steps(3);
    }
}

#[test]
fn a_name_pointed_at_shows_its_value_and_where_it_is_defined() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        type_formulas(
            &mut harness,
            &["h_max := 150 m", "f(x) := x^2 + 1", "h_max/f(2) ="],
        );
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        harness.run_steps(4);
        let formula = rect(&harness, 2);
        assert!(!told(&harness, "h_max = 150 m"));
        // The numerator.
        point_at(
            &mut harness,
            pos2(formula.left() + 20.0, formula.top() + 8.0),
        );
        assert!(told(&harness, "h_max = 150 m"), "{mode:?}");
        assert!(outlined(&harness, 0) && !outlined(&harness, 1));
        picture(&mut harness, &format!("definition-{mode:?}"));
        // The function in the denominator, at once.
        point_at(
            &mut harness,
            pos2(formula.left() + 9.0, formula.bottom() - 8.0),
        );
        assert!(told(&harness, "f(x) := x^2 + 1"), "{mode:?}");
        assert!(outlined(&harness, 1) && !outlined(&harness, 0));
        // The number after it is no name.
        point_at(&mut harness, formula.right_center() - vec2(4.0, 0.0));
        assert!(!told(&harness, "f(x) := x^2 + 1"));
        assert!(!outlined(&harness, 1));
        // While it is edited, too.
        click(&mut harness, formula.center());
        press(&mut harness, Key::End);
        harness.run_steps(4);
        let formula = rect(&harness, 2);
        let name = match mode {
            FormulaMode::Graphical => pos2(formula.left() + 20.0, formula.top() + 8.0),
            FormulaMode::Text => pos2(formula.left() + 20.0, formula.center().y),
        };
        point_at(&mut harness, name);
        assert!(told(&harness, "h_max = 150 m"), "{mode:?} edited");
    }
}

#[test]
fn the_caret_resting_on_a_name_outlines_its_definition() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        type_formulas(&mut harness, &["a := 1", "b := 2"]);
        type_text(&mut harness, "2 + a");
        // Not at once.
        assert!(!outlined(&harness, 0), "{mode:?}");
        harness.run_steps(4);
        assert!(outlined(&harness, 0) && !outlined(&harness, 1), "{mode:?}");
        assert!(!told(&harness, "a = 1"));
        type_text(&mut harness, " + 3");
        harness.run_steps(4);
        assert!(!outlined(&harness, 0), "{mode:?}");
    }
}

/// The error's color in light mode.
const ERROR: Color32 = Color32::from_rgb(200, 30, 30);

/// The colors the characters of the formula edited are drawn in, each once.
fn colors(harness: &Harness<'_, App>, index: usize) -> Vec<Color32> {
    let around = rect(harness, index);
    let mut colors = Vec::new();
    for shape in shapes(harness) {
        if let Shape::Text(text) = shape
            && around
                .expand(2.0)
                .contains(text.visual_bounding_rect().center())
        {
            for section in &text.galley.job.sections {
                let color = match section.format.color {
                    Color32::PLACEHOLDER => text.fallback_color,
                    color => color,
                };
                if !section.byte_range.is_empty() && !colors.contains(&color) {
                    colors.push(color);
                }
            }
        }
    }
    colors
}

#[test]
fn a_command_being_typed_is_muted_and_one_that_is_none_red() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        harness.ctx.set_theme(egui::Theme::Light);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "\\alph");
        calculate(&mut harness);
        harness.run_steps(2);
        assert_eq!(colors(&harness, 0), [Color32::from_gray(100)], "{mode:?}");
        // What is wrong is only that it isn't finished.
        assert!(harness.query_by_label_contains("is no command").is_none());
        type_text(&mut harness, "x");
        calculate(&mut harness);
        harness.run_steps(2);
        assert_eq!(colors(&harness, 0), [ERROR], "{mode:?}");
        assert!(harness.query_by_label_contains("is no command").is_some());
        picture(&mut harness, &format!("command-{mode:?}"));
        press_command(&mut harness, command(), Key::A);
        type_text(&mut harness, "\\alpha ");
        assert_eq!(colors(&harness, 0), [Color32::from_gray(10)], "{mode:?}");
    }
}

/// The boxes behind characters of the text field, but for the selection: their middles.
fn marked(harness: &Harness<'_, App>) -> usize {
    let around = rect(harness, 0).expand(2.0);
    let small = |r: Rect| r.width() > 5.0 && r.width() < 14.0 && r.height() > 10.0;
    let boxes = shapes(harness).into_iter().filter(|shape| match shape {
        Shape::Rect(shape) => around.contains_rect(shape.rect) && small(shape.rect),
        _ => false,
    });
    boxes.count()
}

#[test]
fn a_bracket_at_the_caret_and_its_partner_are_marked_in_text_mode() {
    let mut harness = window_in(FormulaMode::Text);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "2*(");
    harness.run_steps(2);
    assert_eq!(marked(&harness), 0);
    type_text(&mut harness, "3 + sqrt(4))");
    harness.run_steps(2);
    assert_eq!(marked(&harness), 2);
    picture(&mut harness, "brackets");
    // One too many has no partner.
    type_text(&mut harness, ")");
    harness.run_steps(2);
    assert_eq!(marked(&harness), 1);
    press(&mut harness, Key::Home);
    harness.run_steps(2);
    assert_eq!(marked(&harness), 0);
}

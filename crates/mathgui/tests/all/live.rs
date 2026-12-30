//! The result beside the formula edited.

use eframe::egui::{Key, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use mathgui::action::Action;
use mathgui::app::App;
use mathgui::settings::FormulaMode;
use mathgui_core::worksheet::Content;

use crate::arrange::{edge, selected, window_with};
use crate::pages::perform;
use crate::ui::{calculate, click, click_page, press, regions, type_text, window_in};

const MODES: [FormulaMode; 2] = [FormulaMode::Graphical, FormulaMode::Text];

/// The result beside the formula edited, and where it is.
fn live(harness: &Harness<'_, App>) -> Option<(String, Rect)> {
    let node = harness.query_by_label_contains("Result: ")?;
    let label = node.accesskit_node().value()?;
    Some((label.replace("Result: ", ""), node.rect()))
}

fn value(harness: &Harness<'_, App>) -> Option<String> {
    live(harness).map(|(value, _)| value)
}

/// A window with a formula begun at the page's left top.
fn typing(mode: FormulaMode, text: &str) -> Harness<'static, App> {
    let mut harness = window_in(mode);
    click_page(&mut harness, pos2(72.0, 96.0));
    enter(&mut harness, text);
    harness
}

fn enter(harness: &mut Harness<'_, App>, text: &str) {
    for key in text.chars() {
        type_text(harness, &key.to_string());
    }
    calculate(harness);
}

fn formula(harness: &Harness<'_, App>) -> String {
    match &regions(harness)[0].content {
        Content::Math(text) => text.clone(),
        other => panic!("no formula: {other:?}"),
    }
}

#[test]
fn a_formula_edited_has_its_result_beside_its_frame() {
    for mode in MODES {
        let mut harness = typing(mode, "1+2");
        // Only a formula that asks for its result has one.
        assert_eq!(value(&harness), None, "{mode:?}");
        enter(&mut harness, "=");
        let (shown, at) = live(&harness).expect("a result");
        assert_eq!(shown, "3", "{mode:?}");
        let region = harness.state().sheet().region_rect(0).expect("drawn");
        assert!(at.left() > region.right() + 4.0, "{mode:?}");
        assert!(region.y_range().contains(at.center().y), "{mode:?}");
        // It follows the typing.
        press(&mut harness, Key::ArrowLeft);
        enter(&mut harness, "*7");
        assert_eq!(value(&harness).as_deref(), Some("15"), "{mode:?}");
        assert_eq!(formula(&harness).replace(' ', ""), "1+2*7=");
        // Once the formula is left, its result is a part of it again.
        press(&mut harness, Key::Enter);
        calculate(&mut harness);
        assert_eq!(value(&harness), None, "{mode:?}");
    }
}

#[test]
fn a_result_in_a_unit_is_whole_beside_the_frame() {
    for mode in MODES {
        let mut harness = typing(mode, "1 m/s");
        press(&mut harness, Key::End);
        enter(&mut harness, "=km/h");
        assert_eq!(value(&harness).as_deref(), Some("3.6 km/h"), "{mode:?}");
        // A definition has a result only where it asks for one.
        assert_eq!(value(&typing(mode, "a:=5 m")), None, "{mode:?}");
        let definition = typing(mode, "a:=5 m=");
        assert_eq!(value(&definition).as_deref(), Some("5 m"), "{mode:?}");
    }
}

#[test]
fn the_last_result_stays_while_a_formula_is_unfinished() {
    for mode in MODES {
        let mut harness = typing(mode, "6=");
        press(&mut harness, Key::ArrowLeft);
        enter(&mut harness, "*");
        assert_eq!(value(&harness).as_deref(), Some("6"), "{mode:?}");
        enter(&mut harness, "7");
        assert_eq!(value(&harness).as_deref(), Some("42"), "{mode:?}");
        // A formula that is finished but fails has an error in its place.
        enter(&mut harness, "*x");
        assert_eq!(value(&harness), None, "{mode:?}");
    }
}

#[test]
fn another_formula_does_not_begin_with_the_last_result() {
    for mode in MODES {
        let mut harness = typing(mode, "6=");
        assert!(value(&harness).is_some());
        click_page(&mut harness, pos2(72.0, 200.0));
        enter(&mut harness, "2*");
        assert_eq!(value(&harness), None, "{mode:?}");
    }
}

#[test]
fn a_click_on_the_result_selects_the_formula() {
    for mode in MODES {
        let mut harness = typing(mode, "1+2=");
        let (_, at) = live(&harness).expect("a result");
        click(&mut harness, at.center());
        harness.run_steps(2);
        assert_eq!(selected(&harness), [0], "{mode:?}");
        assert_eq!(value(&harness), None, "{mode:?}");
        assert_eq!(regions(&harness).len(), 1, "{mode:?}");
    }
}

#[test]
fn the_decimals_of_the_result_change_while_it_is_edited() {
    let mut harness = window_with(&[(72.0, 72.0, "10/3 =")]);
    let inside: Pos2 = edge(&harness, 0) + vec2(8.0, 0.0);
    click(&mut harness, inside);
    calculate(&mut harness);
    let before = value(&harness).expect("a result");
    perform(&mut harness, Action::FewerDecimals);
    calculate(&mut harness);
    let after = value(&harness).expect("a result");
    assert_eq!(after.len(), before.len() - 1, "{before} {after}");
}

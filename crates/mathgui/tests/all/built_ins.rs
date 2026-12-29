//! The window that lists what the language has built in.

use eframe::egui::{Key, Theme, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use mathgui::action::Action;
use mathgui::app::App;
use mathgui::settings::FormulaMode;
use mathgui::ui::Overlay;
use mathgui::ui::sheet::Shown;
use mathgui_core::worksheet::Content;

use crate::ui::{
    calculate, click, click_button, click_page, math, press, regions, type_formulas, type_text,
    window_in,
};

const MODES: [FormulaMode; 2] = [FormulaMode::Graphical, FormulaMode::Text];

fn open(harness: &mut Harness<'_, App>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::BuiltIns);
    harness.run_steps(6);
}

fn is_open(harness: &Harness<'_, App>) -> bool {
    harness.query_by_label("Functions").is_some()
}

#[test]
fn a_function_goes_into_the_formula_edited_which_is_typed_on() {
    for mode in MODES {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "2*");
        open(&mut harness);
        assert_eq!(harness.state().active_window(), Some(Overlay::BuiltIns));
        click_button(&mut harness, "Functions");
        click_button(&mut harness, "exp(x): Exponential Function");
        // The window stays, the worksheet has the keyboard.
        assert!(is_open(&harness));
        assert_eq!(harness.state().active_window(), None);
        type_text(&mut harness, "3");
        press(&mut harness, Key::Enter);
        assert_eq!(
            regions(&harness),
            [math(72.0, 72.0, "2*exp(3)")],
            "{mode:?}"
        );
    }
}

#[test]
fn a_search_finds_names_and_meanings_and_return_takes_the_first() {
    for mode in MODES {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "5");
        open(&mut harness);
        // The search field has the keyboard, not the formula.
        type_text(&mut harness, "press");
        for unit in ["Pa: Pascal", "psi: Pound-Force per Square Inch"] {
            assert!(harness.query_by_label(unit).is_some(), "{unit}");
        }
        assert!(harness.query_by_label("N: Newton").is_some());
        assert!(harness.query_by_label("m: Meter").is_none());
        type_text(&mut harness, "urexyz");
        assert!(harness.query_by_label("Nothing found.").is_some());
        for _ in 0..11 {
            press(&mut harness, Key::Backspace);
        }
        // What is written so comes before what only begins so.
        type_text(&mut harness, "m");
        let top = |label: &str| harness.get_by_label(label).rect().top();
        assert!(top("m: Meter") < top("m_e: Electron Mass"));
        press(&mut harness, Key::Backspace);
        type_text(&mut harness, "psi");
        press(&mut harness, Key::Enter);
        harness.run_steps(2);
        press(&mut harness, Key::Enter);
        assert_eq!(regions(&harness), [math(72.0, 72.0, "5 psi")], "{mode:?}");
    }
}

#[test]
fn a_unit_with_a_prefix_finds_both() {
    let mut harness = window_in(FormulaMode::Graphical);
    open(&mut harness);
    type_text(&mut harness, "kPa");
    assert!(harness.query_by_label("Pa: Pascal").is_some());
    assert!(harness.query_by_label("k: Kilo").is_some());
    assert!(harness.query_by_label("k_B: Boltzmann Constant").is_none());
}

#[test]
fn a_physical_constant_is_defined_at_the_insertion_point() {
    for mode in MODES {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        open(&mut harness);
        click_button(&mut harness, "g: Standard Gravity");
        assert_eq!(regions(&harness), [math(72.0, 72.0, "g := 9.80665 m/s^2")]);
        // The insertion point goes on below.
        let point = harness.state().sheet().point().expect("an insertion point");
        assert_eq!(point.x, 72.0);
        assert!(point.y > 72.0);
        click_button(&mut harness, "c: Speed of Light");
        assert_eq!(regions(&harness).len(), 2);
        assert_eq!(regions(&harness)[1].y, point.y);
    }
}

#[test]
fn a_physical_constant_in_a_formula_is_defined_above_it_once() {
    for mode in MODES {
        let mut harness = window_in(mode);
        type_formulas(&mut harness, &["m := 2 kg"]);
        let at = harness.state().sheet().point().expect("an insertion point");
        type_text(&mut harness, "m*");
        open(&mut harness);
        click_button(&mut harness, "q_e: Elementary Charge");
        type_text(&mut harness, "*");
        click_button(&mut harness, "q_e: Elementary Charge");
        press(&mut harness, Key::End);
        type_text(&mut harness, "=");
        press(&mut harness, Key::Enter);
        let regions = regions(&harness);
        assert_eq!(regions.len(), 3, "{mode:?}");
        assert_eq!(regions[1].content, Content::Math("m*q_e*q_e =".into()));
        let defined = "q_e := 1.602176634e-19 C";
        assert_eq!(regions[2].content, Content::Math(defined.into()));
        assert_eq!((regions[2].x, regions[2].y), (at.x, at.y));
        assert!(regions[1].y > at.y);
        calculate(&mut harness);
        let shown = harness.state().sheet().shown(1);
        assert!(matches!(shown, Shown::Value(_)), "{shown:?}");
    }
}

#[test]
fn a_text_region_takes_names_but_no_functions_or_definitions() {
    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "\"An angle in ");
    open(&mut harness);
    let disabled = |harness: &Harness<'_, App>, label: &str| {
        harness.get_by_label(label).accesskit_node().is_disabled()
    };
    assert!(disabled(&harness, "g: Standard Gravity"));
    assert!(!disabled(&harness, "π: Circle Constant"));
    type_text(&mut harness, "degree");
    click_button(&mut harness, "°: Degree");
    type_text(&mut harness, ".");
    assert_eq!(
        regions(&harness)[0].content,
        Content::Text("An angle in °.".into())
    );
}

#[test]
fn esc_closes_the_window_and_the_formula_goes_on() {
    for mode in MODES {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "2*x");
        press(&mut harness, Key::ArrowLeft);
        open(&mut harness);
        type_text(&mut harness, "volt");
        press(&mut harness, Key::Escape);
        harness.run_steps(6);
        assert!(!is_open(&harness));
        type_text(&mut harness, "3");
        press(&mut harness, Key::Enter);
        assert_eq!(regions(&harness), [math(72.0, 72.0, "2*3x")], "{mode:?}");
    }
}

#[test]
fn a_click_on_the_page_ends_the_editing_the_window_kept() {
    for mode in MODES {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "2 + 1");
        open(&mut harness);
        assert_eq!(harness.state().sheet().editing(), Some(0));
        let at = harness.state().sheet().on_screen(pos2(72.0, 200.0));
        click(&mut harness, at);
        harness.run_steps(4);
        assert_eq!(harness.state().sheet().editing(), None, "{mode:?}");
        // What is edited next is not taken for what had the keyboard before.
        type_text(&mut harness, "7*");
        click_button(&mut harness, "π: Circle Constant");
        press(&mut harness, Key::Enter);
        let regions = regions(&harness);
        assert_eq!(regions[0], math(72.0, 72.0, "2 + 1"));
        assert_eq!(regions[1].content, Content::Math("7*π".into()));
    }
}

#[test]
fn screenshots() {
    let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    for (name, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
        let mut harness = window_in(FormulaMode::Graphical);
        harness.set_size(vec2(1000.0, 700.0));
        let ctx = harness.ctx.clone();
        harness.state_mut().perform(&ctx, Action::TogglePalette);
        harness.ctx.set_theme(theme);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "2*");
        open(&mut harness);
        for tab in ["Constants", "Functions", "Units", "Prefixes", "Search"] {
            if tab == "Search" {
                open(&mut harness);
                type_text(&mut harness, "m");
            } else {
                harness.get_all_by_label(tab).last().expect("a tab").click();
            }
            harness.run_steps(4);
            let image = harness.render().expect("a screenshot");
            let file = dir.join(format!("built-ins-{tab}-{name}.png"));
            image.save(file).expect("the screenshot is written");
        }
    }
}

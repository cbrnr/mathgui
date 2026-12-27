//! Plots put on the page and edited in their panel.

use eframe::egui::{Key, Modifiers, Pos2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mathgui::action::Action;
use mathgui::app::App;
use mathgui::settings::FormulaMode;
use mathgui_core::plot::{Field, Plot, Said};
use mathgui_core::worksheet::{Content, Worksheet};

use crate::arrange::{selected, window_of};
use crate::ui::{
    calculate, click, click_button, click_page, command, double_click, press, press_command,
    regions, type_text, window_in, window_stepping,
};

const BOTH: [FormulaMode; 2] = [FormulaMode::Graphical, FormulaMode::Text];

fn perform(harness: &mut Harness<'_, App>, action: Action) {
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, action);
    harness.run_steps(2);
}

/// A window with a new plot, its first formula edited in `mode`.
fn window_with_plot(mode: FormulaMode) -> Harness<'static, App> {
    let mut harness = window_in(mode);
    click_page(&mut harness, pos2(72.0, 96.0));
    perform(&mut harness, Action::InsertPlot);
    harness
}

/// The only plot on the page.
fn plot(harness: &Harness<'_, App>) -> Plot {
    match &regions(harness)[..] {
        [region] => match &region.content {
            Content::Plot(plot) => (**plot).clone(),
            other => panic!("not a plot: {other:?}"),
        },
        other => panic!("not one region: {other:?}"),
    }
}

fn formulas(harness: &Harness<'_, App>) -> Vec<String> {
    let curves = plot(harness).curves;
    curves.into_iter().map(|curve| curve.formula).collect()
}

fn field(harness: &Harness<'_, App>) -> Option<Field> {
    harness.state().sheet().field()
}

/// Clicks what the panel shows as `label`.
fn click_shown(harness: &mut Harness<'_, App>, label: &str) {
    let at = harness.get_by_label(label).rect().center();
    click(harness, at);
}

fn undo(harness: &mut Harness<'_, App>) {
    press_command(harness, command(), Key::Z);
}

#[test]
fn a_new_plot_is_filled_in_from_the_keyboard() {
    for mode in BOTH {
        let mut harness = window_with_plot(mode);
        assert_eq!(field(&harness), Some(Field::Curve(0)));
        type_text(&mut harness, "x^2 for x in 0..3");
        press(&mut harness, Key::Enter);
        type_text(&mut harness, "0->1+2i->5");
        assert_eq!(
            formulas(&harness),
            ["x^2 for x in 0..3", "0 -> 1 + 2i -> 5"],
            "{mode:?}"
        );
        // Tab goes on past the line for a new formula to the axes.
        press(&mut harness, Key::Tab);
        press(&mut harness, Key::Tab);
        assert_eq!(field(&harness), Some(Field::X(Said::From)));
        type_text(&mut harness, "-1");
        press(&mut harness, Key::Tab);
        type_text(&mut harness, "4 ");
        for _ in 0..5 {
            press(&mut harness, Key::Tab);
        }
        assert_eq!(field(&harness), Some(Field::Y(Said::Unit)));
        press(&mut harness, Key::Tab);
        type_text(&mut harness, "Gain");
        harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
        harness.run_steps(2);
        assert_eq!(field(&harness), Some(Field::Y(Said::Unit)));
        press(&mut harness, Key::Escape);
        assert_eq!(field(&harness), None);
        assert_eq!(selected(&harness), [0]);
        let plot = plot(&harness);
        assert_eq!(plot.x.from.as_deref(), Some("-1"));
        assert_eq!(plot.x.to.as_deref(), Some("4"));
        assert_eq!(plot.y.name.as_deref(), Some("Gain"));
        // Each text is undone on its own, the first with the plot.
        undo(&mut harness);
        assert_eq!(self::plot(&harness).y.name, None);
        for _ in 0..3 {
            undo(&mut harness);
        }
        assert_eq!(formulas(&harness), ["x^2 for x in 0..3"]);
        undo(&mut harness);
        assert_eq!(regions(&harness), []);
    }
}

#[test]
fn a_plot_left_empty_is_removed() {
    for mode in BOTH {
        let mut harness = window_with_plot(mode);
        press(&mut harness, Key::Escape);
        assert_eq!(regions(&harness), []);
        // By a click beside it, too.
        click_page(&mut harness, pos2(72.0, 96.0));
        perform(&mut harness, Action::InsertPlot);
        type_text(&mut harness, "x");
        press(&mut harness, Key::Backspace);
        click_page(&mut harness, pos2(480.0, 96.0));
        assert_eq!(regions(&harness), []);
        assert_eq!(field(&harness), None);
    }
}

#[test]
fn return_in_the_empty_line_goes_on_below_the_plot() {
    for mode in BOTH {
        let mut harness = window_with_plot(mode);
        type_text(&mut harness, "x for x in 0..3");
        press(&mut harness, Key::Enter);
        press(&mut harness, Key::Enter);
        assert_eq!(harness.state().sheet().editing(), None);
        let point = harness.state().sheet().point().expect("below");
        let bottom = regions(&harness)[0].y + 200.0;
        assert!(point.y > bottom && point.y < bottom + 60.0, "{point:?}");
        assert_eq!(formulas(&harness), ["x for x in 0..3"]);
    }
}

#[test]
fn a_formula_emptied_is_removed_as_the_caret_leaves_it() {
    for mode in BOTH {
        let mut harness = window_with_plot(mode);
        for text in ["1 for x in 0..3", "x", "3 for x in 0..3"] {
            type_text(&mut harness, text);
            press(&mut harness, Key::Enter);
        }
        click_shown(&mut harness, "Formula 2: x");
        assert_eq!(field(&harness), Some(Field::Curve(1)));
        press(&mut harness, Key::Backspace);
        // Empty, and still there to be typed in.
        assert_eq!(formulas(&harness).len(), 3);
        press(&mut harness, Key::Backspace);
        assert_eq!(field(&harness), Some(Field::Curve(0)));
        assert_eq!(formulas(&harness), ["1 for x in 0..3", "3 for x in 0..3"]);
        // One emptied, then left for the one after it.
        press_command(&mut harness, command(), Key::A);
        press(&mut harness, Key::Backspace);
        press(&mut harness, Key::ArrowDown);
        assert_eq!(formulas(&harness), ["3 for x in 0..3"]);
        assert_eq!(field(&harness), Some(Field::Curve(0)));
        type_text(&mut harness, " step 1");
        assert_eq!(formulas(&harness), ["3 for x in 0..3 step 1"]);
    }
}

#[test]
fn switching_the_mode_keeps_the_formula() {
    let mut harness = window_with_plot(FormulaMode::Graphical);
    type_text(&mut harness, "0->a/2");
    assert!(harness.state().sheet().editor().is_some());
    press_command(&mut harness, command(), Key::E);
    assert_eq!(harness.state().sheet().text_mode(), Some(true));
    type_text(&mut harness, "->3");
    assert_eq!(formulas(&harness), ["0 -> a/2 -> 3"]);
    press_command(&mut harness, command(), Key::E);
    assert!(harness.state().sheet().editor().is_some());
    type_text(&mut harness, "+1");
    assert_eq!(formulas(&harness), ["0 -> a/2 -> 3 + 1"]);
    // The axes' texts have no modes.
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Tab);
    assert_eq!(harness.state().sheet().text_mode(), None);
}

const PARABOLA: &str = "# mathgui 1
@plot 72,96 320x200
curve x^2 for x in 0..3
curve 2*x for x in 0..3
";

/// Where `at`, in points at 100 % from the plot's left top corner, is on the screen.
fn on_plot(harness: &Harness<'_, App>, at: Pos2) -> Pos2 {
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    rect.min + at.to_vec2()
}

#[test]
fn return_or_a_double_click_edits_a_plot() {
    let mut harness = window_of(&Worksheet::read(PARABOLA).expect("a worksheet"));
    let middle = on_plot(&harness, pos2(160.0, 80.0));
    click(&mut harness, middle);
    assert_eq!(selected(&harness), [0]);
    press(&mut harness, Key::Enter);
    assert_eq!(field(&harness), Some(Field::Curve(0)));
    // A click in the plot ends it, and selects the plot.
    click(&mut harness, middle);
    assert_eq!(field(&harness), None);
    assert_eq!(selected(&harness), [0]);

    let mut harness = window_stepping(FormulaMode::Text, 1.0 / 60.0);
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::InsertPlot);
    harness.run_steps(2);
    type_text(&mut harness, "x for x in 0..3");
    press(&mut harness, Key::Escape);
    calculate(&mut harness);
    let middle = on_plot(&harness, pos2(160.0, 80.0));
    double_click(&mut harness, middle);
    assert_eq!(field(&harness), Some(Field::Curve(0)));
    type_text(&mut harness, " step 1");
    assert_eq!(formulas(&harness), ["x for x in 0..3 step 1"]);
    // At an axis's numbers or name, what is said about it.
    let below = on_plot(&harness, pos2(300.0, 178.0));
    press(&mut harness, Key::Escape);
    double_click(&mut harness, below);
    assert!(field(&harness) == Some(Field::X(Said::To)), "{below:?}");
}

#[test]
fn a_click_on_an_axis_edits_what_is_said_about_it() {
    let mut harness = window_of(&Worksheet::read(PARABOLA).expect("a worksheet"));
    let middle = on_plot(&harness, pos2(160.0, 80.0));
    click(&mut harness, middle);
    press(&mut harness, Key::Enter);
    calculate(&mut harness);
    for (at, wanted) in [
        (pos2(4.0, 30.0), Field::Y(Said::To)),
        (pos2(4.0, 140.0), Field::Y(Said::From)),
        (pos2(100.0, 4.0), Field::Y(Said::Name)),
    ] {
        let at = on_plot(&harness, at);
        click(&mut harness, at);
        assert_eq!(field(&harness), Some(wanted));
    }
    type_text(&mut harness, "Area");
    assert_eq!(plot(&harness).y.name.as_deref(), Some("Area"));
    click_shown(&mut harness, "x axis unit: ");
    assert_eq!(field(&harness), Some(Field::X(Said::Unit)));
}

#[test]
fn the_plot_stays_as_it_was_while_a_formula_cannot_be_drawn() {
    let mut harness = window_of(&Worksheet::read(PARABOLA).expect("a worksheet"));
    let middle = on_plot(&harness, pos2(160.0, 80.0));
    click(&mut harness, middle);
    press(&mut harness, Key::Enter);
    calculate(&mut harness);
    let at = on_plot(&harness, pos2(0.0, 0.0));
    // The strip of the panel's fields shows what the axes have by themselves.
    let axes = |harness: &mut Harness<'_, App>| {
        let image = harness.render().expect("an image");
        let part = |dx: u32, dy: u32| *image.get_pixel(at.x as u32 + dx, at.y as u32 + dy);
        (0..150)
            .flat_map(|y| (0..20).map(move |x| (x, y)))
            .map(|(x, y)| part(x, y))
            .collect::<Vec<_>>()
    };
    let before = axes(&mut harness);
    type_text(&mut harness, "+");
    calculate(&mut harness);
    assert_eq!(formulas(&harness)[0], "x^(2) for x in 0‥3+");
    assert!(axes(&mut harness) == before, "the y axis's numbers changed");
    // Once it can be, the axis goes further.
    type_text(&mut harness, "3");
    calculate(&mut harness);
    assert!(axes(&mut harness) != before, "the y axis is as before");
}

#[test]
fn undo_takes_formulas_away_while_the_plot_is_edited() {
    for mode in BOTH {
        let mut harness = window_with_plot(mode);
        for text in ["x for x in 0..3", "2*x for x in 0..3"] {
            type_text(&mut harness, text);
            press(&mut harness, Key::Enter);
        }
        undo(&mut harness);
        assert_eq!(formulas(&harness), ["x for x in 0..3"]);
        // Its line is one for a new formula again.
        assert_eq!(field(&harness), Some(Field::Curve(1)));
        type_text(&mut harness, "5 for x in 0..3");
        assert_eq!(formulas(&harness), ["x for x in 0..3", "5 for x in 0..3"]);
        undo(&mut harness);
        undo(&mut harness);
        assert_eq!(regions(&harness), []);
        assert_eq!(field(&harness), None);
    }
}

#[test]
fn a_click_on_the_panel_does_not_reach_what_is_below_it() {
    let text = format!("{PARABOLA}@math 80,360\na := 1\n");
    let mut harness = window_of(&Worksheet::read(&text).expect("a worksheet"));
    let middle = on_plot(&harness, pos2(160.0, 80.0));
    click(&mut harness, middle);
    press(&mut harness, Key::Enter);
    let below = harness.state().sheet().region_rect(1).expect("drawn");
    click(&mut harness, below.center());
    assert_eq!(harness.state().sheet().editing(), Some(0));
    press(&mut harness, Key::Escape);
    click(&mut harness, below.center());
    assert_eq!(harness.state().sheet().editing(), Some(1));
    assert_eq!(field(&harness), None);
}

#[test]
fn the_panel_of_a_plot_at_the_end_of_the_last_page_is_above_it() {
    let text = PARABOLA.replace("72,96", "72,816");
    let mut harness = window_of(&Worksheet::read(&text).expect("a worksheet"));
    perform(&mut harness, Action::SelectAll);
    press(&mut harness, Key::Enter);
    harness.run_steps(20);
    let plot = harness.state().sheet().region_rect(0).expect("drawn");
    let line = harness.get_by_label("Formula 3: ").rect();
    assert!(line.bottom() < plot.top(), "{line:?} {plot:?}");
    // Scrolled into sight.
    assert!(line.top() > 0.0, "{line:?}");
    click(&mut harness, line.center());
    assert_eq!(field(&harness), Some(Field::Curve(2)));
}

#[test]
fn the_toolbar_has_a_button_for_a_plot() {
    let mut harness = window_in(FormulaMode::Text);
    click_button(&mut harness, "Insert Plot");
    assert_eq!(field(&harness), Some(Field::Curve(0)));
    type_text(&mut harness, "x for x in 0..1");
    // A press outside the page leaves the keyboard with the formula.
    click_button(&mut harness, "Zoom In");
    type_text(&mut harness, "0");
    assert_eq!(formulas(&harness), ["x for x in 0..10"]);
}

#[test]
fn screenshots_of_a_plot_edited() {
    let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let text = "# mathgui 1
@math 72,48
u(t) := (325 V)*sin(2*π*(50 Hz)*t)
@plot 72,72 320x200
curve u(t) for t in 0..20 ms
curve abs(u(t))/2 for t in 0..20 ms
y name Voltage
@math 80,344
a := 1
";
    let worksheet = Worksheet::read(text).expect("a worksheet");
    let arrows = "# mathgui 1
@math 72,48
Z_R := 30 Ω
@math 200,48
Z_L := 1i*2*π*50 Hz*0.2 H
@plot 72,72 320x200
curve 0 -> Z_R -> Z_R + Z_L
label parts
curve 0 -> Z_R + Z_L
label $Z$
";
    let mut harness = window_of(&Worksheet::read(arrows).expect("a worksheet"));
    harness.set_size(vec2(760.0, 640.0));
    harness.run_steps(2);
    let last = harness.state().sheet().region_rect(2).expect("drawn");
    click(&mut harness, last.center());
    press(&mut harness, Key::Enter);
    calculate(&mut harness);
    harness.run_steps(3);
    let image = harness.render().expect("a screenshot");
    image.save(dir.join("plot-arrows.png")).expect("written");
    for (name, theme) in [
        ("light", eframe::egui::Theme::Light),
        ("dark", eframe::egui::Theme::Dark),
    ] {
        let mut harness = window_of(&worksheet);
        harness.set_size(vec2(760.0, 640.0));
        harness.ctx.set_theme(theme);
        harness.run_steps(2);
        let shot = |harness: &mut Harness<'_, App>, what: &str| {
            calculate(harness);
            harness.run_steps(3);
            let image = harness.render().expect("a screenshot");
            let file = dir.join(format!("plot-{what}-{name}.png"));
            image.save(file).expect("the screenshot is written");
        };
        let middle = on_plot(&harness, pos2(160.0, 80.0));
        click(&mut harness, middle);
        press(&mut harness, Key::Enter);
        shot(&mut harness, "graphical");
        type_text(&mut harness, "/");
        shot(&mut harness, "failing");
        press(&mut harness, Key::Backspace);
        press(&mut harness, Key::Enter);
        press_command(&mut harness, command(), Key::E);
        shot(&mut harness, "text");
        press(&mut harness, Key::Enter);
        shot(&mut harness, "next");
        press(&mut harness, Key::Tab);
        type_text(&mut harness, "-5 ms");
        shot(&mut harness, "axis");
    }
}

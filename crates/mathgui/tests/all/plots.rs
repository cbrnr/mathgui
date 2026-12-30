//! Plots put on the page and edited in their panel.

use eframe::egui::{Key, Modifiers, Pos2, Rect, Shape, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mathgui::action::{Action, PlotOption};
use mathgui::app::App;
use mathgui::settings::FormulaMode;
use mathgui_core::plot::{Field, Line, Plot, Said};
use mathgui_core::worksheet::{Content, Worksheet};

use crate::arrange::{right_click, selected, window_of};
use crate::ui::{
    calculate, click, click_button, click_page, command, double_click, press, press_command,
    regions, shapes, type_text, window_in, window_stepping,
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
        // Tab goes on past its legend text and the line for a new formula to the axes.
        press(&mut harness, Key::Tab);
        assert_eq!(field(&harness), Some(Field::Label(1)));
        press(&mut harness, Key::Tab);
        press(&mut harness, Key::Tab);
        assert_eq!(field(&harness), Some(Field::X(Said::From)));
        type_text(&mut harness, "-1");
        press(&mut harness, Key::Tab);
        type_text(&mut harness, "4 ");
        for _ in 0..7 {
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
        assert!(regions(&harness).is_empty());
    }
}

#[test]
fn a_plot_left_empty_is_removed() {
    for mode in BOTH {
        let mut harness = window_with_plot(mode);
        press(&mut harness, Key::Escape);
        assert!(regions(&harness).is_empty());
        // By a click beside it, too.
        click_page(&mut harness, pos2(72.0, 96.0));
        perform(&mut harness, Action::InsertPlot);
        type_text(&mut harness, "x");
        press(&mut harness, Key::Backspace);
        click_page(&mut harness, pos2(480.0, 96.0));
        assert!(regions(&harness).is_empty());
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
    click_shown(&mut harness, "x Axis Unit: ");
    assert_eq!(field(&harness), Some(Field::X(Said::Unit)));
}

#[test]
fn a_click_on_an_axis_through_the_origin_edits_what_is_said_about_it() {
    let text = "# mathgui 1\n@plot 72,96 320x200\ncurve x for x in -1..1\norigin on\n";
    let mut harness = window_of(&Worksheet::read(text).expect("a worksheet"));
    let corner = on_plot(&harness, pos2(40.0, 40.0));
    click(&mut harness, corner);
    press(&mut harness, Key::Enter);
    calculate(&mut harness);
    // The axes cross about the middle, their numbers below and at the left.
    for (at, wanted) in [
        (pos2(300.0, 112.0), Field::X(Said::To)),
        (pos2(150.0, 50.0), Field::Y(Said::To)),
    ] {
        let at = on_plot(&harness, at);
        click(&mut harness, at);
        assert_eq!(field(&harness), Some(wanted));
    }
    // Elsewhere is the plot.
    click(&mut harness, corner);
    assert_eq!(field(&harness), None);
}

#[test]
fn the_plot_stays_as_it_was_while_a_formula_cannot_be_drawn() {
    let mut harness = window_of(&Worksheet::read(PARABOLA).expect("a worksheet"));
    let middle = on_plot(&harness, pos2(160.0, 80.0));
    click(&mut harness, middle);
    press(&mut harness, Key::Enter);
    calculate(&mut harness);
    // The numbers at the y axis and their places, as they are drawn: not from an image, which
    // needs a graphics adapter.
    let strip = Rect::from_min_size(on_plot(&harness, pos2(0.0, 0.0)), vec2(20.0, 150.0));
    let axes = |harness: &mut Harness<'_, App>| {
        let texts = shapes(harness).into_iter().filter_map(|shape| match shape {
            Shape::Text(text) if strip.contains(text.pos) => {
                Some((text.galley.text().to_owned(), text.pos))
            }
            _ => None,
        });
        texts.collect::<Vec<_>>()
    };
    let before = axes(&mut harness);
    assert!(!before.is_empty(), "no numbers at the y axis");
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
        assert!(regions(&harness).is_empty());
        assert_eq!(field(&harness), None);
    }
}

#[test]
fn a_click_on_the_panel_does_not_reach_what_is_below_it() {
    let text = format!("{PARABOLA}@math 120,360\na := 1\n");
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

/// Edits the plot of `PARABOLA`, its first formula.
fn window_with_parabola() -> Harness<'static, App> {
    let mut harness = window_of(&Worksheet::read(PARABOLA).expect("a worksheet"));
    let middle = on_plot(&harness, pos2(160.0, 80.0));
    click(&mut harness, middle);
    press(&mut harness, Key::Enter);
    calculate(&mut harness);
    harness
}

#[test]
fn a_legend_text_is_typed_beside_its_formula() {
    let mut harness = window_with_parabola();
    press(&mut harness, Key::Tab);
    assert_eq!(field(&harness), Some(Field::Label(0)));
    type_text(&mut harness, "area ");
    // Return goes to the next formula, a click to any text.
    press(&mut harness, Key::Enter);
    assert_eq!(field(&harness), Some(Field::Curve(1)));
    assert_eq!(plot(&harness).curves[0].label.as_deref(), Some("area"));
    click_shown(&mut harness, "Legend 1: area");
    assert_eq!(field(&harness), Some(Field::Label(0)));
    // Emptied, the legend has the formula again.
    press_command(&mut harness, command(), Key::A);
    press(&mut harness, Key::Backspace);
    assert_eq!(plot(&harness).curves[0].label, None);
    calculate(&mut harness);
    // The legend in the plot leads to it too.
    let entry = on_plot(&harness, pos2(140.0, 192.0));
    press(&mut harness, Key::Tab);
    click(&mut harness, entry);
    assert_eq!(field(&harness), Some(Field::Label(0)));
}

#[test]
fn undoing_a_curve_whose_legend_text_is_edited_goes_back_to_its_formula() {
    for mode in BOTH {
        let mut harness = window_with_plot(mode);
        type_text(&mut harness, "1 for x in 0..3");
        press(&mut harness, Key::Enter);
        type_text(&mut harness, "2 for x in 0..3");
        press(&mut harness, Key::Tab);
        type_text(&mut harness, "two");
        undo(&mut harness);
        assert_eq!(field(&harness), Some(Field::Label(1)));
        undo(&mut harness);
        assert_eq!(field(&harness), Some(Field::Curve(1)));
        let text = harness.state().sheet().text_mode();
        assert_eq!(text, Some(mode == FormulaMode::Text));
        type_text(&mut harness, "5 for x in 0..3");
        assert_eq!(formulas(&harness), ["1 for x in 0..3", "5 for x in 0..3"]);
    }
}

#[test]
fn a_formula_emptied_goes_as_the_caret_leaves_it_for_its_legend_text() {
    let mut harness = window_with_parabola();
    press_command(&mut harness, command(), Key::A);
    press(&mut harness, Key::Backspace);
    press(&mut harness, Key::Tab);
    assert_eq!(formulas(&harness), ["2*x for x in 0..3"]);
    assert_eq!(field(&harness), Some(Field::Curve(0)));
}

#[test]
fn the_color_of_a_formula_opens_colors_and_lines() {
    let mut harness = window_with_parabola();
    click_button(&mut harness, "Color and Line 2");
    click_button(&mut harness, "Violet");
    // The menu stays for the line.
    click_button(&mut harness, "Dashed Line");
    let curve = plot(&harness).curves[1].clone();
    assert_eq!((curve.color, curve.line), (Some(4), Some(Line::Dashed)));
    undo(&mut harness);
    assert_eq!(plot(&harness).curves[1].line, None);
    click_button(&mut harness, "Gray");
    assert_eq!(plot(&harness).curves[1].color, Some(9));
    click_button(&mut harness, "Automatic");
    assert_eq!(plot(&harness).curves[1].color, None);
    // Esc closes the menu alone, and the formula has the keyboard again.
    press(&mut harness, Key::Escape);
    assert!(harness.query_by_label("Automatic").is_none());
    assert_eq!(field(&harness), Some(Field::Curve(0)));
    type_text(&mut harness, "0");
    assert_eq!(formulas(&harness)[0], "x^2 for x in 0..30");
}

#[test]
fn arrows_are_lines_or_dashed() {
    let mut harness = window_with_plot(FormulaMode::Text);
    type_text(&mut harness, "0 -> 1 + 2i");
    click_button(&mut harness, "Color and Line 1");
    assert!(harness.query_by_label("Dashed Line").is_some());
    assert!(harness.query_by_label("Points").is_none());
}

#[test]
fn a_right_click_chooses_the_axes_and_the_grid() {
    let mut harness = window_of(&Worksheet::read(PARABOLA).expect("a worksheet"));
    let middle = on_plot(&harness, pos2(160.0, 80.0));
    right_click(&mut harness, middle);
    assert!(harness.query_by_label_contains("Duplicate").is_some());
    click_button(&mut harness, "Grid Lines");
    assert!(plot(&harness).grid);
    right_click(&mut harness, middle);
    click_button(&mut harness, "Axes Cross at Origin");
    assert!(plot(&harness).origin);
    right_click(&mut harness, middle);
    click_button(&mut harness, "Same Scale on Both Axes");
    assert_eq!(plot(&harness).equal, Some(true));
    let sheet = harness.state().sheet();
    assert_eq!(sheet.plot_option(PlotOption::Equal), Some(true));
    // While the plot is edited, it stays so.
    press(&mut harness, Key::Enter);
    right_click(&mut harness, middle);
    assert!(harness.query_by_label_contains("Duplicate").is_none());
    click_button(&mut harness, "Logarithmic y Axis");
    assert!(plot(&harness).y.log);
    assert_eq!(field(&harness), Some(Field::Curve(0)));
    // Logarithmic axes have no scale in common.
    let sheet = harness.state().sheet();
    assert_eq!(sheet.plot_option(PlotOption::Equal), None);
    type_text(&mut harness, "0");
    assert_eq!(formulas(&harness)[0], "x^2 for x in 0..30");
    press(&mut harness, Key::Escape);
    undo(&mut harness);
    undo(&mut harness);
    assert!(!plot(&harness).y.log);
}

#[test]
fn a_choice_is_for_all_plots_selected() {
    let text = format!("{PARABOLA}y log\n@plot 72,400 320x200\ncurve x for x in 1..9\n");
    let mut harness = window_of(&Worksheet::read(&text).expect("a worksheet"));
    let logs = |harness: &Harness<'_, App>| {
        let regions = regions(harness).into_iter();
        let logs = regions.filter_map(|region| match region.content {
            Content::Plot(plot) => Some(plot.y.log),
            _ => None,
        });
        logs.collect::<Vec<_>>()
    };
    let log = Action::TogglePlot(PlotOption::LogY);
    perform(&mut harness, log);
    assert_eq!(logs(&harness), [true, false]);
    perform(&mut harness, Action::SelectAll);
    perform(&mut harness, log);
    assert_eq!(logs(&harness), [true, true]);
    perform(&mut harness, log);
    assert_eq!(logs(&harness), [false, false]);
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
        click_button(&mut harness, "Color and Line 2");
        click_button(&mut harness, "Dashed Line");
        shot(&mut harness, "line");
        press(&mut harness, Key::Escape);
        right_click(&mut harness, middle);
        shot(&mut harness, "menu");
    }
}

/// The guide prints what to type for the plots of its section on them: each formula is there as it
/// is in the plot, and typing it gives the same.
#[test]
fn the_plots_of_the_guide_are_typed_as_it_says() {
    let sheet = crate::ui::guide();
    let texts: Vec<&str> = (sheet.regions.iter())
        .filter_map(|region| match &region.content {
            Content::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let plots = sheet.regions.iter().filter_map(|region| {
        // The plots on the pages after it belong to the examples.
        let on_their_page = region.y < 8.0 * sheet.page_size.length();
        match &region.content {
            Content::Plot(plot) if on_their_page => Some(plot),
            _ => None,
        }
    });
    let mut count = 0;
    for plot in plots {
        count += 1;
        let said = |text: &str| {
            let code = format!("`{text}`");
            assert!(texts.iter().any(|t| t.contains(&code)), "{code}");
        };
        let formulas: Vec<&str> = plot.curves.iter().map(|c| c.formula.as_str()).collect();
        for curve in &plot.curves {
            said(&curve.formula);
            curve.label.iter().for_each(|label| said(label));
        }
        for axis in [&plot.x, &plot.y] {
            for text in [&axis.from, &axis.to, &axis.unit, &axis.name] {
                text.iter().for_each(|text| said(text));
            }
        }
        for mode in BOTH {
            let mut harness = window_with_plot(mode);
            for formula in &formulas {
                type_text(&mut harness, formula);
                press(&mut harness, Key::Enter);
            }
            assert_eq!(self::formulas(&harness), formulas, "{mode:?}");
        }
    }
    assert_eq!(count, 4);
}

#[test]
fn the_step_of_an_axis_is_typed_beside_its_limits() {
    let mut harness = window_with_parabola();
    let shown = harness.get_by_label_contains("y Axis Step").rect().center();
    click(&mut harness, shown);
    assert_eq!(field(&harness), Some(Field::Y(Said::Step)));
    type_text(&mut harness, "4");
    calculate(&mut harness);
    assert_eq!(plot(&harness).y.step.as_deref(), Some("4"));
    press(&mut harness, Key::Escape);
    undo(&mut harness);
    assert_eq!(plot(&harness).y.step, None);
}

#[test]
fn what_is_said_about_an_axis_is_spaced_as_the_caret_leaves_it() {
    let mut harness = window_with_plot(FormulaMode::Text);
    type_text(&mut harness, "x for x in 0 V..3 V");
    // Past the legend text and the empty line, to the x axis.
    for text in ["", "", "", "-1V", "2V+3V", "500mV", "k V", "a  b"] {
        type_text(&mut harness, text);
        press(&mut harness, Key::Tab);
    }
    let x = plot(&harness).x;
    assert_eq!(x.from.as_deref(), Some("-1 V"));
    assert_eq!(x.to.as_deref(), Some("2 V + 3 V"));
    assert_eq!(x.step.as_deref(), Some("500 mV"));
    // Not read as a unit, and a name: both as typed.
    assert_eq!(x.unit.as_deref(), Some("k V"));
    assert_eq!(x.name.as_deref(), Some("a  b"));
    // The last one edited, too, as the panel closes.
    type_text(&mut harness, "10mV");
    press(&mut harness, Key::Escape);
    assert_eq!(plot(&harness).y.from.as_deref(), Some("10 mV"));
}

#[test]
fn a_plot_pointed_at_says_how_to_edit_it() {
    // At the pace of a screen, so that the clicks count as one double-click.
    let mut harness = window_stepping(FormulaMode::Graphical, 1.0 / 60.0);
    click_page(&mut harness, pos2(72.0, 96.0));
    perform(&mut harness, Action::InsertPlot);
    type_text(&mut harness, "x^2 for x in 0..3");
    press(&mut harness, Key::Escape);
    calculate(&mut harness);
    let hint = "Double-click to edit";
    let middle = on_plot(&harness, pos2(160.0, 80.0));
    assert!(harness.query_by_label_contains(hint).is_none());
    harness.hover_at(middle);
    harness.run_steps(60);
    assert!(harness.query_by_label_contains(hint).is_some());
    // Not while it is edited.
    double_click(&mut harness, middle);
    harness.hover_at(middle + vec2(4.0, 0.0));
    harness.run_steps(60);
    assert!(field(&harness).is_some());
    assert!(harness.query_by_label_contains(hint).is_none());
}

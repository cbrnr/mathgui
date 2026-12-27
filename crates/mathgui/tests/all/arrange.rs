//! Selecting regions with the mouse and the keyboard, and what acts on those selected.

use eframe::egui::{Event, Key, Modifiers, OutputCommand, PointerButton, Pos2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mathgui::action::Action;
use mathgui::app::App;
use mathgui::settings::FormulaMode;
use mathgui_core::arrange::Arrangement;
use mathgui_core::worksheet::{Region, Worksheet};

use crate::ui::{
    click, click_button, click_page, command, drag, insert_picture, math, png, press,
    press_command, regions, type_text, window, window_in, window_with_picture,
};

/// A window with a formula at each of the places, none selected.
pub fn window_with(formulas: &[(f32, f32, &str)]) -> Harness<'static, App> {
    let regions: Vec<Region> = formulas.iter().map(|&(x, y, t)| math(x, y, t)).collect();
    window_of(&Worksheet {
        regions,
        ..Worksheet::default()
    })
}

/// A window with `worksheet` opened from a file.
fn window_of(worksheet: &Worksheet) -> Harness<'static, App> {
    let mut harness = window_in(FormulaMode::Graphical);
    let dir = crate::ui::scratch(&format!("arrange-{:?}", std::thread::current().id()));
    let path = dir.join("sheet.mgw");
    std::fs::write(&path, worksheet.write()).expect("written");
    harness.state_mut().open(&path);
    let _ = std::fs::remove_dir_all(dir);
    harness.run_steps(2);
    crate::ui::calculate(&mut harness);
    harness
}

pub fn selected(harness: &Harness<'_, App>) -> Vec<usize> {
    harness.state().sheet().selected()
}

/// The regions' places.
pub fn places(harness: &Harness<'_, App>) -> Vec<(f32, f32)> {
    regions(harness).iter().map(|r| (r.x, r.y)).collect()
}

/// On the edge of region `index`, left of its text.
pub fn edge(harness: &Harness<'_, App>, index: usize) -> Pos2 {
    let rect = harness.state().sheet().region_rect(index).expect("drawn");
    rect.left_center() - vec2(2.0, 0.0)
}

fn center(harness: &Harness<'_, App>, index: usize) -> Pos2 {
    let rect = harness.state().sheet().region_rect(index).expect("drawn");
    rect.center()
}

/// Does `act` with Shift held.
fn with_shift(harness: &mut Harness<'_, App>, act: impl FnOnce(&mut Harness<'_, App>)) {
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    act(harness);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.step();
}

/// Drags on the page between two places on it, in points at 100 %.
fn drag_page(harness: &mut Harness<'_, App>, from: Pos2, to: Pos2) {
    let sheet = harness.state().sheet();
    let (from, to) = (sheet.on_screen(from), sheet.on_screen(to));
    drag(harness, from, to);
}

const THREE: [(f32, f32, &str); 3] = [
    (72.0, 72.0, "a := 1"),
    (72.0, 120.0, "b := 2"),
    (320.0, 200.0, "c := 3"),
];

#[test]
fn a_click_on_the_edge_selects_a_region_and_one_inside_edits_it() {
    let mut harness = window_with(&THREE);
    let at = edge(&harness, 1);
    click(&mut harness, at);
    assert_eq!(selected(&harness), [1]);
    assert_eq!(harness.state().sheet().editing(), None);
    let at = center(&harness, 1);
    click(&mut harness, at);
    assert_eq!(selected(&harness), []);
    assert_eq!(harness.state().sheet().editing(), Some(1));
    // From editing too, in either mode.
    for _ in 0..2 {
        let at = edge(&harness, 1);
        click(&mut harness, at);
        assert_eq!(selected(&harness), [1]);
        assert_eq!(harness.state().sheet().editing(), None);
        let at = center(&harness, 1);
        click(&mut harness, at);
        press_command(&mut harness, command(), Key::E);
        assert_eq!(harness.state().sheet().editing(), Some(1));
    }
    // A click on the page selects nothing.
    click_page(&mut harness, pos2(400.0, 400.0));
    assert_eq!(selected(&harness), []);
}

#[test]
fn shift_and_a_click_add_and_remove_a_region() {
    let mut harness = window_with(&THREE);
    let (first, third) = (center(&harness, 0), edge(&harness, 2));
    with_shift(&mut harness, |h| click(h, first));
    with_shift(&mut harness, |h| click(h, third));
    assert_eq!(selected(&harness), [0, 2]);
    assert_eq!(harness.state().sheet().editing(), None);
    // One that misses changes nothing.
    with_shift(&mut harness, |h| click_page(h, pos2(400.0, 400.0)));
    assert_eq!(selected(&harness), [0, 2]);
    with_shift(&mut harness, |h| click(h, first));
    assert_eq!(selected(&harness), [2]);
}

#[test]
fn a_drag_on_the_page_selects_the_regions_it_touches() {
    let mut harness = window_with(&THREE);
    drag_page(&mut harness, pos2(40.0, 40.0), pos2(80.0, 130.0));
    assert_eq!(selected(&harness), [0, 1]);
    // From any corner, in place of those selected before.
    drag_page(&mut harness, pos2(500.0, 300.0), pos2(330.0, 190.0));
    assert_eq!(selected(&harness), [2]);
    // With Shift, as well as those.
    with_shift(&mut harness, |h| {
        drag_page(h, pos2(40.0, 40.0), pos2(80.0, 80.0));
    });
    assert_eq!(selected(&harness), [0, 2]);
    drag_page(&mut harness, pos2(500.0, 300.0), pos2(520.0, 340.0));
    assert_eq!(selected(&harness), []);
    assert_eq!(places(&harness), THREE.map(|(x, y, _)| (x, y)));
}

#[test]
fn dragging_one_region_selected_moves_all_as_one() {
    let mut harness = window_with(&THREE);
    drag_page(&mut harness, pos2(40.0, 40.0), pos2(80.0, 130.0));
    let from = edge(&harness, 1);
    drag(&mut harness, from, from + vec2(42.0, 23.0));
    let moved = [(112.0, 96.0), (112.0, 144.0), (320.0, 200.0)];
    assert_eq!(places(&harness), moved);
    assert_eq!(selected(&harness), [0, 1]);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(places(&harness), THREE.map(|(x, y, _)| (x, y)));
    // At the page's edge the group stops together.
    let from = edge(&harness, 1);
    drag(&mut harness, from, from - vec2(150.0, 100.0));
    assert_eq!(places(&harness), [(0.0, 16.0), (0.0, 64.0), (320.0, 200.0)]);
    // Another region dragged moves alone, and is selected.
    let from = edge(&harness, 2);
    drag(&mut harness, from, from + vec2(8.0, 0.0));
    assert_eq!(places(&harness)[2], (328.0, 200.0));
    assert_eq!(places(&harness)[0], (0.0, 16.0));
    assert_eq!(selected(&harness), [2]);
}

#[test]
fn the_keyboard_selects_moves_edits_and_removes() {
    let mut harness = window_with(&THREE);
    let at = center(&harness, 0);
    click(&mut harness, at);
    // Esc goes from the text to the region, then to nothing.
    press(&mut harness, Key::Escape);
    assert_eq!(selected(&harness), [0]);
    // Tab goes round, in the order of evaluation.
    press(&mut harness, Key::Tab);
    assert_eq!(selected(&harness), [1]);
    press_command(&mut harness, Modifiers::SHIFT, Key::Tab);
    press_command(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert_eq!(selected(&harness), [2]);
    press(&mut harness, Key::ArrowUp);
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(places(&harness)[2], (312.0, 192.0));
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().sheet().editing(), Some(2));
    assert_eq!(selected(&harness), []);
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Escape);
    assert_eq!(selected(&harness), []);
    press_command(&mut harness, command(), Key::A);
    assert_eq!(selected(&harness), [0, 1, 2]);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(
        places(&harness),
        [(80.0, 72.0), (80.0, 120.0), (320.0, 192.0)]
    );
    // Typing into a selection changes nothing.
    type_text(&mut harness, "x");
    assert_eq!(regions(&harness).len(), 3);
    press(&mut harness, Key::Delete);
    assert_eq!(regions(&harness), []);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(regions(&harness).len(), 3);
}

#[test]
fn shift_and_the_arrow_keys_select_from_the_insertion_point() {
    let mut harness = window_with(&THREE);
    click_page(&mut harness, pos2(56.0, 40.0));
    let extend = |h: &mut Harness<'_, App>, key, times| {
        for _ in 0..times {
            press_command(h, Modifiers::SHIFT, key);
        }
    };
    extend(&mut harness, Key::ArrowRight, 4);
    assert_eq!(selected(&harness), []);
    // Nothing touched: the insertion point is there again for typing and the arrows.
    press(&mut harness, Key::ArrowUp);
    assert_eq!(harness.state().sheet().point(), Some(pos2(56.0, 32.0)));
    extend(&mut harness, Key::ArrowRight, 4);
    extend(&mut harness, Key::ArrowDown, 5);
    assert_eq!(selected(&harness), [0]);
    extend(&mut harness, Key::ArrowDown, 6);
    assert_eq!(selected(&harness), [0, 1]);
    extend(&mut harness, Key::ArrowUp, 5);
    assert_eq!(selected(&harness), [0]);
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(places(&harness)[..2], [(64.0, 72.0), (72.0, 120.0)]);
}

#[test]
fn select_all_in_a_formula_edited_selects_its_text() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        let ctx = harness.ctx.clone();
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "x := 12");
        harness.state_mut().perform(&ctx, Action::SelectAll);
        harness.run_steps(2);
        assert_eq!(selected(&harness), []);
        type_text(&mut harness, "7");
        assert_eq!(regions(&harness), [math(72.0, 72.0, "7")], "{mode:?}");
    }
}

#[test]
fn a_picture_is_selected_and_moved_with_the_formulas() {
    let (mut harness, dir) = window_with_picture("group", "plot.png", &png(80, 40));
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x := 1");
    click_page(&mut harness, pos2(200.0, 96.0));
    insert_picture(&mut harness);
    drag_page(&mut harness, pos2(40.0, 40.0), pos2(210.0, 120.0));
    assert_eq!(selected(&harness), [0, 1]);
    let from = center(&harness, 1);
    drag(&mut harness, from, from + vec2(16.0, 8.0));
    assert_eq!(places(&harness), [(88.0, 80.0), (216.0, 96.0)]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn regions_stay_on_the_grid_at_the_pages_right_edge() {
    let mut harness = window();
    click_page(&mut harness, pos2(776.0, 72.0));
    for _ in 0..3 {
        press(&mut harness, Key::ArrowRight);
    }
    type_text(&mut harness, "x");
    press(&mut harness, Key::Escape);
    for _ in 0..3 {
        press(&mut harness, Key::ArrowRight);
    }
    assert_eq!(places(&harness), [(784.0, 72.0)]);
}

/// Where region `index` is drawn, on the screen.
fn rect(harness: &Harness<'_, App>, index: usize) -> eframe::egui::Rect {
    harness.state().sheet().region_rect(index).expect("drawn")
}

fn arrange(harness: &mut Harness<'_, App>, how: Arrangement) {
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::Arrange(how));
    harness.run_steps(2);
}

#[test]
fn the_arrange_menu_aligns_the_regions_selected() {
    let mut harness = window_with(&[
        (72.0, 72.0, "a := 1"),
        (200.0, 120.0, "1234567*8 ="),
        (400.0, 200.0, "c := 3"),
    ]);
    // Nothing to arrange with one region.
    let at = edge(&harness, 0);
    click(&mut harness, at);
    arrange(&mut harness, Arrangement::Left);
    assert_eq!(places(&harness)[1], (200.0, 120.0));
    let second = edge(&harness, 1);
    with_shift(&mut harness, |h| click(h, second));
    click_button(&mut harness, "Arrange");
    click_button(&mut harness, "Align Left");
    assert_eq!(
        places(&harness),
        [(72.0, 72.0), (72.0, 120.0), (400.0, 200.0)]
    );
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(places(&harness)[1], (200.0, 120.0));
    assert_eq!(selected(&harness), [0, 1]);
    // By where they are drawn, the result included.
    arrange(&mut harness, Arrangement::Right);
    assert_eq!(places(&harness)[1], (200.0, 120.0));
    assert!((rect(&harness, 0).right() - rect(&harness, 1).right()).abs() <= 4.1);
    assert_eq!(places(&harness)[0].0 % 8.0, 0.0);
}

#[test]
fn baselines_align_whatever_the_formulas_heights() {
    let mut harness = window_with(&[(72.0, 96.0, "x := 1/2"), (200.0, 120.0, "y := 2")]);
    press_command(&mut harness, command(), Key::A);
    arrange(&mut harness, Arrangement::Baselines);
    assert_eq!(places(&harness), [(72.0, 96.0), (200.0, 96.0)]);
}

#[test]
fn a_right_click_opens_the_menu_of_the_regions_selected() {
    let mut harness = window_with(&[
        (72.0, 72.0, "a := 1"),
        (72.0, 96.0, "b := 2"),
        (72.0, 200.0, "c := 3"),
    ]);
    press_command(&mut harness, command(), Key::A);
    let at = center(&harness, 1);
    right_click(&mut harness, at);
    assert_eq!(selected(&harness), [0, 1, 2]);
    click_button(&mut harness, "Distribute Vertically");
    assert_eq!(
        places(&harness),
        [(72.0, 72.0), (72.0, 136.0), (72.0, 200.0)]
    );
    // On a region not selected, it selects that one.
    click_page(&mut harness, pos2(400.0, 400.0));
    let at = center(&harness, 2);
    right_click(&mut harness, at);
    assert_eq!(selected(&harness), [2]);
    assert!(harness.query_by_label("Align Left").is_some());
    press(&mut harness, Key::Escape);
    assert!(harness.query_by_label("Align Left").is_none());
    assert_eq!(selected(&harness), [2]);
}

/// The text copied in the last frame.
fn copied(harness: &Harness<'_, App>) -> Option<String> {
    let commands = &harness.output().platform_output.commands;
    commands.iter().find_map(|command| match command {
        OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}

#[test]
fn regions_copied_are_pasted_at_the_insertion_point() {
    let mut harness = window_with(&THREE);
    drag_page(&mut harness, pos2(200.0, 100.0), pos2(80.0, 210.0));
    let third = edge(&harness, 2);
    with_shift(&mut harness, |h| click(h, third));
    assert_eq!(selected(&harness), [1, 2]);
    harness.event(Event::Copy);
    harness.step();
    let text = copied(&harness).expect("copied");
    // As a worksheet file has them, so another window takes them too.
    assert_eq!(
        Worksheet::read(&text).expect("a worksheet").regions,
        regions(&harness)[1..]
    );
    let mut other = window();
    click_page(&mut other, pos2(160.0, 80.0));
    other.event(Event::Paste(text.clone()));
    other.run_steps(2);
    let pasted = [math(160.0, 80.0, "b := 2"), math(408.0, 160.0, "c := 3")];
    assert_eq!(regions(&other), pasted);
    assert_eq!(selected(&other), [0, 1]);
    assert_eq!(other.state().sheet().point(), None);
    press_command(&mut other, command(), Key::Z);
    assert_eq!(regions(&other), []);
    // Without an insertion point where they were, or beside what is there.
    press(&mut other, Key::Escape);
    for _ in 0..2 {
        other.event(Event::Paste(text.clone()));
        other.run_steps(2);
    }
    assert_eq!(
        places(&other),
        [(72.0, 120.0), (320.0, 200.0), (88.0, 136.0), (336.0, 216.0)]
    );
    assert_eq!(selected(&other), [2, 3]);
}

#[test]
fn cutting_and_duplicating_regions() {
    let mut harness = window_with(&THREE);
    let ctx = harness.ctx.clone();
    let at = edge(&harness, 0);
    click(&mut harness, at);
    harness.event(Event::Cut);
    harness.step();
    assert!(copied(&harness).is_some_and(|text| text.contains("a := 1")));
    assert_eq!(places(&harness), [(72.0, 120.0), (320.0, 200.0)]);
    press_command(&mut harness, command(), Key::A);
    harness.state_mut().perform(&ctx, Action::Duplicate);
    harness.run_steps(2);
    assert_eq!(places(&harness)[2..], [(88.0, 136.0), (336.0, 216.0)]);
    assert_eq!(selected(&harness), [2, 3]);
}

#[test]
fn a_region_pasted_into_one_edited_gives_its_text() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "x := ");
        let copied = Worksheet {
            regions: vec![math(8.0, 80.0, "a + 1")],
            ..Worksheet::default()
        };
        harness.event(Event::Paste(copied.write()));
        harness.run_steps(2);
        press(&mut harness, Key::Escape);
        assert_eq!(regions(&harness), [math(72.0, 72.0, "x := a + 1")]);
    }
}

pub fn right_click(harness: &mut Harness<'_, App>, at: Pos2) {
    for pressed in [true, false] {
        harness.event(Event::PointerMoved(at));
        harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(2);
}

#[test]
fn a_plot_is_selected_moved_and_kept_as_it_is() {
    let text = "# mathgui 1\n@plot 72,96 320x200\ncurve x^2 for x in 0..3\ny log\n";
    let worksheet = Worksheet::read(text).expect("a worksheet");
    let mut harness = window_of(&worksheet);
    let at = center(&harness, 0);
    click(&mut harness, at);
    assert_eq!(selected(&harness), [0]);
    // It has no text to edit.
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(places(&harness), [(72.0, 104.0)]);
    assert_eq!(regions(&harness)[0].content, worksheet.regions[0].content);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(harness.state().sheet().worksheet().write(), text);
}

#[test]
fn a_plots_corner_gives_it_any_size_on_the_grid() {
    let text = "# mathgui 1\n@plot 72,96 320x200\ncurve x^2 for x in 0..3\n";
    let mut harness = window_of(&Worksheet::read(text).expect("a worksheet"));
    let size = |harness: &Harness<'_, App>| regions(harness)[0].content.size();
    let corner = |harness: &Harness<'_, App>| {
        let rect = harness.state().sheet().region_rect(0).expect("drawn");
        rect.right_bottom()
    };
    let from = corner(&harness);
    drag(&mut harness, from, from + vec2(83.0, -42.0));
    assert_eq!(size(&harness), Some((400.0, 160.0)));
    // Not too small to be read.
    let from = corner(&harness);
    drag(&mut harness, from, from - vec2(1000.0, 1000.0));
    assert_eq!(size(&harness), Some((96.0, 80.0)));
    press_command(&mut harness, command(), Key::Z);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(size(&harness), Some((320.0, 200.0)));
    crate::ui::calculate(&mut harness);
    harness.get_by_label("Plot: x^2 for x in 0..3");
}

#[test]
fn screenshots_of_plots() {
    let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let text = "# mathgui 1
@math 72,48
u(t) := (325 V)*sin(2*π*(50 Hz)*t)
@math 400,48
Z_R := 30 Ω
@math 520,48
Z_L := 1i*2*π*50 Hz*0.2 H
@plot 72,72 320x200
curve u(t) for t in 0..20 ms
@plot 400,72 320x200
curve 0 -> Z_R -> Z_R + Z_L
label parts
curve 0 -> Z_R + Z_L
label $Z$
@plot 72,296 320x200
curve sin(x) for x in 0..10
curve cos(x) for x in 0..10
style dashed
curve tan(x) for x in 0..10
curve floor(x)/5 for x in 0..10
curve sin(x)/2 for x in 0..10 step 0.5
curve 0.1*x*y for x in 0..10
@plot 400,296 320x200
curve 1/sqrt(1 + (f/(1 kHz))^2) for f in 1 Hz..1 MHz
x log
y log
@plot 72,520 320x200
curve 0 -> U for U in [230∠0° V; 230∠-120° V; 230∠120° V]
curve ((230 V)*cos(φ), (230 V)*sin(φ)) for φ in 0..2*π
@plot 400,520 320x200
curve (2e9 Pa)*x^2 for x in 0..3
curve 1e10 Pa for x in 0..3
y name Stress
@plot 72,744 320x200
curve 0 -> (3 N, 4 N) -> [5; 1] N
@plot 400,744 320x200
curve 0 -> 1i
";
    let worksheet = Worksheet::read(text).expect("a worksheet");
    for (name, theme) in [
        ("light", eframe::egui::Theme::Light),
        ("dark", eframe::egui::Theme::Dark),
    ] {
        let mut harness = window_of(&worksheet);
        harness.set_size(vec2(1000.0, 1100.0));
        harness.ctx.set_theme(theme);
        crate::ui::calculate(&mut harness);
        harness.run_steps(3);
        let image = harness.render().expect("a screenshot");
        let file = dir.join(format!("plots-{name}.png"));
        image.save(file).expect("the screenshot is written");
        let data = harness.state().sheet().pdf("Plots").expect("a file");
        std::fs::write(dir.join("plots.pdf"), data).expect("written");
    }
}

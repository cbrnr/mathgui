//! Inserting and removing space on the page with the keys at the insertion point, the
//! commands and the page's menu.

use eframe::egui::{Event, Key, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mathgui::app::App;
use mathgui::settings::FormulaMode;

use crate::arrange::{edge, places, right_click, selected, window_with};
use crate::ui::{
    calculate, click, click_page, command, press, press_command, regions, shift_command,
    type_formulas, type_text, window_in,
};

/// A row of two formulas between one above and one below.
const ROWS: [(f32, f32, &str); 4] = [
    (72.0, 72.0, "a := 1"),
    (72.0, 144.0, "b := 2"),
    (320.0, 144.0, "c := 3"),
    (72.0, 200.0, "a + b + c ="),
];

/// The baselines of the regions.
fn lines(harness: &Harness<'_, App>) -> Vec<f32> {
    places(harness).into_iter().map(|(_, y)| y).collect()
}

fn point(harness: &Harness<'_, App>) -> Option<(f32, f32)> {
    harness.state().sheet().point().map(|p| (p.x, p.y))
}

#[test]
fn return_moves_everything_below_down_and_backspace_back_up() {
    let mut harness = window_with(&ROWS);
    click_page(&mut harness, pos2(72.0, 112.0));
    press(&mut harness, Key::Enter);
    assert_eq!(lines(&harness), [72.0, 168.0, 168.0, 224.0]);
    assert_eq!(point(&harness), Some((72.0, 136.0)));
    press(&mut harness, Key::Backspace);
    assert_eq!(lines(&harness), [72.0, 144.0, 144.0, 200.0]);
    assert_eq!(point(&harness), Some((72.0, 112.0)));
    // Up to the first formula, and no further.
    for _ in 0..5 {
        press(&mut harness, Key::Backspace);
    }
    let [first, second, third, last] = lines(&harness)[..] else {
        panic!("four regions");
    };
    assert_eq!((first, third, last - second), (72.0, second, 56.0));
    assert!((88.0..=96.0).contains(&second), "{second}");
}

#[test]
fn a_region_on_the_insertion_points_line_moves_with_it() {
    let mut harness = window_with(&ROWS);
    click_page(&mut harness, pos2(200.0, 144.0));
    press(&mut harness, Key::Enter);
    assert_eq!(lines(&harness), [72.0, 168.0, 168.0, 224.0]);
}

#[test]
fn delete_removes_the_space_below_the_insertion_point() {
    let mut harness = window_with(&ROWS);
    click_page(&mut harness, pos2(72.0, 104.0));
    press(&mut harness, Key::Delete);
    assert_eq!(lines(&harness), [72.0, 120.0, 120.0, 176.0]);
    for _ in 0..3 {
        press(&mut harness, Key::Delete);
    }
    // Up to the insertion point's line, which stays.
    assert_eq!(lines(&harness), [72.0, 104.0, 104.0, 160.0]);
    assert_eq!(point(&harness), Some((72.0, 104.0)));
}

#[test]
fn undo_takes_space_back_and_the_insertion_point_with_it() {
    let mut harness = window_with(&ROWS);
    click_page(&mut harness, pos2(72.0, 112.0));
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Enter);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(lines(&harness), [72.0, 168.0, 168.0, 224.0]);
    assert_eq!(point(&harness), Some((72.0, 136.0)));
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(lines(&harness), [72.0, 144.0, 144.0, 200.0]);
    assert_eq!(point(&harness), Some((72.0, 112.0)));
    press_command(&mut harness, shift_command(), Key::Z);
    assert_eq!(point(&harness), Some((72.0, 136.0)));
    assert_eq!(lines(&harness), [72.0, 168.0, 168.0, 224.0]);
}

#[test]
fn with_nothing_below_only_the_insertion_point_moves() {
    let mut harness = window_with(&ROWS);
    click_page(&mut harness, pos2(72.0, 304.0));
    press(&mut harness, Key::Enter);
    assert_eq!(point(&harness), Some((72.0, 328.0)));
    press(&mut harness, Key::Backspace);
    assert_eq!(point(&harness), Some((72.0, 304.0)));
    assert_eq!(lines(&harness), [72.0, 144.0, 144.0, 200.0]);
    assert!(!harness.state().sheet().can_undo());
}

#[test]
fn removing_space_changes_no_result() {
    // The second `a` is beside the first formula that reads it, below its line.
    let mut harness = window_with(&[
        (72.0, 72.0, "a := 1"),
        (72.0, 96.0, "a ="),
        (320.0, 160.0, "a := 2"),
        (72.0, 200.0, "a ="),
    ]);
    calculate(&mut harness);
    click_page(&mut harness, pos2(320.0, 144.0));
    for _ in 0..8 {
        press(&mut harness, Key::Backspace);
    }
    calculate(&mut harness);
    assert_eq!(lines(&harness)[..3], [72.0, 96.0, 104.0]);
    use mathgui::ui::sheet::Shown;
    let sheet = harness.state().sheet();
    assert_eq!(sheet.shown(1), Shown::Value("1".into()));
    assert_eq!(sheet.shown(3), Shown::Value("2".into()));
}

#[test]
fn the_commands_move_the_region_edited_or_selected_too() {
    let mut harness = window_with(&ROWS);
    let at = edge(&harness, 1);
    click(&mut harness, at);
    press_command(&mut harness, command(), Key::Enter);
    assert_eq!(lines(&harness), [72.0, 168.0, 168.0, 224.0]);
    assert_eq!(selected(&harness), [1]);
    // Edited, it stays so.
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().sheet().editing(), Some(1));
    press_command(&mut harness, shift_command(), Key::Enter);
    assert_eq!(lines(&harness), [72.0, 144.0, 144.0, 200.0]);
    assert_eq!(harness.state().sheet().editing(), Some(1));
    type_text(&mut harness, "5");
    press(&mut harness, Key::Enter);
    assert_eq!(
        regions(&harness)[1],
        crate::ui::math(72.0, 144.0, "b := 25")
    );
    // In a text field, too.
    click_page(&mut harness, pos2(400.0, 304.0));
    type_text(&mut harness, "\"Text");
    press_command(&mut harness, command(), Key::Enter);
    assert_eq!(lines(&harness)[4], 328.0);
    assert_eq!(harness.state().sheet().editing(), Some(4));
}

#[test]
fn a_right_click_on_the_page_opens_its_menu() {
    let mut harness = window_with(&ROWS);
    // It ends what is edited.
    click_page(&mut harness, pos2(400.0, 304.0));
    type_text(&mut harness, "\"Text");
    let sheet = harness.state().sheet();
    let at = sheet.on_screen(sheet.caret_rect(pos2(72.0, 112.0)).center());
    right_click(&mut harness, at);
    assert_eq!(harness.state().sheet().editing(), None);
    assert_eq!(point(&harness), Some((72.0, 112.0)));
    assert!(harness.query_by_label("Align Left").is_none());
    // Its label has the shortcut too.
    let item = harness
        .get_by_label_contains("Insert Space")
        .rect()
        .center();
    click(&mut harness, item);
    assert_eq!(lines(&harness), [72.0, 168.0, 168.0, 224.0, 328.0]);
    // The keys go on from there.
    harness.event(Event::Text("x".into()));
    harness.run_steps(2);
    assert_eq!(
        (regions(&harness)[5].x, regions(&harness)[5].y),
        (72.0, 136.0)
    );
}

/// Cases three lines tall, centered on their baseline.
const CASES: &str = "f(x) := {0 if x < 0; x if x < 1; 1 otherwise}";

#[test]
fn a_formula_that_grows_into_the_one_above_makes_room() {
    for (mode, end) in [
        (FormulaMode::Graphical, Key::Enter),
        (FormulaMode::Graphical, Key::Escape),
        (FormulaMode::Text, Key::Enter),
        (FormulaMode::Text, Key::Escape),
    ] {
        let mut harness = window_in(mode);
        type_formulas(&mut harness, &["a := 1", "b := 2"]);
        let before = lines(&harness);
        let y = point(&harness).expect("the insertion point").1;
        click_page(&mut harness, pos2(72.0, 200.0));
        type_text(&mut harness, "c := 3");
        press(&mut harness, Key::Escape);
        click_page(&mut harness, pos2(72.0, y));
        type_text(&mut harness, CASES);
        press(&mut harness, end);
        harness.run_steps(2);
        let after = lines(&harness);
        assert_eq!(after[..2], before[..], "those above stay");
        let by = after[3] - y;
        assert!(by > 0.0, "{mode:?} {end:?} {after:?}");
        assert_eq!(after[2], 200.0 + by, "what is below goes along");
        let rect = |index: usize| {
            let sheet = harness.state().sheet();
            sheet.region_rect(index).expect("drawn")
        };
        assert!(
            rect(3).top() >= rect(1).bottom(),
            "{mode:?} {end:?} {:?} {:?} {after:?}",
            rect(1),
            rect(3)
        );
        if end == Key::Enter {
            assert!(point(&harness).is_some_and(|p| p.1 > after[3]));
        }
        // One step with the typing.
        press_command(&mut harness, command(), Key::Z);
        assert_eq!(lines(&harness), [before[0], before[1], 200.0]);
    }
}

#[test]
fn a_formula_left_as_it_was_stays_where_it_is() {
    let mut harness = window_with(&[(72.0, 72.0, "a := 1"), (72.0, 96.0, CASES)]);
    let rect = harness.state().sheet().region_rect(1).expect("drawn");
    click(&mut harness, rect.center());
    assert_eq!(harness.state().sheet().editing(), Some(1));
    press(&mut harness, Key::Escape);
    harness.run_steps(2);
    assert_eq!(lines(&harness), [72.0, 96.0]);
}

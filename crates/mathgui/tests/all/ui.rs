//! The window, driven headless through egui_kittest: regions typed on the page and their
//! results, undo, files, the question about unsaved changes, zoom and the windows over the
//! worksheet.

use std::path::PathBuf;

use eframe::egui::accesskit::Toggled;
use eframe::egui::{self, Event, Key, Modifiers, Pos2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use mathgui::action::Action;
use mathgui::app::{App, Menus, Options, Pending};
use mathgui::document::{ExportFormat, FileDialogs};
use mathgui::keymap::Platform;
use mathgui::recent::RecentFiles;
use mathgui::settings::{FormulaMode, Settings};
use mathgui::ui::Overlay;
use mathgui::ui::palette::Group;
use mathgui::ui::sheet::Shown;
use mathgui_core::look::{DecimalMark, Look, Powers, ResultFormat, Rounding, WorksheetFormat};
use mathgui_core::pages::{Margins, PageSize};
use mathgui_core::rows::{Caret, Step};
use mathgui_core::worksheet::{Content, Format, Picture, Region, Worksheet};

/// The menu bar drawn by egui as on Linux, on every platform, egui's fonts, the same on
/// every platform, the menu bar shown, the palette hidden, and formulas edited in `mode`.
fn options(mode: FormulaMode) -> Options {
    Options {
        menus: Menus::Egui(Platform::Linux),
        settings: Settings {
            menu_bar: true,
            palette: false,
            formula_mode: mode,
            ..Settings::default()
        },
        system_font: false,
    }
}

/// The window, formulas edited in text mode.
pub fn window() -> Harness<'static, App> {
    window_in(FormulaMode::Text)
}

pub fn window_in(mode: FormulaMode) -> Harness<'static, App> {
    window_stepping(mode, 0.25)
}

/// The window, a frame every `dt` seconds: a sixtieth for clicks that are to count as one
/// double-click, which kittest's quarter of a second between frames nearly takes up.
pub fn window_stepping(mode: FormulaMode, dt: f32) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(vec2(1100.0, 800.0))
        .with_step_dt(dt)
        .build_eframe(move |cc| App::new(&cc.egui_ctx, options(mode)));
    harness.run_steps(2);
    harness
}

/// ⌘ on macOS, Ctrl elsewhere, as winit reports them.
pub fn command() -> Modifiers {
    let base = if cfg!(target_os = "macos") {
        Modifiers::MAC_CMD
    } else {
        Modifiers::CTRL
    };
    base | Modifiers::COMMAND
}

pub fn shift_command() -> Modifiers {
    command() | Modifiers::SHIFT
}

pub fn click(harness: &mut Harness<'_, App>, at: Pos2) {
    harness.drag_at(at);
    harness.step();
    harness.drop_at(at);
    harness.run_steps(2);
}

/// Clicks the page where the insertion point `at` (in points at 100 % from the page's left
/// top corner, a baseline's left end) has its caret.
pub fn click_page(harness: &mut Harness<'_, App>, at: Pos2) {
    let sheet = harness.state().sheet();
    let at = sheet.on_screen(sheet.caret_rect(at).center());
    click(harness, at);
}

pub fn type_text(harness: &mut Harness<'_, App>, text: &str) {
    harness.event(Event::Text(text.into()));
    harness.run_steps(2);
}

pub fn press(harness: &mut Harness<'_, App>, key: Key) {
    harness.key_press(key);
    harness.run_steps(2);
}

pub fn press_command(harness: &mut Harness<'_, App>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run_steps(2);
}

/// Runs frames until the results are those of the worksheet as it is.
pub fn calculate(harness: &mut Harness<'_, App>) {
    for _ in 0..500 {
        harness.step();
        if harness.state().sheet().calculated() {
            harness.step();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("no results");
}

/// The shapes last drawn, those in others too.
pub fn shapes<'a>(harness: &'a Harness<'_, App>) -> Vec<&'a egui::Shape> {
    let mut left: Vec<_> = harness.output().shapes.iter().map(|c| &c.shape).collect();
    let mut shapes = Vec::new();
    while let Some(shape) = left.pop() {
        match shape {
            egui::Shape::Vec(inner) => left.extend(inner),
            _ => shapes.push(shape),
        }
    }
    shapes
}

pub fn regions(harness: &Harness<'_, App>) -> Vec<Region> {
    harness.state().sheet().worksheet().regions.clone()
}

pub fn math(x: f32, y: f32, text: &str) -> Region {
    Region {
        rounding: None,
        powers: None,
        highlight: false,
        x,
        y,
        content: Content::Math(text.into()),
    }
}

/// Types formulas from the page's (72, 72) down, each ended with Return.
pub fn type_formulas(harness: &mut Harness<'_, App>, formulas: &[&str]) {
    click_page(harness, pos2(72.0, 72.0));
    for formula in formulas {
        type_text(harness, formula);
        press(harness, Key::Enter);
    }
}

#[test]
fn typing_at_the_insertion_point_makes_a_formula_and_return_goes_on_below() {
    let mut harness = window();
    click_page(&mut harness, pos2(70.0, 75.0));
    // On the grid.
    assert_eq!(harness.state().sheet().point(), Some(pos2(72.0, 72.0)));
    type_text(&mut harness, "x := 3");
    assert_eq!(harness.state().sheet().editing(), Some(0));
    assert_eq!(harness.state().sheet().point(), None);
    type_text(&mut harness, "+1");
    press(&mut harness, Key::Enter);
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x := 3 + 1")]);
    assert_eq!(harness.state().sheet().editing(), None);
    let below = harness.state().sheet().point().expect("a point below");
    assert_eq!(below.x, 72.0);
    assert!(below.y > 72.0 && below.y < 120.0, "{below:?}");
}

#[test]
fn results_show_after_their_formulas() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 3", "x*2 =", "1/0 =", "y ="]);
    calculate(&mut harness);
    let sheet = harness.state().sheet();
    assert_eq!(sheet.shown(0), Shown::Nothing);
    assert_eq!(sheet.shown(1), Shown::Value("6".into()));
    assert!(
        matches!(sheet.shown(2), Shown::Error(ref m) if m.contains("division")),
        "{:?}",
        sheet.shown(2)
    );
    assert!(matches!(sheet.shown(3), Shown::Error(_)));
}

#[test]
fn a_definition_ending_in_equals_shows_its_value() {
    let mut harness = window();
    type_formulas(
        &mut harness,
        &["x := 3 + 4 =", "v := 36 km/h = m/s", "x*v ="],
    );
    calculate(&mut harness);
    let sheet = harness.state().sheet();
    assert_eq!(sheet.shown(0), Shown::Value("7".into()));
    assert_eq!(sheet.shown(1), Shown::Value("10 m/s".into()));
    assert_eq!(sheet.shown(2), Shown::Value("70 m/s".into()));
}

#[test]
fn a_change_is_evaluated_again() {
    let mut harness = window();
    type_formulas(&mut harness, &["a := 2", "a^2 ="]);
    calculate(&mut harness);
    assert_eq!(harness.state().sheet().shown(1), Shown::Value("4".into()));
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    click(&mut harness, rect.right_center() - vec2(1.0, 0.0));
    assert_eq!(harness.state().sheet().editing(), Some(0));
    press(&mut harness, Key::End);
    type_text(&mut harness, "0");
    calculate(&mut harness);
    assert_eq!(
        regions(&harness)[0].content,
        Content::Math("a := 20".into())
    );
    assert_eq!(harness.state().sheet().shown(1), Shown::Value("400".into()));
}

#[test]
fn a_quote_starts_a_text_region() {
    let mut harness = window();
    click_page(&mut harness, pos2(200.0, 400.0));
    type_text(&mut harness, "\"");
    type_text(&mut harness, "Notes");
    press_command(&mut harness, Modifiers::SHIFT, Key::Enter);
    type_text(&mut harness, "more");
    press(&mut harness, Key::Escape);
    assert_eq!(
        regions(&harness),
        [Region {
            rounding: None,
            powers: None,
            highlight: false,
            x: 200.0,
            y: 400.0,
            content: Content::Text("Notes\nmore".into())
        }]
    );
    assert_eq!(harness.state().sheet().editing(), None);
}

#[test]
fn a_click_beside_a_region_ends_its_editing() {
    let mut harness = window();
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x := 3");
    assert_eq!(harness.state().sheet().editing(), Some(0));
    click_page(&mut harness, pos2(300.0, 300.0));
    assert_eq!(harness.state().sheet().editing(), None);
    assert_eq!(harness.state().sheet().point(), Some(pos2(304.0, 304.0)));
    type_text(&mut harness, "y := 4");
    assert_eq!(
        regions(&harness),
        [math(72.0, 72.0, "x := 3"), math(304.0, 304.0, "y := 4")]
    );
}

/// The rows of text shown in the window, as screen readers get them.
fn text_rows(harness: &Harness<'_, App>) -> usize {
    harness
        .query_all_by_role(egui::accesskit::Role::TextRun)
        .count()
}

#[test]
fn typing_never_wraps_a_line_not_even_for_a_frame() {
    let mut harness = window();
    for start in ["\"", ""] {
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, &format!("{start}Notes"));
        assert_eq!(text_rows(&harness), 1);
        // The frame of the keystroke, before the region grows to the text.
        harness.event(Event::Text("x".into()));
        harness.step();
        assert_eq!(text_rows(&harness), 1);
        press_command(&mut harness, command(), Key::Z);
    }
}

/// Where the rows of text shown begin, left to right, as screen readers get them.
fn row_lefts(harness: &Harness<'_, App>) -> Vec<f32> {
    harness
        .query_all_by_role(egui::accesskit::Role::TextRun)
        .map(|node| node.rect().left())
        .collect()
}

#[test]
fn text_stays_in_place_as_it_is_typed() {
    let mut harness = window();
    for start in ["\"", ""] {
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, &format!("{start}Notes"));
        let settled = row_lefts(&harness);
        // The frame of the keystroke, before the region grows to the text.
        harness.event(Event::Text("x".into()));
        harness.step();
        assert_eq!(row_lefts(&harness), settled, "typing after {start:?}");
        press_command(&mut harness, command(), Key::Z);
    }
}

#[test]
fn return_ends_a_text_region_and_goes_on_below_it() {
    let mut harness = window();
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "\"Two");
    press_command(&mut harness, Modifiers::SHIFT, Key::Enter);
    type_text(&mut harness, "lines");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().sheet().editing(), None);
    assert_eq!(
        regions(&harness)[0].content,
        Content::Text("Two\nlines".into())
    );
    // Below both lines.
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    let point = harness.state().sheet().point().expect("a point below");
    assert_eq!(point.x, 72.0);
    assert!(
        harness.state().sheet().on_screen(point).y > rect.bottom(),
        "{point:?}"
    );
    type_text(&mut harness, "x := 1");
    assert_eq!(regions(&harness)[1].content, Content::Math("x := 1".into()));
}

#[test]
fn shift_return_in_a_formula_is_return() {
    let mut harness = window();
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x := 1");
    press_command(&mut harness, Modifiers::SHIFT, Key::Enter);
    assert_eq!(harness.state().sheet().editing(), None);
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x := 1")]);
    let point = harness.state().sheet().point().expect("a point below");
    assert_eq!(point.x, 72.0);
    assert!(point.y > 72.0, "{point:?}");
}

#[test]
fn return_goes_on_below_the_regions_in_the_way() {
    let mut harness = window();
    type_formulas(&mut harness, &["a := 1", "b := 2", "c := 3"]);
    let after = harness.state().sheet().point().expect("a point");
    // Back to the first: Return goes on below the third, the first free line.
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    click(&mut harness, rect.right_center() - vec2(1.0, 0.0));
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().sheet().point(), Some(after));
}

#[test]
fn a_region_left_empty_is_removed() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 1"]);
    click_page(&mut harness, pos2(300.0, 300.0));
    type_text(&mut harness, "y");
    assert_eq!(regions(&harness).len(), 2);
    press(&mut harness, Key::Backspace);
    press(&mut harness, Key::Escape);
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x := 1")]);
}

#[test]
fn undo_takes_back_a_region_typed_and_redo_brings_it_back() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 1", "y := 2"]);
    let typed = regions(&harness);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(regions(&harness), typed[..1]);
    press_command(&mut harness, command(), Key::Z);
    assert!(regions(&harness).is_empty());
    press_command(&mut harness, shift_command(), Key::Z);
    press_command(&mut harness, command(), Key::Y);
    assert_eq!(regions(&harness), typed);
}

#[test]
fn undo_while_typing_keeps_the_caret_in_the_region() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 1"]);
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    click(&mut harness, rect.right_center() - vec2(1.0, 0.0));
    press(&mut harness, Key::End);
    type_text(&mut harness, "23");
    assert_eq!(
        regions(&harness)[0].content,
        Content::Math("x := 123".into())
    );
    // The text field's own undo doesn't act: the worksheet's does.
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(regions(&harness)[0].content, Content::Math("x := 1".into()));
    assert_eq!(harness.state().sheet().editing(), Some(0));
    type_text(&mut harness, "0");
    assert_eq!(
        regions(&harness)[0].content,
        Content::Math("x := 10".into())
    );
}

#[test]
fn dragging_a_region_by_its_edge_moves_it() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 1"]);
    press(&mut harness, Key::Escape);
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    let from = rect.left_center() - vec2(2.0, 0.0);
    harness.drag_at(from);
    harness.step();
    for step in 1..=10 {
        harness.hover_at(from + vec2(4.0 * step as f32, 8.0 * step as f32));
        harness.step();
    }
    harness.drop_at(from + vec2(40.0, 80.0));
    harness.run_steps(2);
    assert_eq!(regions(&harness), [math(112.0, 152.0, "x := 1")]);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x := 1")]);
}

#[test]
fn a_dragged_region_moves_from_one_grid_place_to_the_next() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 1"]);
    press(&mut harness, Key::Escape);
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    let from = rect.left_center() - vec2(2.0, 0.0);
    harness.drag_at(from);
    harness.step();
    // Before the drop: on the grid already, the step nearest to where the pointer went.
    harness.hover_at(from + vec2(3.0, 0.0));
    harness.step();
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x := 1")]);
    harness.hover_at(from + vec2(13.0, 13.0));
    harness.step();
    assert_eq!(regions(&harness), [math(88.0, 88.0, "x := 1")]);
    harness.drop_at(from + vec2(13.0, 13.0));
    harness.run_steps(2);
    assert_eq!(regions(&harness), [math(88.0, 88.0, "x := 1")]);
}

#[test]
fn a_regions_place_is_where_its_baseline_begins() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 1"]);
    click_page(&mut harness, pos2(200.0, 72.0));
    type_text(&mut harness, "y := a/b");
    press(&mut harness, Key::Escape);
    let plain = harness.state().sheet().region_rect(0).expect("drawn");
    let fraction = harness.state().sheet().region_rect(1).expect("drawn");
    let baseline = harness.state().sheet().on_screen(pos2(72.0, 72.0));
    assert_eq!(plain.left(), baseline.x);
    // Both on one baseline: the fraction reaches higher above it.
    assert!(plain.top() < baseline.y && baseline.y < plain.bottom());
    assert!(fraction.top() < plain.top() && baseline.y < fraction.bottom());
    // A formula edited as text keeps its baseline too.
    click(&mut harness, plain.center());
    let edited = harness.state().sheet().region_rect(0).expect("drawn");
    assert!(edited.top() < baseline.y && baseline.y < edited.bottom());
}

/// The text fields shown, as screen readers get them.
fn text_fields(harness: &Harness<'_, App>) -> usize {
    harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .count()
}

#[test]
fn a_region_is_typeset_until_a_click_edits_its_text() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 1/2"]);
    press(&mut harness, Key::Escape);
    // Typeset: no text field, its text for screen readers.
    assert_eq!(text_fields(&harness), 0);
    let typeset = harness.state().sheet().region_rect(0).expect("drawn");
    harness.get_by_label("x := 1/2");
    click(&mut harness, typeset.center());
    assert_eq!(harness.state().sheet().editing(), Some(0));
    assert_eq!(text_fields(&harness), 1);
    // The caret at the end.
    type_text(&mut harness, "0");
    assert_eq!(
        regions(&harness)[0].content,
        Content::Math("x := 1/20".into())
    );
    press(&mut harness, Key::Escape);
    assert_eq!(harness.state().sheet().editing(), None);
    assert_eq!(text_fields(&harness), 0);
}

#[test]
fn a_fraction_makes_its_region_taller_and_return_goes_on_below_it() {
    let mut harness = window();
    type_formulas(&mut harness, &["a := 1+2", "b := 1/2"]);
    let sheet = harness.state().sheet();
    let flat = sheet.region_rect(0).expect("drawn");
    let tall = sheet.region_rect(1).expect("drawn");
    assert!(tall.height() > 1.5 * flat.height(), "{flat:?} {tall:?}");
    // Below the fraction as it is typeset, not only below its text.
    let point = sheet.point().expect("a point below");
    assert!(
        sheet.on_screen(point).y > tall.bottom(),
        "{point:?} {tall:?}"
    );
}

#[test]
fn a_click_on_a_link_opens_it() {
    let mut harness = window();
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "\"[link](https://example.org) and more");
    press(&mut harness, Key::Escape);
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    let at = rect.left_center() + vec2(8.0, 0.0);
    harness.drag_at(at);
    harness.step();
    // Only the release, for its frame's output to be the last.
    harness.event(Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    let opened =
        harness.output().platform_output.commands.iter().any(
            |c| matches!(c, egui::OutputCommand::OpenUrl(o) if o.url == "https://example.org"),
        );
    assert!(opened);
    harness.run_steps(2);
    assert_eq!(harness.state().sheet().editing(), None);
    // Elsewhere, a click edits the text.
    click(&mut harness, rect.right_center() - vec2(4.0, 0.0));
    assert_eq!(harness.state().sheet().editing(), Some(0));
}

/// File dialogs that answer with the paths given.
#[derive(Default)]
pub struct Dialogs {
    pub open: Option<PathBuf>,
    pub save: Option<PathBuf>,
    pub picture: Option<PathBuf>,
    pub import: Option<PathBuf>,
    /// The directory to export to, under the name suggested.
    pub export: Option<PathBuf>,
}

impl FileDialogs for Dialogs {
    fn open(&mut self) -> Option<PathBuf> {
        self.open.clone()
    }

    fn save(&mut self, _: &str) -> Option<PathBuf> {
        self.save.clone()
    }

    fn import(&mut self) -> Option<PathBuf> {
        self.import.clone()
    }

    fn export(&mut self, name: &str, _: ExportFormat) -> Option<PathBuf> {
        self.export.as_ref().map(|dir| dir.join(name))
    }

    fn picture(&mut self) -> Option<PathBuf> {
        self.picture.clone()
    }
}

/// An empty directory of its own for a test's files.
pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mathgui-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn save_new_and_open_bring_a_worksheet_back() {
    let dir = scratch("save");
    let mut harness = window();
    // Without an extension, the dialog's answer gets one.
    harness.state_mut().set_dialogs(Box::new(Dialogs {
        open: Some(dir.join("sheet.mgw")),
        save: Some(dir.join("sheet")),
        ..Dialogs::default()
    }));
    type_formulas(&mut harness, &["x := 1", "x ="]);
    assert!(harness.state().modified());
    let edited = if cfg!(target_os = "macos") {
        "Untitled — Edited"
    } else {
        "*Untitled"
    };
    assert_eq!(harness.state().document_title(), edited);
    press_command(&mut harness, command(), Key::S);
    assert_eq!(
        harness.state().path(),
        Some(dir.join("sheet.mgw").as_path())
    );
    assert!(!harness.state().modified());
    assert_eq!(harness.state().document_title(), "sheet.mgw");
    let saved = regions(&harness);
    let text = std::fs::read_to_string(dir.join("sheet.mgw")).expect("saved");
    assert_eq!(Worksheet::read(&text).expect("a worksheet").regions, saved);

    press_command(&mut harness, command(), Key::N);
    assert!(regions(&harness).is_empty());
    assert_eq!(harness.state().path(), None);
    press_command(&mut harness, command(), Key::O);
    assert_eq!(regions(&harness), saved);
    assert!(!harness.state().modified());
    calculate(&mut harness);
    assert_eq!(harness.state().sheet().shown(1), Shown::Value("1".into()));
    // Nothing to undo in a worksheet just opened.
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(regions(&harness), saved);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn unsaved_changes_are_asked_about_first() {
    let dir = scratch("unsaved");
    let mut harness = window();
    harness.state_mut().set_dialogs(Box::new(Dialogs {
        open: None,
        save: Some(dir.join("kept.mgw")),
        ..Dialogs::default()
    }));
    type_formulas(&mut harness, &["x := 1"]);
    press_command(&mut harness, command(), Key::N);
    assert_eq!(harness.state().question(), Some(&Pending::New));
    // Cancel keeps everything.
    harness.get_by_label("Cancel").click();
    harness.run_steps(2);
    assert_eq!(harness.state().question(), None);
    assert_eq!(regions(&harness).len(), 1);
    // Don't Save lets the changes go.
    press_command(&mut harness, command(), Key::N);
    harness.get_by_label("Don't Save").click();
    harness.run_steps(2);
    assert!(regions(&harness).is_empty());
    // Save saves them first.
    type_formulas(&mut harness, &["y := 2"]);
    press_command(&mut harness, command(), Key::Q);
    assert_eq!(harness.state().question(), Some(&Pending::Close));
    harness.get_by_label("Save").click();
    harness.run_steps(2);
    let text = std::fs::read_to_string(dir.join("kept.mgw")).expect("saved");
    assert!(text.contains("y := 2"), "{text}");
    let _ = std::fs::remove_dir_all(dir);
}

/// The worksheet of the tour, as its file in the repository has it.
pub fn tour() -> Worksheet {
    example("tour.mgw")
}

/// That of the guide.
pub fn guide() -> Worksheet {
    example("guide.mgw")
}

fn example(name: &str) -> Worksheet {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let path = std::path::Path::new(folder).join(name);
    let text = std::fs::read_to_string(path).expect("the example's file");
    Worksheet::read(&text).expect("a worksheet")
}

#[test]
fn what_the_tour_says_to_type_gives_its_formulas() {
    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(456.0, 232.0));
    type_text(&mut harness, "2+3/4=");
    press(&mut harness, Key::Enter);
    calculate(&mut harness);
    assert_eq!(value(&harness, 0), "2.75");

    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(456.0, 376.0));
    for c in "h_0:=45 m".chars() {
        type_text(&mut harness, &c.to_string());
    }
    press(&mut harness, Key::Enter);
    assert_eq!(
        regions(&harness)[0].content,
        Content::Math("h_0 := 45 m".into())
    );

    let mut harness = window_in(FormulaMode::Graphical);
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::Tour);
    harness.run_steps(2);
    let count = regions(&harness).len();
    click_page(&mut harness, pos2(456.0, 640.0));
    for c in "t_1:=sqrt(2*h_0/g=".chars() {
        type_text(&mut harness, &c.to_string());
    }
    press(&mut harness, Key::Enter);
    calculate(&mut harness);
    let index = regions(&harness).iter().position(|r| r.y == 640.0);
    let index = index.expect("the formula typed");
    assert_eq!(regions(&harness).len(), count + 1);
    assert_eq!(value(&harness, index), "3.02891 s");
}

fn value(harness: &Harness<'_, App>, index: usize) -> String {
    match harness.state().sheet().shown(index) {
        Shown::Value(value) => value,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_help_menu_opens_the_tour_as_a_new_worksheet() {
    let dir = scratch("tour");
    let mut harness = window();
    harness.state_mut().set_dialogs(Box::new(Dialogs {
        save: Some(dir.join("mine.mgw")),
        ..Dialogs::default()
    }));
    // Changes to the worksheet shown are asked about first.
    type_formulas(&mut harness, &["x := 1"]);
    click_button(&mut harness, "Help");
    click_button(&mut harness, "Interactive Tour");
    assert_eq!(harness.state().question(), Some(&Pending::Tour));
    harness.get_by_label("Don't Save").click();
    harness.run_steps(2);
    assert_eq!(regions(&harness), tour().regions);
    assert_eq!(harness.state().path(), None);
    assert_eq!(harness.state().document_title(), "Untitled");
    assert!(!harness.state().modified());
    // Saving asks where to.
    press_command(&mut harness, command(), Key::S);
    assert_eq!(harness.state().path(), Some(dir.join("mine.mgw").as_path()));
    assert_eq!(regions(&harness), tour().regions);
    // Opened again, the tour is no longer that file.
    click_button(&mut harness, "Help");
    click_button(&mut harness, "Interactive Tour");
    assert_eq!(harness.state().path(), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_the_first_start_shows_the_tour() {
    let dir = scratch("first");
    let file = dir.join("sheet.mgw");
    std::fs::write(&file, Worksheet::default().write()).expect("written");
    let mut storage = Memory::default();
    // A start with a file shows the file, and leaves the tour for the next one.
    let mut harness = window();
    harness.state_mut().open_first(Some(&file), Some(&storage));
    assert!(regions(&harness).is_empty());
    assert_eq!(harness.state().path(), Some(file.as_path()));
    eframe::App::save(harness.state_mut(), &mut storage);

    let mut harness = window();
    harness.state_mut().open_first(None, Some(&storage));
    assert_eq!(regions(&harness), tour().regions);
    assert!(!harness.state().modified());
    eframe::App::save(harness.state_mut(), &mut storage);

    let mut harness = window();
    harness.state_mut().open_first(None, Some(&storage));
    assert!(regions(&harness).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// A worksheet file at `path` with one formula.
pub fn worksheet_file(path: &std::path::Path, formula: &str) {
    let sheet = Worksheet {
        regions: vec![math(72.0, 72.0, formula)],
        ..Worksheet::default()
    };
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
    std::fs::write(path, sheet.write()).expect("written");
}

#[test]
fn the_recent_files_menu_opens_files_of_earlier_runs() {
    let dir = scratch("recent");
    let (a, b) = (dir.join("a.mgw"), dir.join("b.mgw"));
    worksheet_file(&a, "a := 1");
    worksheet_file(&b, "b := 2");
    let mut storage = Memory::default();
    let mut harness = window();
    click_button(&mut harness, "File");
    assert!(disabled(&harness, "Recent Files"));
    press(&mut harness, Key::Escape);
    harness.state_mut().open(&a);
    harness.state_mut().open(&b);
    eframe::App::save(harness.state_mut(), &mut storage);

    let mut harness = window();
    harness.state_mut().open_first(Some(&b), Some(&storage));
    harness.run_steps(2);
    // Changes are asked about first.
    click_page(&mut harness, pos2(200.0, 200.0));
    type_text(&mut harness, "c := 3");
    press(&mut harness, Key::Enter);
    click_button(&mut harness, "File");
    click_button(&mut harness, "Recent Files");
    click_button(&mut harness, "a.mgw");
    assert_eq!(harness.state().question(), Some(&Pending::Open(a.clone())));
    harness.get_by_label("Don't Save").click();
    harness.run_steps(2);
    assert_eq!(harness.state().path(), Some(a.as_path()));
    assert_eq!(regions(&harness), [math(72.0, 72.0, "a := 1")]);

    click_button(&mut harness, "File");
    click_button(&mut harness, "Recent Files");
    click_button(&mut harness, "Clear Recent Files");
    click_button(&mut harness, "File");
    assert!(disabled(&harness, "Recent Files"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_recent_file_that_is_gone_leaves_the_menu() {
    let dir = scratch("recent-gone");
    let (a, b) = (dir.join("a.mgw"), dir.join("b.mgw"));
    worksheet_file(&a, "a := 1");
    worksheet_file(&b, "b := 2");
    let mut harness = window();
    harness.state_mut().open(&a);
    harness.state_mut().open(&b);
    std::fs::remove_file(&a).expect("removed");
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::OpenRecent(1));
    harness.run_steps(2);
    assert!(harness.state().notice().is_some());
    assert_eq!(harness.state().path(), Some(b.as_path()));
    harness.get_by_label("OK").click();
    harness.run_steps(2);
    click_button(&mut harness, "File");
    click_button(&mut harness, "Recent Files");
    assert!(harness.query_by_label("b.mgw").is_some());
    assert!(harness.query_by_label("a.mgw").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn recent_files_are_the_latest_first_each_once_told_apart_by_folder() {
    let root = std::env::temp_dir();
    let mut recent = RecentFiles::default();
    for i in 0..20 {
        recent.add(&root.join(format!("{i}.mgw")));
    }
    assert_eq!(recent.paths().len(), mathgui::recent::MOST);
    assert_eq!(recent.labels()[..2], ["19.mgw", "18.mgw"]);
    recent.add(&root.join("18.mgw"));
    assert_eq!(recent.labels()[..3], ["18.mgw", "19.mgw", "17.mgw"]);
    let folder = root.join("other");
    recent.add(&folder.join("18.mgw"));
    let labels = recent.labels();
    assert_eq!(labels[0], format!("18.mgw — {}", folder.display()));
    assert_eq!(
        labels[1],
        format!(
            "18.mgw — {}",
            root.join("18.mgw").parent().expect("a folder").display()
        )
    );
    assert_eq!(labels[2], "19.mgw");
    let mut storage = Memory::default();
    recent.save(&mut storage);
    assert_eq!(RecentFiles::load(Some(&storage)), recent);
}

#[test]
fn a_worksheet_put_in_place_is_shown_from_its_top() {
    let mut harness = window();
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::Tour);
    harness.run_steps(2);
    let top = harness.state().sheet().on_screen(Pos2::ZERO);
    wheel(&mut harness, pos2(500.0, 400.0), -10.0, Modifiers::NONE);
    assert!(harness.state().sheet().on_screen(Pos2::ZERO).y < top.y);
    harness.state_mut().perform(&ctx, Action::Tour);
    harness.run_steps(2);
    assert_eq!(harness.state().sheet().on_screen(Pos2::ZERO), top);
}

#[test]
fn a_file_that_is_not_a_worksheet_is_not_opened() {
    let dir = scratch("notice");
    let path = dir.join("other.mgw");
    std::fs::write(&path, "hello\n").expect("written");
    let mut harness = window();
    harness.state_mut().open(&path);
    harness.run_steps(2);
    let notice = harness.state().notice().expect("a notice").to_owned();
    assert!(notice.contains("other.mgw"), "{notice}");
    assert!(notice.contains("not a MathGUI worksheet"), "{notice}");
    assert_eq!(harness.state().path(), None);
    harness.get_by_label("OK").click();
    harness.run_steps(2);
    assert_eq!(harness.state().notice(), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_caret_goes_where_the_click_is_and_text_begins_at_it() {
    let mut harness = window();
    for at in [pos2(100.0, 100.0), pos2(203.0, 305.0), pos2(75.0, 211.0)] {
        let screen = harness.state().sheet().on_screen(at);
        click(&mut harness, screen);
        let sheet = harness.state().sheet();
        let caret = sheet.caret_rect(sheet.point().expect("a point"));
        assert!((caret.center() - at).abs().max_elem() <= 4.0, "{caret:?}");
        assert!(caret.height() > 12.0 && caret.height() < 24.0, "{caret:?}");
        type_text(&mut harness, "\"Text");
        press(&mut harness, Key::Escape);
        let sheet = harness.state().sheet();
        let index = sheet.worksheet().regions.len() - 1;
        let text = sheet.region_rect(index).expect("drawn");
        assert!((text.left_top() - sheet.on_screen(caret.min)).length() < 1.0);
        press(&mut harness, Key::Escape);
    }
}

#[test]
fn the_insertion_point_stays_in_sight_as_keys_move_it() {
    let mut harness = window();
    click_page(&mut harness, pos2(72.0, 72.0));
    for _ in 0..200 {
        press(&mut harness, Key::ArrowDown);
    }
    harness.run_steps(10);
    // On a second page now.
    let sheet = harness.state().sheet();
    let point = sheet.point().expect("a point");
    assert_eq!(point.y, 72.0 + 200.0 * 8.0);
    let y = sheet.on_screen(point).y;
    assert!(y > 100.0 && y < 800.0, "{y}");
}

#[test]
fn esc_takes_the_insertion_point_away() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 1"]);
    press(&mut harness, Key::Escape);
    click_page(&mut harness, pos2(100.0, 100.0));
    assert!(harness.state().sheet().point().is_some());
    press(&mut harness, Key::ArrowRight);
    assert_eq!(harness.state().sheet().point(), Some(pos2(112.0, 104.0)));
    press(&mut harness, Key::Escape);
    assert_eq!(harness.state().sheet().point(), None);
}

#[test]
fn command_plus_and_minus_zoom_the_worksheet() {
    let mut harness = window();
    harness.key_press_modifiers(command(), Key::Equals);
    harness.run_steps(2);
    assert!(harness.state().sheet().zoom() > 1.0);
    harness.key_press_modifiers(command(), Key::Num0);
    harness.run_steps(2);
    assert_eq!(harness.state().sheet().zoom(), 1.0);
    harness.key_press_modifiers(command(), Key::Minus);
    harness.run_steps(2);
    assert!(harness.state().sheet().zoom() < 1.0);
}

#[test]
fn settings_open_with_command_comma_and_close_with_esc() {
    let mut harness = window();
    harness.key_press_modifiers(command(), Key::Comma);
    harness.run_steps(3);
    assert!(harness.state().settings_open());
    assert_eq!(harness.state().active_window(), Some(Overlay::Settings));
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(!harness.state().settings_open());
}

/// A screenshot of the window, light and dark, written to the directory in
/// `MATHGUI_SCREENSHOTS`; skipped without it.
/// The tree of the formula edited graphically, written as text, and its caret.
fn edited_tree(harness: &Harness<'_, App>) -> Option<(String, Caret)> {
    let editor = harness.state().sheet().editor()?;
    Some((editor.root().linear(), editor.caret().clone()))
}

#[test]
fn a_formula_is_typed_as_a_tree_in_graphical_mode() {
    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x:3+1/2");
    assert_eq!(harness.state().sheet().editing(), Some(0));
    assert_eq!(
        text_fields(&harness),
        0,
        "no text field: the tree is edited"
    );
    let (tree, caret) = edited_tree(&harness).expect("a graphical editor");
    assert_eq!(tree, "x:=3+((1)/(2))");
    // In the denominator.
    assert_eq!(caret.path.len(), 1);
    // Kept as text mode prints it.
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x := 3 + 1/2")]);
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().sheet().editing(), None);
    assert!(harness.state().sheet().point().is_some_and(|p| p.y > 72.0));
    // The result of a formula typed so.
    type_text(&mut harness, "x^2=");
    calculate(&mut harness);
    assert_eq!(
        harness.state().sheet().shown(1),
        Shown::Value("12.25".into())
    );
}

#[test]
fn a_unit_typed_after_a_number_and_after_equals_shows_the_value_in_it() {
    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    // `/` after a number takes its unit: 100 km/h.
    type_text(&mut harness, "v:100km/h");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "v := 100 km/h")]);
    press(&mut harness, Key::Enter);
    type_text(&mut harness, "v=mph");
    assert_eq!(
        regions(&harness)[1].content,
        Content::Math("v = mph".into())
    );
    press(&mut harness, Key::Enter);
    calculate(&mut harness);
    assert_eq!(
        harness.state().sheet().shown(1),
        Shown::Value("62.1371 mph".into())
    );
    // Its number goes between `=` and the unit; a click at the end is after the unit.
    let rect = harness.state().sheet().region_rect(1).expect("drawn");
    click(&mut harness, rect.right_center() - vec2(1.0, 0.0));
    let (tree, caret) = edited_tree(&harness).expect("a graphical editor");
    assert_eq!((tree.as_str(), caret.offset), ("v=mph", 5));
    // Edited, it holds only what was typed: the number is gone until it is left.
    let edited = harness.state().sheet().region_rect(1).expect("drawn");
    assert!(edited.width() < rect.width() - 20.0, "{edited:?} {rect:?}");
    for _ in 0..3 {
        press(&mut harness, Key::Backspace);
    }
    type_text(&mut harness, "m/s");
    calculate(&mut harness);
    assert_eq!(
        harness.state().sheet().shown(1),
        Shown::Value("27.7778 m/s".into())
    );
}

#[test]
fn up_and_down_move_between_numerator_and_denominator() {
    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "ab/c");
    press(&mut harness, Key::ArrowUp);
    let (_, caret) = edited_tree(&harness).expect("a graphical editor");
    assert_eq!(caret.path, [Step { node: 0, child: 0 }]);
    type_text(&mut harness, "d");
    press(&mut harness, Key::ArrowDown);
    type_text(&mut harness, "e");
    // At the place nearest across: `c`'s end is under the middle of `ab`.
    let (tree, _) = edited_tree(&harness).expect("a graphical editor");
    assert_eq!(tree, "((adb)/(ce))");
}

#[test]
fn shift_with_up_and_down_selects_more_and_less_of_a_formula() {
    for mode in [FormulaMode::Text, FormulaMode::Graphical] {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        // Typed without spaces, it is spaced as it is printed.
        type_text(&mut harness, "z:=3*x+5*y");
        assert_eq!(regions(&harness), [math(72.0, 72.0, "z := 3*x + 5*y")]);
        // `y`, `5*y`, the sum, and back to `5*y`, which typing replaces.
        for key in [Key::ArrowUp, Key::ArrowUp, Key::ArrowUp, Key::ArrowDown] {
            press_command(&mut harness, Modifiers::SHIFT, key);
        }
        type_text(&mut harness, "w");
        assert_eq!(regions(&harness), [math(72.0, 72.0, "z := 3*x + w")]);
        // `w`, the sum, the definition.
        for _ in 0..3 {
            press_command(&mut harness, Modifiers::SHIFT, Key::ArrowUp);
        }
        type_text(&mut harness, "a");
        assert_eq!(regions(&harness), [math(72.0, 72.0, "a")]);
    }
}

#[test]
fn space_is_typed_and_goes_where_none_belongs_as_the_editing_ends() {
    for mode in [FormulaMode::Text, FormulaMode::Graphical] {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        for key in "v := 5 m + 2 m ".chars() {
            type_text(&mut harness, &key.to_string());
        }
        press(&mut harness, Key::Escape);
        assert_eq!(regions(&harness), [math(72.0, 72.0, "v := 5 m + 2 m")]);
        // One undo step takes all of it back.
        press_command(&mut harness, command(), Key::Z);
        assert!(regions(&harness).is_empty());
    }
}

/// Drags the pointer from `from` to `to` in steps, then lets go.
pub fn drag(harness: &mut Harness<'_, App>, from: Pos2, to: Pos2) {
    harness.drag_at(from);
    harness.step();
    for step in 1..=10 {
        harness.hover_at(from + (to - from) * step as f32 / 10.0);
        harness.step();
    }
    harness.drop_at(to);
    harness.run_steps(2);
}

#[test]
fn a_drag_selects_in_a_formula_edited_graphically() {
    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "a+b*c+d");
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    // Across all of it, from its end back to its start: typing replaces the selection.
    drag(
        &mut harness,
        rect.right_center() - vec2(1.0, 0.0),
        rect.left_center() + vec2(1.0, 0.0),
    );
    let selected = harness.state().sheet().editor().and_then(|e| e.selected());
    assert_eq!(selected.map(|r| r.linear()), Some("a+b*c+d".into()));
    type_text(&mut harness, "x");
    assert_eq!(edited_tree(&harness).map(|(t, _)| t), Some("x".into()));
    // A drag on a formula not edited edits it and selects.
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().sheet().editing(), None);
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    drag(
        &mut harness,
        rect.left_center() + vec2(1.0, 0.0),
        rect.right_center() + vec2(-1.0, 0.0),
    );
    assert_eq!(harness.state().sheet().editing(), Some(0));
    let selected = harness.state().sheet().editor().and_then(|e| e.selected());
    assert_eq!(selected.map(|r| r.linear()), Some("x".into()));
}

/// Half a second without input, so that the clicks before don't count with the next.
fn pause(harness: &mut Harness<'_, App>) {
    harness.run_steps(30);
}

/// Clicks twice at `at` in a window stepping fast enough (`window_stepping`).
pub fn double_click(harness: &mut Harness<'_, App>, at: Pos2) {
    pause(harness);
    for _ in 0..2 {
        harness.drag_at(at);
        harness.step();
        harness.drop_at(at);
        harness.step();
    }
    harness.run_steps(2);
}

/// Clicks three times at `at`, as [`double_click`].
fn triple_click(harness: &mut Harness<'_, App>, at: Pos2) {
    pause(harness);
    for _ in 0..3 {
        harness.drag_at(at);
        harness.step();
        harness.drop_at(at);
        harness.step();
    }
    harness.run_steps(2);
}

#[test]
fn a_double_click_selects_an_operand_and_a_triple_click_all() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_stepping(mode, 1.0 / 60.0);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "ab:=3*x+5*y");
        press(&mut harness, Key::Enter);
        // On the formula's first name, typeset still: typing replaces it.
        let rect = harness.state().sheet().region_rect(0).expect("drawn");
        double_click(&mut harness, rect.left_center() + vec2(2.0, 0.0));
        type_text(&mut harness, "w");
        assert_eq!(
            regions(&harness),
            [math(72.0, 72.0, "w := 3*x + 5*y")],
            "{mode:?}"
        );
        let rect = harness.state().sheet().region_rect(0).expect("drawn");
        triple_click(&mut harness, rect.left_center() + vec2(2.0, 0.0));
        type_text(&mut harness, "q");
        assert_eq!(regions(&harness), [math(72.0, 72.0, "q")], "{mode:?}");
    }
}

#[test]
fn a_double_click_in_text_mode_selects_a_number_whole() {
    let mut harness = window_stepping(FormulaMode::Text, 1.0 / 60.0);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "a:=9.81*x");
    let text = "a := 9.81*x";
    assert_eq!(regions(&harness), [math(72.0, 72.0, text)]);
    // On the `8`, in monospace: egui's word would end at the point.
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    let advance = rect.width() / text.chars().count() as f32;
    double_click(&mut harness, rect.left_center() + vec2(advance * 7.5, 0.0));
    type_text(&mut harness, "2");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "a := 2*x")]);
}

#[test]
fn an_unfinished_formula_keeps_its_structure() {
    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x/");
    press(&mut harness, Key::Escape);
    assert_eq!(regions(&harness), [math(72.0, 80.0, "((x)/(■))")]);
    calculate(&mut harness);
    assert_eq!(
        harness.state().sheet().shown(0),
        Shown::Error("a placeholder is empty".into())
    );
    // Clicked again, it is the fraction it was, the caret where the click is.
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    click(&mut harness, rect.left_center() + vec2(1.0, 0.0));
    let (tree, caret) = edited_tree(&harness).expect("a graphical editor");
    assert_eq!(tree, "((x)/(■))");
    assert_eq!(caret, Caret::start());
}

#[test]
fn command_e_switches_a_formula_between_graphical_and_text_mode() {
    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "a/b");
    assert_eq!(harness.state().sheet().text_mode(), Some(false));
    press_command(&mut harness, command(), Key::E);
    assert_eq!(harness.state().sheet().text_mode(), Some(true));
    assert_eq!(text_fields(&harness), 1);
    type_text(&mut harness, "+1");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "a/b + 1")]);
    press_command(&mut harness, command(), Key::E);
    assert_eq!(harness.state().sheet().text_mode(), Some(false));
    let (tree, _) = edited_tree(&harness).expect("a graphical editor");
    assert_eq!(tree, "((a)/(b))+1");
    // Still in graphical mode when it is edited again.
    press(&mut harness, Key::Escape);
    assert_eq!(harness.state().sheet().text_mode(), None);
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    click(&mut harness, rect.center());
    assert_eq!(harness.state().sheet().text_mode(), Some(false));
}

#[test]
fn undo_in_graphical_mode_brings_the_tree_back() {
    let mut harness = window_in(FormulaMode::Graphical);
    type_formulas(&mut harness, &["a+b"]);
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    click(&mut harness, rect.right_center() - vec2(1.0, 0.0));
    type_text(&mut harness, "/c");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "a + b/c")]);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(regions(&harness), [math(72.0, 72.0, "a + b")]);
    let (tree, _) = edited_tree(&harness).expect("still edited");
    assert_eq!(tree, "a+b");
}

#[test]
fn an_at_sign_types_polar_form_in_both_modes() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        // A key at a time, as typed.
        for key in ["z", ":=", "5", "@", "3", "0", "°", "V"] {
            type_text(&mut harness, key);
        }
        press(&mut harness, Key::Enter);
        for key in ["z", "=", "@"] {
            type_text(&mut harness, key);
        }
        press(&mut harness, Key::Enter);
        calculate(&mut harness);
        let formulas: Vec<Content> = regions(&harness).into_iter().map(|r| r.content).collect();
        assert_eq!(
            formulas,
            [
                Content::Math("z := 5∠30° V".into()),
                Content::Math("z = ∠".into())
            ]
        );
        assert_eq!(
            harness.state().sheet().shown(1),
            Shown::Value("5∠30° V".into())
        );
    }
}

#[test]
fn a_menu_over_the_page_leaves_the_keyboard_with_the_text_edited() {
    let mut harness = window();
    click_page(&mut harness, pos2(72.0, 200.0));
    type_text(&mut harness, "x := 1");
    let view = harness.get_by_label("View").rect().center();
    click(&mut harness, view);
    let grid = harness.get_by_label("Show Grid").rect().center();
    click(&mut harness, grid);
    assert_eq!(harness.state().sheet().editing(), Some(0));
    type_text(&mut harness, "2");
    assert_eq!(regions(&harness), [math(72.0, 200.0, "x := 12")]);
}

/// The window with the palette shown, formulas edited in `mode`.
fn window_with_palette(mode: FormulaMode) -> Harness<'static, App> {
    let mut harness = window_in(mode);
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::TogglePalette);
    harness.run_steps(2);
    harness
}

/// Clicks the palette's button `label` with the mouse, as a press and a release.
pub fn click_button(harness: &mut Harness<'_, App>, label: &str) {
    let at = harness.get_by_label(label).rect().center();
    click(harness, pos2(at.x, at.y));
}

/// Whether the palette's button `label` is disabled.
fn disabled(harness: &Harness<'_, App>, label: &str) -> bool {
    harness.get_by_label(label).accesskit_node().is_disabled()
}

#[test]
fn the_palette_types_into_the_formula() {
    let mut harness = window_with_palette(FormulaMode::Graphical);
    type_formulas(&mut harness, &["x"]);
    press(&mut harness, Key::Escape);
    // With nothing to put them into, the buttons are disabled.
    assert!(disabled(&harness, "Square Root"));
    assert!(disabled(&harness, "Circle Constant"));
    // At the insertion point, a button starts a formula.
    click_page(&mut harness, pos2(72.0, 120.0));
    assert!(!disabled(&harness, "Square Root"));
    click_button(&mut harness, "Square Root");
    type_text(&mut harness, "2*");
    click_button(&mut harness, "Circle Constant");
    let (tree, _) = edited_tree(&harness).expect("a graphical editor");
    assert_eq!(tree, "sqrt(2*π)");
    press(&mut harness, Key::Enter);
    assert_eq!(regions(&harness)[1], math(72.0, 120.0, "sqrt(2*π)"));
}

#[test]
fn the_palettes_tooltips_name_a_button_and_what_to_type_on_one_line() {
    let mut harness = window_with_palette(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    for (name, typed) in [
        ("Fraction", "/"),
        ("Sum", "sum(k^2 for k in 1..n)"),
        ("Not Equal", "!="),
        ("Circle Constant", "\\pi"),
        ("Euler's Number", "e"),
        ("Alpha", "\\alpha"),
        ("Capital Gamma", "\\Gamma"),
        ("Ohm", "ohm"),
    ] {
        let at = harness.get_by_label(name).rect().center();
        harness.hover_at(at);
        harness.run_steps(10);
        // The button's and the tooltip's.
        let names: Vec<_> = harness.get_all_by_label(name).map(|n| n.rect()).collect();
        assert_eq!(names.len(), 2, "{name}");
        let typed = harness.get_by_label(typed).rect();
        let beside =
            |r: &egui::Rect| r.right() < typed.left() && r.y_range().contains(typed.center().y);
        assert!(names.iter().any(beside), "{name}");
        if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
            let path = std::path::PathBuf::from(dir).join(format!("tip-{name}.png"));
            let image = harness.render().expect("a screenshot");
            image.save(path).expect("written");
        }
    }
}

#[test]
fn a_disabled_palette_button_says_why_below_its_name() {
    let mut harness = window_with_palette(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "\"Text");
    let at = harness.get_by_label("Sum").rect().center();
    harness.hover_at(at);
    harness.run_steps(10);
    let typed = harness.get_by_label("sum(k^2 for k in 1..n)").rect();
    let why = harness.get_by_label("Structures can only be inserted into formulas.");
    assert!(why.rect().top() >= typed.bottom());
    if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        let path = std::path::PathBuf::from(dir).join("tip-disabled.png");
        let image = harness.render().expect("a screenshot");
        image.save(path).expect("written");
    }
}

#[test]
fn the_palettes_groups_fold_away() {
    let mut harness = window_with_palette(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "5");
    let top = |harness: &Harness<'_, App>| harness.get_by_label("Ohm").rect().top();
    let before = top(&harness);
    click_button(&mut harness, "Collapse Greek");
    assert!(harness.query_by_label("Alpha").is_none());
    assert!(top(&harness) < before - 200.0);
    // The formula edited keeps the keyboard.
    click_button(&mut harness, "Ohm");
    press(&mut harness, Key::Enter);
    assert_eq!(regions(&harness), [math(72.0, 72.0, "5 Ω")]);
    // The settings keep it.
    assert_eq!(harness.state().settings().folded, [Group::Greek].into());
    click_button(&mut harness, "Expand Greek");
    assert!(harness.query_by_label("Alpha").is_some());
    assert_eq!(top(&harness), before);
}

#[test]
fn the_palette_scrolls_in_a_low_window() {
    let mut harness = window_with_palette(FormulaMode::Graphical);
    harness.set_size(vec2(700.0, 480.0));
    harness.run_steps(2);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "5 ");
    assert!(harness.get_by_label("Ohm").rect().top() > 480.0);
    let over = harness.get_by_label("Square Root").rect().center();
    harness.hover_at(over);
    harness.event(Event::MouseWheel {
        source: egui::MouseWheelSource::Unknown,
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -2000.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(10);
    let ohm = harness.get_by_label("Ohm").rect();
    assert!(ohm.bottom() < 480.0, "{ohm}");
    // The formula edited keeps the keyboard.
    click_button(&mut harness, "Ohm");
    press(&mut harness, Key::Enter);
    assert_eq!(regions(&harness), [math(72.0, 72.0, "5 Ω")]);
    if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        let picture = harness.render().expect("a picture");
        let path = std::path::PathBuf::from(dir).join("palette-scrolled.png");
        picture.save(path).expect("written");
    }
}

#[test]
fn an_error_shows_over_the_regions_around_the_formula_edited() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        type_formulas(&mut harness, &["x := 3 m + 4 s", "y := h_max*2", "z := 1"]);
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        // Where the message is, and the color of its text.
        let message = |harness: &Harness<'_, App>| {
            let label = harness.get_by_label_contains("can't be added");
            let color = shapes(harness).into_iter().find_map(|shape| match shape {
                egui::Shape::Text(text) if text.galley.text().contains("can't be added") => {
                    Some(text.galley.job.sections[0].format.color)
                }
                _ => None,
            });
            (label.rect(), color.expect("the message"))
        };
        let first = harness.state().sheet().region_rect(0).expect("drawn");
        // While it is pointed at, the message is the one shown while it is edited.
        harness.hover_at(first.center());
        harness.run_steps(10);
        let hovered = message(&harness);
        click(&mut harness, first.center());
        calculate(&mut harness);
        harness.run_steps(4);
        let edited = message(&harness);
        assert_eq!(hovered.1, edited.1);
        // Text mode's field is as large as its own font needs.
        if mode == FormulaMode::Graphical {
            assert_eq!(hovered.0, edited.0);
        }
        let rect = edited.0;
        let next = harness.state().sheet().region_rect(1).expect("drawn");
        assert!(
            rect.top() >= first.bottom() && rect.intersects(next),
            "{rect}"
        );
        if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
            let dir = std::path::PathBuf::from(dir);
            harness.ctx.set_theme(match mode {
                FormulaMode::Graphical => egui::Theme::Light,
                FormulaMode::Text => egui::Theme::Dark,
            });
            harness.run_steps(3);
            let picture = harness.render().expect("a picture");
            picture
                .save(dir.join(format!("error-{mode:?}.png")))
                .expect("written");
        }
        // Without room below, it is above.
        harness.set_size(vec2(700.0, first.bottom() + 12.0));
        harness.run_steps(4);
        let rect = message(&harness).0;
        let edited = harness.state().sheet().region_rect(0).expect("drawn");
        assert!(rect.bottom() <= edited.top(), "{rect} {edited}");
    }
}

#[test]
fn an_empty_worksheet_says_how_to_begin() {
    let hint = |harness: &Harness<'_, App>| {
        let mut shapes = shapes(harness);
        shapes.reverse();
        let text: String = shapes
            .iter()
            .filter_map(|shape| match shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        text.replace(' ', "").contains("Typeaformulaor\"fortext.")
    };
    let mut harness = window();
    assert!(hint(&harness));
    if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        for (name, theme) in [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)] {
            harness.ctx.set_theme(theme);
            harness.run_steps(3);
            let picture = harness.render().expect("a picture");
            let dir = PathBuf::from(&dir);
            picture
                .save(dir.join(format!("empty-{name}.png")))
                .expect("written");
        }
    }
    // Typing starts on the first line, without a click.
    type_text(&mut harness, "x");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x")]);
    assert!(!hint(&harness));
    // It is back once nothing is left.
    press(&mut harness, Key::Backspace);
    press(&mut harness, Key::Escape);
    assert!(regions(&harness).is_empty());
    assert!(hint(&harness));
}

#[test]
fn only_the_part_at_fault_is_marked() {
    // Where the wavy line is, the only thing drawn in the errors' color.
    let red = |color: egui::Color32| color.r() > 150 && color.g() < 80;
    let mark = |harness: &Harness<'_, App>| {
        let mut marks = shapes(harness).into_iter().filter_map(|shape| match shape {
            egui::Shape::Path(path) => match path.stroke.color {
                egui::epaint::ColorMode::Solid(color) if red(color) => {
                    Some(shape.visual_bounding_rect())
                }
                _ => None,
            },
            _ => None,
        });
        let mark = marks.next();
        assert_eq!(marks.next(), None);
        mark
    };
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        harness.ctx.set_theme(egui::Theme::Light);
        type_formulas(&mut harness, &["x := 1000000 + q", "y := 2"]);
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        harness.run_steps(3);
        // Below the `q` at the end, typeset and edited alike.
        for edited in [false, true] {
            let region = harness.state().sheet().region_rect(0).expect("drawn");
            if edited {
                click(&mut harness, region.center());
                calculate(&mut harness);
                harness.run_steps(3);
            }
            let region = harness.state().sheet().region_rect(0).expect("drawn");
            let mark = mark(&harness).expect("a mark");
            assert!(mark.width() < 20.0, "{mode:?} {edited}: {mark}");
            assert!(
                (mark.right() - region.right()).abs() < 6.0,
                "{mark} {region}"
            );
            assert!(
                (mark.top() - region.bottom()).abs() < 6.0,
                "{mark} {region}"
            );
        }
        // Once it is replaced by a number, nothing is.
        press(&mut harness, Key::End);
        press(&mut harness, Key::Backspace);
        type_text(&mut harness, "7");
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        harness.run_steps(3);
        assert_eq!(mark(&harness), None);
    }
    let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") else {
        return;
    };
    for (name, mode, theme) in [
        ("light", FormulaMode::Graphical, egui::Theme::Light),
        ("dark", FormulaMode::Text, egui::Theme::Dark),
    ] {
        let mut harness = window_in(mode);
        harness.ctx.set_theme(theme);
        type_formulas(
            &mut harness,
            &[
                "F := m_1*9.81 m/s^2",
                "x := 1 m + 5 m + 3 s",
                "y := 2 + 1/0",
                "v := [1; 2]",
                "v[5] + 3 =",
                "z := 2 +",
                "5 m = kg",
                "f(3) + sqrt(q)/2 =",
            ],
        );
        calculate(&mut harness);
        harness.run_steps(3);
        let picture = harness.render().expect("a picture");
        let dir = std::path::PathBuf::from(&dir);
        picture
            .save(dir.join(format!("faults-{name}.png")))
            .expect("written");
    }
}

#[test]
fn an_error_stays_shown_as_a_click_begins_editing() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        type_formulas(&mut harness, &["x := 3 m + 4 s"]);
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        let shown = |harness: &Harness<'_, App>| {
            shapes(harness).into_iter().any(|shape| {
                matches!(shape, egui::Shape::Text(text)
                    if text.galley.text().contains("can't be added") && text.opacity_factor > 0.0)
            })
        };
        let region = harness.state().sheet().region_rect(0).expect("drawn");
        let at = region.center();
        harness.hover_at(at);
        harness.run_steps(10);
        assert!(shown(&harness), "{mode:?}");
        // In every frame from the press on.
        for pressed in [true, false] {
            harness.event(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            for frame in 0..6 {
                harness.step();
                assert!(shown(&harness), "{mode:?}, pressed: {pressed}, {frame}");
            }
        }
        assert!(harness.state().sheet().editing().is_some(), "{mode:?}");
    }
}

#[test]
fn an_error_pointed_at_shows_in_a_tooltip_that_stays_in_place() {
    let mut harness = window();
    type_formulas(&mut harness, &["x := 3 m + 4 s"]);
    press(&mut harness, Key::Escape);
    calculate(&mut harness);
    let region = harness.state().sheet().region_rect(0).expect("drawn");
    let tooltip = |harness: &Harness<'_, App>| {
        let label = harness.query_by_label_contains("can't be added");
        label.map(|label| label.rect())
    };
    let mut places = Vec::new();
    for x in [region.left() + 10.0, region.right() - 10.0] {
        harness.hover_at(pos2(x, region.center().y));
        harness.run_steps(10);
        places.push(tooltip(&harness).expect("a tooltip"));
    }
    assert_eq!(places[0], places[1]);
    assert!(places[0].top() > region.bottom());
    harness.hover_at(region.center() + vec2(0.0, 200.0));
    harness.run_steps(10);
    assert_eq!(tooltip(&harness), None);
}

#[test]
fn a_page_larger_than_the_window_goes_on_to_its_edges() {
    let mut harness = window();
    harness.set_size(vec2(700.0, 480.0));
    harness.run_steps(8);
    let edge = pos2(699.0, 479.0);
    let output = harness.output();
    // The page is drawn there, clipped by nothing but the window.
    assert!(output.shapes.iter().any(|clipped| {
        let page = matches!(&clipped.shape, egui::Shape::Rect(r) if r.rect.contains(edge)
            && r.rect.width() > 700.0 && r.rect.height() > 800.0);
        page && clipped.clip_rect.contains(edge)
    }));
    // No gradient over it.
    let gradient = shapes(&harness)
        .into_iter()
        .any(|shape| matches!(shape, egui::Shape::Mesh(_)));
    assert!(!gradient);
    if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        let dir = std::path::PathBuf::from(dir);
        for (name, theme) in [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)] {
            harness.ctx.set_theme(theme);
            harness.run_steps(3);
            let picture = harness.render().expect("a picture");
            picture
                .save(dir.join(format!("page-edge-{name}.png")))
                .expect("written");
        }
    }
}

#[test]
fn a_scroll_bar_stays_narrow_under_the_pointer() {
    let mut harness = window();
    harness.set_size(vec2(700.0, 480.0));
    harness.run_steps(2);
    // The widest bar down the window's right edge, but for what is as wide as the page.
    let bar = |harness: &Harness<'_, App>| {
        shapes(harness)
            .into_iter()
            .filter_map(|shape| match shape {
                egui::Shape::Rect(rect) if rect.fill.a() > 0 => Some(rect.rect),
                _ => None,
            })
            .filter(|r| r.left() > 670.0 && r.height() > 100.0)
            .map(|r| r.width())
            .fold(0.0, f32::max)
    };
    harness.hover_at(pos2(400.0, 300.0));
    harness.run_steps(8);
    assert_eq!(bar(&harness), 3.0);
    harness.hover_at(pos2(695.0, 150.0));
    harness.run_steps(8);
    assert_eq!(bar(&harness), 6.0);
    if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        let picture = harness.render().expect("a picture");
        let path = std::path::PathBuf::from(dir).join("scroll-bar.png");
        picture.save(path).expect("written");
    }
}

#[test]
fn a_piecewise_definition_is_typed_as_text_with_its_spaces() {
    let mut harness = window_in(FormulaMode::Text);
    click_page(&mut harness, pos2(72.0, 72.0));
    // A key at a time, as the keyboard sends them.
    for key in "f(x):={0 if x=0;x if x>1 and x<=2;1/x otherwise}".chars() {
        type_text(&mut harness, &key.to_string());
    }
    let text = "f(x) := {0 if x = 0; x if x > 1 and x <= 2; 1/x otherwise}";
    assert_eq!(regions(&harness), [math(72.0, 72.0, text)]);
    press(&mut harness, Key::Enter);
    type_text(&mut harness, "f(0)=");
    calculate(&mut harness);
    assert_eq!(harness.state().sheet().shown(1), Shown::Value("0".into()));
}

#[test]
fn a_piecewise_definition_is_typed_as_a_tree() {
    let mut harness = window_with_palette(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "f(x):");
    click_button(&mut harness, "Piecewise Definition");
    for key in "0 if x=0;x otherwise}".chars() {
        type_text(&mut harness, &key.to_string());
    }
    let text = "f(x) := {0 if x = 0; x otherwise}";
    assert_eq!(regions(&harness), [math(72.0, 72.0, text)]);
}

#[test]
fn a_matrix_is_typed_in_both_modes_and_its_product_shown() {
    for mode in [FormulaMode::Text, FormulaMode::Graphical] {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        for key in "A := [1, 2; 3, 4]".chars() {
            type_text(&mut harness, &key.to_string());
        }
        press(&mut harness, Key::Enter);
        type_text(&mut harness, "A*[1;1]=");
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        let region = &regions(&harness)[0];
        assert_eq!(region.content, Content::Math("A := [1, 2; 3, 4]".into()));
        assert_eq!(
            harness.state().sheet().shown(1),
            Shown::Value("[3; 7]".into())
        );
    }
}

#[test]
fn a_loop_over_a_range_is_typed_in_both_modes() {
    for mode in [FormulaMode::Text, FormulaMode::Graphical] {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        for key in "[1/x for x in 1..2 step 0.5]=".chars() {
            type_text(&mut harness, &key.to_string());
        }
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        assert_eq!(
            harness.state().sheet().shown(0),
            Shown::Value("[1; 0.666667; 0.5]".into())
        );
    }
}

#[test]
fn the_palette_makes_a_matrix_and_its_transpose() {
    let mut harness = window_with_palette(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    click_button(&mut harness, "Vector, Matrix, or Index");
    type_text(&mut harness, "1,2]");
    click_button(&mut harness, "Transpose");
    type_text(&mut harness, "=");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "transpose([1, 2]) =")]);
}

#[test]
fn the_palette_makes_a_loop_over_a_range() {
    for mode in [FormulaMode::Text, FormulaMode::Graphical] {
        let mut harness = window_with_palette(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        click_button(&mut harness, "Vector, Matrix, or Index");
        // In graphical mode `for` leaves the fraction.
        type_text(&mut harness, "1/x");
        click_button(&mut harness, "Element for Each Value");
        type_text(&mut harness, "x in 1");
        click_button(&mut harness, "Range");
        type_text(&mut harness, "3");
        press(&mut harness, Key::Escape);
        assert_eq!(
            regions(&harness),
            [math(72.0, 80.0, "[1/x for x in 1..3]")],
            "{mode:?}"
        );
    }
}

#[test]
fn the_palette_makes_integrals_and_derivatives() {
    let integral = "Integral";
    let derivative = "Derivative";
    for mode in [FormulaMode::Text, FormulaMode::Graphical] {
        let mut harness = window_with_palette(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        click_button(&mut harness, integral);
        if mode == FormulaMode::Text {
            // Between the parentheses, then at the end of the range.
            type_text(&mut harness, "3*x^2");
            for _ in 0.." for x in 0..1".len() {
                press(&mut harness, Key::ArrowRight);
            }
            press(&mut harness, Key::Backspace);
            type_text(&mut harness, "2");
        } else {
            // The lower limit, the upper one, what is integrated, its variable.
            for text in ["0", "2", "3*x^2", "x"] {
                type_text(&mut harness, text);
                if text.contains('^') {
                    // Out of the exponent.
                    press(&mut harness, Key::ArrowRight);
                }
                press(&mut harness, Key::ArrowRight);
            }
        }
        press(&mut harness, Key::Escape);
        click_page(&mut harness, pos2(72.0, 144.0));
        type_text(&mut harness, "x := 3");
        press(&mut harness, Key::Escape);
        click_page(&mut harness, pos2(72.0, 192.0));
        click_button(&mut harness, derivative);
        if mode == FormulaMode::Text {
            type_text(&mut harness, "x^2");
            press(&mut harness, Key::End);
        } else {
            type_text(&mut harness, "x");
            press(&mut harness, Key::ArrowRight);
            type_text(&mut harness, "x^2");
        }
        click_button(&mut harness, "Evaluate");
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        let texts: Vec<_> = regions(&harness);
        assert_eq!(
            texts,
            [
                math(72.0, 80.0, "integral(3*x^2 for x in 0..2)"),
                math(72.0, 144.0, "x := 3"),
                math(72.0, 192.0, "derivative(x^2, x) ="),
            ],
            "{mode:?}"
        );
        assert_eq!(harness.state().sheet().shown(2), Shown::Value("6".into()));
    }
}

#[test]
fn a_change_does_not_wait_for_a_long_calculation() {
    // Minutes of work, without a cancellation.
    let slow = "sum(sum(sin(j*k) for j in 1..20000) for k in 1..20000) =";
    let mut harness = window();
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, slow);
    press(&mut harness, Key::Escape);
    harness.run_steps(3);
    assert!(!harness.state().sheet().calculated());
    assert_eq!(harness.state().sheet().shown(0), Shown::Nothing);
    click_page(&mut harness, pos2(72.0, 72.0));
    press_command(&mut harness, command(), Key::A);
    type_text(&mut harness, "1 + 1 =");
    press(&mut harness, Key::Escape);
    let start = std::time::Instant::now();
    calculate(&mut harness);
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    assert_eq!(harness.state().sheet().shown(0), Shown::Value("2".into()));
}

#[test]
fn the_palette_makes_a_sum() {
    let name = "Sum";
    for mode in [FormulaMode::Text, FormulaMode::Graphical] {
        let mut harness = window_with_palette(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        click_button(&mut harness, name);
        if mode == FormulaMode::Text {
            // Between the parentheses, then at the end of the range.
            type_text(&mut harness, "k^2");
            for _ in 0.." for k in 1..".len() {
                press(&mut harness, Key::ArrowRight);
            }
            type_text(&mut harness, "4");
        } else {
            // Below the sign, above it, after it.
            type_text(&mut harness, "k=1");
            press(&mut harness, Key::ArrowUp);
            type_text(&mut harness, "4");
            press(&mut harness, Key::ArrowRight);
            type_text(&mut harness, "k^2");
        }
        click_button(&mut harness, "Evaluate");
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        assert_eq!(
            regions(&harness),
            [math(72.0, 88.0, "sum(k^2 for k in 1..4) =")],
            "{mode:?}"
        );
        assert_eq!(harness.state().sheet().shown(0), Shown::Value("30".into()));
    }
}

#[test]
fn the_palette_inserts_cases_into_a_formula_edited_as_text() {
    let mut harness = window_with_palette(FormulaMode::Text);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "y := ");
    click_button(&mut harness, "Piecewise Definition");
    type_text(&mut harness, "3");
    assert_eq!(
        regions(&harness),
        [math(72.0, 72.0, "y := {3 if ; otherwise}")]
    );
}

#[test]
fn the_palette_puts_units_symbols_after_a_number() {
    let mut harness = window_with_palette(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "20");
    click_button(&mut harness, "Degree Celsius");
    type_text(&mut harness, "=");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "20 °C =")]);
    calculate(&mut harness);
    assert_eq!(
        harness.state().sheet().shown(0),
        Shown::Value("293.15 K".into())
    );
}

#[test]
fn the_palette_inserts_text_mode_syntax_into_a_formula_edited_as_text() {
    let mut harness = window_with_palette(FormulaMode::Text);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "2*");
    // The text field keeps the keyboard; the caret goes between the parentheses.
    click_button(&mut harness, "Square Root");
    assert_eq!(harness.state().sheet().editing(), Some(0));
    type_text(&mut harness, "x");
    click_button(&mut harness, "Evaluate");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "2*sqrt(x) =")]);
    // A palette button at the insertion point starts a formula in text mode too.
    press(&mut harness, Key::Escape);
    click_page(&mut harness, pos2(72.0, 200.0));
    click_button(&mut harness, "Parentheses");
    type_text(&mut harness, "a");
    assert_eq!(regions(&harness)[1], math(72.0, 200.0, "(a)"));
}

#[test]
fn a_text_region_takes_the_symbols_but_not_the_structures() {
    let mut harness = window_with_palette(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "\"The angle ");
    assert!(disabled(&harness, "Fraction"));
    assert!(!disabled(&harness, "Alpha"));
    click_button(&mut harness, "Alpha");
    type_text(&mut harness, " is small.");
    assert_eq!(harness.state().sheet().editing(), Some(0));
    assert_eq!(
        regions(&harness)[0].content,
        Content::Text("The angle α is small.".into())
    );
}

/// A PNG file of `width` × `height` pixels, a gradient.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255])
    });
    let mut data = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut data),
            image::ImageFormat::Png,
        )
        .expect("a PNG");
    data
}

/// A JPEG file of `width` × `height` pixels at `dpi` pixels per inch.
pub fn jpeg(width: u32, height: u32, dpi: u16) -> Vec<u8> {
    let image =
        image::RgbImage::from_fn(width, height, |x, _| image::Rgb([(x % 256) as u8, 90, 40]));
    let mut data = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut data);
    encoder.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(dpi));
    encoder.encode_image(&image).expect("a JPEG");
    data
}

pub const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="80" viewBox="0 0 160 80">
<rect x="0" y="0" width="160" height="80" fill="none" stroke="black"/>
<circle cx="80" cy="40" r="30" fill="steelblue"/>
<line x1="80" y1="40" x2="110" y2="40" stroke="black" stroke-width="2"/>
</svg>"#;

/// The window, with a file dialog that chooses `file`, holding `data`, as the picture to
/// insert.
pub fn window_with_picture(
    name: &str,
    file: &str,
    data: &[u8],
) -> (Harness<'static, App>, PathBuf) {
    let dir = scratch(name);
    let path = dir.join(file);
    std::fs::write(&path, data).expect("a picture file");
    let mut harness = window();
    harness.state_mut().set_dialogs(Box::new(Dialogs {
        picture: Some(path.clone()),
        ..Dialogs::default()
    }));
    (harness, dir)
}

pub fn insert_picture(harness: &mut Harness<'_, App>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::InsertPicture);
    harness.run_steps(2);
}

/// Region `index`'s picture: its size, format and bytes.
fn picture(harness: &Harness<'_, App>, index: usize) -> Picture {
    match &regions(harness)[index].content {
        Content::Picture(picture) => picture.clone(),
        content => panic!("no picture: {content:?}"),
    }
}

#[test]
fn a_picture_inserted_goes_at_the_insertion_point_at_its_natural_size() {
    let data = png(120, 60);
    let (mut harness, dir) = window_with_picture("insert", "plot.png", &data);
    click_page(&mut harness, pos2(200.0, 96.0));
    insert_picture(&mut harness);
    let regions = regions(&harness);
    assert_eq!(
        (regions.len(), regions[0].x, regions[0].y),
        // Its top at the caret's top, a line's ascent above the baseline.
        (1, 200.0, 80.0)
    );
    let inserted = picture(&harness, 0);
    assert_eq!((inserted.width, inserted.height), (120.0, 60.0));
    assert_eq!(inserted.format, Format::Png);
    // The file's bytes, unchanged.
    assert_eq!(&inserted.data[..], &data[..]);
    assert_eq!(harness.state().sheet().selected(), [0]);
    assert_eq!(harness.state().sheet().point(), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_picture_takes_its_size_from_its_resolution_and_fits_the_page() {
    // 288 × 144 pixels at 192 per inch, twice the page's 96: half as many points.
    let (mut harness, dir) = window_with_picture("resolution", "photo.jpg", &jpeg(288, 144, 192));
    click_page(&mut harness, pos2(72.0, 72.0));
    insert_picture(&mut harness);
    let inserted = picture(&harness, 0);
    assert_eq!(inserted.format, Format::Jpeg);
    assert_eq!((inserted.width, inserted.height), (144.0, 72.0));

    // Wider than the room up to the margin: scaled down to fit, its proportions kept.
    let (mut harness, dir2) = window_with_picture("wide", "wide.png", &png(2000, 1000));
    click_page(&mut harness, pos2(72.0, 72.0));
    insert_picture(&mut harness);
    let inserted = picture(&harness, 0);
    assert_eq!(72.0 + inserted.width, 720.0);
    assert!((inserted.width / inserted.height - 2.0).abs() < 1e-3);
    // An SVG's size is its width and height.
    let (mut harness, dir3) = window_with_picture("svg", "circle.svg", SVG.as_bytes());
    insert_picture(&mut harness);
    let inserted = picture(&harness, 0);
    assert_eq!(inserted.format, Format::Svg);
    assert_eq!((inserted.width, inserted.height), (160.0, 80.0));
    // Without an insertion point, where the margins of an empty page meet.
    assert_eq!(
        (regions(&harness)[0].x, regions(&harness)[0].y),
        (72.0, 56.0)
    );
    for dir in [dir, dir2, dir3] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn a_file_that_is_no_picture_is_not_inserted() {
    let (mut harness, dir) = window_with_picture("no-picture", "notes.txt", b"x := 1");
    insert_picture(&mut harness);
    assert!(regions(&harness).is_empty());
    let notice = harness.state().notice().expect("a notice");
    assert!(
        notice.contains("notes.txt") && notice.contains("no PNG, JPEG, or SVG"),
        "{notice}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_picture_is_selected_moved_and_removed() {
    let (mut harness, dir) = window_with_picture("select", "plot.png", &png(80, 40));
    click_page(&mut harness, pos2(72.0, 88.0));
    insert_picture(&mut harness);
    press(&mut harness, Key::Escape);
    assert!(harness.state().sheet().selected().is_empty());
    // A click selects it, the arrow keys move it.
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    click(&mut harness, rect.center());
    assert_eq!(harness.state().sheet().selected(), [0]);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(
        (regions(&harness)[0].x, regions(&harness)[0].y),
        (80.0, 80.0)
    );
    // A drag anywhere on it moves it, onto the grid.
    let rect = harness.state().sheet().region_rect(0).expect("drawn");
    let from = rect.center();
    harness.drag_at(from);
    harness.step();
    for step in 1..=10 {
        harness.hover_at(from + vec2(4.0 * step as f32, 2.0 * step as f32));
        harness.step();
    }
    harness.drop_at(from + vec2(41.0, 22.0));
    harness.run_steps(2);
    assert_eq!(
        (regions(&harness)[0].x, regions(&harness)[0].y),
        (120.0, 104.0)
    );
    // Delete removes it; undo brings it back.
    press(&mut harness, Key::Delete);
    assert!(regions(&harness).is_empty());
    assert!(harness.state().sheet().selected().is_empty());
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(picture(&harness, 0).width, 80.0);
    let _ = std::fs::remove_dir_all(dir);
}

/// Drags region 0's corner (a picture's) by `by`.
fn drag_corner(harness: &mut Harness<'_, App>, by: egui::Vec2) {
    let from = harness
        .state()
        .sheet()
        .region_rect(0)
        .expect("drawn")
        .right_bottom();
    harness.drag_at(from);
    harness.step();
    for step in 1..=10 {
        harness.hover_at(from + by * step as f32 / 10.0);
        harness.step();
    }
    harness.drop_at(from + by);
    harness.run_steps(2);
}

#[test]
fn a_picture_scaled_near_the_right_margin_ends_there() {
    let (mut harness, dir) = window_with_picture("margin", "plot.png", &png(400, 40));
    click_page(&mut harness, pos2(200.0, 200.0));
    insert_picture(&mut harness);
    // To 710 across, 10 points before it, and its proportions kept.
    drag_corner(&mut harness, vec2(110.0, 0.0));
    let scaled = picture(&harness, 0);
    assert_eq!((scaled.width, scaled.height), (520.0, 52.0));
    // Not from further away.
    drag_corner(&mut harness, vec2(-20.0, -2.0));
    assert_eq!(picture(&harness, 0).width, 500.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn dragging_a_pictures_corner_scales_it() {
    let (mut harness, dir) = window_with_picture("scale", "plot.png", &png(100, 50));
    click_page(&mut harness, pos2(72.0, 88.0));
    insert_picture(&mut harness);
    // Its proportions kept: the larger of the two scales wins.
    drag_corner(&mut harness, vec2(100.0, 10.0));
    let scaled = picture(&harness, 0);
    assert_eq!((scaled.width, scaled.height), (200.0, 100.0));
    assert_eq!(
        (regions(&harness)[0].x, regions(&harness)[0].y),
        (72.0, 72.0)
    );
    // Smaller: half as wide, and so half as high.
    drag_corner(&mut harness, vec2(-100.0, -60.0));
    let scaled = picture(&harness, 0);
    assert_eq!((scaled.width, scaled.height), (100.0, 50.0));
    // Undo takes back one drag at a time.
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(picture(&harness, 0).height, 100.0);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(picture(&harness, 0).width, 100.0);
    assert_eq!(picture(&harness, 0).height, 50.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_picture_pasted_goes_at_the_insertion_point_as_a_png() {
    let mut harness = window();
    click_page(&mut harness, pos2(160.0, 240.0));
    let image = egui::ColorImage::new([30, 20], vec![egui::Color32::RED; 600]);
    harness.event(Event::PasteImage(std::sync::Arc::new(image)));
    harness.run_steps(2);
    assert_eq!(
        (regions(&harness)[0].x, regions(&harness)[0].y),
        (160.0, 224.0)
    );
    let pasted = picture(&harness, 0);
    assert_eq!(pasted.format, Format::Png);
    assert_eq!((pasted.width, pasted.height), (30.0, 20.0));
    let decoded = image::load_from_memory(&pasted.data)
        .expect("a PNG")
        .to_rgba8();
    assert_eq!(decoded.get_pixel(3, 4), &image::Rgba([255, 0, 0, 255]));
}

/// A file dropped on the window.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn files_dropped_go_where_they_are_dropped() {
    let dir = scratch("drop");
    let (svg, text) = (dir.join("circle.svg"), dir.join("notes.txt"));
    std::fs::write(&svg, SVG).expect("written");
    std::fs::write(&text, "notes").expect("written");
    let mut harness = window();
    let at = harness.state().sheet().on_screen(pos2(300.0, 200.0));
    harness.hover_at(at);
    harness.step();
    harness.input_mut().dropped_files = vec![
        std::sync::Arc::new(Dropped(svg)),
        std::sync::Arc::new(Dropped(text)),
    ];
    harness.run_steps(2);
    assert_eq!(regions(&harness).len(), 1);
    assert_eq!(
        (regions(&harness)[0].x, regions(&harness)[0].y),
        (304.0, 200.0)
    );
    assert_eq!(picture(&harness, 0).format, Format::Svg);
    let notice = harness.state().notice().expect("a notice");
    assert!(notice.contains("notes.txt"), "{notice}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_worksheet_dropped_is_opened() {
    let dir = scratch("drop-worksheet");
    let (file, svg) = (dir.join("sheet.MGW"), dir.join("circle.svg"));
    let sheet = Worksheet {
        regions: vec![math(72.0, 72.0, "a := 1")],
        ..Worksheet::default()
    };
    std::fs::write(&file, sheet.write()).expect("written");
    std::fs::write(&svg, SVG).expect("written");
    let drop = |harness: &mut Harness<'_, App>| {
        harness.input_mut().dropped_files = vec![
            std::sync::Arc::new(Dropped(svg.clone())),
            std::sync::Arc::new(Dropped(file.clone())),
        ];
        harness.run_steps(2);
    };
    let mut harness = window();
    drop(&mut harness);
    assert_eq!(harness.state().path(), Some(file.as_path()));
    assert_eq!(regions(&harness), sheet.regions);
    assert_eq!(harness.state().notice(), None);

    // Unsaved changes are asked about first, but the file shown stays as it is.
    type_formulas(&mut harness, &["b := 2"]);
    let changed = regions(&harness);
    assert_ne!(changed, sheet.regions);
    drop(&mut harness);
    assert_eq!(harness.state().question(), None);
    assert_eq!(regions(&harness), changed);
    let mut harness = window();
    type_formulas(&mut harness, &["b := 2"]);
    drop(&mut harness);
    let pending = Pending::Open(file.clone());
    assert_eq!(harness.state().question(), Some(&pending));
    click_button(&mut harness, "Don't Save");
    assert_eq!(regions(&harness), sheet.regions);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_picture_that_cannot_be_read_is_kept_unchanged() {
    let dir = scratch("broken");
    let path = dir.join("broken.mgw");
    let text = "# mathgui 1\n@picture 72,72 100x50 png\niVBORw0KGgoAAAAA\n";
    std::fs::write(&path, text).expect("written");
    let mut harness = window();
    harness.state_mut().set_dialogs(Box::new(Dialogs {
        open: Some(path.clone()),
        save: Some(path.clone()),
        ..Dialogs::default()
    }));
    press_command(&mut harness, command(), Key::O);
    harness.run_steps(2);
    // Shown as a box that says why, for screen readers too.
    let label = harness
        .get_by_label_contains("can't be read")
        .accesskit_node()
        .label()
        .unwrap_or_default();
    assert!(label.starts_with("PNG picture"), "{label}");
    press_command(&mut harness, shift_command(), Key::S);
    assert_eq!(std::fs::read_to_string(&path).expect("saved"), text);
    let _ = std::fs::remove_dir_all(dir);
}

/// The README's pictures: the guide's example of a ball thrown, in the window as it is at first.
#[test]
fn screenshots_for_the_readme() {
    let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    for (name, theme) in [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)] {
        let mut harness = Harness::builder()
            .with_size(vec2(1100.0, 720.0))
            .with_pixels_per_point(2.0)
            .with_step_dt(0.25)
            .build_eframe(|cc| {
                let options = Options {
                    settings: Settings::default(),
                    ..options(FormulaMode::Graphical)
                };
                App::new(&cc.egui_ctx, options)
            });
        harness.run_steps(2);
        harness.ctx.set_theme(theme);
        let ctx = harness.ctx.clone();
        harness.state_mut().perform(&ctx, Action::Guide);
        calculate(&mut harness);
        // The page scrolled to the window's top.
        let page = harness.state().sheet().worksheet().regions.iter();
        let title = page.rev().find_map(|region| match &region.content {
            Content::Text(text) if text.ends_with("throwing a ball") => {
                Some(pos2(region.x, region.y))
            }
            _ => None,
        });
        let title = title.expect("the example");
        let above = harness.state().sheet().on_screen(title).y - 130.0;
        harness.hover_at(pos2(400.0, 400.0));
        harness.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -above),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(20);
        harness.event(Event::PointerGone);
        harness.run_steps(8);
        let image = harness.render().expect("a screenshot");
        image
            .save(dir.join(format!("readme-{name}.png")))
            .expect("the screenshot is written");
    }
}

#[test]
fn screenshots() {
    let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    for (name, theme) in [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)] {
        let mut harness = window_in(FormulaMode::Graphical);
        // The caret shown whenever the picture is taken.
        harness
            .ctx
            .all_styles_mut(|style| style.visuals.text_cursor.blink = false);
        type_formulas(
            &mut harness,
            &[
                "r := 2.5 cm",
                "A := π*r^2",
                "A = mm^2",
                "f(x) := x^2 + 1",
                "f(3) =",
                "1/0 =",
                "v := 12 s*9.81 m/s^2",
                "v = km/h",
                "sin(30°)^2 + 4.2e7 =",
            ],
        );
        click_page(&mut harness, pos2(400.0, 72.0));
        type_text(&mut harness, "\"## Area of a circle");
        for line in [
            "The **area** of a circle of *radius* $r$ is $A = π*r^2$.",
            "",
            "- `r` in meters",
            "- see [the notes](https://example.org)",
        ] {
            press_command(&mut harness, Modifiers::SHIFT, Key::Enter);
            type_text(&mut harness, line);
        }
        press(&mut harness, Key::Escape);
        click_page(&mut harness, pos2(72.0, 440.0));
        type_text(
            &mut harness,
            "p(t) := {0 if t < 0 or t > 4; t^2/2 if 0 <= t < 2; 2 otherwise}",
        );
        press(&mut harness, Key::Escape);
        let files = scratch(&format!("screenshot-{name}"));
        std::fs::write(files.join("circle.svg"), SVG).expect("written");
        harness.state_mut().set_dialogs(Box::new(Dialogs {
            picture: Some(files.join("circle.svg")),
            ..Dialogs::default()
        }));
        click_page(&mut harness, pos2(400.0, 232.0));
        insert_picture(&mut harness);
        let _ = std::fs::remove_dir_all(files);
        // The formula clicked is edited graphically, beside the palette.
        let ctx = harness.ctx.clone();
        harness.state_mut().perform(&ctx, Action::TogglePalette);
        harness.run_steps(2);
        let rect = harness.state().sheet().region_rect(7).expect("drawn");
        click(&mut harness, rect.right_center() - vec2(1.0, 0.0));
        press(&mut harness, Key::ArrowLeft);
        harness.ctx.set_theme(theme);
        calculate(&mut harness);
        harness.run_steps(3);
        let image = harness.render().expect("a screenshot");
        image
            .save(dir.join(format!("mathgui-{name}.png")))
            .expect("the screenshot is written");
    }
}

/// Whether the toolbar's button `label` is selected (a mode) or pressed (a toggle).
fn toggled(harness: &Harness<'_, App>, label: &str) -> Option<Toggled> {
    harness.get_by_label(label).accesskit_node().toggled()
}

#[test]
fn the_toolbar_switches_the_formula_edited_between_the_modes() {
    let mut harness = window_in(FormulaMode::Graphical);
    let (graphical, text) = ("Edit Graphically", "Edit as Text");
    // With no formula edited, there is nothing to switch.
    assert!(disabled(&harness, graphical) && disabled(&harness, text));
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x/2");
    assert!(!disabled(&harness, graphical) && !disabled(&harness, text));
    assert_eq!(toggled(&harness, graphical), Some(Toggled::True));
    assert_eq!(toggled(&harness, text), Some(Toggled::False));
    click_button(&mut harness, text);
    assert_eq!(harness.state().sheet().text_mode(), Some(true));
    assert_eq!(toggled(&harness, graphical), Some(Toggled::False));
    assert_eq!(toggled(&harness, text), Some(Toggled::True));
    // The mode selected is chosen already.
    click_button(&mut harness, text);
    assert_eq!(harness.state().sheet().text_mode(), Some(true));
    click_button(&mut harness, graphical);
    assert_eq!(harness.state().sheet().text_mode(), Some(false));
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x/2")]);
}

#[test]
fn the_edit_menu_chooses_the_mode_of_the_formula_edited() {
    let mut harness = window_in(FormulaMode::Graphical);
    let ctx = harness.ctx.clone();
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x/2");
    harness.state_mut().perform(&ctx, Action::EditAsText);
    harness.run_steps(2);
    assert_eq!(harness.state().sheet().text_mode(), Some(true));
    // Choosing the mode in use changes nothing.
    harness.state_mut().perform(&ctx, Action::EditAsText);
    harness.run_steps(2);
    assert_eq!(harness.state().sheet().text_mode(), Some(true));
    harness.state_mut().perform(&ctx, Action::EditGraphically);
    harness.run_steps(2);
    assert_eq!(harness.state().sheet().text_mode(), Some(false));
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x/2")]);
}

#[test]
fn the_toolbar_undoes_and_redoes() {
    let mut harness = window();
    assert!(disabled(&harness, "Undo") && disabled(&harness, "Redo"));
    type_formulas(&mut harness, &["x := 1"]);
    assert!(!disabled(&harness, "Undo") && disabled(&harness, "Redo"));
    click_button(&mut harness, "Undo");
    assert!(regions(&harness).is_empty());
    click_button(&mut harness, "Redo");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x := 1")]);
    assert!(disabled(&harness, "Redo"));
    // In the middle of a formula too.
    type_text(&mut harness, "y");
    click_button(&mut harness, "Undo");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x := 1")]);
}

#[test]
fn the_toolbar_shows_and_hides_the_palette() {
    let mut harness = window();
    // At the bar's right end, however wide the window is.
    for width in [1100.0, 640.0] {
        harness.set_size(vec2(width, 600.0));
        harness.run_steps(3);
        let button = harness.get_by_label("Palette").rect();
        assert_eq!(button.right(), width - 10.0);
        assert!(harness.get_by_label("Zoom In").rect().right() < button.left());
        assert_eq!(toggled(&harness, "Palette"), Some(Toggled::False));
        click_button(&mut harness, "Palette");
        assert_eq!(toggled(&harness, "Palette"), Some(Toggled::True));
        assert!(harness.query_by_label("Square Root").is_some());
        click_button(&mut harness, "Palette");
        assert!(harness.query_by_label("Square Root").is_none());
    }
}

#[test]
fn the_palette_slides_in_and_out() {
    let mut harness = window_stepping(FormulaMode::Graphical, 1.0 / 60.0);
    // egui's, which kittest turns off.
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 1.0 / 12.0);
    let ctx = harness.ctx.clone();
    let left = |harness: &Harness<'_, App>| {
        let button = harness.query_by_label("Square Root");
        button.map(|button| button.rect().left())
    };
    // The page's left edge, which follows the room there is.
    let page = |harness: &Harness<'_, App>| harness.state().sheet().on_screen(Pos2::ZERO).x;
    // Where they are 0.1 seconds after the palette is toggled, and at the end.
    let toggle = |harness: &mut Harness<'_, App>| {
        harness.state_mut().perform(&ctx, Action::TogglePalette);
        harness.run_steps(6);
        let midway = (left(harness), page(harness));
        harness.run_steps(12);
        (midway, (left(harness), page(harness)))
    };
    let alone = page(&harness);
    let (midway, shown) = toggle(&mut harness);
    assert!(midway.0 > shown.0, "{midway:?} {shown:?}");
    assert!(
        shown.1 < midway.1 && midway.1 < alone,
        "{midway:?} {shown:?}"
    );
    let (midway, hidden) = toggle(&mut harness);
    assert!(midway.0 > shown.0, "{midway:?} {shown:?}");
    assert_eq!(hidden, (None, alone));
}

#[test]
fn the_toolbars_open_button_opens_a_worksheet() {
    let dir = scratch("toolbar-open");
    let path = dir.join("sheet.mgw");
    let sheet = Worksheet {
        regions: vec![math(72.0, 72.0, "x := 1")],
        ..Worksheet::default()
    };
    std::fs::write(&path, sheet.write()).expect("written");
    let mut harness = window();
    harness.state_mut().set_dialogs(Box::new(Dialogs {
        open: Some(path.clone()),
        ..Dialogs::default()
    }));
    click_button(&mut harness, "Open");
    assert_eq!(harness.state().path(), Some(path.as_path()));
    assert_eq!(regions(&harness), sheet.regions);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_toolbar_shows_the_zoom_and_chooses_one_from_its_menu() {
    let mut harness = window();
    assert!(harness.query_by_label("Zoom: 100%").is_some());
    click_button(&mut harness, "Zoom: 100%");
    click_button(&mut harness, "150%");
    assert_eq!(harness.state().sheet().zoom(), 1.5);
    press_command(&mut harness, command(), Key::Minus);
    assert!(harness.query_by_label("Zoom: 125%").is_some());
}

#[test]
fn show_grid_turns_the_grid_on_and_off() {
    let mut harness = window();
    let ctx = harness.ctx.clone();
    assert!(!harness.state().settings().grid);
    harness.state_mut().perform(&ctx, Action::ToggleGrid);
    harness.run_steps(2);
    assert!(harness.state().settings().grid);
    harness.state_mut().perform(&ctx, Action::ToggleGrid);
    harness.run_steps(2);
    assert!(!harness.state().settings().grid);
}

/// Turns the mouse wheel by `lines` over `at`, with `modifiers` held, and waits for it to
/// take effect.
fn wheel(harness: &mut Harness<'_, App>, at: Pos2, lines: f32, modifiers: Modifiers) {
    harness.hover_at(at);
    harness.step();
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, lines),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers,
    });
    // egui spreads a zoom over a few frames.
    harness.run_steps(30);
}

#[test]
fn command_and_the_mouse_wheel_zoom_about_the_pointer() {
    let mut harness = window();
    let under = pos2(300.0, 200.0);
    let at = harness.state().sheet().on_screen(under);
    wheel(&mut harness, at, 2.0, command());
    let zoom = harness.state().sheet().zoom();
    assert!(zoom > 1.05, "{zoom}");
    // The place on the page under the pointer stays under it.
    let now = harness.state().sheet().on_screen(under);
    assert!((now - at).length() < 1.0, "{at:?} {now:?}");
    wheel(&mut harness, at, -4.0, command());
    assert!(harness.state().sheet().zoom() < zoom);
    // Without ⌘ (Ctrl), the wheel scrolls and doesn't zoom.
    let zoom = harness.state().sheet().zoom();
    wheel(&mut harness, at, -2.0, Modifiers::NONE);
    assert_eq!(harness.state().sheet().zoom(), zoom);
}

/// Storage in memory, as eframe keeps settings between runs.
#[derive(Default)]
pub struct Memory(std::collections::HashMap<String, String>);

impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

#[test]
fn settings_are_kept_between_runs() {
    let settings = Settings {
        theme: mathgui::settings::Theme::Dark,
        menu_bar: true,
        formula_mode: FormulaMode::Text,
        palette: false,
        folded: [Group::Greek, Group::Units].into(),
        grid: true,
        check_updates: false,
        format: WorksheetFormat {
            page_size: PageSize::Letter,
            margins: Margins::Wide,
            look: Look {
                results: ResultFormat {
                    rounding: Rounding::Decimals(3),
                    powers: Powers::Engineering,
                    prefixes: false,
                },
                imaginary: mathgui_core::typeset::ImaginaryUnit::J,
                decimal: DecimalMark::Comma,
                muted_units: false,
            },
        },
    };
    let mut storage = Memory::default();
    settings.save(&mut storage);
    assert_eq!(Settings::load(Some(&storage)), settings);
    assert_eq!(Settings::load(None), Settings::default());
}

/// Drags with `button` from `from` by `by`, in steps, as a mouse does.
fn drag_with(
    harness: &mut Harness<'_, App>,
    button: egui::PointerButton,
    from: Pos2,
    by: egui::Vec2,
) {
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.event(Event::PointerMoved(from));
    harness.event(press(from, true));
    harness.step();
    for step in 1..=5 {
        harness.event(Event::PointerMoved(from + by * step as f32 / 5.0));
        harness.step();
    }
    harness.event(press(from + by, false));
    harness.run_steps(2);
}

#[test]
fn the_middle_button_pans_the_worksheet_and_the_left_one_does_not() {
    let mut harness = window();
    let corner = harness.state().sheet().on_screen(Pos2::ZERO);
    let empty = harness.state().sheet().on_screen(pos2(400.0, 400.0));
    drag_with(
        &mut harness,
        egui::PointerButton::Primary,
        empty,
        vec2(0.0, -100.0),
    );
    assert_eq!(harness.state().sheet().on_screen(Pos2::ZERO), corner);
    drag_with(
        &mut harness,
        egui::PointerButton::Middle,
        empty,
        vec2(0.0, -100.0),
    );
    let moved = harness.state().sheet().on_screen(Pos2::ZERO) - corner;
    assert!((moved - vec2(0.0, -100.0)).length() < 1.0, "{moved:?}");
    // The page doesn't scroll past its top.
    drag_with(
        &mut harness,
        egui::PointerButton::Middle,
        empty,
        vec2(0.0, 300.0),
    );
    assert_eq!(harness.state().sheet().on_screen(Pos2::ZERO), corner);
}

/// How many glyphs and other texts the last frame drew inside `rect`.
fn texts_in(harness: &Harness<'_, App>, rect: egui::Rect) -> usize {
    let shapes = harness.output().shapes.iter();
    shapes
        .filter(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => {
                rect.contains(text.visual_bounding_rect().center())
                    && clipped.clip_rect.intersects(rect)
            }
            _ => false,
        })
        .count()
}

/// Where region `index` was last drawn.
fn rect_of(harness: &Harness<'_, App>, index: usize) -> egui::Rect {
    let rect = harness.state().sheet().region_rect(index);
    rect.expect("the region is on the page")
}

#[test]
fn a_region_out_of_sight_is_drawn_once_scrolled_to_with_its_newest_result() {
    let mut harness = window();
    let region = |y: f32, text: &str| Region {
        rounding: None,
        powers: None,
        highlight: false,
        x: 72.0,
        y,
        content: Content::Math(text.into()),
    };
    let worksheet = Worksheet {
        regions: vec![region(72.0, "x := 1"), region(3000.0, "x =")],
        ..Worksheet::default()
    };
    let name = format!("mathgui-test-{}-scrolled.mgw", std::process::id());
    let file = std::env::temp_dir().join(name);
    std::fs::write(&file, worksheet.write()).expect("the file is written");
    harness.state_mut().open(&file);
    std::fs::remove_file(&file).expect("the file is removed");
    calculate(&mut harness);
    let short = rect_of(&harness, 1);
    assert_eq!(texts_in(&harness, short), 0, "it is out of sight");

    // A definition changed: the region below is laid out again, its text unchanged.
    let first = rect_of(&harness, 0);
    click(&mut harness, first.center());
    press(&mut harness, Key::End);
    type_text(&mut harness, "23456");
    press(&mut harness, Key::Escape);
    calculate(&mut harness);
    let long = rect_of(&harness, 1);
    assert!(long.width() > short.width() + 20.0, "{long:?} {short:?}");

    harness.hover_at(pos2(500.0, 400.0));
    for _ in 0..200 {
        if rect_of(&harness, 1).top() < 500.0 {
            break;
        }
        harness.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -100.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(5);
    let shown = rect_of(&harness, 1);
    // x = 123456, a glyph each.
    assert_eq!(texts_in(&harness, shown), 8);
}

#[test]
fn an_imported_worksheet_is_new_and_placed_and_tells_what_is_missing() {
    let dir = scratch("import");
    let path = dir.join("beam.mcdx");
    // Two formulas at almost one height, and a region of a kind MathGUI doesn't have.
    let worksheet = r#"<worksheet><regions>
        <region left="0" top="0"><math><define><id labels="VARIABLE">a</id><real>2</real></define></math></region>
        <region left="0" top="4"><math><define><id labels="VARIABLE">b</id><eval><id labels="VARIABLE">a</id></eval></define></math></region>
        <region left="0" top="80"><solveBlock/></region>
    </regions></worksheet>"#;
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).expect("a file"));
    zip.start_file(
        "mathcad/worksheet.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .expect("a part");
    std::io::Write::write_all(&mut zip, worksheet.as_bytes()).expect("written");
    zip.finish().expect("a zip");
    let mut harness = window();
    harness.state_mut().set_dialogs(Box::new(Dialogs {
        import: Some(path),
        ..Dialogs::default()
    }));
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::Import);
    // Placing waits for the results.
    calculate(&mut harness);
    calculate(&mut harness);
    let regions = regions(&harness);
    assert_eq!(regions[0].content, Content::Math("a := 2".into()));
    assert_eq!(regions[1].content, Content::Math("b := a =".into()));
    assert!(regions[1].y >= regions[0].y + 16.0, "{regions:?}");
    assert!(harness.state().modified());
    assert_eq!(harness.state().path(), None);
    let notice = harness.state().notice().expect("told");
    assert!(
        notice.contains("beam.mcdx") && notice.contains("solveBlock"),
        "{notice}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// Whether a result is drawn dimmed: anything on the page at half the ink of formulas.
fn dimmed(harness: &Harness<'_, App>) -> bool {
    let ink = egui::Color32::from_gray(10).gamma_multiply(0.5);
    shapes(harness).into_iter().any(|shape| match shape {
        egui::Shape::Text(text) => {
            let sections = &text.galley.job.sections;
            text.fallback_color == ink || sections.iter().any(|s| s.format.color == ink)
        }
        _ => false,
    })
}

#[test]
fn results_dim_only_while_a_calculation_takes_long() {
    let mut harness = window_stepping(FormulaMode::Graphical, 1.0 / 60.0);
    harness.ctx.set_theme(egui::Theme::Light);
    type_formulas(&mut harness, &["a := 1", "7*6 ="]);
    calculate(&mut harness);
    click_page(&mut harness, pos2(300.0, 72.0));
    // Quick ones never: not in the frame of a change, nor in those after it.
    for key in ["b", ":", "=", "2", "+", "a"] {
        harness.event(Event::Text(key.into()));
        for _ in 0..4 {
            harness.step();
            assert!(!dimmed(&harness), "{key}");
        }
        calculate(&mut harness);
    }
    press(&mut harness, Key::Enter);
    // One of minutes does after a moment, however much is typed meanwhile.
    type_text(
        &mut harness,
        "sum(sum(sin(j*k) for j in 1..20000) for k in 1..20000) =",
    );
    assert!(!dimmed(&harness));
    for _ in 0..20 {
        harness.event(Event::Text(" ".into()));
        harness.step();
    }
    assert!(dimmed(&harness));
    // It is full again once there are results.
    press_command(&mut harness, command(), Key::Z);
    calculate(&mut harness);
    assert!(!dimmed(&harness));
}

//! Headers and footers: edited in place on a page, their fields, and what Tab, Esc, undo and
//! the menus do with them.

use eframe::egui::{Key, Modifiers, Pos2, Shape, Theme, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mathgui::action::Action;
use mathgui::app::App;
use mathgui::settings::FormulaMode;
use mathgui_core::headers::{Edge, Field, Side, Slot};
use mathgui_core::pages::PageSize;

use crate::arrange::window_with;
use crate::ui::{
    calculate, click, click_page, command, double_click, press, press_command, type_text, window,
    window_stepping,
};

const HEADER: Slot = Slot {
    edge: Edge::Header,
    side: Side::Center,
};

const FOOTER: Slot = Slot {
    edge: Edge::Footer,
    side: Side::Center,
};

fn perform(harness: &mut Harness<'_, App>, action: Action) {
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, action);
    harness.run_steps(3);
}

fn written(harness: &Harness<'_, App>, slot: Slot) -> Option<String> {
    let headers = &harness.state().sheet().worksheet().headers;
    headers.get(&slot).cloned()
}

fn edited(harness: &Harness<'_, App>) -> Option<Slot> {
    harness.state().sheet().header_edited()
}

#[test]
fn a_header_is_typed_in_place_and_undone_as_one_step() {
    let mut harness = window();
    perform(&mut harness, Action::EditHeader(Edge::Header));
    assert_eq!(edited(&harness), Some(HEADER));
    type_text(&mut harness, "Beam ");
    type_text(&mut harness, "**A**, x = 1 ");
    press(&mut harness, Key::Escape);
    assert_eq!(edited(&harness), None);
    // No space at its end, and nothing else on the page.
    assert_eq!(
        written(&harness, HEADER).as_deref(),
        Some("Beam **A**, x = 1")
    );
    assert!(harness.state().sheet().worksheet().regions.is_empty());
    assert!(harness.state().modified());
    perform(&mut harness, Action::Undo);
    assert_eq!(written(&harness, HEADER), None);
    perform(&mut harness, Action::Redo);
    assert_eq!(
        written(&harness, HEADER).as_deref(),
        Some("Beam **A**, x = 1")
    );
}

#[test]
fn return_ends_a_header_and_an_empty_one_goes() {
    let mut harness = window();
    perform(&mut harness, Action::EditHeader(Edge::Header));
    type_text(&mut harness, "x");
    press(&mut harness, Key::Enter);
    assert_eq!(
        (edited(&harness), written(&harness, HEADER)),
        (None, Some("x".into()))
    );
    perform(&mut harness, Action::EditHeader(Edge::Header));
    press(&mut harness, Key::Backspace);
    press(&mut harness, Key::Escape);
    assert_eq!(written(&harness, HEADER), None);
}

#[test]
fn tab_goes_round_the_places_beside_each_other() {
    let mut harness = window();
    perform(&mut harness, Action::EditHeader(Edge::Header));
    for (text, key, modifiers, side) in [
        ("b", Key::Tab, Modifiers::NONE, Side::Right),
        ("c", Key::Tab, Modifiers::NONE, Side::Left),
        ("a", Key::Tab, Modifiers::SHIFT, Side::Right),
        ("d", Key::Tab, Modifiers::SHIFT, Side::Center),
    ] {
        type_text(&mut harness, text);
        press_command(&mut harness, modifiers, key);
        let slot = Slot { side, ..HEADER };
        assert_eq!(edited(&harness), Some(slot), "after {text}");
    }
    let texts: Vec<String> = harness
        .state()
        .sheet()
        .worksheet()
        .headers
        .values()
        .cloned()
        .collect();
    assert_eq!(texts, ["a", "b", "cd"]);
}

#[test]
fn a_double_click_near_the_pages_edges_edits_the_header_or_footer() {
    let mut harness = window_stepping(FormulaMode::Graphical, 1.0 / 60.0);
    perform(&mut harness, Action::Zoom(50));
    let size = PageSize::A4;
    for (at, edge, side) in [
        (pos2(100.0, 24.0), Edge::Header, Side::Left),
        (
            pos2(size.width() / 2.0, size.length() - 24.0),
            Edge::Footer,
            Side::Center,
        ),
        (pos2(size.width() - 100.0, 24.0), Edge::Header, Side::Right),
    ] {
        let at = harness.state().sheet().on_screen(at);
        double_click(&mut harness, at);
        assert_eq!(edited(&harness), Some(Slot { edge, side }));
        assert_eq!(harness.state().sheet().point(), None);
    }
    // Elsewhere it is the insertion point's, and ends the editing.
    let at = harness.state().sheet().on_screen(pos2(200.0, 400.0));
    double_click(&mut harness, at);
    assert_eq!(edited(&harness), None);
    assert!(harness.state().sheet().point().is_some());
}

/// How many outlines around `at` on the page there are with the pointer there, but for those
/// of pages.
fn outlines(harness: &mut Harness<'_, App>, at: Pos2) -> usize {
    let at = harness.state().sheet().on_screen(at);
    harness.hover_at(at);
    harness.run_steps(3);
    let shapes = harness.output().shapes.iter();
    shapes
        .filter(|shape| match &shape.shape {
            Shape::Rect(rect) => {
                rect.stroke.width > 0.0 && rect.rect.height() < 60.0 && rect.rect.contains(at)
            }
            _ => false,
        })
        .count()
}

#[test]
fn the_pointer_outlines_the_header_or_footer_it_would_edit() {
    let mut harness = window();
    perform(&mut harness, Action::Zoom(50));
    let size = PageSize::A4;
    let center = size.width() / 2.0;
    let footer = size.length() - 40.0;
    // Empty places, too.
    assert_eq!(outlines(&mut harness, pos2(100.0, 40.0)), 1);
    assert_eq!(outlines(&mut harness, pos2(center, footer)), 1);
    assert_eq!(outlines(&mut harness, pos2(200.0, 400.0)), 0);
    perform(&mut harness, Action::InsertField(Field::Page));
    press(&mut harness, Key::Escape);
    // On the text and beside it.
    assert_eq!(outlines(&mut harness, pos2(center, footer)), 1);
    assert_eq!(outlines(&mut harness, pos2(center - 50.0, footer)), 1);
    assert_eq!(outlines(&mut harness, pos2(200.0, 400.0)), 0);
    // An outline takes no clicks: one there puts the insertion point there.
    click_page(&mut harness, pos2(104.0, 40.0));
    assert_eq!(edited(&harness), None);
    assert!(harness.state().sheet().point().is_some());
}

#[test]
fn a_click_on_a_footer_edits_it() {
    let mut harness = window();
    perform(&mut harness, Action::Zoom(50));
    perform(&mut harness, Action::InsertField(Field::Page));
    press(&mut harness, Key::Escape);
    let shown = harness.get_by_label("footer center: 1").rect().center();
    click(&mut harness, shown);
    assert_eq!(edited(&harness), Some(FOOTER));
    // The caret at the end.
    type_text(&mut harness, "!");
    assert_eq!(written(&harness, FOOTER).as_deref(), Some("{page}!"));
}

#[test]
fn fields_go_where_they_usually_are_or_into_the_text_edited() {
    let mut harness = window();
    perform(&mut harness, Action::InsertField(Field::Page));
    perform(&mut harness, Action::InsertField(Field::Pages));
    // The second into the text edited by then.
    assert_eq!(written(&harness, FOOTER).as_deref(), Some("{page}{pages}"));
    press(&mut harness, Key::Escape);
    perform(&mut harness, Action::Undo);
    perform(&mut harness, Action::Undo);
    perform(&mut harness, Action::InsertField(Field::Page));
    press(&mut harness, Key::Escape);
    perform(&mut harness, Action::InsertField(Field::Pages));
    assert_eq!(
        written(&harness, FOOTER).as_deref(),
        Some("{page} / {pages}")
    );
    press(&mut harness, Key::Escape);
    // Not a second time.
    perform(&mut harness, Action::InsertField(Field::Page));
    assert_eq!(edited(&harness), Some(FOOTER));
    assert_eq!(
        written(&harness, FOOTER).as_deref(),
        Some("{page} / {pages}")
    );
    // In place of what is selected.
    perform(&mut harness, Action::SelectAll);
    perform(&mut harness, Action::InsertField(Field::Date));
    assert_eq!(written(&harness, FOOTER).as_deref(), Some("{date}"));
}

#[test]
fn a_field_chosen_from_the_menu_leaves_the_keyboard_with_the_header() {
    let mut harness = window();
    perform(&mut harness, Action::EditHeader(Edge::Header));
    type_text(&mut harness, "of ");
    let insert = harness.get_by_label("Insert").rect().center();
    click(&mut harness, insert);
    let date = harness.get_by_label("Date").rect().center();
    click(&mut harness, date);
    type_text(&mut harness, ".");
    assert_eq!(written(&harness, HEADER).as_deref(), Some("of {date}."));
}

#[test]
fn a_region_clicked_takes_the_keyboard_from_a_header() {
    let mut harness = window_with(&[(72.0, 200.0, "a := 1")]);
    perform(&mut harness, Action::EditHeader(Edge::Header));
    type_text(&mut harness, "x");
    let at = harness
        .state()
        .sheet()
        .region_rect(0)
        .expect("drawn")
        .center();
    click(&mut harness, at);
    assert_eq!(edited(&harness), None);
    assert_eq!(harness.state().sheet().editing(), Some(0));
    // And back.
    perform(&mut harness, Action::EditHeader(Edge::Header));
    assert_eq!(harness.state().sheet().editing(), None);
    type_text(&mut harness, "y");
    assert_eq!(written(&harness, HEADER).as_deref(), Some("xy"));
    let empty = harness.state().sheet().on_screen(pos2(400.0, 400.0));
    click(&mut harness, empty);
    assert_eq!(edited(&harness), None);
}

#[test]
fn each_page_shows_its_number_of_as_many_as_are_exported() {
    let mut harness = window_with(&[(72.0, 72.0, "a := 1"), (72.0, 1200.0, "a =")]);
    perform(&mut harness, Action::Zoom(50));
    perform(&mut harness, Action::InsertField(Field::Page));
    press(&mut harness, Key::Escape);
    perform(&mut harness, Action::InsertField(Field::Pages));
    press(&mut harness, Key::Escape);
    harness.get_by_label("footer center: 1 / 2");
    // The last page is empty now, and gone.
    let at = harness
        .state()
        .sheet()
        .region_rect(1)
        .expect("drawn")
        .center();
    click(&mut harness, at);
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Delete);
    harness.run_steps(2);
    harness.get_by_label("footer center: 1 / 1");
}

#[test]
fn headers_change_neither_results_nor_places() {
    let mut harness = window_with(&[(72.0, 72.0, "a := 1"), (72.0, 112.0, "a + 1 =")]);
    calculate(&mut harness);
    let before = harness.state().sheet().worksheet().regions.clone();
    let shown = harness.state().sheet().shown(1);
    perform(&mut harness, Action::EditHeader(Edge::Header));
    type_text(&mut harness, "a := 5");
    press(&mut harness, Key::Escape);
    calculate(&mut harness);
    assert_eq!(harness.state().sheet().shown(1), shown);
    assert_eq!(harness.state().sheet().worksheet().regions, before);
}

#[test]
fn screenshots() {
    let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    for (name, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
        let mut harness = window_with(&[(72.0, 72.0, "a := 1/2"), (72.0, 1200.0, "a + 1 =")]);
        for (side, text) in [
            (Side::Center, "**Beam** $A = b*h$"),
            (Side::Right, "{date}"),
            (Side::Left, "{title}"),
        ] {
            if side == Side::Center {
                perform(&mut harness, Action::EditHeader(Edge::Header));
            } else {
                press(&mut harness, Key::Tab);
            }
            type_text(&mut harness, text);
        }
        press(&mut harness, Key::Escape);
        perform(&mut harness, Action::InsertField(Field::Page));
        press(&mut harness, Key::Escape);
        perform(&mut harness, Action::InsertField(Field::Pages));
        press(&mut harness, Key::Escape);
        harness.ctx.set_theme(theme);
        calculate(&mut harness);
        let save = |harness: &mut Harness<'_, App>, what: &str| {
            harness.run_steps(3);
            let image = harness.render().expect("a screenshot");
            let file = dir.join(format!("headers-{what}-{name}.png"));
            image.save(file).expect("the screenshot is written");
        };
        click_page(&mut harness, pos2(72.0, 200.0));
        save(&mut harness, "shown");
        perform(&mut harness, Action::EditHeader(Edge::Header));
        press_command(&mut harness, Modifiers::SHIFT, Key::Tab);
        save(&mut harness, "edited");
        press_command(&mut harness, command(), Key::A);
        press(&mut harness, Key::Escape);
        perform(&mut harness, Action::Zoom(50));
        save(&mut harness, "pages");
        let data = harness.state().sheet().pdf("Beam").expect("a file");
        std::fs::write(dir.join("headers.pdf"), data).expect("written");
    }
}

//! `^` as a dead key, as macOS hands it over: text being composed.

use eframe::egui::{Event, ImeEvent, Key, pos2};
use egui_kittest::Harness;
use mathgui::app::App;
use mathgui::settings::FormulaMode;
use mathgui_core::worksheet::Content;

use crate::ui::{click_page, math, press, regions, type_text, window_in};

const MODES: [FormulaMode; 2] = [FormulaMode::Graphical, FormulaMode::Text];

fn composing(text: &str) -> Event {
    Event::Ime(ImeEvent::Preedit {
        text: text.into(),
        active_range_chars: None,
    })
}

fn composed(text: &str) -> Event {
    Event::Ime(ImeEvent::Commit(text.into()))
}

/// What comes in one frame.
fn events(harness: &mut Harness<'_, App>, events: &[Event]) {
    // `Harness::event` gives each a frame of its own.
    harness.input_mut().events.extend_from_slice(events);
    harness.run_steps(2);
}

/// Types `x`, then `after`, each in a frame of its own, and gives the formula that makes.
fn formula(mode: FormulaMode, after: &[&[Event]]) -> Vec<mathgui_core::worksheet::Region> {
    let mut harness = window_in(mode);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x");
    for frame in after {
        events(&mut harness, frame);
    }
    press(&mut harness, Key::Enter);
    regions(&harness)
}

fn typed(text: &str) -> Event {
    Event::Text(text.into())
}

#[test]
fn a_dead_circumflex_is_typed_as_it_is_pressed() {
    for mode in MODES {
        let shown = formula(mode, &[&[composing("^")], &[typed("2")]]);
        assert_eq!(shown, [math(72.0, 72.0, "x^2")], "{mode:?}");
        // The composition was ended.
        let shown = formula(mode, &[&[composing("^")], &[composing("")], &[typed("e")]]);
        assert_eq!(shown, [math(72.0, 72.0, "x^e")], "{mode:?}");
    }
}

#[test]
fn a_key_in_the_same_frame_is_not_composed_with_it() {
    for mode in MODES {
        let e: &[Event] = &[composing("^"), composing(""), composed("ê")];
        assert_eq!(formula(mode, &[e]), [math(72.0, 72.0, "x^e")], "{mode:?}");
        // As macOS gives what has no letter of its own.
        let two: &[Event] = &[composing("^"), composing(""), composed("^"), typed("2")];
        assert_eq!(formula(mode, &[two]), [math(72.0, 72.0, "x^2")], "{mode:?}");
        let two: &[Event] = &[composing("^"), composing(""), composed("^2")];
        assert_eq!(formula(mode, &[two]), [math(72.0, 72.0, "x^2")], "{mode:?}");
    }
}

#[test]
fn other_composed_letters_are_typed_once_complete() {
    for mode in MODES {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        events(&mut harness, &[composing("´")]);
        assert!(regions(&harness).is_empty());
        events(&mut harness, &[composing(""), composed("é")]);
        type_text(&mut harness, ":=1");
        press(&mut harness, Key::Enter);
        assert_eq!(regions(&harness), [math(72.0, 72.0, "é := 1")], "{mode:?}");
    }
}

#[test]
fn a_text_region_composes_letters_with_a_circumflex() {
    let mut harness = window_in(FormulaMode::Graphical);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "\"f");
    events(&mut harness, &[composing("^")]);
    events(&mut harness, &[composing(""), composed("ê")]);
    type_text(&mut harness, "te");
    assert_eq!(regions(&harness)[0].content, Content::Text("fête".into()));
}

#[test]
#[cfg(target_os = "macos")]
fn the_page_and_the_graphical_editor_take_composed_text() {
    let mut harness = window_in(FormulaMode::Graphical);
    let takes = |harness: &Harness<'_, App>| harness.output().platform_output.ime.is_some();
    click_page(&mut harness, pos2(72.0, 72.0));
    assert!(takes(&harness));
    type_text(&mut harness, "x");
    assert!(harness.state().sheet().editor().is_some());
    assert!(takes(&harness));
}

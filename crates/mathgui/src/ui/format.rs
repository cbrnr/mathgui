//! The Worksheet Format window, and its rows, which the Settings window has too for new
//! worksheets.

use eframe::egui::{self, Ui};

use mathgui_core::look::{Rounding, WorksheetFormat};
use mathgui_core::pages::{Margins, PageSize};
use mathgui_core::typeset::ImaginaryUnit;

use crate::ui::focus::{self, Ring};
use crate::ui::settings::{GAP, LABELS, WIDTH, hint};
use crate::ui::{Overlay, OverlayWindow, window_title};

/// The most significant digits and decimal places to choose from.
const DIGITS: u8 = 12;
const PLACES: u8 = 10;

/// What a change from one way of rounding to the other begins with.
const FIRST_DIGITS: Rounding = Rounding::Digits(6);
const FIRST_PLACES: Rounding = Rounding::Decimals(2);

/// The Worksheet Format window, while `open`: the `format` of the worksheet shown. Returns
/// whether it changed; the caller applies it at once.
pub fn format_window(ctx: &egui::Context, open: &mut bool, format: &mut WorksheetFormat) -> bool {
    let before = *format;
    Overlay::Format.center_on_open(ctx, *open);
    egui::Window::new(window_title(ctx, Overlay::Format, "Worksheet Format"))
        .resizable(false)
        .min_width(WIDTH)
        .show_overlay(ctx, Overlay::Format, open, |ui| rows(ui, format));
    *format != before
}

/// A row for each part of `format`.
pub(super) fn rows(ui: &mut Ui, format: &mut WorksheetFormat) {
    egui::Grid::new("format")
        .num_columns(2)
        .min_col_width(LABELS)
        .spacing([GAP, 6.0])
        .show(ui, |ui| {
            let look = &mut format.look;
            ui.label("Page Size");
            radios(ui, &mut format.page_size, &PageSize::ALL, |s| {
                s.label().into()
            });
            ui.label("Margins");
            radios(ui, &mut format.margins, &Margins::ALL, |m| m.label().into());

            let results = &mut look.results;
            ui.label("Round Results To");
            ui.horizontal(|ui| {
                let digits = matches!(results.rounding, Rounding::Digits(_));
                for (on, first, label) in [
                    (digits, FIRST_DIGITS, "Significant Digits"),
                    (!digits, FIRST_PLACES, "Decimal Places"),
                ] {
                    if focus::control(ui, Ring::Radio, |ui| ui.radio(on, label)).clicked() && !on {
                        results.rounding = first;
                    }
                }
            });
            ui.end_row();
            ui.label("");
            how_many(ui, &mut results.rounding);
            ui.end_row();
            hint(ui, "Calculations always use the full value.");

            ui.label("Powers of Ten");
            focus::control(ui, Ring::Checkbox, |ui| {
                ui.checkbox(&mut results.engineering, "Engineering Notation")
            });
            ui.end_row();
            hint(ui, "In steps of three: 12.5\u{D7}10\u{B3}.");

            ui.label("Units");
            ui.horizontal(|ui| {
                focus::control(ui, Ring::Checkbox, |ui| {
                    ui.checkbox(&mut results.prefixes, "SI Prefixes")
                });
                focus::control(ui, Ring::Checkbox, |ui| {
                    ui.checkbox(&mut look.muted_units, "Muted")
                });
            });
            ui.end_row();
            hint(ui, "Prefixes show 12.5 kN, not 12500 N.");

            ui.label("Imaginary Unit");
            radios(ui, &mut look.imaginary, &ImaginaryUnit::ALL, |u| {
                u.letter().to_string()
            });
            hint(ui, "Typing either works.");
        });
}

/// A radio button for each of `all`, called what `label` says, in the row's second column.
fn radios<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, all: &[T], label: impl Fn(T) -> String) {
    ui.horizontal(|ui| {
        for &one in all {
            focus::control(ui, Ring::Radio, |ui| ui.radio_value(value, one, label(one)));
        }
    });
    ui.end_row();
}

/// A menu of how many digits or decimal places there are.
fn how_many(ui: &mut Ui, rounding: &mut Rounding) {
    let (now, all, make): (u8, _, fn(u8) -> Rounding) = match *rounding {
        Rounding::Digits(n) => (n, 1..=DIGITS, Rounding::Digits),
        Rounding::Decimals(n) => (n, 0..=PLACES, Rounding::Decimals),
    };
    let label = |n: u8| match (make(n), n) {
        (Rounding::Digits(_), 1) => "1 Digit".into(),
        (Rounding::Digits(_), _) => format!("{n} Digits"),
        (Rounding::Decimals(_), 1) => "1 Place".into(),
        (Rounding::Decimals(_), _) => format!("{n} Places"),
    };
    focus::control(ui, Ring::Edge, |ui| {
        egui::ComboBox::from_id_salt("how many")
            .selected_text(label(now))
            .show_ui(ui, |ui| {
                for n in all {
                    ui.selectable_value(rounding, make(n), label(n));
                }
            })
            .response
    });
}

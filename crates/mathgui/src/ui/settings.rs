//! The Settings window.

use eframe::egui::{self, Ui};

use crate::action::Action;
use crate::keymap::{Keymap, Platform};
use crate::settings::{FormulaMode, Settings, Theme};
use crate::ui::focus::{self, Ring};
use crate::ui::format;
use crate::ui::push_button::PushButton;
use crate::ui::{Overlay, OverlayWindow, window_title};

/// The Settings window, while `open`. Returns whether a setting changed; the caller applies
/// it at once.
pub fn settings_window(ctx: &egui::Context, open: &mut bool, settings: &mut Settings) -> bool {
    let before = settings.clone();
    Overlay::Settings.center_on_open(ctx, *open);
    egui::Window::new(window_title(ctx, Overlay::Settings, "Settings"))
        .resizable(false)
        .min_width(WIDTH)
        .show_overlay(ctx, Overlay::Settings, open, |ui| {
            heading(ui, "General");
            egui::Grid::new("settings")
                .num_columns(2)
                .min_col_width(LABELS)
                .spacing([GAP, 6.0])
                .show(ui, |ui| {
                    ui.label("Theme");
                    ui.horizontal(|ui| {
                        for theme in Theme::ALL {
                            focus::control(ui, Ring::Radio, |ui| {
                                ui.radio_value(&mut settings.theme, theme, theme.label())
                            });
                        }
                    });
                    ui.end_row();
                    hint(ui, "System follows the system setting.");
                    ui.label("New Formulas");
                    ui.horizontal(|ui| {
                        for mode in FormulaMode::ALL {
                            focus::control(ui, Ring::Radio, |ui| {
                                ui.radio_value(&mut settings.formula_mode, mode, mode.label())
                            });
                        }
                    });
                    ui.end_row();
                    let switch = Keymap::chord(Action::ToggleTextMode)
                        .map(|c| c.display(Platform::current()))
                        .unwrap_or_default();
                    hint(ui, &format!("{switch} switches the formula edited."));
                });
            ui.add_space(14.0);
            heading(ui, "New Worksheets");
            format::rows(ui, &mut settings.format);
            ui.add_space(6.0);
            if ui.add(PushButton::new("Restore Defaults")).clicked() {
                // What the View menu and the palette set stays as it is.
                *settings = Settings {
                    menu_bar: settings.menu_bar,
                    palette: settings.palette,
                    folded: std::mem::take(&mut settings.folded),
                    grid: settings.grid,
                    ..Settings::default()
                };
            }
        });
    *settings != before
}

/// The label columns' least width, so that all begin their values at one place.
pub(super) const LABELS: f32 = 100.0;

/// Space between the label and value columns.
pub(super) const GAP: f32 = 12.0;

/// The window's least width: room for the longest row on one line.
pub(super) const WIDTH: f32 = 300.0;

/// The heading of a group of rows: larger than their text, as the interface's font has no
/// bold one.
fn heading(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(HEADING).strong());
    ui.add_space(4.0);
}

const HEADING: f32 = 18.0;

/// A hint below a row, in the value's column.
pub(super) fn hint(ui: &mut Ui, text: &str) {
    ui.label("");
    ui.add(super::hint(text));
    ui.end_row();
}

//! The Settings window.

use eframe::egui::{self, Ui};

use mathgui_core::pages::{Margins, PageSize};
use mathgui_core::typeset::ImaginaryUnit;

use crate::action::Action;
use crate::keymap::{Keymap, Platform};
use crate::settings::{FormulaMode, Settings, Theme};
use crate::ui::focus::{self, Ring};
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
            egui::Grid::new("settings")
                .num_columns(2)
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
                    ui.label("New formulas");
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
                    ui.label("Page size");
                    ui.horizontal(|ui| {
                        for size in PageSize::ALL {
                            focus::control(ui, Ring::Radio, |ui| {
                                ui.radio_value(&mut settings.page_size, size, size.label())
                            });
                        }
                    });
                    ui.end_row();
                    ui.label("Margins");
                    ui.horizontal(|ui| {
                        for margins in Margins::ALL {
                            focus::control(ui, Ring::Radio, |ui| {
                                ui.radio_value(&mut settings.margins, margins, margins.label())
                            });
                        }
                    });
                    ui.end_row();
                    hint(ui, "Both for this worksheet and new ones.");
                    ui.label("Imaginary unit");
                    ui.horizontal(|ui| {
                        for unit in ImaginaryUnit::ALL {
                            focus::control(ui, Ring::Radio, |ui| {
                                let label = unit.letter().to_string();
                                ui.radio_value(&mut settings.imaginary, unit, label)
                            });
                        }
                    });
                    ui.end_row();
                    hint(ui, "Typing either works.");
                    ui.label("Units");
                    focus::control(ui, Ring::Checkbox, |ui| {
                        ui.checkbox(&mut settings.muted_units, "Muted")
                    });
                    ui.end_row();
                    hint(ui, "Drawn in gray, apart from names.");
                });
            ui.add_space(6.0);
            if ui.add(PushButton::new("Restore Defaults")).clicked() {
                // What the View menu sets stays as it is.
                *settings = Settings {
                    menu_bar: settings.menu_bar,
                    palette: settings.palette,
                    grid: settings.grid,
                    ..Settings::default()
                };
            }
        });
    *settings != before
}

/// Space between the label and value columns.
const GAP: f32 = 12.0;

/// The window's least width: room for the longest row on one line.
const WIDTH: f32 = 300.0;

/// A hint below a row, in the value's column.
fn hint(ui: &mut Ui, text: &str) {
    ui.label("");
    ui.add(super::hint(text));
    ui.end_row();
}

//! What the user can set in the Settings window, kept between runs in eframe's storage.

use std::collections::BTreeSet;

use eframe::Storage;
use eframe::egui;
use mathgui_core::look::{DecimalMark, Look, ResultFormat, WorksheetFormat};
use mathgui_core::pages::{Margins, PageSize};
use mathgui_core::typeset::ImaginaryUnit;

use crate::ui::palette::Group;

const THEME_KEY: &str = "mathgui.theme";
const MENU_BAR_KEY: &str = "mathgui.menu_bar";
const FORMULA_MODE_KEY: &str = "mathgui.formula_mode";
const PALETTE_KEY: &str = "mathgui.palette";
const FOLDED_KEY: &str = "mathgui.palette_folded";
const GRID_KEY: &str = "mathgui.grid";
const IMAGINARY_KEY: &str = "mathgui.imaginary_unit";
const DECIMAL_KEY: &str = "mathgui.decimal_mark";
const PAGE_SIZE_KEY: &str = "mathgui.page_size";
const MARGINS_KEY: &str = "mathgui.margins";
const RESULTS_KEY: &str = "mathgui.results";
const MUTED_UNITS_KEY: &str = "mathgui.muted_units";
const CHECK_UPDATES_KEY: &str = "mathgui.check_updates";

/// How a formula is edited: graphically, as a tree of fractions, scripts and roots with a
/// caret in it, or as text mode's linear syntax.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormulaMode {
    #[default]
    Graphical,
    Text,
}

impl FormulaMode {
    pub const ALL: [FormulaMode; 2] = [FormulaMode::Graphical, FormulaMode::Text];

    pub fn label(self) -> &'static str {
        match self {
            FormulaMode::Graphical => "Graphical",
            FormulaMode::Text => "Text",
        }
    }

    /// How it is kept in the storage.
    fn key(self) -> &'static str {
        match self {
            FormulaMode::Graphical => "graphical",
            FormulaMode::Text => "text",
        }
    }

    fn parse(text: &str) -> Option<FormulaMode> {
        FormulaMode::ALL
            .into_iter()
            .find(|m| m.key() == text.trim())
    }
}

/// Light or dark: the system's choice, or one of them whatever the system uses. On
/// Windows, the system's choice is the default app mode (not the default Windows mode,
/// which is for the taskbar and Start), as for other apps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Theme::System => "System",
            Theme::Light => "Light",
            Theme::Dark => "Dark",
        }
    }

    /// How it is kept in the storage.
    fn key(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    fn parse(text: &str) -> Option<Theme> {
        Theme::ALL.into_iter().find(|t| t.key() == text.trim())
    }

    /// egui's look for it.
    pub fn preference(self) -> egui::ThemePreference {
        match self {
            Theme::System => egui::ThemePreference::System,
            Theme::Light => egui::ThemePreference::Light,
            Theme::Dark => egui::ThemePreference::Dark,
        }
    }

    /// The window's title bar for it.
    pub fn window(self) -> egui::SystemTheme {
        match self {
            Theme::System => egui::SystemTheme::SystemDefault,
            Theme::Light => egui::SystemTheme::Light,
            Theme::Dark => egui::SystemTheme::Dark,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: Theme,
    /// Whether the menu bar is shown on Windows and Linux, rather than its menus under the
    /// toolbar's menu button; macOS's is always there.
    pub menu_bar: bool,
    /// How new formulas are edited, until ⌘E switches one.
    pub formula_mode: FormulaMode,
    /// Whether the palette is shown beside the worksheet.
    pub palette: bool,
    /// The palette's groups that are folded away.
    pub folded: BTreeSet<Group>,
    /// Whether the page shows the grid regions snap to.
    pub grid: bool,
    /// Whether MathGUI looks for a newer version as it starts, at most once a day.
    pub check_updates: bool,
    /// The pages and the look of new worksheets. Each worksheet keeps its own in its file,
    /// which the Worksheet Format window sets.
    pub format: WorksheetFormat,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: Theme::System,
            menu_bar: false,
            formula_mode: FormulaMode::Graphical,
            palette: true,
            folded: BTreeSet::new(),
            grid: false,
            check_updates: true,
            format: WorksheetFormat {
                look: Look {
                    results: ResultFormat {
                        prefixes: true,
                        ..ResultFormat::default()
                    },
                    ..Look::default()
                },
                ..WorksheetFormat::default()
            },
        }
    }
}

impl Settings {
    /// The settings kept in `storage`; each one missing or unreadable is the default.
    pub fn load(storage: Option<&dyn Storage>) -> Settings {
        let defaults = Settings::default();
        let get = |key: &str| storage.and_then(|s| s.get_string(key));
        Settings {
            theme: get(THEME_KEY)
                .and_then(|v| Theme::parse(&v))
                .unwrap_or(defaults.theme),
            menu_bar: get(MENU_BAR_KEY)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(defaults.menu_bar),
            formula_mode: get(FORMULA_MODE_KEY)
                .and_then(|v| FormulaMode::parse(&v))
                .unwrap_or(defaults.formula_mode),
            palette: get(PALETTE_KEY)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(defaults.palette),
            folded: get(FOLDED_KEY)
                .map(|v| v.split_whitespace().filter_map(Group::from_name).collect())
                .unwrap_or(defaults.folded),
            grid: get(GRID_KEY)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(defaults.grid),
            check_updates: get(CHECK_UPDATES_KEY)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(defaults.check_updates),
            format: WorksheetFormat {
                page_size: get(PAGE_SIZE_KEY)
                    .and_then(|v| PageSize::from_name(v.trim()))
                    .unwrap_or(defaults.format.page_size),
                margins: get(MARGINS_KEY)
                    .and_then(|v| Margins::from_name(v.trim()))
                    .unwrap_or(defaults.format.margins),
                look: Look {
                    results: get(RESULTS_KEY)
                        .and_then(|v| ResultFormat::parse(&v).ok())
                        .unwrap_or(defaults.format.look.results),
                    imaginary: get(IMAGINARY_KEY)
                        .and_then(|v| {
                            ImaginaryUnit::ALL
                                .into_iter()
                                .find(|u| v.trim() == u.letter().to_string())
                        })
                        .unwrap_or(defaults.format.look.imaginary),
                    decimal: get(DECIMAL_KEY)
                        .and_then(|v| DecimalMark::from_name(v.trim()))
                        .unwrap_or(defaults.format.look.decimal),
                    muted_units: get(MUTED_UNITS_KEY)
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(defaults.format.look.muted_units),
                },
            },
        }
    }

    /// Keeps the settings in `storage`.
    pub fn save(&self, storage: &mut dyn Storage) {
        storage.set_string(THEME_KEY, self.theme.key().to_owned());
        storage.set_string(MENU_BAR_KEY, self.menu_bar.to_string());
        storage.set_string(FORMULA_MODE_KEY, self.formula_mode.key().to_owned());
        storage.set_string(PALETTE_KEY, self.palette.to_string());
        let folded: Vec<String> = self.folded.iter().map(|group| group.name()).collect();
        storage.set_string(FOLDED_KEY, folded.join(" "));
        storage.set_string(GRID_KEY, self.grid.to_string());
        storage.set_string(CHECK_UPDATES_KEY, self.check_updates.to_string());
        let WorksheetFormat {
            page_size,
            margins,
            look,
        } = self.format;
        storage.set_string(PAGE_SIZE_KEY, page_size.name().to_owned());
        storage.set_string(MARGINS_KEY, margins.name().to_owned());
        storage.set_string(RESULTS_KEY, look.results.to_string());
        storage.set_string(IMAGINARY_KEY, look.imaginary.letter().to_string());
        storage.set_string(DECIMAL_KEY, look.decimal.name().to_owned());
        storage.set_string(MUTED_UNITS_KEY, look.muted_units.to_string());
    }
}

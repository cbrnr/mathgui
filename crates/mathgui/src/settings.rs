//! What the user can set in the Settings window, kept between runs in eframe's storage.

use eframe::Storage;
use eframe::egui;
use mathgui_core::pages::{Margins, PageSize};
use mathgui_core::typeset::ImaginaryUnit;

const THEME_KEY: &str = "mathgui.theme";
const MENU_BAR_KEY: &str = "mathgui.menu_bar";
const FORMULA_MODE_KEY: &str = "mathgui.formula_mode";
const PALETTE_KEY: &str = "mathgui.palette";
const GRID_KEY: &str = "mathgui.grid";
const IMAGINARY_KEY: &str = "mathgui.imaginary_unit";
const PAGE_SIZE_KEY: &str = "mathgui.page_size";
const MARGINS_KEY: &str = "mathgui.margins";
const MUTED_UNITS_KEY: &str = "mathgui.muted_units";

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
    /// Whether the page shows the grid regions snap to.
    pub grid: bool,
    /// The letter formulas and results show the imaginary unit as.
    pub imaginary: ImaginaryUnit,
    /// Whether units are drawn in a muted color, set apart from names, in formulas edited
    /// either way and in results.
    pub muted_units: bool,
    /// The size of new worksheets' pages. Each worksheet keeps its own in its file; the
    /// Settings window shows that of the one open, and sets both.
    pub page_size: PageSize,
    /// The margins of new worksheets' pages, kept and set as their size is.
    pub margins: Margins,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: Theme::System,
            menu_bar: false,
            formula_mode: FormulaMode::Graphical,
            palette: true,
            grid: false,
            imaginary: ImaginaryUnit::I,
            muted_units: true,
            page_size: PageSize::default(),
            margins: Margins::default(),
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
            grid: get(GRID_KEY)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(defaults.grid),
            imaginary: get(IMAGINARY_KEY)
                .and_then(|v| {
                    ImaginaryUnit::ALL
                        .into_iter()
                        .find(|u| v.trim() == u.letter().to_string())
                })
                .unwrap_or(defaults.imaginary),
            muted_units: get(MUTED_UNITS_KEY)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(defaults.muted_units),
            page_size: get(PAGE_SIZE_KEY)
                .and_then(|v| PageSize::from_name(v.trim()))
                .unwrap_or(defaults.page_size),
            margins: get(MARGINS_KEY)
                .and_then(|v| Margins::from_name(v.trim()))
                .unwrap_or(defaults.margins),
        }
    }

    /// Keeps the settings in `storage`.
    pub fn save(&self, storage: &mut dyn Storage) {
        storage.set_string(THEME_KEY, self.theme.key().to_owned());
        storage.set_string(MENU_BAR_KEY, self.menu_bar.to_string());
        storage.set_string(FORMULA_MODE_KEY, self.formula_mode.key().to_owned());
        storage.set_string(PALETTE_KEY, self.palette.to_string());
        storage.set_string(GRID_KEY, self.grid.to_string());
        storage.set_string(IMAGINARY_KEY, self.imaginary.letter().to_string());
        storage.set_string(MUTED_UNITS_KEY, self.muted_units.to_string());
        storage.set_string(PAGE_SIZE_KEY, self.page_size.name().to_owned());
        storage.set_string(MARGINS_KEY, self.margins.name().to_owned());
    }
}

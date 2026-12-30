//! The window that lists what the language has built in: constants, functions, units and
//! prefixes, each on a tab of its own, or those that a search finds on all of them. A click
//! puts one into what is edited, or at the insertion point; a physical constant, which isn't
//! predefined, comes with its definition.

use eframe::egui::{
    self, Align, Align2, Color32, Key, Rect, RichText, ScrollArea, Sense, TextEdit, TextStyle, Ui,
    pos2, vec2,
};
use mathgui_core::commands::letter_name;
use mathgui_core::reference::{
    self, BINARY_PREFIXES, CONSTANTS, FUNCTIONS, PHYSICAL, PREFIXES, Physical, UNITS,
};
use mathgui_core::reference::{printed, shown};
use mathgui_core::typeset::{self, ImaginaryUnit};
use mathgui_core::units;
use mathgui_layout::{MathFont, layout};

use crate::action::Action;
use crate::ui::focus::{self, Ring};
use crate::ui::palette::{self, Target};
use crate::ui::sheet::paint_items;
use crate::ui::{Overlay, OverlayWindow, hint, window_title};

/// What the window shows, kept while MathGUI runs.
#[derive(Debug, Default)]
pub struct BuiltIns {
    pub open: bool,
    tab: Tab,
    search: String,
    /// Whether the search field gets the keyboard: in the frame after the window opens, once
    /// what had it is remembered, for the window to give it back.
    focus: Focus,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Focus {
    #[default]
    Leave,
    Soon,
    Now,
}

impl BuiltIns {
    /// Opens the window, or brings the keyboard back to its search field.
    pub fn show(&mut self) {
        self.open = true;
        self.focus = Focus::Soon;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Tab {
    #[default]
    Constants,
    Functions,
    Units,
    Prefixes,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Constants, Tab::Functions, Tab::Units, Tab::Prefixes];

    fn label(self) -> &'static str {
        match self {
            Tab::Constants => "Constants",
            Tab::Functions => "Functions",
            Tab::Units => "Units",
            Tab::Prefixes => "Prefixes",
        }
    }

    /// What is said above its sections, about all of them.
    fn hint(self) -> Option<&'static str> {
        match self {
            Tab::Constants => None,
            Tab::Functions => Some("These names are reserved, so you can't define them yourself."),
            Tab::Units => Some(
                "Write a unit after a number, as in 5 km. Units with an example \
                 such as km also accept other prefixes. \
                 You can still use the names of units for variables.",
            ),
            Tab::Prefixes => Some("Write a prefix directly before a unit, as in kPa or mA."),
        }
    }

    fn sections(self) -> Vec<Section> {
        match self {
            Tab::Constants => constants(),
            Tab::Functions => functions(),
            Tab::Units => units(),
            Tab::Prefixes => prefixes(),
        }
    }
}

/// What was chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    /// To put in as a palette's button does ([`palette::Insert`]).
    Insert {
        keys: String,
        text: String,
        back: usize,
        structure: bool,
    },
    /// To define.
    Define(&'static Physical),
}

impl Chosen {
    /// A name, which goes into text too.
    fn name(name: &str) -> Chosen {
        Chosen::Insert {
            keys: name.to_owned(),
            text: name.to_owned(),
            back: 0,
            structure: false,
        }
    }

    /// Whether it can go into `target`, or be defined there.
    fn acts_on(&self, (target, define): (Target, bool)) -> bool {
        match self {
            Chosen::Define(_) => define,
            Chosen::Insert { structure, .. } => match target {
                Target::Graphical | Target::FormulaText | Target::Point => true,
                Target::Text => !structure,
                Target::None => false,
            },
        }
    }
}

/// Rows with a title, and a hint below it.
struct Section {
    title: &'static str,
    hint: Option<&'static str>,
    /// How wide the column of the names is.
    names: f32,
    rows: Vec<Entry>,
}

/// One row: a name, what it is, and what it is worth.
struct Entry {
    /// The names it is found by, the first as it is written.
    found: Vec<String>,
    shown: Name,
    /// More after the name, dimmed.
    after: String,
    about: &'static str,
    value: String,
    chosen: Chosen,
}

enum Name {
    /// Typeset, as formulas show it.
    Math(&'static str),
    Text(String),
}

fn constants() -> Vec<Section> {
    let predefined = CONSTANTS.iter().map(|constant| {
        let mut found = vec![constant.name.to_owned()];
        let letter = constant.name.chars().next();
        if let Some(name) = letter.and_then(letter_name) {
            found.extend([name.to_owned(), format!("\\{name}")]);
        }
        Entry {
            found,
            shown: Name::Math(constant.name),
            after: String::new(),
            about: constant.about,
            value: constant.value.to_owned(),
            chosen: Chosen::name(constant.name),
        }
    });
    let physical = PHYSICAL.iter().map(|constant| Entry {
        found: vec![constant.name.to_owned()],
        shown: Name::Math(constant.name),
        after: String::new(),
        about: constant.about,
        value: printed(constant.value),
        chosen: Chosen::Define(constant),
    });
    vec![
        Section {
            title: "Predefined",
            hint: Some("These names are reserved, so you can't use them for your own variables."),
            names: SYMBOLS,
            rows: predefined.collect(),
        },
        Section {
            title: "Physical",
            hint: Some("Clicking one of these adds its definition to your worksheet."),
            names: SYMBOLS,
            rows: physical.collect(),
        },
    ]
}

fn functions() -> Vec<Section> {
    let entry = |function: &reference::Function| {
        let name = function.name;
        // One of a plain call's own; `sum(v)` is none.
        let own = matches!(name, "sqrt" | "derivative") || function.usage.contains(" for ");
        let chosen = match own.then(|| palette::structure(name)).flatten() {
            Some(insert) => Chosen::Insert {
                keys: insert.keys.to_owned(),
                text: insert.text.to_owned(),
                back: insert.back,
                structure: true,
            },
            None => {
                let words = if own { " for x in " } else { "" };
                Chosen::Insert {
                    keys: format!("{name}("),
                    text: format!("{name}({words})"),
                    back: words.chars().count() + 1,
                    structure: true,
                }
            }
        };
        Entry {
            found: vec![name.to_owned()],
            shown: Name::Text(function.usage.to_owned()),
            after: String::new(),
            about: function.about,
            value: String::new(),
            chosen,
        }
    };
    FUNCTIONS
        .iter()
        .map(|group| Section {
            title: group.title,
            hint: None,
            names: CALLS,
            rows: group.functions.iter().map(entry).collect(),
        })
        .collect()
}

fn units() -> Vec<Section> {
    let entry = |unit: &reference::Unit| Entry {
        found: unit.names.iter().map(|&n| n.to_owned()).collect(),
        shown: Name::Text(shown(unit.names)),
        after: unit.prefixed.map_or(String::new(), |p| format!("{p}, …")),
        about: unit.about,
        value: units::in_si(unit.names[0]).map_or(String::new(), |si| printed(&si)),
        chosen: Chosen::name(unit.names[0]),
    };
    UNITS
        .iter()
        .map(|group| Section {
            title: group.quantity,
            hint: None,
            names: SYMBOLS_AND_MORE,
            rows: group.units.iter().map(entry).collect(),
        })
        .collect()
}

fn prefixes() -> Vec<Section> {
    let entry = |prefix: &reference::Prefix, base: i32| Entry {
        found: prefix.names.iter().map(|&n| n.to_owned()).collect(),
        shown: Name::Text(shown(prefix.names)),
        after: String::new(),
        about: prefix.about,
        value: printed(&format!("{base}^{}", prefix.power)),
        chosen: Chosen::name(prefix.names[0]),
    };
    vec![
        Section {
            title: "Prefixes",
            hint: None,
            names: SYMBOLS,
            rows: PREFIXES.iter().map(|p| entry(p, 10)).collect(),
        },
        Section {
            title: "Binary Prefixes",
            hint: Some("Only bytes and bits take these: 1 KiB is 1024 B, while 1 kB is 1000 B."),
            names: SYMBOLS,
            rows: BINARY_PREFIXES.iter().map(|p| entry(p, 2)).collect(),
        },
    ]
}

/// The widths of the names' columns: of symbols, of units with an example of a prefix, and
/// of functions' calls.
const SYMBOLS: f32 = 64.0;
const SYMBOLS_AND_MORE: f32 = 120.0;
const CALLS: f32 = 210.0;

/// Whether `entry` of the section `title` is found by `search`: each of its words begins a
/// name, or a word of what it is or of the title. A unit with a prefix finds both.
fn finds(search: &str, title: &str, entry: &Entry) -> bool {
    let split = units::split(search.trim());
    if let Some((prefix, unit)) = split
        && matches!(
            &entry.chosen,
            Chosen::Insert {
                structure: false,
                ..
            }
        )
        && entry
            .found
            .iter()
            .any(|name| name == prefix || name == unit)
    {
        return true;
    }
    let search = search.to_lowercase();
    search.split_whitespace().all(|word| {
        let names = entry.found.iter().map(String::as_str);
        let words = [entry.about, title]
            .into_iter()
            .flat_map(|text| text.split(|c: char| !c.is_alphanumeric()));
        names
            .chain(words)
            .any(|name| name.to_lowercase().starts_with(word))
    })
}

const WIDTH: f32 = 460.0;
const HEIGHT: f32 = 520.0;

/// The window, while open: what was chosen in it. `target` is what has the keyboard in the
/// worksheet, and whether a definition has a place there; `font` sets the constants' names.
pub fn built_ins_window(
    ctx: &egui::Context,
    state: &mut BuiltIns,
    font: &MathFont,
    target: (Target, bool),
) -> Option<Chosen> {
    let mut open = state.open;
    Overlay::BuiltIns.center_on_open(ctx, open);
    let title = window_title(ctx, Overlay::BuiltIns, Action::BuiltIns.label());
    let shown = egui::Window::new(title)
        .resizable([false, true])
        .min_width(WIDTH)
        .max_width(WIDTH)
        .default_height(HEIGHT)
        .min_height(240.0)
        .show_overlay(ctx, Overlay::BuiltIns, &mut open, |ui| {
            contents(ui, state, font, target)
        });
    state.open = open;
    shown?.inner?
}

fn contents(
    ui: &mut Ui,
    state: &mut BuiltIns,
    font: &MathFont,
    target: (Target, bool),
) -> Option<Chosen> {
    let field = focus::control(ui, Ring::Edge, |ui| {
        ui.add(
            TextEdit::singleline(&mut state.search)
                .hint_text("Search")
                .desired_width(f32::INFINITY),
        )
    });
    state.focus = match state.focus {
        Focus::Soon => {
            ui.ctx().request_repaint();
            Focus::Now
        }
        Focus::Now => {
            field.request_focus();
            Focus::Leave
        }
        Focus::Leave => Focus::Leave,
    };
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    ui.add_space(4.0);
    let searching = !state.search.trim().is_empty();
    ui.horizontal(|ui| {
        for tab in Tab::ALL {
            let on = !searching && state.tab == tab;
            let clicked = focus::control(ui, Ring::Edge, |ui| ui.selectable_label(on, tab.label()));
            if clicked.clicked() {
                state.tab = tab;
                state.search.clear();
            }
        }
    });
    ui.separator();

    let searching = !state.search.trim().is_empty();
    let mut sections: Vec<Section> = if searching {
        Tab::ALL.into_iter().flat_map(Tab::sections).collect()
    } else {
        state.tab.sections()
    };
    if searching {
        for section in &mut sections {
            section
                .rows
                .retain(|e| finds(&state.search, section.title, e));
            section.hint = None;
        }
        sections.retain(|section| !section.rows.is_empty());
        // What is written exactly so comes first.
        let other = |e: &Entry| !e.found.iter().any(|name| name == state.search.trim());
        for section in &mut sections {
            section.rows.sort_by_key(other);
        }
        sections.sort_by_key(|section| section.rows.iter().all(other));
    }
    let mut chosen = None;
    // Return takes the first.
    if entered && searching {
        let first = sections.first().and_then(|section| section.rows.first());
        chosen = first
            .map(|e| e.chosen.clone())
            .filter(|c| c.acts_on(target));
    }

    let footer = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    let place = if searching { None } else { Some(state.tab) };
    ScrollArea::vertical()
        .id_salt(("built-ins", place))
        .auto_shrink(false)
        .max_height(ui.available_height() - footer)
        .show(ui, |ui| {
            if sections.is_empty() {
                ui.label(RichText::new("Nothing found.").weak());
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            if let Some(text) = state.tab.hint().filter(|_| !searching) {
                ui.add(hint(text));
                ui.add_space(12.0);
            }
            for (i, section) in sections.iter().enumerate() {
                if i > 0 {
                    ui.add_space(12.0);
                }
                // The tab says it already where it is the only one.
                if searching || sections.len() > 1 {
                    ui.label(RichText::new(section.title).strong());
                }
                if let Some(text) = section.hint {
                    ui.add_space(2.0);
                    ui.add(hint(text));
                }
                ui.add_space(4.0);
                for entry in &section.rows {
                    if row(ui, font, section, entry, entry.chosen.acts_on(target)) {
                        chosen = Some(entry.chosen.clone());
                    }
                }
            }
        });
    ui.with_layout(egui::Layout::bottom_up(Align::Min), |ui| {
        ui.add(hint(match target.0 {
            Target::Graphical | Target::FormulaText => {
                "Click an entry to insert it into the formula."
            }
            Target::Text => "Click a constant, unit, or prefix to insert it into the text.",
            Target::Point => "Click an entry to insert it at the insertion point.",
            Target::None => "To insert an entry, first click in a formula or on the page.",
        }));
    });
    chosen
}

/// The row of `entry`, dimmed where it can't be put in; whether it was clicked.
fn row(ui: &mut Ui, font: &MathFont, section: &Section, entry: &Entry, enabled: bool) -> bool {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y + 4.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let name = &entry.found[0];
    let label = match &entry.shown {
        Name::Text(text) if section.names == CALLS => text,
        _ => name,
    };
    let label = format!("{label}: {}", entry.about);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if !ui.is_rect_visible(rect) {
        return response.clicked();
    }
    let visuals = ui.visuals();
    if enabled && response.hovered() {
        let fill = visuals.widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(rect, 4.0, fill);
    }
    let weak = visuals.weak_text_color();
    let ink = if enabled { visuals.text_color() } else { weak };
    let strong = if enabled {
        visuals.strong_text_color()
    } else {
        weak
    };
    let body = TextStyle::Body.resolve(ui.style());
    let row = rect.shrink2(vec2(PADDING, 0.0));
    let text = |x: f32, align: Align2, text: &str, color: Color32| -> Rect {
        let at = pos2(x, row.center().y);
        ui.painter().text(at, align, text, body.clone(), color)
    };
    let left = Align2::LEFT_CENTER;
    let about = row.left() + section.names;
    match &entry.shown {
        Name::Math(name) => {
            let formula = layout(
                font,
                &typeset::formula(name, ImaginaryUnit::default()),
                16.0,
            );
            // Its baseline about where the text's is.
            let origin = pos2(row.left(), row.center().y + 5.0);
            paint_items(ui.painter(), &formula.items, origin, 1.0, |_| strong);
        }
        Name::Text(name) => {
            let end = text(row.left(), left, name, strong).right();
            if !entry.after.is_empty() {
                text(end + 8.0, left, &entry.after, weak);
            }
        }
    }
    text(about, left, entry.about, ink);
    text(row.right(), Align2::RIGHT_CENTER, &entry.value, weak);
    response.clicked()
}

/// The room at a row's left and right ends.
const PADDING: f32 = 6.0;

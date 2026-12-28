//! The shortcut overview (⌘/) as data: every key binding, grouped as the menus are, built
//! from the same tables so it can't drift from them, and the worksheet's keys.

use crate::action::Action;
use crate::keymap::{BINDINGS, Keymap, Platform};
use crate::menu::{Role, menu_bar};

/// One line: the keys (or gesture) and what they do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub keys: String,
    pub action: &'static str,
}

/// A titled group of rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: &'static str,
    pub rows: Vec<Row>,
}

/// The overview for `platform`: the worksheet's keys first, then each menu's actions
/// with keys, then the keys without a menu item.
pub fn overview(platform: Platform) -> Vec<Section> {
    let mut sections = vec![Section {
        title: "Worksheet",
        rows: editing(platform),
    }];
    let mut listed = Vec::new();
    for menu in menu_bar(platform) {
        let title = match menu.role {
            Role::App => "MathGUI",
            _ => menu.title,
        };
        // Submenus' items too.
        let rows: Vec<Row> = menu
            .actions()
            .filter_map(|action| row(platform, action))
            .collect();
        listed.extend(menu.actions());
        if !rows.is_empty() {
            sections.push(Section { title, rows });
        }
    }
    let mut others: Vec<Action> = Vec::new();
    for (action, _) in BINDINGS {
        if action.available(platform) && !listed.contains(action) && !others.contains(action) {
            others.push(*action);
        }
    }
    sections.push(Section {
        title: "Other Keys",
        rows: others
            .into_iter()
            .filter_map(|a| row(platform, a))
            .collect(),
    });
    sections
}

/// `action` with all its keys, the one menus show first; `None` without keys.
fn row(platform: Platform, action: Action) -> Option<Row> {
    let keys: Vec<String> = Keymap::chords(action)
        .map(|c| c.display(platform))
        .collect();
    (!keys.is_empty()).then(|| Row {
        keys: keys.join(" or "),
        action: action.label(),
    })
}

/// The worksheet's keys, clicks and gestures on `platform`.
fn editing(platform: Platform) -> Vec<Row> {
    let command = if platform == Platform::Mac {
        "⌘"
    } else {
        "Ctrl+"
    };
    let row = |action, keys: &str| Row {
        keys: keys.to_owned(),
        action,
    };
    vec![
        row("Place the Insertion Point", "Click on the page"),
        row("Move the Insertion Point", "Arrow keys"),
        row("Start a Formula", "Type at the insertion point"),
        row("Start a Text Region", "\" at the insertion point"),
        row(
            "Insert Space, Move All Below Down",
            "Return at the insertion point",
        ),
        row(
            "Remove Space, Move All Below Up",
            "Backspace at the insertion point",
        ),
        row("Remove Space Below", "Delete at the insertion point"),
        row(
            "Remove a Page Break",
            "Backspace at the top of the page after it",
        ),
        row("Edit a Region", "Click in it"),
        row("End a Region, Go On Below", "Return"),
        row("Select More of a Formula", "Shift+↑"),
        row("Select Less of a Formula", "Shift+↓"),
        row("Break a Line in a Text Region", "Shift+Return"),
        row("End a Region and Select It", "Esc"),
        row(
            "Select a Region",
            "Click on its edge, or on a picture or plot",
        ),
        row("Select More Regions", "Shift+click"),
        row("Select Regions in a Rectangle", "Drag on the page"),
        row("Select from the Insertion Point", "Shift+arrow keys"),
        row("Select the Next Region", "Tab when one is selected"),
        row("Edit the Region Selected", "Return"),
        row("Move the Regions Selected", "Drag an edge, or arrow keys"),
        row("Place Without Lining Up", "Alt with a click or a drag"),
        row("Delete the Regions Selected", "Delete"),
        row("Arrange the Regions Selected", "Right-click"),
        row("Edit a Plot", "Double-click it, or Return when selected"),
        row("Go Through a Plot's Texts", "Tab, Shift+Tab"),
        row(
            "Choose a Curve's Color and Line",
            "Click its color while the plot is edited",
        ),
        row("Choose a Plot's Axes and Grid", "Right-click it"),
        row("Scale a Picture or Plot", "Drag its corner"),
        row("Zoom", &format!("{command}scroll, or pinch")),
        row("Pan", "Scroll, or drag with the middle button"),
    ]
}

//! The menu bar as plain data, built from the keymap. The viewer turns it into native
//! menus (macOS, Windows) or draws it with egui (Linux).

use eframe::egui::Key;

use mathgui_core::arrange::Arrangement;
use mathgui_core::headers::{Edge, Field};
use mathgui_core::look::Powers;
use mathgui_core::worksheet::Highlight;

use crate::action::{Action, PlotOption};
use crate::keymap::{Chord, Keymap, Platform};

/// Items the system provides on macOS, with their standard behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemItem {
    About,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Minimize,
    Zoom,
    BringAllToFront,
}

impl SystemItem {
    pub fn label(self) -> &'static str {
        match self {
            SystemItem::About => "About MathGUI",
            SystemItem::Services => "Services",
            SystemItem::Hide => "Hide MathGUI",
            SystemItem::HideOthers => "Hide Others",
            SystemItem::ShowAll => "Show All",
            SystemItem::Minimize => "Minimize",
            SystemItem::Zoom => "Zoom",
            SystemItem::BringAllToFront => "Bring All to Front",
        }
    }

    /// The system's shortcut, which the menu takes.
    pub fn chord(self) -> Option<Chord> {
        match self {
            SystemItem::Hide => Some(Chord::cmd(Key::H)),
            SystemItem::HideOthers => Some(Chord::alt_cmd(Key::H)),
            SystemItem::Minimize => Some(Chord::cmd(Key::M)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Action {
        action: Action,
        label: &'static str,
        /// The shortcut shown next to the label.
        shortcut: Option<Chord>,
        /// Whether the native menu takes the shortcut as its key equivalent: on macOS, for
        /// shortcuts with ⌘ (all menu shortcuts; bare navigation keys have no menu item).
        attached: bool,
        /// Shown with a checkmark when on (see [`Action::checkable`]).
        checkable: bool,
    },
    System(SystemItem),
    Separator,
    Submenu {
        title: &'static str,
        items: Vec<Item>,
    },
    /// The colors to highlight formulas in, as swatches in a row after the title: a right
    /// click's menu has them in place of the submenu.
    Swatches {
        title: &'static str,
        items: Vec<Item>,
    },
    /// The Open Recent submenu: the files `MenuState::recent` names, then Clear Menu; disabled
    /// without any.
    OpenRecent,
}

/// The title of [`Item::OpenRecent`].
pub const OPEN_RECENT: &str = "Open Recent";

/// The items of `items` and of their submenus, depth first, without the submenus
/// themselves.
pub fn leaves(items: &[Item]) -> Vec<&Item> {
    items
        .iter()
        .flat_map(|item| match item {
            Item::Submenu { items, .. } | Item::Swatches { items, .. } => leaves(items),
            item => vec![item],
        })
        .collect()
}

/// The role a menu plays for the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The macOS application menu, titled with the app's name.
    App,
    Plain,
    /// The macOS Window menu, which lists the open windows.
    Window,
    /// The Help menu, which gets the search field on macOS.
    Help,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub title: &'static str,
    pub role: Role,
    pub items: Vec<Item>,
}

impl Menu {
    /// The actions in this menu and its submenus.
    pub fn actions(&self) -> impl Iterator<Item = Action> + '_ {
        leaves(&self.items)
            .into_iter()
            .filter_map(|item| match item {
                Item::Action { action, .. } => Some(*action),
                _ => None,
            })
    }
}

fn action(platform: Platform, action: Action) -> Item {
    let shortcut = Keymap::chord(action);
    let label = match (platform, action) {
        (Platform::Mac, Action::Quit) => "Quit MathGUI",
        _ => action.label(),
    };
    Item::Action {
        action,
        label,
        shortcut,
        attached: platform.menu_takes_shortcuts() && shortcut.is_some_and(|c| c.command),
        checkable: action.checkable(),
    }
}

/// The Arrange menu's items. Baselines come first of the ways to align regions in a row:
/// formulas are evaluated by where their baselines are.
fn arrange_items(platform: Platform) -> Vec<Item> {
    let a = |how| action(platform, Action::Arrange(how));
    vec![
        a(Arrangement::Left),
        a(Arrangement::Center),
        a(Arrangement::Right),
        Item::Separator,
        a(Arrangement::Baselines),
        a(Arrangement::Top),
        a(Arrangement::Middle),
        a(Arrangement::Bottom),
        Item::Separator,
        a(Arrangement::Horizontally),
        a(Arrangement::Vertically),
    ]
}

/// The menus a right click on the worksheet opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextMenu {
    /// On a region: for the regions selected.
    Regions,
    /// On a plot: for how it is drawn, and for the regions selected.
    Plot,
    /// On the plot edited: for how it is drawn.
    PlotEdited,
    /// On the page's empty space: for the insertion point put there.
    Page,
}

impl ContextMenu {
    pub fn items(self, platform: Platform) -> Vec<Item> {
        match self {
            ContextMenu::Regions => region_items(platform),
            ContextMenu::Plot => {
                let mut items = plot_items(platform);
                items.push(Item::Separator);
                items.extend(region_items(platform));
                items
            }
            ContextMenu::PlotEdited => plot_items(platform),
            ContextMenu::Page => vec![
                action(platform, Action::Paste),
                Item::Separator,
                action(platform, Action::InsertSpace),
                action(platform, Action::RemoveSpace),
                Item::Separator,
                action(platform, Action::InsertPlot),
                action(platform, Action::InsertPicture),
                Item::Separator,
                action(platform, Action::InsertPageBreak),
                action(platform, Action::RemovePageBreak),
            ],
        }
    }
}

/// `items` without the groups between separators that have nothing to offer, no item in them
/// `enabled`: a right click's menu shows what can be done there, the menu bar all there is.
pub fn offered(items: Vec<Item>, enabled: impl Fn(Action) -> bool) -> Vec<Item> {
    let offers = |group: &&[Item]| {
        leaves(group).into_iter().any(|item| match item {
            Item::Action { action, .. } => enabled(*action),
            Item::Separator => false,
            _ => true,
        })
    };
    let groups = items.split(|item| *item == Item::Separator);
    let groups: Vec<&[Item]> = groups.filter(offers).collect();
    groups.join(&Item::Separator)
}

fn plot_items(platform: Platform) -> Vec<Item> {
    let options = PlotOption::ALL.into_iter();
    options
        .map(|option| action(platform, Action::TogglePlot(option)))
        .collect()
}

/// The items for how a single result is written: its decimals and its powers of ten.
fn result_items(platform: Platform) -> Vec<Item> {
    let powers = Powers::ALL.map(|powers| action(platform, Action::PowersOfTen(Some(powers))));
    let mut submenu = vec![action(platform, Action::PowersOfTen(None)), Item::Separator];
    submenu.extend(powers);
    vec![
        action(platform, Action::FewerDecimals),
        action(platform, Action::MoreDecimals),
        action(platform, Action::ResetDecimals),
        Item::Submenu {
            title: "Powers of Ten",
            items: submenu,
        },
    ]
}

/// The title over the colors to highlight formulas in.
const HIGHLIGHT: &str = "Highlight";

/// No highlight, then the colors.
fn highlight_items(platform: Platform) -> Vec<Item> {
    let colors = Highlight::ALL.into_iter().map(Some);
    [None]
        .into_iter()
        .chain(colors)
        .map(|color| action(platform, Action::Highlight(color)))
        .collect()
}

fn region_items(platform: Platform) -> Vec<Item> {
    let mut items = vec![
        action(platform, Action::Cut),
        action(platform, Action::Copy),
        action(platform, Action::Duplicate),
        action(platform, Action::Delete),
        Item::Separator,
    ];
    items.extend(result_items(platform));
    items.extend([
        Item::Separator,
        Item::Swatches {
            title: HIGHLIGHT,
            items: highlight_items(platform),
        },
        Item::Separator,
    ]);
    items.extend(arrange_items(platform));
    items.extend([Item::Separator, action(platform, Action::ExportSvg)]);
    items
}

/// The menu bar for `platform`, left to right.
pub fn menu_bar(platform: Platform) -> Vec<Menu> {
    let mac = platform == Platform::Mac;
    let a = |act| action(platform, act);
    let mut menus = Vec::new();
    if mac {
        menus.push(Menu {
            title: "MathGUI",
            role: Role::App,
            items: vec![
                Item::System(SystemItem::About),
                a(Action::CheckForUpdates),
                Item::Separator,
                a(Action::Settings),
                Item::Separator,
                Item::System(SystemItem::Services),
                Item::Separator,
                Item::System(SystemItem::Hide),
                Item::System(SystemItem::HideOthers),
                Item::System(SystemItem::ShowAll),
                Item::Separator,
                a(Action::Quit),
            ],
        });
    }
    let mut file = vec![
        a(Action::New),
        a(Action::Open),
        Item::OpenRecent,
        a(Action::Import),
        Item::Separator,
        a(Action::Save),
        a(Action::SaveAs),
        Item::Separator,
        a(Action::WorksheetFormat),
        a(Action::ExportPdf),
        a(Action::ExportSvg),
    ];
    if !mac {
        file.extend([
            Item::Separator,
            a(Action::Settings),
            Item::Separator,
            a(Action::Quit),
        ]);
    }
    menus.push(Menu {
        title: "File",
        role: Role::Plain,
        items: file,
    });
    menus.push(Menu {
        title: "Edit",
        role: Role::Plain,
        items: [
            a(Action::Undo),
            a(Action::Redo),
            Item::Separator,
            a(Action::Cut),
            a(Action::Copy),
            a(Action::Paste),
            a(Action::Duplicate),
            a(Action::Delete),
            a(Action::SelectAll),
            Item::Separator,
            a(Action::InsertSpace),
            a(Action::RemoveSpace),
            a(Action::RemovePageBreak),
            Item::Separator,
            a(Action::EditGraphically),
            a(Action::EditAsText),
            Item::Separator,
        ]
        .into_iter()
        .chain(result_items(platform))
        .chain([
            Item::Separator,
            Item::Submenu {
                title: HIGHLIGHT,
                items: highlight_items(platform),
            },
        ])
        .collect(),
    });
    // The menu bar first, as it is the topmost; macOS's is always there.
    let menu_bar_item = (!mac).then(|| a(Action::ToggleMenuBar));
    menus.push(Menu {
        title: "View",
        role: Role::Plain,
        items: menu_bar_item
            .into_iter()
            .chain([
                a(Action::TogglePalette),
                a(Action::ToggleGrid),
                Item::Separator,
                a(Action::ZoomIn),
                a(Action::ZoomOut),
                a(Action::ActualSize),
            ])
            .collect(),
    });
    menus.push(Menu {
        title: "Insert",
        role: Role::Plain,
        items: vec![
            a(Action::InsertPlot),
            a(Action::InsertPicture),
            a(Action::InsertPageBreak),
            Item::Separator,
            a(Action::EditHeader(Edge::Header)),
            a(Action::EditHeader(Edge::Footer)),
            Item::Separator,
            a(Action::InsertField(Field::Page)),
            a(Action::InsertField(Field::Pages)),
            a(Action::InsertField(Field::Title)),
            a(Action::InsertField(Field::Date)),
        ],
    });
    menus.push(Menu {
        title: "Arrange",
        role: Role::Plain,
        items: arrange_items(platform),
    });
    if mac {
        menus.push(Menu {
            title: "Window",
            role: Role::Window,
            items: vec![
                Item::System(SystemItem::Minimize),
                Item::System(SystemItem::Zoom),
                Item::Separator,
                Item::System(SystemItem::BringAllToFront),
            ],
        });
    }
    let mut help = vec![
        a(Action::Tour),
        a(Action::Guide),
        a(Action::BuiltIns),
        a(Action::Shortcuts),
    ];
    if !mac {
        help.extend([
            Item::Separator,
            a(Action::CheckForUpdates),
            a(Action::About),
        ]);
    }
    menus.push(Menu {
        title: "Help",
        role: Role::Help,
        items: help,
    });
    menus
}

/// The chords a native menu bar takes on `platform`: attached item shortcuts and the
/// system items' own. None on Windows and Linux, where egui handles every shortcut.
pub fn taken_chords(platform: Platform) -> Vec<Chord> {
    if !platform.menu_takes_shortcuts() {
        return Vec::new();
    }
    menu_bar(platform)
        .iter()
        .flat_map(|menu| leaves(&menu.items))
        .filter_map(|item| match item {
            Item::Action {
                shortcut: Some(chord),
                attached: true,
                ..
            } => Some(*chord),
            Item::System(system) => system.chord(),
            _ => None,
        })
        .collect()
}

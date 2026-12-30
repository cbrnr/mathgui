//! What the user can ask for with a key or a menu item.

use mathgui_core::arrange::Arrangement;
use mathgui_core::headers::{Edge, Field};
use mathgui_core::look::Powers;
use mathgui_core::worksheet::Highlight;

use crate::keymap::Platform;

/// A command from a key or a menu item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    /// Puts an empty worksheet in place of the one shown.
    New,
    Open,
    /// Opens a file of the Open Recent menu, by its place there from 0.
    OpenRecent(usize),
    /// Empties the Open Recent menu.
    ClearRecent,
    /// Reads a MathCAD `.mcdx` file, chosen in a file dialog, into a new worksheet.
    Import,
    Save,
    SaveAs,
    /// Opens the window that sets the worksheet's pages and its look.
    WorksheetFormat,
    /// Writes the worksheet to a PDF file, chosen in a file dialog.
    ExportPdf,
    /// Writes the regions selected, or else the page in sight, to an SVG file likewise.
    ExportSvg,
    Undo,
    Redo,
    /// Cuts the regions selected, or what is selected in the one edited, to the clipboard.
    Cut,
    Copy,
    Paste,
    /// Puts copies of the regions selected beside them.
    Duplicate,
    /// Removes the regions selected.
    Delete,
    /// Selects all regions, or everything in the one edited.
    SelectAll,
    /// Moves everything from the insertion point's line on, or from the region edited or
    /// selected on, a line down.
    InsertSpace,
    /// Moves it a line up, as far as there is room.
    RemoveSpace,
    Quit,
    Settings,
    Shortcuts,
    /// Opens the window that lists the constants, functions, units and prefixes.
    BuiltIns,
    /// Puts the tour of MathGUI in place of the worksheet shown, as one without a file.
    Tour,
    /// Puts the guide to all features in its place likewise.
    Guide,
    /// Asks GitHub whether a newer version is out.
    CheckForUpdates,
    /// An About window; macOS uses the system's About panel instead.
    About,
    /// Shows the worksheet larger.
    ZoomIn,
    ZoomOut,
    /// The worksheet at 100 %.
    ActualSize,
    /// The worksheet at this zoom, in percent.
    Zoom(u16),
    /// Shows or hides the menu bar on Windows and Linux (a setting, off by default); while
    /// it is hidden, the toolbar's menu button holds its menus.
    ToggleMenuBar,
    /// Opens the toolbar's menu button's menu, while the menu bar is hidden (Windows and
    /// Linux).
    ShowMenu,
    /// Ends the editing of a region and selects it, takes away the selection or the insertion
    /// point, or closes the active window.
    Deselect,
    /// Switches the formula being edited between graphical mode and text mode (⌘E).
    ToggleTextMode,
    /// Edits the formula being edited graphically.
    EditGraphically,
    /// Edits the formula being edited as text.
    EditAsText,
    /// Shows or hides the palette of structures and symbols beside the worksheet.
    TogglePalette,
    /// Shows or hides the grid on the page.
    ToggleGrid,
    /// Puts an empty plot on the page, to edit its first formula.
    InsertPlot,
    /// Puts a picture file on the page, chosen in a file dialog.
    InsertPicture,
    /// Begins a new page at the insertion point's line, or that of the region edited or
    /// selected.
    InsertPageBreak,
    /// Takes away the page break before the page of the insertion point, or of the region
    /// edited or selected.
    RemovePageBreak,
    /// Edits the header or the footer of the pages.
    EditHeader(Edge),
    /// Puts a field that fills itself in into the header or footer edited, or where it
    /// usually goes.
    InsertField(Field),
    /// Shows the results of the formula edited, or of those selected, with a decimal place
    /// less.
    FewerDecimals,
    MoreDecimals,
    /// Rounds them as the worksheet's format says again.
    ResetDecimals,
    /// Writes those results with powers of ten as this says, or as the worksheet's format does.
    PowersOfTen(Option<Powers>),
    /// Puts the formula edited, or those selected, on a background of this color that makes them
    /// stand out, or takes it away.
    Highlight(Option<Highlight>),
    /// Aligns or distributes the regions selected.
    Arrange(Arrangement),
    /// Switches how the plot edited, or those selected, are drawn.
    TogglePlot(PlotOption),
}

/// A choice about how a plot is drawn, on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PlotOption {
    /// A logarithmic x axis, and y axis.
    LogX,
    LogY,
    /// One scale for both axes, so that angles and circles are true.
    Equal,
    /// Axes that cross at 0, not at the plot's edge.
    Origin,
    /// The grid behind the curves.
    Grid,
}

impl PlotOption {
    /// All, in their order above.
    pub const ALL: [PlotOption; 5] = [
        PlotOption::LogX,
        PlotOption::LogY,
        PlotOption::Equal,
        PlotOption::Origin,
        PlotOption::Grid,
    ];
}

impl Action {
    /// The name in menus and the shortcut overview.
    pub fn label(self) -> &'static str {
        match self {
            Action::New => "New",
            Action::Open => "Open…",
            Action::OpenRecent(_) => "Open Recent",
            Action::ClearRecent => "Clear Menu",
            Action::Import => "Import…",
            Action::Save => "Save",
            Action::SaveAs => "Save As…",
            Action::WorksheetFormat => "Worksheet Format…",
            Action::ExportPdf => "Export as PDF…",
            Action::ExportSvg => "Export as SVG…",
            Action::Undo => "Undo",
            Action::Redo => "Redo",
            Action::Cut => "Cut",
            Action::Copy => "Copy",
            Action::Paste => "Paste",
            Action::Duplicate => "Duplicate",
            Action::Delete => "Delete",
            Action::SelectAll => "Select All",
            Action::InsertSpace => "Insert Space",
            Action::RemoveSpace => "Remove Space",
            Action::Quit => "Quit",
            Action::Settings => "Settings…",
            Action::Shortcuts => "Keyboard Shortcuts",
            Action::BuiltIns => "Constants, Functions, and Units",
            Action::Tour => "Interactive Tour",
            Action::Guide => "Feature Guide",
            Action::CheckForUpdates => "Check for Updates…",
            Action::About => "About MathGUI",
            Action::ZoomIn => "Zoom In",
            Action::ZoomOut => "Zoom Out",
            Action::ActualSize => "Actual Size",
            Action::Zoom(_) => "Zoom",
            Action::ToggleMenuBar => "Show Menu Bar",
            Action::ShowMenu => "Show Menu",
            Action::Deselect => "Deselect",
            Action::ToggleTextMode => "Switch Formula Mode",
            Action::EditGraphically => "Edit Graphically",
            Action::EditAsText => "Edit as Text",
            Action::TogglePalette => "Show Palette",
            Action::ToggleGrid => "Show Grid",
            Action::InsertPlot => "Plot",
            Action::InsertPicture => "Picture…",
            Action::InsertPageBreak => "Page Break",
            Action::RemovePageBreak => "Remove Page Break",
            Action::EditHeader(Edge::Header) => "Header",
            Action::EditHeader(Edge::Footer) => "Footer",
            Action::InsertField(field) => match field {
                Field::Page => "Page Number",
                Field::Pages => "Number of Pages",
                Field::Title => "Title",
                Field::Date => "Date",
            },
            Action::FewerDecimals => "Fewer Decimals",
            Action::MoreDecimals => "More Decimals",
            Action::ResetDecimals => "Reset Decimals",
            Action::Highlight(None) => "None",
            Action::Highlight(Some(color)) => color.label(),
            Action::PowersOfTen(None) => "As in the Worksheet",
            Action::PowersOfTen(Some(powers)) => powers.label(),
            Action::Arrange(how) => match how {
                Arrangement::Left => "Align Left",
                Arrangement::Center => "Align Center",
                Arrangement::Right => "Align Right",
                Arrangement::Baselines => "Align Baselines",
                Arrangement::Top => "Align Top",
                Arrangement::Middle => "Align Middle",
                Arrangement::Bottom => "Align Bottom",
                Arrangement::Horizontally => "Distribute Horizontally",
                Arrangement::Vertically => "Distribute Vertically",
            },
            Action::TogglePlot(option) => match option {
                PlotOption::LogX => "Logarithmic x Axis",
                PlotOption::LogY => "Logarithmic y Axis",
                PlotOption::Equal => "Same Scale on Both Axes",
                PlotOption::Origin => "Axes Cross at Origin",
                PlotOption::Grid => "Grid Lines",
            },
        }
    }

    /// Whether menus show the action with a checkmark when it is on: a toggle, or one of
    /// the modes, checked while it is the one in use.
    pub fn checkable(self) -> bool {
        matches!(
            self,
            Action::ToggleMenuBar
                | Action::EditGraphically
                | Action::EditAsText
                | Action::TogglePalette
                | Action::ToggleGrid
                | Action::PowersOfTen(_)
                | Action::Highlight(_)
                | Action::TogglePlot(_)
        )
    }

    /// Whether the action exists on `platform`: the menu bar can't be hidden on macOS,
    /// where it is the system's, at the screen's top.
    pub fn available(self, platform: Platform) -> bool {
        platform != Platform::Mac || !matches!(self, Action::ToggleMenuBar | Action::ShowMenu)
    }
}

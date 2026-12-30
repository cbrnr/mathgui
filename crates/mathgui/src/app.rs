//! The window: the worksheet, the menus and toolbar around it, and the windows over it;
//! the file the worksheet is kept in.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use eframe::egui::{self, Event, Ui};
use eframe::egui_wgpu::{WgpuSetup, wgpu::Backends};
use mathgui_core::look::Powers;
use mathgui_core::mcdx;
use mathgui_core::worksheet::{Highlight, Worksheet};

use crate::action::{Action, PlotOption};
use crate::app_mode::AppMode;
use crate::document::{self, ExportFormat, FileDialogs, SystemDialogs};
use crate::keymap::{Keymap, Platform};
use crate::native_menu::NativeMenu;
use crate::opened::Inbox;
use crate::recent::RecentFiles;
use crate::recovery::{self, Found, Recovery};
use crate::settings::{Settings, Theme};
use crate::ui::Overlay;
use crate::ui::built_ins::{BuiltIns, Chosen, built_ins_window};
use crate::ui::dialogs::{
    Answer, Offer, Restore, notice, restore_question, unsaved_question, update_offer,
};
use crate::ui::focus::Windows;
use crate::ui::fonts::apply_fonts;
use crate::ui::format::format_window;
use crate::ui::menus::{MenuState, about_window, context_popup, egui_menu_bar, shortcuts_window};
use crate::ui::palette;
use crate::ui::settings::settings_window;
use crate::ui::sheet::export::Subject;
use crate::ui::sheet::{Sheet, ZOOMS};
use crate::ui::theme;
use crate::ui::title_bar::{self, TitleBar};
use crate::ui::toolbar::{self, MenuButton};
use crate::update::{self, Check, Release, Source, UpdateState};
use crate::window_chrome::Chrome;

const APP_NAME: &str = "MathGUI";

/// What the system knows it by, and the directory its settings are kept in.
const APP_ID: &str = "mathgui";

/// The smallest the window gets, in points.
const MIN_WINDOW_SIZE: [f32; 2] = [640.0, 480.0];

/// The app's icon, for the window: the title bar's and the taskbar's on Windows and X11.
/// Wayland takes it from the desktop entry; macOS gets [`window_icon`]'s.
pub fn icon() -> egui::IconData {
    embedded_icon(include_bytes!("../assets/png/mathgui-256.png"))
}

/// An icon of the app's own; empty, which shows none, if its file were broken (a test checks
/// that it isn't).
fn embedded_icon(png: &[u8]) -> egui::IconData {
    eframe::icon_data::from_png_bytes(png).unwrap_or_default()
}

/// The icon eframe gives the window, and on macOS the Dock while MathGUI runs. In an app
/// bundle that is none, so that the bundle's own stays, which adapts to light, dark, tinted
/// and clear mode. A bare binary gets one with the margins the Dock expects.
#[cfg(target_os = "macos")]
fn window_icon() -> egui::IconData {
    let bundle = objc2_foundation::NSBundle::mainBundle();
    if bundle.bundleIdentifier().is_some() {
        return egui::IconData::default();
    }
    embedded_icon(include_bytes!("../assets/png/mathgui-macos-256.png"))
}

#[cfg(not(target_os = "macos"))]
fn window_icon() -> egui::IconData {
    icon()
}

/// How the window shows its menus, and the settings it starts with.
#[derive(Clone, Debug)]
pub struct Options {
    pub menus: Menus,
    pub settings: Settings,
    /// Whether text is in the system's interface font where MathGUI has one (macOS,
    /// Windows; see [`crate::ui::fonts`]); off for egui's fonts, which lay text out the
    /// same on every platform.
    pub system_font: bool,
}

/// Where the menu bar comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menus {
    /// The system's, handed over with [`App::set_native_menu`] (macOS, Windows).
    Native,
    /// Drawn by egui in the window, as on `Platform` (Linux).
    Egui(Platform),
}

impl Default for Options {
    /// Native menus where the platform has them; default settings; the system's font.
    fn default() -> Self {
        let platform = Platform::current();
        Options {
            menus: if platform.native_menu() {
                Menus::Native
            } else {
                Menus::Egui(platform)
            },
            settings: Settings::default(),
            system_font: true,
        }
    }
}

/// Where the storage keeps that the tour was shown, so only the first start shows it.
const TOUR_SHOWN_KEY: &str = "mathgui.tour_shown";

/// What waits for the question whether to save the changes first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pending {
    /// An empty worksheet in place of this one.
    New,
    /// The worksheet in this file, or a new one read from this `.mcdx` file, in place of
    /// this one.
    Open(PathBuf),
    /// The tour of MathGUI in place of this one.
    Tour,
    /// The guide to all it can do in place of this one.
    Guide,
    /// Closing the window, which quits.
    Close,
}

/// What is to be exported.
enum Export {
    Pdf,
    Svg(Subject),
}

impl Export {
    fn format(&self) -> ExportFormat {
        match self {
            Export::Pdf => ExportFormat::Pdf,
            Export::Svg(_) => ExportFormat::Svg,
        }
    }
}

/// The checks for a newer version.
struct Updates {
    source: Source,
    state: UpdateState,
    /// The check under way, and whether it was asked for from the menu, which reports every
    /// answer.
    check: Option<(Check, bool)>,
    /// The newer release to offer, and whether it was asked for.
    offer: Option<(Release, bool)>,
}

pub struct App {
    sheet: Sheet,
    /// The worksheet's file, once it was opened or saved.
    path: Option<PathBuf>,
    /// The worksheet as it was last opened or saved, to tell whether it changed since.
    saved: Worksheet,
    /// The files last opened or saved, in this run or earlier ones.
    recent: RecentFiles,
    dialogs: Box<dyn FileDialogs>,
    /// Keeps a copy of unsaved changes, once told where.
    recovery: Option<Recovery>,
    /// The copies earlier runs left behind that are still to be asked about.
    left_behind: Vec<Found>,
    /// Where to write what once the results are computed.
    exporting: Option<(PathBuf, Export)>,
    /// The worksheet imported, its regions shown where the file has them until the results
    /// are computed, which their sizes are measured with to place them.
    importing: Option<Worksheet>,
    /// What waits for the answer to whether the changes should be saved first.
    question: Option<Pending>,
    /// Files the system hands over (Finder on macOS), once
    /// [`receive_opened`](Self::receive_opened) says where they arrive.
    opened: Option<Arc<Inbox>>,
    /// A message shown until it is dismissed.
    notice: Option<String>,
    /// The checks for a newer version, once told where to ask.
    updates: Option<Updates>,
    /// Whether the tour was shown, in this run or an earlier one.
    tour_shown: bool,
    /// Whether the window may close, unsaved changes or not.
    closing: bool,
    /// The window's title as last set.
    title: String,
    keymap: Keymap,
    options: Options,
    native_menu: Option<NativeMenu>,
    /// The window's title bar, unified with the header bar egui draws (macOS).
    chrome: Option<Chrome>,
    /// Where the toolbar's menu button was last drawn, for the system's menu to open below
    /// it (Windows).
    menu_button: Option<egui::Rect>,
    shortcuts_open: bool,
    built_ins: BuiltIns,
    about_open: bool,
    settings_open: bool,
    format_open: bool,
    /// The window that has the keyboard, and the focus each window had.
    windows: Windows,
    /// The system's app mode where winit can't tell it (Windows, Linux), which System
    /// follows where it is known (see [`AppMode`]).
    app_mode: AppMode,
    /// The theme setting, the system's theme and the app mode it was last applied for.
    theme_applied: Option<(Theme, Option<egui::Theme>, Option<bool>)>,
    /// The accent color the looks were last made with (see [`theme::apply`]); `None` as
    /// the app starts, so the first frame makes them.
    accent_applied: Option<Option<egui::Color32>>,
    /// Whether the window had focus in the last frame: gaining it reads the accent color
    /// again (see [`AppMode::refresh_accent`]).
    focused: bool,
}

impl App {
    pub fn new(ctx: &egui::Context, options: Options) -> Self {
        // ⌘+ and ⌘− zoom the worksheet, not the interface. The title bar's theme is ours:
        // egui sets it only when its theme changes, not again when the system's does (see
        // `apply_theme`). A press held any time still clicks when released over the
        // widget, as native buttons do.
        ctx.options_mut(|o| {
            o.zoom_with_keyboard = false;
            o.sync_window_theme = false;
            o.input_options.max_click_duration = f64::INFINITY;
        });
        apply_fonts(ctx, options.system_font);
        let empty = empty_worksheet(&options.settings);
        let mut sheet = Sheet::new(ctx);
        sheet.set_worksheet(empty.clone());
        App {
            sheet,
            path: None,
            saved: empty,
            recent: RecentFiles::default(),
            dialogs: Box::new(SystemDialogs),
            recovery: None,
            left_behind: Vec::new(),
            exporting: None,
            importing: None,
            question: None,
            opened: None,
            notice: None,
            updates: None,
            tour_shown: false,
            closing: false,
            title: String::new(),
            keymap: Keymap::new(Platform::current()),
            options,
            native_menu: None,
            chrome: None,
            menu_button: None,
            shortcuts_open: false,
            built_ins: BuiltIns::default(),
            about_open: false,
            settings_open: false,
            format_open: false,
            windows: Windows::default(),
            app_mode: AppMode::new(),
            theme_applied: None,
            accent_applied: None,
            focused: false,
        }
    }

    /// Takes over the native menu bar, already installed: its items act from now on, and
    /// its shortcuts no longer reach egui. Without one, [`Menus::Native`] draws the menu bar
    /// with egui.
    pub fn set_native_menu(&mut self, mut menu: NativeMenu) {
        // Before the first frame, while the window is still hidden.
        menu.show_bar(!self.menu_bar_hidden());
        self.native_menu = Some(menu);
    }

    /// Takes over the window's title bar, made transparent over the window's content: egui
    /// draws the header bar there from now on.
    pub fn set_chrome(&mut self, chrome: Chrome) {
        self.chrome = Some(chrome);
    }

    /// Whether the native menu bar takes its shortcuts before egui sees them.
    fn menu_takes_keys(&self) -> bool {
        self.native_menu.is_some() && self.keymap.platform().menu_takes_shortcuts()
    }

    /// The platform whose menu bar egui draws, if egui draws one.
    fn egui_menus(&self) -> Option<Platform> {
        match self.options.menus {
            Menus::Egui(platform) => Some(platform),
            Menus::Native if self.native_menu.is_some() => None,
            Menus::Native => Some(self.keymap.platform()),
        }
    }

    /// Opens the toolbar's menu button's menu: the system's below the button (Windows), or
    /// egui's, which closes if it is open.
    fn show_menu(&mut self, ctx: &egui::Context) {
        match (&self.native_menu, self.menu_button) {
            (Some(menu), Some(button)) if self.egui_menus().is_none() => {
                // egui's points are the window's logical pixels at a zoom factor of 1.
                menu.popup(button.left_bottom() * ctx.zoom_factor());
            }
            _ => {
                egui::Popup::toggle_id(ctx, toolbar::menu_id());
                ctx.request_repaint();
            }
        }
    }

    /// Whether the menu bar is hidden, its menus under the toolbar's menu button instead
    /// (Windows and Linux, unless Show Menu Bar is on).
    pub fn menu_bar_hidden(&self) -> bool {
        let platform = self.egui_menus().unwrap_or(self.keymap.platform());
        platform != Platform::Mac && !self.options.settings.menu_bar
    }

    pub fn sheet(&self) -> &Sheet {
        &self.sheet
    }

    /// Asks `dialogs` for files to open and places to save to, instead of the system.
    pub fn set_dialogs(&mut self, dialogs: Box<dyn FileDialogs>) {
        self.dialogs = dialogs;
    }

    /// The worksheet's file, once opened or saved.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether the worksheet changed since it was last opened or saved.
    pub fn modified(&self) -> bool {
        self.sheet.worksheet() != &self.saved
    }

    /// What waits for the answer to whether to save the changes first, while it is asked.
    pub fn question(&self) -> Option<&Pending> {
        self.question.as_ref()
    }

    /// The message shown, until it is dismissed.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// The worksheet's name and whether it changed, as titles show it: `*name` on Linux and
    /// Windows. On macOS the window's close button shows that, with a dot in it.
    pub fn document_title(&self) -> String {
        let name = document::name(self.path.as_deref());
        match (self.modified(), self.keymap.platform()) {
            (false, _) | (true, Platform::Mac) => name,
            (true, _) => format!("*{name}"),
        }
    }

    /// What the worksheet's headers and footers, and its PDF file, call it: its file's name
    /// without the extension.
    fn worksheet_title(&self) -> String {
        let name = document::name(self.path.as_deref());
        let title = Path::new(&name).with_extension("");
        title.to_string_lossy().into_owned()
    }

    /// Opens the worksheet in the file at `path`, or tells why it can't. Changes to the one
    /// shown are lost: ask first ([`Pending::Open`]). A `.mcdx` file is imported.
    pub fn open(&mut self, path: &Path) {
        if document::is_mcdx(path) {
            return self.import(path);
        }
        match document::read(path) {
            Ok(worksheet) => {
                self.saved = worksheet.clone();
                self.sheet.set_worksheet(worksheet);
                self.path = Some(path.to_owned());
                self.recent.add(path);
            }
            Err(error) => {
                self.notice = Some(format!("{error:#}"));
                // A file that is gone can't be opened again; one that can't be read now may be.
                if matches!(path.try_exists(), Ok(false)) {
                    self.recent.remove(path);
                }
            }
        }
    }

    /// Puts what the `.mcdx` file at `path` holds in place of the worksheet shown, as a
    /// new worksheet without a file, and tells what wasn't imported. Changes to the one
    /// shown are lost: ask first ([`Pending::Open`]).
    fn import(&mut self, path: &Path) {
        let mut import = match document::read_mcdx(path) {
            Ok(import) => import,
            Err(error) => {
                self.notice = Some(format!("{error:#}"));
                return;
            }
        };
        import.worksheet.look = self.options.settings.format.look;
        self.saved = empty_worksheet(&self.options.settings);
        self.sheet.set_worksheet(import.worksheet.clone());
        self.path = None;
        if let Some(skipped) = import.summary() {
            let name = document::name(Some(path));
            self.notice = Some(format!("Not all of {name} was imported:\n{skipped}"));
        }
        self.importing = Some(import.worksheet);
    }

    /// Places the regions of an import, once the results are computed; the worker wakes
    /// the window when they are.
    fn finish_import(&mut self) {
        if !self.sheet.calculated() {
            return;
        }
        let Some(mut worksheet) = self.importing.take() else {
            return;
        };
        // Not if it was changed, or another worksheet shown, in the meantime.
        if self.sheet.worksheet() == &worksheet {
            mcdx::place(&mut worksheet, &self.sheet.measure());
            self.sheet.set_worksheet(worksheet);
        }
    }

    /// Shows what the window starts with: the worksheet in the file at `path`, or without
    /// one the tour, if `storage` tells it was never shown. Without a storage to keep that
    /// it was, the page is empty. A file the system handed over already takes the tour's
    /// place. The Open Recent menu gets the files `storage` keeps.
    pub fn open_first(&mut self, path: Option<&Path>, storage: Option<&dyn eframe::Storage>) {
        self.tour_shown = storage.is_none_or(|s| s.get_string(TOUR_SHOWN_KEY).is_some());
        self.recent = RecentFiles::load(storage);
        match path {
            Some(path) => self.open(path),
            None if !self.tour_shown && !self.has_opened() => {
                self.open_included(document::tour());
                self.tour_shown = true;
            }
            None => {}
        }
    }

    /// Opens the files the system hands over through `inbox` (see [`crate::opened`]) from now
    /// on, as Open does.
    pub fn receive_opened(&mut self, ctx: &egui::Context, inbox: Arc<Inbox>) {
        inbox.wake(ctx);
        self.opened = Some(inbox);
    }

    /// Whether a file the system handed over waits to be opened.
    fn has_opened(&self) -> bool {
        self.opened.as_ref().is_some_and(|inbox| !inbox.is_empty())
    }

    /// Opens a file the system handed over (the first, if several, as the window shows one
    /// worksheet). While a question or notice is shown, it waits. The file already shown
    /// stays as it is, with its unsaved changes.
    fn take_opened(&mut self, ctx: &egui::Context) {
        if self.dialog_open() {
            return;
        }
        let path = self.opened.as_ref().map(|inbox| inbox.take());
        if let Some(path) = path.and_then(|paths| paths.into_iter().next()) {
            self.open_given(ctx, path);
        }
    }

    /// Opens the worksheet dropped on the window (the first, if several), and leaves other files
    /// dropped to the page. While a question or notice is shown, nothing happens.
    fn take_dropped(&mut self, ctx: &egui::Context) {
        let path = ctx.input_mut(|i| {
            let files = &mut i.raw.dropped_files;
            let path = files.iter().map(|file| file.path().to_owned());
            let path = path.into_iter().find(|path| document::is_worksheet(path));
            if path.is_some() {
                // Nothing goes on the page that the worksheet replaces.
                files.clear();
            }
            path
        });
        if let Some(path) = path
            && !self.dialog_open()
        {
            self.open_given(ctx, path);
        }
    }

    /// Opens the worksheet at `path`, unless it is the one shown.
    fn open_given(&mut self, ctx: &egui::Context, path: PathBuf) {
        let shown = self.path.as_deref();
        if !shown.is_some_and(|shown| document::is_same_file(shown, &path)) {
            self.after_saving(ctx, Pending::Open(path));
        }
    }

    /// Keeps a copy of unsaved changes in `directory` from now on, and asks about those an
    /// earlier run left there.
    pub fn recover_from(&mut self, directory: &Path) {
        self.recovery = Some(Recovery::new(directory));
        self.left_behind = recovery::left_behind(directory);
    }

    /// Asks `source` for newer versions from now on: at once, if the setting is on and the last
    /// check `storage` tells of was a day ago, and from the menu.
    pub fn update_from(
        &mut self,
        ctx: &egui::Context,
        source: Source,
        storage: Option<&dyn eframe::Storage>,
    ) {
        let state = UpdateState::load(storage);
        let due = self.options.settings.check_updates && state.due(jiff::Timestamp::now());
        self.updates = Some(Updates {
            source,
            state,
            check: None,
            offer: None,
        });
        if due {
            self.check_for_updates(ctx, false);
        }
    }

    /// Starts a check for a newer version, one at a time. One `asked` for from the menu
    /// reports every answer, one at startup only offers a newer version that wasn't skipped.
    fn check_for_updates(&mut self, ctx: &egui::Context, asked: bool) {
        let Some(updates) = &mut self.updates else {
            return;
        };
        match &mut updates.check {
            Some((_, reported)) => *reported |= asked,
            None => {
                let repaint = ctx.clone();
                let check = Check::start(&updates.source, move || repaint.request_repaint());
                updates.check = Some((check, asked));
            }
        }
    }

    /// Takes the answer of the check for a newer version, once it is there.
    fn finish_check(&mut self) {
        let Some(updates) = &mut self.updates else {
            return;
        };
        let Some((check, asked)) = &updates.check else {
            return;
        };
        let (Some(result), asked) = (check.poll(), *asked) else {
            return;
        };
        updates.check = None;
        if result.is_ok() {
            updates.state.last_check = Some(jiff::Timestamp::now());
        }
        match result {
            Ok(Some(release))
                if release.is_newer() && (asked || updates.state.offers(&release)) =>
            {
                updates.offer = Some((release, asked));
            }
            Ok(_) if asked => {
                self.notice = Some(format!(
                    "MathGUI {} is the latest version.",
                    update::current()
                ));
            }
            Err(error) if asked => {
                self.notice = Some(format!("Cannot check for updates: {error:#}"));
            }
            _ => {}
        }
    }

    /// Whether a check for a newer version is under way.
    pub fn checking_for_updates(&self) -> bool {
        self.updates.as_ref().is_some_and(|u| u.check.is_some())
    }

    /// The newer release offered now. One found at startup waits while something is edited,
    /// so that it doesn't take the keys typed there.
    pub fn update_offered(&self) -> Option<&Release> {
        let (release, asked) = self.updates.as_ref()?.offer.as_ref()?;
        (*asked || !self.edits()).then_some(release)
    }

    /// Offers the newer release, and acts on the answer.
    fn offer_update(&mut self, ctx: &egui::Context) {
        let Some(release) = self.update_offered().cloned() else {
            return;
        };
        let newer = release.version.to_string();
        let answer = update_offer(ctx, &newer, &update::current().to_string());
        let (Some(answer), Some(updates)) = (answer, &mut self.updates) else {
            return;
        };
        updates.offer = None;
        match answer {
            Offer::Download => ctx.open_url(egui::OpenUrl::new_tab(release.url())),
            Offer::Skip => updates.state.skipped = Some(release.version),
            Offer::Later => {}
        }
    }

    /// Whether a region, header or footer is edited.
    fn edits(&self) -> bool {
        self.sheet.editing().is_some() || self.sheet.header_edited().is_some()
    }

    /// Has the copy of unsaved changes follow the worksheet.
    fn keep_copy(&mut self, ctx: &egui::Context) {
        let modified = self.modified();
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        let time = ctx.input(|i| i.time);
        let worksheet = self.sheet.worksheet();
        if let Some(wait) = recovery.follow(self.path.as_deref(), worksheet, modified, time) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }
    }

    /// Asks whether to restore the latest changes left behind, and does.
    fn ask_to_restore(&mut self, ctx: &egui::Context) {
        let Some(found) = self.left_behind.first() else {
            return;
        };
        let name = document::name(found.path.as_deref());
        let time = jiff::ZonedDateTime::try_from(found.time).unwrap_or_default();
        let mut about = format!(
            "MathGUI ended before they were saved. They are from {}.",
            time.strftime("%Y-%m-%d at %H:%M")
        );
        if found.is_older_than_file() {
            about.push_str(" The file was saved again after that.");
        }
        match restore_question(ctx, &name, &about) {
            None => {}
            Some(Restore::Restore) => {
                let found = self.left_behind.remove(0);
                // The next start asks about the others.
                self.left_behind.clear();
                self.restore(found);
            }
            Some(Restore::Later) => self.left_behind.clear(),
            Some(Restore::Discard) => self.left_behind.remove(0).discard(),
        }
    }

    /// Shows the worksheet of `found`, with its changes unsaved.
    fn restore(&mut self, found: Found) {
        let saved = found.path.as_ref().and_then(|p| document::read(p).ok());
        self.saved = saved.unwrap_or_else(|| empty_worksheet(&self.options.settings));
        self.sheet.set_worksheet(found.worksheet.clone());
        self.path.clone_from(&found.path);
        if let Some(path) = &self.path {
            self.recent.add(path);
        }
        if let Some(recovery) = &mut self.recovery {
            recovery.take_over(found);
        }
    }

    /// Opens a worksheet that is part of MathGUI, the tour or the guide, as one without a file,
    /// so saving asks where to. Changes to the one shown are lost: ask first
    /// ([`Pending::Tour`], [`Pending::Guide`]).
    fn open_included(&mut self, worksheet: Result<Worksheet>) {
        match worksheet {
            Ok(worksheet) => {
                self.saved = worksheet.clone();
                self.sheet.set_worksheet(worksheet);
                self.path = None;
            }
            Err(error) => self.notice = Some(format!("{error:#}")),
        }
    }

    /// Saves the worksheet to its file, or where the save dialog says if it has none yet.
    /// Whether it was saved.
    fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(path) => self.save_to(path),
            None => self.save_as(),
        }
    }

    /// Saves the worksheet where the save dialog says. Whether it was saved.
    fn save_as(&mut self) -> bool {
        let name = match &self.path {
            Some(path) => document::name(Some(path)),
            None => format!("Untitled.{}", document::EXTENSION),
        };
        match self.dialogs.save(&name) {
            Some(path) => self.save_to(document::with_extension(path, document::EXTENSION)),
            None => false,
        }
    }

    fn save_to(&mut self, path: PathBuf) -> bool {
        let worksheet = self.sheet.worksheet().clone();
        match document::write(&path, &worksheet) {
            Ok(()) => {
                self.saved = worksheet;
                self.recent.add(&path);
                self.path = Some(path);
                true
            }
            Err(error) => {
                self.notice = Some(format!("{error:#}"));
                false
            }
        }
    }

    /// Exports the worksheet as a PDF file where the dialog says, once the results of its
    /// formulas are computed.
    fn export_pdf(&mut self) {
        self.export("", Export::Pdf);
    }

    /// Exports the regions selected, or else the page in sight, as an SVG file likewise.
    fn export_svg(&mut self) {
        let subject = self.sheet.svg_subject();
        // The name says that it is one page of several.
        let suffix = match subject {
            Subject::Page(page) if self.sheet.used_pages() > 1 => format!("-page-{}", page + 1),
            _ => String::new(),
        };
        self.export(&suffix, Export::Svg(subject));
    }

    /// Asks where to write `export`, the worksheet's name with `suffix` suggested.
    fn export(&mut self, suffix: &str, export: Export) {
        let format = export.format();
        let name = document::name(self.path.as_deref());
        let name = Path::new(&name).with_extension("");
        let name = format!("{}{suffix}.{}", name.display(), format.extension());
        self.exporting = self
            .dialogs
            .export(&name, format)
            .map(|path| (document::with_extension(path, format.extension()), export));
    }

    /// Writes the file asked for, if the results are computed; the worker wakes the window when
    /// they are.
    fn finish_export(&mut self) {
        if !self.sheet.calculated() {
            return;
        }
        let Some((path, export)) = self.exporting.take() else {
            return;
        };
        let title = self.worksheet_title();
        let data = match &export {
            Export::Pdf => self.sheet.pdf(&title),
            Export::Svg(subject) => self
                .sheet
                .svg(&title, subject)
                .map(String::into_bytes)
                .ok_or_else(|| "the regions selected are gone".to_owned()),
        };
        let written = data
            .map_err(|reason| anyhow::anyhow!("cannot export the worksheet: {reason}"))
            .and_then(|data| document::write_data(&path, &data));
        let cut_off = match &export {
            Export::Pdf => self.sheet.off_page(None),
            Export::Svg(Subject::Page(page)) => self.sheet.off_page(Some(*page)),
            Export::Svg(Subject::Regions(_)) => 0,
        };
        let file = export.format().label();
        self.notice = match (written, cut_off) {
            (Err(error), _) => Some(format!("{error:#}")),
            (Ok(()), 0) => return,
            (Ok(()), 1) => Some(format!(
                "1 region reaches off the page and is cut off in the {file}."
            )),
            (Ok(()), n) => Some(format!(
                "{n} regions reach off the page and are cut off in the {file}."
            )),
        };
    }

    /// Does `pending`, once the changes are saved or the user lets them go: asks first if
    /// there are any.
    pub fn after_saving(&mut self, ctx: &egui::Context, pending: Pending) {
        if self.modified() {
            self.question = Some(pending);
        } else {
            self.carry_out(ctx, pending);
        }
    }

    fn carry_out(&mut self, ctx: &egui::Context, pending: Pending) {
        // What was to be exported goes.
        self.exporting = None;
        match pending {
            Pending::New => {
                self.show_empty();
            }
            Pending::Open(path) => self.open(&path),
            Pending::Tour => {
                self.open_included(document::tour());
                self.tour_shown = true;
            }
            Pending::Guide => self.open_included(document::guide()),
            Pending::Close => {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Puts an empty worksheet in place of the one shown.
    fn show_empty(&mut self) {
        self.saved = empty_worksheet(&self.options.settings);
        self.sheet.set_worksheet(self.saved.clone());
        self.path = None;
    }

    /// Acts on the answer to whether to save the changes before what waits.
    fn answer(&mut self, ctx: &egui::Context, answer: Answer) {
        let Some(pending) = self.question.take() else {
            return;
        };
        match answer {
            Answer::Save if self.save() => self.carry_out(ctx, pending),
            Answer::Save | Answer::Cancel => {}
            Answer::DontSave => self.carry_out(ctx, pending),
        }
    }

    /// Sets the window's title to the worksheet's, when it changed, and on macOS its close
    /// button's dot.
    fn update_title(&mut self, ctx: &egui::Context) {
        if let Some(chrome) = &self.chrome {
            chrome.follow_edited(self.modified());
        }
        let title = format!("{} — {APP_NAME}", self.document_title());
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    pub fn shortcuts_open(&self) -> bool {
        self.shortcuts_open
    }

    pub fn format_open(&self) -> bool {
        self.format_open
    }

    pub fn settings_open(&self) -> bool {
        self.settings_open
    }

    pub fn about_open(&self) -> bool {
        self.about_open
    }

    pub fn settings(&self) -> &Settings {
        &self.options.settings
    }

    /// Changes the settings; the theme applies from the next frame. A new worksheet still
    /// empty takes their format for new ones.
    pub fn set_settings(&mut self, settings: Settings) {
        let changed = settings.format != self.options.settings.format;
        let new = self.sheet.worksheet() == &empty_worksheet(&self.options.settings);
        self.options.settings = settings;
        if changed && new && self.path.is_none() {
            self.show_empty();
        }
    }

    /// Has System follow `mode` (the system's app mode, read on Windows and Linux) instead
    /// of the system's theme as winit reports it, wherever the mode is known, and the
    /// selection the system's accent color.
    pub fn follow_app_mode(&mut self, mode: AppMode) {
        mode.refresh_accent();
        self.app_mode = mode;
    }

    /// Applies the theme before the first frame. Call it once the app mode is known and the
    /// native menu attached.
    pub fn start(&mut self, ctx: &egui::Context) {
        self.apply_theme(ctx);
    }

    /// Applies the theme setting to egui, the title bar and the native menus, when it, the
    /// system's theme or the app mode changed. Again on a change of the system's: Windows
    /// puts the title bar back to the system's mode then, whatever the window was set to.
    /// Following an app mode, System is applied as Light or Dark. On macOS with the native
    /// menus the system's appearance comes from AppKit instead, and is applied to egui
    /// only: the window and the menus follow the system themselves. The light and dark
    /// looks are made again when the accent color changed.
    fn apply_theme(&mut self, ctx: &egui::Context) {
        let accent = self.app_mode.accent();
        if self.accent_applied != Some(accent) {
            self.accent_applied = Some(accent);
            theme::apply(ctx, accent);
        }
        let theme = self.options.settings.theme;
        let appkit = cfg!(target_os = "macos") && self.native_menu.is_some();
        let app_dark = if appkit {
            appkit_dark(theme)
        } else {
            self.app_mode.dark()
        };
        let now = (theme, ctx.system_theme(), app_dark);
        if self.theme_applied == Some(now) {
            return;
        }
        self.theme_applied = Some(now);
        let shown = match (theme, app_dark) {
            (Theme::System, Some(true)) => Theme::Dark,
            (Theme::System, Some(false)) => Theme::Light,
            (theme, _) => theme,
        };
        let window = if appkit { theme } else { shown };
        ctx.set_theme(shown.preference());
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(window.window()));
        if let Some(menu) = &self.native_menu {
            menu.set_theme(window);
        }
        // Back to System from a forced theme, AppKit tells the system's appearance now
        // that the menus no longer force one on the application.
        if appkit
            && theme == Theme::System
            && app_dark.is_none()
            && let Some(dark) = appkit_dark(theme)
        {
            let shown = if dark { Theme::Dark } else { Theme::Light };
            ctx.set_theme(shown.preference());
            self.theme_applied = Some((theme, ctx.system_theme(), Some(dark)));
        }
    }

    fn menu_state(&self) -> AppMenuState {
        AppMenuState {
            overlay: self.windows.active().is_some(),
            active: self.sheet.active(),
            selected: self.sheet.selected().len(),
            editing: self.edits(),
            space: self.sheet.can_space(),
            broken: self.sheet.can_remove_page_break(),
            undo: self.sheet.can_undo(),
            redo: self.sheet.can_redo(),
            zoom: self.sheet.zoom(),
            recent: self.recent.labels(),
            text_mode: self.sheet.text_mode(),
            palette: self.options.settings.palette,
            grid: self.options.settings.grid,
            menu_bar: self.options.settings.menu_bar,
            menu_button: self.menu_button.is_some(),
            decimals: [false, true].map(|more| self.sheet.can_step_decimals(more)),
            rounded: self.sheet.can_reset_decimals(),
            powers: self.sheet.powers_chosen(),
            highlights: self.sheet.highlights_chosen(),
            plot: PlotOption::ALL.map(|option| self.sheet.plot_option(option)),
        }
    }

    /// The windows over the worksheet that are open.
    fn open_overlays(&self) -> Vec<Overlay> {
        Overlay::ALL
            .into_iter()
            .filter(|&overlay| match overlay {
                Overlay::Settings => self.settings_open,
                Overlay::Format => self.format_open,
                Overlay::Shortcuts => self.shortcuts_open,
                Overlay::BuiltIns => self.built_ins.open,
                Overlay::About => self.about_open,
            })
            .collect()
    }

    /// Brings `overlay`'s window in front and makes it the active one, as choosing an open
    /// window again does.
    fn bring_to_front(&mut self, ctx: &egui::Context, overlay: Overlay) {
        overlay.bring_to_front(ctx);
        self.windows.activate(Some(overlay));
    }

    /// The window that has the keyboard: one over the worksheet, or the main window
    /// (`None`).
    pub fn active_window(&self) -> Option<Overlay> {
        self.windows.active()
    }

    fn overlay_open(&mut self, overlay: Overlay) -> &mut bool {
        match overlay {
            Overlay::Settings => &mut self.settings_open,
            Overlay::Format => &mut self.format_open,
            Overlay::Shortcuts => &mut self.shortcuts_open,
            Overlay::BuiltIns => &mut self.built_ins.open,
            Overlay::About => &mut self.about_open,
        }
    }

    /// One frame: handles menus and keys, and draws the window.
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // Before any control is shown, so the focus moves before they read it.
        let open = self.open_overlays();
        self.windows.begin_frame(&ctx, &open);
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(false);
        if focused && !self.focused {
            self.app_mode.refresh_accent();
        }
        self.focused = focused;
        self.apply_theme(&ctx);
        // The window's close button, or the system quitting: unsaved changes are asked about
        // first.
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing && self.modified() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.question = Some(Pending::Close);
        }
        self.finish_check();
        self.take_opened(&ctx);
        self.take_dropped(&ctx);
        self.update_title(&ctx);

        let mut actions = self
            .native_menu
            .as_ref()
            .map(NativeMenu::poll)
            .unwrap_or_default();
        actions.extend(self.key_actions(&ctx));
        // AppKit's points are egui's at a zoom factor of 1.
        let insets = self.chrome.as_ref().map(|chrome| {
            chrome.follow_full_screen();
            chrome.follow_live_resize();
            chrome.insets().scaled(1.0 / ctx.zoom_factor())
        });
        if let (Some(chrome), Some(insets)) = (&self.chrome, insets)
            && title_bar::drag_strip(ui, insets.top)
        {
            chrome.double_click();
        }
        if let Some(platform) = self.egui_menus()
            && !self.menu_bar_hidden()
        {
            let state = self.menu_state();
            egui::Panel::top("menu bar").show(ui, |ui| {
                actions.extend(egui_menu_bar(ui, platform, &state));
            });
        }
        let state = self.menu_state();
        let platform = self.keymap.platform();
        match insets {
            // macOS: the toolbar unified with the title bar.
            Some(insets) => {
                let title = self.document_title();
                let bar = TitleBar {
                    height: insets.top,
                    left: insets.left,
                    title: &title,
                };
                actions.extend(title_bar::show(ui, bar, &state, platform));
                self.menu_button = None;
            }
            // Elsewhere a bar of its own under the menu bar, across the window.
            None => {
                let menu = self.menu_bar_hidden().then(|| match self.egui_menus() {
                    Some(platform) => MenuButton::Egui(platform),
                    None => MenuButton::Native,
                });
                let (action, menu_button) = toolbar::panel(ui, menu, &state, platform);
                actions.extend(action);
                self.menu_button = menu_button;
            }
        }
        for action in actions {
            self.perform(&ctx, action);
        }
        shortcuts_window(&ctx, &mut self.shortcuts_open, platform);
        let target = (self.sheet.palette_target(), self.sheet.can_define());
        let math = &self.sheet.fonts().math;
        if let Some(chosen) = built_ins_window(&ctx, &mut self.built_ins, math, target) {
            // The keyboard goes back to the worksheet, to type on.
            self.windows.activate(None);
            match chosen {
                Chosen::Insert {
                    keys,
                    text,
                    back,
                    structure,
                } => {
                    let insert = palette::Insert {
                        keys: &keys,
                        text: &text,
                        back,
                        structure,
                    };
                    self.sheet.palette(&ctx, insert);
                }
                Chosen::Define(constant) => self.sheet.define(&ctx, constant),
            }
        }
        about_window(&ctx, &mut self.about_open);
        let mut settings = self.options.settings.clone();
        if settings_window(&ctx, &mut self.settings_open, &mut settings) {
            self.set_settings(settings);
            self.apply_theme(&ctx);
        }
        let mut format = self.sheet.worksheet().format();
        if format_window(&ctx, &mut self.format_open, &mut format) {
            self.sheet.set_format(format);
        }
        if !self.left_behind.is_empty() {
            self.ask_to_restore(&ctx);
        } else if self.question.is_some() {
            let name = document::name(self.path.as_deref());
            if let Some(answer) = unsaved_question(&ctx, &name) {
                self.answer(&ctx, answer);
            }
        } else if let Some(message) = &self.notice {
            if notice(&ctx, message) {
                self.notice = None;
            }
        } else {
            self.offer_update(&ctx);
        }
        if self.native_menu.is_some() {
            let state = self.menu_state();
            let bar = !self.menu_bar_hidden();
            if let Some(menu) = &mut self.native_menu {
                menu.update(&state);
                menu.show_bar(bar);
            }
        }
        let keys = self.windows.active().is_none()
            && !self.dialog_open()
            && !egui::Popup::is_any_open(&ctx);
        let target = self.sheet.palette_target();
        let Settings {
            palette, folded, ..
        } = &self.options.settings;
        match palette::panel(ui, &self.sheet.fonts().math, target, folded, *palette) {
            Some(palette::Clicked::Insert(insert)) => self.sheet.palette(&ctx, insert),
            Some(palette::Clicked::Title(group)) => {
                let folded = &mut self.options.settings.folded;
                if !folded.remove(&group) {
                    folded.insert(group);
                }
            }
            None => {}
        }
        self.sheet.set_away(self.windows.active().is_some());
        self.sheet.set_mode(self.options.settings.formula_mode);
        self.sheet.set_title(&self.worksheet_title());
        self.sheet.set_grid(self.options.settings.grid);
        egui::CentralPanel::default()
            // Without a margin: the pages scroll to the window's edges.
            .frame(egui::Frame::NONE.fill(theme::desk_fill(ui.visuals())))
            .show(ui, |ui| self.sheet.show(ui, keys));
        self.finish_import();
        self.finish_export();
        self.keep_copy(&ctx);
        let menu = self.sheet.take_menu();
        if let Some(action) = context_popup(&ctx, menu, platform, &self.menu_state()) {
            self.perform(&ctx, action);
        }
        if let Some(message) = self.sheet.take_notice() {
            self.notice = Some(message);
        }
        // Once every control is shown.
        self.windows.end_frame(&ctx);
    }

    /// Carries out `action`, unless it is disabled now.
    pub fn perform(&mut self, ctx: &egui::Context, action: Action) {
        // Esc closes the active window, if it is one over the worksheet.
        if action == Action::Deselect
            && let Some(active) = self.windows.active()
        {
            *self.overlay_open(active) = false;
            return;
        }
        let state = self.menu_state();
        if !state.enabled(action) {
            // Esc with nothing to take back.
            if action == Action::Deselect
                && let Some(chrome) = &self.chrome
            {
                chrome.escape();
            }
            return;
        }
        match action {
            Action::Quit => self.after_saving(ctx, Pending::Close),
            Action::New => self.after_saving(ctx, Pending::New),
            Action::Open => {
                if let Some(path) = self.dialogs.open() {
                    self.after_saving(ctx, Pending::Open(path));
                }
            }
            Action::OpenRecent(index) => {
                if let Some(path) = self.recent.paths().get(index).cloned() {
                    self.after_saving(ctx, Pending::Open(path));
                }
            }
            Action::ClearRecent => self.recent.clear(),
            Action::Import => {
                if let Some(path) = self.dialogs.import() {
                    self.after_saving(ctx, Pending::Open(path));
                }
            }
            Action::Save => {
                self.save();
            }
            Action::SaveAs => {
                self.save_as();
            }
            Action::ExportPdf => self.export_pdf(),
            Action::ExportSvg => self.export_svg(),
            Action::Undo => self.sheet.undo(ctx),
            Action::Redo => self.sheet.redo(ctx),
            // They come back as events, as the keys give them, to what has the keyboard.
            Action::Cut | Action::Copy | Action::Paste => {
                ctx.send_viewport_cmd(match action {
                    Action::Cut => egui::ViewportCommand::RequestCut,
                    Action::Copy => egui::ViewportCommand::RequestCopy,
                    _ => egui::ViewportCommand::RequestPaste,
                });
                ctx.request_repaint();
            }
            Action::Duplicate => self.sheet.duplicate(),
            Action::Delete => self.sheet.remove_selected(),
            Action::SelectAll => self.sheet.select_all(ctx),
            Action::InsertSpace => self.sheet.insert_space(),
            Action::RemoveSpace => self.sheet.remove_space(),
            Action::InsertPageBreak => self.sheet.insert_page_break(),
            Action::RemovePageBreak => self.sheet.remove_page_break(),
            Action::EditHeader(edge) => self.sheet.edit_header(ctx, edge),
            Action::InsertField(field) => self.sheet.insert_field(ctx, field),
            Action::Shortcuts => self.shortcuts_open = !self.shortcuts_open,
            Action::BuiltIns => {
                self.built_ins.show();
                self.bring_to_front(ctx, Overlay::BuiltIns);
            }
            Action::Tour => self.after_saving(ctx, Pending::Tour),
            Action::Guide => self.after_saving(ctx, Pending::Guide),
            Action::CheckForUpdates => self.check_for_updates(ctx, true),
            Action::About => {
                self.about_open = true;
                self.bring_to_front(ctx, Overlay::About);
            }
            Action::Settings => {
                self.settings_open = true;
                self.bring_to_front(ctx, Overlay::Settings);
            }
            Action::WorksheetFormat => {
                self.format_open = true;
                self.bring_to_front(ctx, Overlay::Format);
            }
            Action::ZoomIn => self.sheet.step_zoom(true),
            Action::ZoomOut => self.sheet.step_zoom(false),
            Action::ActualSize => self.sheet.set_zoom(1.0),
            Action::Zoom(percent) => self.sheet.set_zoom(f32::from(percent) / 100.0),
            Action::ToggleMenuBar => self.set_settings(Settings {
                menu_bar: !self.options.settings.menu_bar,
                ..self.options.settings.clone()
            }),
            Action::ShowMenu => self.show_menu(ctx),
            Action::Deselect => self.sheet.escape(ctx),
            Action::ToggleTextMode => self.sheet.toggle_mode(ctx),
            Action::EditGraphically | Action::EditAsText => {
                let text = action == Action::EditAsText;
                if self.sheet.text_mode() == Some(!text) {
                    self.sheet.toggle_mode(ctx);
                }
            }
            Action::ToggleGrid => self.set_settings(Settings {
                grid: !self.options.settings.grid,
                ..self.options.settings.clone()
            }),
            Action::TogglePalette => self.set_settings(Settings {
                palette: !self.options.settings.palette,
                ..self.options.settings.clone()
            }),
            Action::FewerDecimals => self.sheet.step_decimals(false),
            Action::MoreDecimals => self.sheet.step_decimals(true),
            Action::ResetDecimals => self.sheet.reset_decimals(),
            Action::PowersOfTen(powers) => self.sheet.set_powers(powers),
            Action::Highlight(color) => self.sheet.highlight(color),
            Action::Arrange(how) => self.sheet.arrange(how),
            Action::TogglePlot(option) => self.sheet.toggle_plot(option),
            Action::InsertPlot => self.sheet.insert_plot(ctx),
            Action::InsertPicture => {
                if let Some(path) = self.dialogs.picture() {
                    self.insert_picture(ctx, &path);
                }
            }
        }
    }

    /// Puts the picture in the file at `path` on the page, or tells why it can't.
    fn insert_picture(&mut self, ctx: &egui::Context, path: &Path) {
        let inserted = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|data| self.sheet.insert_picture(ctx, data, None));
        if let Err(reason) = inserted {
            self.notice = Some(format!("Cannot insert {}: {reason}", path.display()));
        }
    }

    /// Whether a modal dialog is open (a question about unsaved changes, a notice, the offer
    /// of a newer version), which has the keys.
    fn dialog_open(&self) -> bool {
        !self.left_behind.is_empty()
            || self.question.is_some()
            || self.notice.is_some()
            || self.update_offered().is_some()
    }

    /// The actions of this frame's key presses. While a region's text has the keyboard,
    /// only keys with ⌘ (Ctrl) act, and the text field doesn't see them (it would undo on
    /// its own). Esc with a menu or popup open only closes it. While a window over the
    /// worksheet is active, it has the keys without ⌘ (Ctrl), as the system's active window
    /// does, but Esc (which closes it) and F10 (the menus'). A modal dialog has all keys.
    fn key_actions(&self, ctx: &egui::Context) -> Vec<Action> {
        if self.dialog_open() {
            return Vec::new();
        }
        let text = ctx.text_edit_focused();
        let window = self.windows.active().is_some();
        let to_window = |action: Action, modifiers: egui::Modifiers| {
            window && !modifiers.command && !matches!(action, Action::Deselect | Action::ShowMenu)
        };
        let popup = egui::Popup::is_any_open(ctx);
        let mut actions = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = *event
                else {
                    return true;
                };
                if text && !modifiers.command {
                    return true;
                }
                let action = if self.menu_takes_keys() {
                    self.keymap.egui_action(key, modifiers)
                } else {
                    self.keymap.action(key, modifiers)
                }
                .filter(|&a| !to_window(a, modifiers));
                actions.extend(action);
                !(text && action.is_some())
            });
        });
        actions
            .into_iter()
            .filter(|&a| !(popup && a == Action::Deselect))
            .collect()
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    /// Keeps the settings, the recent files, the last check for a newer version, and whether
    /// the tour was shown, for the next run.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.options.settings.save(storage);
        self.recent.save(storage);
        if let Some(updates) = &self.updates {
            updates.state.save(storage);
        }
        if self.tour_shown {
            storage.set_string(TOUR_SHOWN_KEY, true.to_string());
        }
    }

    /// The copy of unsaved changes goes, unless nobody was asked about them.
    fn on_exit(&mut self) {
        let lost = self.modified() && !self.closing;
        if let Some(recovery) = &mut self.recovery {
            if lost {
                recovery.keep(self.path.as_deref(), self.sheet.worksheet());
            } else {
                recovery.forget();
            }
        }
    }
}

/// A new worksheet, in the format `settings` have for it.
fn empty_worksheet(settings: &Settings) -> Worksheet {
    let mut worksheet = Worksheet::default();
    worksheet.set_format(settings.format);
    worksheet
}

/// What the menus show: what can be done now, and the toggles' states.
struct AppMenuState {
    /// Whether a window over the worksheet is active, for Esc to close it.
    overlay: bool,
    /// Whether the insertion point is shown or a region edited or selected, for Esc to end
    /// it.
    active: bool,
    /// How many regions are selected.
    selected: usize,
    /// Whether a region, header or footer is edited.
    editing: bool,
    /// Whether there is a place to insert or remove space at.
    space: bool,
    /// Whether that place is on a page that begins after a page break.
    broken: bool,
    undo: bool,
    redo: bool,
    zoom: f32,
    /// What the Open Recent menu calls its files.
    recent: Vec<String>,
    /// Whether the formula edited is in text mode; `None` while none is edited.
    text_mode: Option<bool>,
    palette: bool,
    grid: bool,
    menu_bar: bool,
    /// Whether the toolbar has its menu button, for Show Menu to open.
    menu_button: bool,
    /// Whether the results chosen can have fewer and more decimals, and whether one has a
    /// rounding of its own.
    decimals: [bool; 2],
    rounded: bool,
    /// The powers of ten of the results chosen (see [`Sheet::powers_chosen`]).
    powers: Vec<Option<Powers>>,
    /// The colors the formulas chosen are highlighted in (see [`Sheet::highlights_chosen`]).
    highlights: Vec<Option<Highlight>>,
    /// Whether the plots that [`Action::TogglePlot`] acts on have each [`PlotOption`];
    /// `None` for one that can't be chosen.
    plot: [Option<bool>; PlotOption::ALL.len()],
}

impl MenuState for AppMenuState {
    fn enabled(&self, action: Action) -> bool {
        match action {
            Action::Deselect => self.overlay || self.active,
            Action::ShowMenu => self.menu_button,
            Action::OpenRecent(index) => index < self.recent.len(),
            Action::ClearRecent => !self.recent.is_empty(),
            Action::Undo => self.undo,
            Action::Redo => self.redo,
            Action::Cut | Action::Copy => !self.overlay && (self.selected > 0 || self.editing),
            Action::Duplicate | Action::Delete => !self.overlay && self.selected > 0,
            Action::Paste | Action::SelectAll => !self.overlay,
            Action::InsertSpace | Action::RemoveSpace | Action::InsertPageBreak => {
                !self.overlay && self.space
            }
            Action::EditHeader(_) | Action::InsertField(_) => !self.overlay,
            Action::RemovePageBreak => !self.overlay && self.broken,
            Action::Arrange(how) => !self.overlay && self.selected >= how.least(),
            Action::FewerDecimals => !self.overlay && self.decimals[0],
            Action::MoreDecimals => !self.overlay && self.decimals[1],
            Action::ResetDecimals => !self.overlay && self.rounded,
            Action::PowersOfTen(_) => !self.overlay && !self.powers.is_empty(),
            Action::Highlight(_) => !self.overlay && !self.highlights.is_empty(),
            Action::TogglePlot(option) => !self.overlay && self.plot[option as usize].is_some(),
            Action::ZoomIn => self.zoom < ZOOMS[ZOOMS.len() - 1] - 1e-3,
            Action::ZoomOut => self.zoom > ZOOMS[0] + 1e-3,
            Action::ActualSize => (self.zoom - 1.0).abs() > 1e-3,
            Action::ToggleTextMode | Action::EditGraphically | Action::EditAsText => {
                self.text_mode.is_some()
            }
            _ => true,
        }
    }

    fn checked(&self, action: Action) -> Option<bool> {
        match action {
            Action::ToggleMenuBar => Some(self.menu_bar),
            Action::EditGraphically => Some(self.text_mode == Some(false)),
            Action::EditAsText => Some(self.text_mode == Some(true)),
            Action::TogglePalette => Some(self.palette),
            Action::ToggleGrid => Some(self.grid),
            Action::PowersOfTen(powers) => Some(self.powers == [powers]),
            Action::Highlight(color) => Some(self.highlights == [color]),
            Action::TogglePlot(option) => Some(self.plot[option as usize] == Some(true)),
            _ => None,
        }
    }

    fn zoom(&self) -> f32 {
        self.zoom
    }

    fn recent(&self) -> &[String] {
        &self.recent
    }
}

/// Starts the window, with the worksheet in the file at `path` if there is one, and runs
/// until it closes.
pub fn run(path: Option<PathBuf>) -> Result<()> {
    // macOS titles the app menu with the process name.
    #[cfg(target_os = "macos")]
    objc2_foundation::NSProcessInfo::processInfo()
        .setProcessName(objc2_foundation::ns_string!(APP_NAME));
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id(APP_ID)
            .with_icon(window_icon())
            .with_inner_size([1100.0, 800.0])
            .with_min_inner_size(MIN_WINDOW_SIZE)
            // macOS: the title bar unified with the header bar egui draws.
            .with_fullsize_content_view(cfg!(target_os = "macos"))
            .with_titlebar_shown(!cfg!(target_os = "macos"))
            .with_title_shown(!cfg!(target_os = "macos")),
        ..Default::default()
    };
    avoid_vulkan_on_windows(&mut options.wgpu_options.wgpu_setup);
    let inbox = Arc::new(Inbox::new());
    let receiving = inbox.clone();
    let creator: eframe::AppCreator<'static> = Box::new(move |cc| {
        let options = Options {
            settings: Settings::load(cc.storage),
            ..Options::default()
        };
        let native = options.menus == Menus::Native;
        let mut app = App::new(&cc.egui_ctx, options);
        app.follow_app_mode(AppMode::watch(&cc.egui_ctx));
        // Without it, egui draws the menu bar.
        if native {
            match NativeMenu::attach(cc) {
                Ok(menu) => app.set_native_menu(menu),
                Err(error) => eprintln!("mathgui: no native menu bar: {error}"),
            }
        }
        if let Some(chrome) = Chrome::attach() {
            app.set_chrome(chrome);
        }
        app.start(&cc.egui_ctx);
        // Before the first worksheet is chosen: files the app was started for are there.
        app.receive_opened(&cc.egui_ctx, receiving);
        app.open_first(path.as_deref(), cc.storage);
        if let Some(directory) = eframe::storage_dir(APP_ID) {
            app.recover_from(&directory.join("recovery"));
        }
        app.update_from(&cc.egui_ctx, Source::github(), cc.storage);
        Ok(Box::new(app))
    });
    run_window(options, creator, inbox)
}

/// Runs the window on eframe's own event loop: Windows and Linux hand over files only as
/// arguments.
#[cfg(not(target_os = "macos"))]
fn run_window(
    options: eframe::NativeOptions,
    creator: eframe::AppCreator<'static>,
    _inbox: Arc<Inbox>,
) -> Result<()> {
    eframe::run_native(APP_NAME, options, creator)
        .map_err(|e| anyhow::anyhow!("cannot open a window: {e}"))
}

/// Runs the window on an event loop built here, so that winit's app delegate can receive
/// the files Finder hands over (into `inbox`) before the app has launched: those it was
/// started for arrive before then.
#[cfg(target_os = "macos")]
fn run_window(
    options: eframe::NativeOptions,
    creator: eframe::AppCreator<'static>,
    inbox: Arc<Inbox>,
) -> Result<()> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let event_loop = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event()
        .build()
        .map_err(|e| anyhow::anyhow!("cannot open a window: {e}"))?;
    crate::opened::receive_on(inbox);
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| anyhow::anyhow!("the window must be opened on the main thread"))?;
    // Winit's delegate, which it set while building the event loop.
    match NSApplication::sharedApplication(mtm).delegate() {
        Some(delegate) => {
            let delegate: &objc2::runtime::AnyObject = delegate.as_ref();
            crate::opened::add_open_urls(delegate.class());
        }
        None => eprintln!("mathgui: no app delegate, files from Finder can't be opened"),
    }
    let mut app = eframe::create_native(APP_NAME, options, creator, &event_loop);
    event_loop
        .run_app(&mut app)
        .map_err(|e| anyhow::anyhow!("cannot open a window: {e}"))
}

/// Has wgpu draw with Direct 3D 12 on Windows, or OpenGL without it, unless the environment
/// variable `WGPU_BACKEND` names another. By default wgpu takes Vulkan first, whose swapchain
/// some Windows drivers take seconds to create: at the start and at every step of a resize,
/// while the window is frozen (<https://github.com/emilk/egui/issues/7718>).
fn avoid_vulkan_on_windows(setup: &mut WgpuSetup) {
    if cfg!(windows)
        && Backends::from_env().is_none()
        && let WgpuSetup::CreateNew(new) = setup
    {
        new.instance_descriptor.backends = Backends::DX12 | Backends::GL;
    }
}

/// Under System, whether the system's appearance is dark as AppKit tells it; `None` under
/// a forced theme, while the menus still force one, and off macOS. egui's system theme is
/// winit's report, which takes a theme forced on the menus for the system's and keeps it
/// after (see [`crate::app_mode::appkit_dark`]).
fn appkit_dark(theme: Theme) -> Option<bool> {
    #[cfg(target_os = "macos")]
    if theme == Theme::System {
        return crate::app_mode::appkit_dark();
    }
    let _ = theme;
    None
}

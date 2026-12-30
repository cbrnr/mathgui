//! The menu bar drawn by egui (Linux, where there is no native one), the shortcut overview
//! and the About window. Native menus are in `native_menu`.

use eframe::egui::accesskit::Role;
use eframe::egui::{
    self, Align, Atom, Button, IdSalt, Label, Layout, Response, RichText, Sense, Shape, Stroke,
    StrokeKind, TextStyle, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::action::Action;
use crate::keymap::Platform;
use crate::menu::{ContextMenu, Item, RECENT_FILES, SystemItem, leaves, menu_bar, offered};
use crate::shortcuts::overview;
use crate::ui::{Overlay, OverlayWindow, theme, window_title};

/// What a menu shows for an action: whether it can run now, and its checkmark if it has
/// one.
pub trait MenuState {
    fn enabled(&self, action: Action) -> bool;
    /// `Some(on)` for checkable items.
    fn checked(&self, action: Action) -> Option<bool>;
    /// The worksheet's zoom, 1 at 100 %.
    fn zoom(&self) -> f32;
    /// What the Recent Files menu calls its files, the latest first.
    fn recent(&self) -> &[String];
}

/// The menu bar of `platform` drawn by egui. Returns the action of a clicked item.
pub fn egui_menu_bar(ui: &mut Ui, platform: Platform, state: &dyn MenuState) -> Option<Action> {
    let mut clicked = None;
    egui::MenuBar::new().ui(ui, |ui| {
        for menu in menu_bar(platform) {
            // Never focused, as a menu bar's titles aren't: Tab moves between the window's
            // controls.
            let title = Button::new(menu.title).sense(Sense::CLICK);
            egui::containers::menu::MenuButton::from_button(title).ui(ui, |ui| {
                menu_items(ui, &menu.items, platform, state, &mut clicked);
            });
        }
    });
    clicked
}

/// The menu bar's menus as submenus of an open menu (the toolbar's menu button's, while
/// the menu bar is hidden). Returns the action of a clicked item.
pub fn egui_menus(ui: &mut Ui, platform: Platform, state: &dyn MenuState) -> Option<Action> {
    let mut clicked = None;
    for menu in menu_bar(platform) {
        ui.menu_button(menu.title, |ui| {
            menu_items(ui, &menu.items, platform, state, &mut clicked);
        });
    }
    clicked
}

/// The menu a right click on the worksheet opens, at the place `open` has if one asks for it
/// this frame, and shown while it is open, without what can't be done there (see
/// [`offered`]). Returns the action of a clicked item.
pub fn context_popup(
    ctx: &egui::Context,
    open: Option<(egui::Pos2, ContextMenu)>,
    platform: Platform,
    state: &dyn MenuState,
) -> Option<Action> {
    let id = egui::Id::unique("mathgui context menu");
    if let Some(open) = open {
        ctx.data_mut(|d| d.insert_temp(id, open));
        egui::Popup::open_id(ctx, id);
    }
    let (at, menu) = ctx.data(|d| d.get_temp::<(egui::Pos2, ContextMenu)>(id))?;
    let items = offered(menu.items(platform), |action| state.enabled(action));
    let mut clicked = None;
    egui::Popup::new(id, ctx.clone(), at, egui::LayerId::background())
        .kind(egui::PopupKind::Menu)
        .open_memory(None)
        .layout(Layout::top_down_justified(Align::Min))
        .style(egui::containers::menu::menu_style)
        .show(|ui| menu_items(ui, &items, platform, state, &mut clicked));
    clicked
}

/// Draws `items` into an open menu; `clicked` gets the action of a clicked item.
fn menu_items(
    ui: &mut Ui,
    items: &[Item],
    platform: Platform,
    state: &dyn MenuState,
    clicked: &mut Option<Action>,
) {
    for item in items {
        match item {
            Item::Action {
                action,
                label,
                shortcut,
                ..
            } => {
                let shortcut = shortcut.map(|chord| chord.display(platform));
                let enabled = state.enabled(*action);
                let response = match state.checked(*action) {
                    Some(on) => check_item(ui, enabled, on, label, shortcut),
                    None => {
                        let mut button = Button::new(*label);
                        if let Some(shortcut) = shortcut {
                            button = button.shortcut_text(shortcut);
                        }
                        ui.add_enabled(enabled, button)
                    }
                };
                if response.clicked() {
                    *clicked = Some(*action);
                    ui.close();
                }
            }
            // Only macOS has system items, and its menus are native.
            Item::System(SystemItem::About) => {
                if ui.button(SystemItem::About.label()).clicked() {
                    *clicked = Some(Action::About);
                    ui.close();
                }
            }
            Item::System(_) => {}
            Item::Separator => {
                ui.separator();
            }
            Item::Submenu { title, items } => {
                let enabled = leaves(items).into_iter().any(|item| match item {
                    Item::Action { action, .. } => state.enabled(*action),
                    _ => false,
                });
                ui.add_enabled_ui(enabled, |ui| {
                    ui.menu_button(*title, |ui| menu_items(ui, items, platform, state, clicked));
                });
            }
            Item::Swatches { title, items } => {
                ui.horizontal(|ui| {
                    // As far in as the buttons' labels.
                    ui.add_space(ui.spacing().button_padding.x);
                    ui.label(*title);
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for action in leaves(items) {
                        if let Item::Action { action, .. } = action
                            && swatch(ui, *action, state).clicked()
                        {
                            *clicked = Some(*action);
                            ui.close();
                        }
                    }
                });
            }
            Item::RecentFiles => {
                let recent = state.recent();
                ui.add_enabled_ui(!recent.is_empty(), |ui| {
                    ui.menu_button(RECENT_FILES, |ui| {
                        for (i, label) in recent.iter().enumerate() {
                            if ui.button(label).clicked() {
                                *clicked = Some(Action::OpenRecent(i));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button(Action::ClearRecent.label()).clicked() {
                            *clicked = Some(Action::ClearRecent);
                            ui.close();
                        }
                    });
                });
            }
        }
    }
}

/// A color to highlight formulas in, as a disc with a ring around the one they have; no color is
/// an empty disc crossed out.
fn swatch(ui: &mut Ui, action: Action, state: &dyn MenuState) -> Response {
    const RADIUS: f32 = 7.0;
    let on = state.checked(action) == Some(true);
    let enabled = state.enabled(action);
    let label = action.label();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), sense);
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, on, label));
    let visuals = &ui.ctx().global_style().visuals;
    let (center, painter) = (rect.center(), ui.painter());
    match action {
        Action::Highlight(Some(color)) => {
            painter.circle_filled(center, RADIUS, theme::swatch(color));
        }
        _ => {
            let stroke = Stroke::new(1.0, visuals.weak_text_color());
            painter.circle_stroke(center, RADIUS - 0.5, stroke);
            let end = Vec2::new(1.0, -1.0) * (RADIUS - 0.5) * std::f32::consts::FRAC_1_SQRT_2;
            painter.line_segment([center - end, center + end], stroke);
        }
    }
    if on || response.hovered() {
        let ring = if on {
            visuals.text_color()
        } else {
            visuals.weak_text_color()
        };
        painter.circle_stroke(center, RADIUS + 2.5, Stroke::new(1.5, ring));
    }
    response.on_hover_text(label)
}

/// A menu item with a checkbox, `on` or not, and its
/// shortcut: a button, so it highlights as the other items do, with the box drawn into room
/// left at its start (egui's selectable buttons only change their background, and its
/// checkboxes have no shortcut).
pub(crate) fn check_item(
    ui: &mut Ui,
    enabled: bool,
    on: bool,
    label: &str,
    shortcut: Option<String>,
) -> Response {
    let icon = IdSalt::new("check");
    let size = ui.spacing().icon_width;
    let mut button = Button::new((Atom::custom(icon, Vec2::splat(size)), label));
    if let Some(shortcut) = shortcut {
        button = button.shortcut_text(shortcut);
    }
    let atoms = ui.add_enabled_ui(enabled, |ui| button.atom_ui(ui)).inner;
    let response = atoms.response.clone();
    if let Some(rect) = atoms.rect(icon) {
        let (small, big) = ui.spacing().icon_rectangles(rect);
        // The app's look, as menus take the outline off inactive widgets.
        let style = ui.ctx().global_style();
        let widgets = &style.visuals.widgets;
        let visuals = if !enabled {
            &widgets.noninteractive
        } else if response.hovered() {
            &widgets.hovered
        } else {
            &widgets.inactive
        };
        let painter = ui.painter();
        // As egui's checkboxes: rounding at most 30 % of the width, so it stays a square.
        painter.rect(
            big,
            visuals.corner_radius.at_most((0.3 * size).round() as u8),
            visuals.bg_fill,
            visuals.bg_stroke,
            StrokeKind::Inside,
        );
        if on {
            painter.add(Shape::line(
                vec![
                    pos2(small.left(), small.center().y),
                    pos2(small.center().x, small.bottom()),
                    pos2(small.right(), small.top()),
                ],
                visuals.fg_stroke,
            ));
        }
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, label));
    response
}

/// The shortcut overview, while `open`: per section a row per action, the action at the
/// left and its keys right-aligned, in columns as wide as their widest entry in
/// any section, so all sections line up.
pub fn shortcuts_window(ctx: &egui::Context, open: &mut bool, platform: Platform) {
    let sections = overview(platform);
    let style = ctx.global_style();
    let font = TextStyle::Body.resolve(&style);
    let color = style.visuals.text_color();
    let widest = |text: &dyn Fn(&crate::shortcuts::Row) -> &str| {
        let rows = sections.iter().flat_map(|s| &s.rows);
        ctx.fonts_mut(|f| {
            rows.map(|row| {
                f.layout_no_wrap(text(row).to_owned(), font.clone(), color)
                    .size()
                    .x
            })
            .fold(0.0, f32::max)
        })
    };
    let padding = 6.0;
    // Measured only while the window shows: egui lays the rows' text out again after a
    // font change, which would cost a few milliseconds of a frame with the window closed.
    let width = if Overlay::Shortcuts.shows(ctx, *open) {
        widest(&|r| r.action) + COLUMN_GAP + widest(&|r| &r.keys) + 2.0 * padding
    } else {
        0.0
    };
    // The window's own scroll area, which egui puts at the window's border, inside its
    // stroke, the frame's margins inside it; a scroll area of ours in the window would end
    // at the window's content, a margin in, and egui keeps a bar inside its parent's clip.
    // The right margin is the scroll bar's room, so the rows end where the bar starts.
    let scroll = &style.spacing.scroll;
    let room = (scroll.bar_width + scroll.bar_inner_margin).ceil();
    let margin = style.spacing.window_margin;
    // The title bar keeps its own [`theme::TITLE_MARGIN`], so its close button stays in the
    // corner; the rows get the window's margin, the right one made the scroll bar's room.
    let title_frame = theme::title_frame(ctx);
    let frame = title_frame.inner_margin(egui::Margin {
        right: room as i8,
        ..margin
    });
    // The window's outer width: the rows, the margins and the stroke.
    let stroke = 2.0 * style.visuals.window_stroke.width;
    let outer = width + f32::from(margin.left) + room + stroke;
    Overlay::Shortcuts.center_on_open(ctx, *open);
    let title = window_title(ctx, Overlay::Shortcuts, Action::Shortcuts.label());
    egui::Window::new(title)
        .frame(frame)
        .resizable([false, true])
        .vscroll(true)
        // Exactly as wide as the rows and margins. A window never shrinks by itself (egui
        // keeps the widest size it had, across runs too), so one that was ever wider (fonts
        // or scale settling, an older layout) would keep a strip right of the scroll bar.
        .min_width(outer)
        .max_width(outer)
        .default_height(480.0)
        .show_overlay(ctx, Overlay::Shortcuts, open, |ui| {
            let row_height = ui.spacing().interact_size.y;
            // Whatever width the window gives them (within a point or two of `width`).
            let width = ui.available_width();
            for (i, section) in sections.iter().enumerate() {
                if i > 0 {
                    ui.add_space(10.0);
                }
                ui.label(RichText::new(section.title).strong());
                for (j, row) in section.rows.iter().enumerate() {
                    let (rect, _) = ui.allocate_exact_size(vec2(width, row_height), Sense::hover());
                    if j % 2 == 1 {
                        ui.painter()
                            .rect_filled(rect, 2.0, ui.visuals().faint_bg_color);
                    }
                    let mut cells = ui.new_child(
                        UiBuilder::new()
                            .max_rect(rect.shrink2(vec2(padding, 0.0)))
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    cells.add(Label::new(row.action).extend());
                    cells.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(Label::new(RichText::new(&row.keys).weak()).extend());
                    });
                }
            }
        });
}

/// Room between an action and its keys in the shortcut overview, in points.
const COLUMN_GAP: f32 = 32.0;

/// The About window (Windows and Linux; macOS uses the system's About panel).
pub fn about_window(ctx: &egui::Context, open: &mut bool) {
    Overlay::About.center_on_open(ctx, *open);
    egui::Window::new(window_title(ctx, Overlay::About, Action::About.label()))
        .resizable(false)
        .show_overlay(ctx, Overlay::About, open, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading("MathGUI");
                ui.label(format!("Version {}", mathgui_core::version()));
                ui.add_space(6.0);
                ui.label(ABOUT);
                ui.add_space(6.0);
                ui.label(COPYRIGHT);
                ui.label(RichText::new(LICENSE).weak());
                ui.label(RichText::new(FONT_LICENSE).weak());
            });
        });
}

/// What MathGUI is, for About windows and panels.
pub const ABOUT: &str = "A worksheet calculator: math as text or typeset.";
pub const COPYRIGHT: &str = "© MathGUI developers";
pub const LICENSE: &str = "BSD 3-Clause License";
/// The math font's license, which asks to be named with the software.
pub const FONT_LICENSE: &str = "STIX Two Math: SIL Open Font License 1.1";

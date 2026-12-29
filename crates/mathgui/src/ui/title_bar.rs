//! The header bar on macOS, where the window's title bar is unified with it
//! ([`crate::window_chrome`]): the window's title after the window buttons, the toolbar
//! buttons ([`crate::ui::toolbar`]) at the right end. Dragging the empty space of the
//! window's top strip moves the window, as the title bar's would.

use eframe::egui::{self, Frame, Label, Rect, RichText, Sense, Ui, pos2, vec2};

use crate::action::Action;
use crate::keymap::Platform;
use crate::ui::menus::MenuState;
use crate::ui::theme;
use crate::ui::toolbar::{self, BUTTON, BUTTON_MARGIN, GAP};

/// The bar's measures: as tall as the window's title bar, and where its window buttons end,
/// from the window's left edge, in egui's points; and the window's title.
#[derive(Clone, Copy)]
pub struct TitleBar<'a> {
    pub height: f32,
    pub left: f32,
    pub title: &'a str,
}

/// The window's top strip, `height` tall, as a title bar: dragging it moves the window.
/// Before any panel, so that the toolbar's buttons, added later, take the clicks on them.
/// Whether it was double-clicked, for the window to zoom (or what the system says).
pub fn drag_strip(ui: &mut Ui, height: f32) -> bool {
    let mut rect = ui.max_rect();
    rect.set_height(height);
    let strip = ui.interact(
        rect,
        ui.scope_id().with("title bar"),
        // Never focused, as a title bar isn't: Tab moves between the window's controls.
        Sense::CLICK | Sense::DRAG,
    );
    if strip.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    strip.double_clicked()
}

/// Draws the bar at the top of `ui`, before the other panels, in the main area's color.
/// The action of a clicked button.
pub fn show(
    ui: &mut Ui,
    bar: TitleBar<'_>,
    state: &dyn MenuState,
    platform: Platform,
) -> Option<Action> {
    let mut clicked = None;
    egui::Panel::top("title bar")
        .exact_size(bar.height)
        .resizable(false)
        // Unified with the window below it, as macOS's toolbars are since macOS 26.
        .show_separator_line(false)
        .frame(Frame::NONE.fill(theme::content_fill(ui.visuals())))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let size = vec2(BUTTON.x, BUTTON.y.min(bar.height - 2.0 * BUTTON_MARGIN));
            // On the window buttons' middle, which is the bar's.
            let y = rect.top() + bar.height / 2.0 - size.y / 2.0;
            let right = rect.right() - GAP;
            let left = right - toolbar::tools_width(size.x);
            clicked = toolbar::tools(ui, (left, right), y, size, state, platform);
            // Left-aligned after the window buttons, as macOS 26 puts titles, on the bar's
            // middle; not selectable, so a drag on it moves the window, as on the rest of
            // the bar.
            let title_left = ui.ctx().content_rect().left() + bar.left + GAP;
            let row = Rect::from_min_max(
                pos2(title_left, rect.top()),
                pos2(left.max(title_left), rect.top() + bar.height),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(row), |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(Label::new(RichText::new(bar.title).strong()).selectable(false));
                });
            });
        });
    clicked
}

//! Toolbar buttons: what each does, its icon, and how it looks and responds. The icons look
//! like the SF Symbols macOS's own toolbars use, drawn here (SF Symbols may only be used on
//! Apple's systems). [`crate::ui::title_bar`] lays the buttons out on macOS, [`panel`]
//! elsewhere, with the menu button at its left end while the menu bar is hidden.

use std::f32::consts::FRAC_1_SQRT_2;

use eframe::egui::containers::menu::MenuConfig;
use eframe::egui::{
    self, Color32, CornerRadius, Frame, Id, Painter, Popup, Pos2, Rangef, Rect, Response, Sense,
    SetOpenCommand, Stroke, StrokeKind, Ui, UiKind, UiStackInfo, Vec2, WidgetInfo, accesskit::Role,
    pos2, vec2,
};

use crate::action::Action;
use crate::keymap::{Keymap, Platform};
use crate::ui::menus::{MenuState, egui_menus};
use crate::ui::sheet::ZOOMS;
use crate::ui::theme;

/// The toolbar's height on Windows and Linux: that of macOS's title bar with a compact
/// toolbar, where the buttons are there.
pub const HEIGHT: f32 = 38.0;

/// What screen readers call the toolbar.
pub const LABEL: &str = "Toolbar";

/// The room between the bar's ends (or the window buttons) and the buttons.
pub const GAP: f32 = 10.0;

/// A button's size, in points; lower in a lower bar.
pub const BUTTON: Vec2 = vec2(32.0, 28.0);

/// The room between the bar's top or bottom and a button, at the least.
pub const BUTTON_MARGIN: f32 = 3.0;

/// The room between buttons.
pub const SPACING: f32 = 2.0;

/// The room between the menu button and the other buttons, and between groups of buttons.
const MENU_GAP: f32 = 12.0;

/// The width of the button showing the zoom.
pub const ZOOM_WIDTH: f32 = 52.0;

/// The room between the zoom's text and its button's right edge.
const ZOOM_PADDING: f32 = 8.0;

/// What a button shows, after the SF Symbol named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// `folder`
    Open,
    /// `arrow.uturn.backward` and `arrow.uturn.forward`
    Undo,
    Redo,
    /// A fraction stacked, two boxes over each other: graphical mode.
    Graphical,
    /// A fraction written with a slash, two boxes beside it: text mode.
    Text,
    /// A decimal place and an arrow to the left, and two and one to the right.
    FewerDecimals,
    MoreDecimals,
    /// `chart.xyaxis.line`: two axes and a curve.
    Plot,
    /// `minus.magnifyingglass`
    ZoomOut,
    /// No icon: the zoom in percent, [`ZOOM_WIDTH`] wide, which opens a menu of zooms.
    ZoomLevel,
    /// `plus.magnifyingglass`
    ZoomIn,
    /// `sidebar.right`
    Palette,
    /// `line.3.horizontal`
    Menu,
}

/// A toolbar button: its action, icon and name.
#[derive(Clone, Copy, Debug)]
pub struct Tool {
    pub action: Action,
    pub icon: Icon,
    pub name: &'static str,
    /// Whether it is a segment of a switch between modes, `action` choosing its mode:
    /// selected while that is in use (its menu item checked), it does nothing when clicked
    /// then. Segments next to each other are joined.
    pub segment: bool,
}

/// The menu button, at the bar's left end while the menu bar is hidden (Windows, Linux),
/// where the menu bar's menus begin; theirs open to its right, inside the window.
pub const MENU: Tool = Tool {
    action: Action::ShowMenu,
    icon: Icon::Menu,
    name: "Menu",
    segment: false,
};

/// The button that shows and hides the palette, at the bar's right end, over the palette. It
/// looks the same while the palette is shown, which says so itself.
const PALETTE: Tool = Tool {
    action: Action::TogglePalette,
    icon: Icon::Palette,
    name: "Palette",
    segment: false,
};

/// The menu button's menu, holding the menu bar's menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuButton {
    /// The menus of `Platform`, drawn by egui below the button (Linux).
    Egui(Platform),
    /// The system's (Windows): pressing the button asks for it with [`Action::ShowMenu`],
    /// below the button's rect, which [`panel`] returns.
    Native,
}

/// The id of the menu button's menu, drawn by egui: [`Action::ShowMenu`] (F10) opens it
/// with [`Popup::toggle_id`].
pub fn menu_id() -> Id {
    Id::unique("mathgui toolbar menu")
}

/// The buttons before [`PALETTE`], left to right. At the bar's right end on macOS, as in
/// macOS's own apps; at its left elsewhere, as toolbars are there. A group begins at each of
/// [`GROUPS`]. One that can't act is disabled, never hidden, so that the others stay in place.
pub const TOOLS: [Tool; 11] = [
    Tool {
        action: Action::Open,
        icon: Icon::Open,
        name: "Open",
        segment: false,
    },
    Tool {
        action: Action::Undo,
        icon: Icon::Undo,
        name: "Undo",
        segment: false,
    },
    Tool {
        action: Action::Redo,
        icon: Icon::Redo,
        name: "Redo",
        segment: false,
    },
    Tool {
        action: Action::EditGraphically,
        icon: Icon::Graphical,
        name: "Edit Graphically",
        segment: true,
    },
    Tool {
        action: Action::EditAsText,
        icon: Icon::Text,
        name: "Edit as Text",
        segment: true,
    },
    Tool {
        action: Action::FewerDecimals,
        icon: Icon::FewerDecimals,
        name: "Fewer Decimals",
        segment: false,
    },
    Tool {
        action: Action::MoreDecimals,
        icon: Icon::MoreDecimals,
        name: "More Decimals",
        segment: false,
    },
    Tool {
        action: Action::InsertPlot,
        icon: Icon::Plot,
        name: "Insert Plot",
        segment: false,
    },
    Tool {
        action: Action::ZoomOut,
        icon: Icon::ZoomOut,
        name: "Zoom Out",
        segment: false,
    },
    Tool {
        action: Action::ActualSize,
        icon: Icon::ZoomLevel,
        name: "Zoom",
        segment: false,
    },
    Tool {
        action: Action::ZoomIn,
        icon: Icon::ZoomIn,
        name: "Zoom In",
        segment: false,
    },
];

/// The indices in [`TOOLS`] where a group of buttons begins, after a gap.
const GROUPS: [usize; 5] = [1, 3, 5, 7, 8];

/// Whether button `i` of [`TOOLS`] is joined to the one before it, both segments.
fn joined(i: usize) -> bool {
    i > 0 && TOOLS[i].segment && TOOLS[i - 1].segment
}

/// The width of button `i` of [`TOOLS`], the others `width` wide.
fn tool_width(i: usize, width: f32) -> f32 {
    if TOOLS[i].icon == Icon::ZoomLevel {
        ZOOM_WIDTH
    } else {
        width
    }
}

/// Where button `i` of [`TOOLS`] begins, its buttons `width` wide, from the first's left.
fn tool_left(i: usize, width: f32) -> f32 {
    (1..=i)
        .map(|j| {
            let spacing = if joined(j) { 0.0 } else { SPACING };
            let gap = if GROUPS.contains(&j) {
                MENU_GAP - SPACING
            } else {
                0.0
            };
            tool_width(j - 1, width) + spacing + gap
        })
        .sum()
}

/// The width of [`TOOLS`] and the palette's button, `width` wide each, side by side.
pub fn tools_width(width: f32) -> f32 {
    let last = TOOLS.len() - 1;
    tool_left(last, width) + tool_width(last, width) + MENU_GAP + width
}

/// Draws [`TOOLS`] left to right from `left`, and the palette's button up to `right`, `size`
/// large each, `y` their top. The action of a clicked button.
pub fn tools(
    ui: &mut Ui,
    (left, right): (f32, f32),
    y: f32,
    size: Vec2,
    state: &dyn MenuState,
    platform: Platform,
) -> Option<Action> {
    let mut clicked = None;
    // The segments joined so far, for their outline.
    let mut segments: Option<Rect> = None;
    for (i, tool) in TOOLS.iter().enumerate() {
        let at = pos2(left + tool_left(i, size.x), y);
        let rect = Rect::from_min_size(at, vec2(tool_width(i, size.x), size.y));
        if tool.icon == Icon::ZoomLevel {
            clicked = zoom_button(ui, rect, tool, state).or(clicked);
        } else if button(ui, rect, tool, state, platform).1 {
            clicked = Some(tool.action);
        }
        if tool.segment {
            segments = Some(match segments {
                Some(segments) if joined(i) => segments.union(rect),
                _ => rect,
            });
        }
        let last = !TOOLS.get(i + 1).is_some_and(|_| joined(i + 1));
        if let Some(outline) = segments.filter(|_| last) {
            let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
            ui.painter().rect_stroke(
                outline,
                CornerRadius::same(6),
                Stroke::new(1.0, stroke.color),
                StrokeKind::Inside,
            );
            segments = None;
        }
    }
    let palette = Rect::from_min_size(pos2(right - size.x, y), size);
    if button(ui, palette, &PALETTE, state, platform).1 {
        clicked = Some(PALETTE.action);
    }
    clicked
}

/// The toolbar on Windows and Linux, where the title bar is the system's: a bar across the
/// window's top, under the menu bar if it is shown, in the main area's color, a line under
/// it, as tall as macOS's. With a `menu`, the menu button at its left end; then the other
/// buttons, the palette's at its right end. The action of a clicked button or menu item, and the menu button's rect.
pub fn panel(
    ui: &mut Ui,
    menu: Option<MenuButton>,
    state: &dyn MenuState,
    platform: Platform,
) -> (Option<Action>, Option<Rect>) {
    egui::Panel::top("toolbar")
        .exact_size(HEIGHT)
        .resizable(false)
        .show_separator_line(true)
        .frame(Frame::NONE.fill(theme::content_fill(ui.visuals())))
        .show(ui, |ui| {
            // One toolbar for screen readers, its buttons in it.
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Toolbar);
                node.set_label(LABEL);
            });
            let rect = ui.max_rect();
            let y = rect.top() + (HEIGHT - BUTTON.y) / 2.0;
            let menu_rect = menu.map(|_| Rect::from_min_size(pos2(rect.left() + GAP, y), BUTTON));
            let left = menu_rect.map_or(rect.left() + GAP, |r| r.right() + MENU_GAP);
            let mut clicked = None;
            if let (Some(menu), Some(menu_rect)) = (menu, menu_rect) {
                clicked = menu_button(ui, menu_rect, menu, state, platform);
            }
            let action = tools(ui, (left, rect.right() - GAP), y, BUTTON, state, platform);
            (clicked.or(action), menu_rect)
        })
        .inner
}

/// The menu button in `rect`, and its menu if egui draws it: the action of a clicked item,
/// or [`Action::ShowMenu`] for the system's menu.
fn menu_button(
    ui: &mut Ui,
    rect: Rect,
    menu: MenuButton,
    state: &dyn MenuState,
    platform: Platform,
) -> Option<Action> {
    let (response, clicked) = button(ui, rect, &MENU, state, platform);
    let MenuButton::Egui(menus) = menu else {
        return clicked.then_some(MENU.action);
    };
    // As egui's menu buttons open theirs, but with an id F10 opens it by, and by clicks
    // only while the button is enabled.
    let config = MenuConfig::find(ui);
    Popup::menu(&response)
        .id(menu_id())
        .open_memory(clicked.then_some(SetOpenCommand::Toggle))
        .close_behavior(config.close_behavior)
        .style(config.style.clone())
        .info(UiStackInfo::new(UiKind::Menu).with_tag_value(MenuConfig::MENU_CONFIG_TAG, config))
        .show(|ui| egui_menus(ui, menus, state))
        .and_then(|inner| inner.inner)
}

/// The button showing the zoom in `rect`, which opens a menu of the zooms View → Zoom In and
/// Zoom Out step through, the one shown selected: the action of the one chosen.
fn zoom_button(ui: &mut Ui, rect: Rect, tool: &Tool, state: &dyn MenuState) -> Option<Action> {
    let zoom = state.zoom();
    let percent = |zoom: f32| (zoom * 100.0).round() as u16;
    let text = format!("{}%", percent(zoom));
    // As `button`'s: never focused, and pressing it never drags the window.
    let response = ui.interact(
        rect,
        ui.scope_id().with(tool.name),
        Sense::CLICK | Sense::DRAG,
    );
    response
        .widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}: {text}", tool.name)));
    let visuals = ui.visuals();
    let fill = if response.is_pointer_button_down_on() {
        visuals.widgets.active.weak_bg_fill
    } else if response.hovered() {
        visuals.widgets.hovered.weak_bg_fill
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    // Right-aligned, so the digits stay in place as the zoom gets a digit more or less.
    ui.painter().text(
        rect.right_center() - vec2(ZOOM_PADDING, 0.0),
        egui::Align2::RIGHT_CENTER,
        &text,
        egui::TextStyle::Body.resolve(ui.style()),
        visuals.text_color(),
    );
    let clicked = response.clicked();
    let response = response.on_hover_text(tool.name);
    let config = MenuConfig::find(ui);
    Popup::menu(&response)
        .open_memory(clicked.then_some(SetOpenCommand::Toggle))
        .close_behavior(config.close_behavior)
        .style(config.style.clone())
        .info(UiStackInfo::new(UiKind::Menu).with_tag_value(MenuConfig::MENU_CONFIG_TAG, config))
        .show(|ui| {
            let mut chosen = None;
            for z in ZOOMS {
                let on = percent(z) == percent(zoom);
                let item = egui::Button::selectable(on, format!("{}%", percent(z)));
                if ui.add(item).clicked() {
                    chosen = Some(Action::Zoom(percent(z)));
                }
            }
            chosen
        })
        .and_then(|inner| inner.inner)
}

/// The button of `tool` in `rect`: filled while hovered or pressed; while it is on (its
/// menu item checked: a toggle on, or a segment's mode in use), filled as pressed, its icon
/// in the accent color, but for [`PALETTE`]; grayed out while its menu item is. A segment's fill is inset in the
/// outline around the segments. Its response, and whether it was clicked. Pressing it never drags the
/// window.
fn button(
    ui: &mut Ui,
    rect: Rect,
    tool: &Tool,
    state: &dyn MenuState,
    platform: Platform,
) -> (Response, bool) {
    let enabled = state.enabled(tool.action);
    // Drags too, disabled as well, so that pressing it and moving doesn't drag the strip
    // below it, and the window with it: egui hands a drag on a button that only clicks to
    // the drag widget underneath. Never focused, as toolbar buttons aren't.
    let response = ui.interact(
        rect,
        ui.scope_id().with(tool.name),
        Sense::CLICK | Sense::DRAG,
    );
    let checked = state.checked(tool.action);
    let on = enabled && checked == Some(true);
    response.widget_info(|| {
        let role = if tool.segment {
            Role::RadioButton
        } else {
            Role::Button
        };
        let mut info = WidgetInfo::labeled(role, enabled, tool.name);
        // A toggle or a segment: screen readers tell whether it is on.
        if checked.is_some() {
            info.selected = Some(on);
        }
        info
    });
    let on = on && tool.icon != Icon::Palette;
    let visuals = ui.visuals();
    let hovered = enabled && response.hovered();
    let fill = if on || (enabled && response.is_pointer_button_down_on()) {
        visuals.widgets.active.weak_bg_fill
    } else if hovered {
        visuals.widgets.hovered.weak_bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if tool.segment {
        painter.rect_filled(rect.shrink(2.0), CornerRadius::same(4), fill);
    } else {
        painter.rect_filled(rect, CornerRadius::same(6), fill);
    }
    let color = if on {
        theme::accent(ui.ctx())
    } else if enabled {
        visuals.text_color()
    } else {
        visuals.weak_text_color().gamma_multiply(0.6)
    };
    draw_icon(painter, tool.icon, rect.center(), Stroke::new(1.3, color));
    let shortcut = Keymap::chord(tool.action)
        .map(|c| format!(" ({})", c.display(platform)))
        .unwrap_or_default();
    // The mode a segment stands for is chosen already while it is selected.
    let clicked = enabled && response.clicked() && !(tool.segment && on);
    (
        response.on_hover_text(format!("{}{shortcut}", tool.name)),
        clicked,
    )
}

/// `icon`, about 18 points wide, around `c`.
pub fn draw_icon(painter: &Painter, icon: Icon, c: Pos2, stroke: Stroke) {
    let pixels_per_point = painter.pixels_per_point();
    let frame = crisp_frame(pixels_per_point, c, vec2(18.0, 14.0));
    let c = frame.center();
    match icon {
        Icon::Open => {
            // As `folder`: 17 points wide and 13 tall with rounded corners, its tab at the
            // top left falling to the back in a soft shoulder; a line across where the front
            // begins.
            let px = |x: f32| pixel_center(pixels_per_point, c.x + x);
            let py = |y: f32| pixel_center(pixels_per_point, c.y + y);
            let (left, right) = (px(-8.5), px(8.5));
            let (top, back, front, bottom) = (py(-6.5), py(-4.0), py(-1.5), py(6.5));
            let mut outline = Vec::new();
            corner(&mut outline, pos2(left + 2.0, bottom - 2.0), 2.0, 90.0);
            corner(&mut outline, pos2(left + 1.5, top + 1.5), 1.5, 180.0);
            // The shoulder, from the tab's top down to the back's.
            let (from, to) = (pos2(c.x - 3.5, top), pos2(c.x - 0.5, back));
            let mid = (from.x + to.x) / 2.0;
            outline.extend(cubic(from, pos2(mid, top), pos2(mid, back), to));
            corner(&mut outline, pos2(right - 2.0, back + 2.0), 2.0, 270.0);
            corner(&mut outline, pos2(right - 2.0, bottom - 2.0), 2.0, 0.0);
            painter.add(egui::Shape::closed_line(outline, stroke));
            painter.hline(Rangef::new(left, right), front, stroke);
        }
        Icon::Undo | Icon::Redo => {
            // A line 12 points long that turns back below, 8 lower, its arrowhead at the end
            // above, to the left; redo is its mirror image.
            let side = if icon == Icon::Undo { 1.0 } else { -1.0 };
            let at = |x: f32, y: f32| pos2(c.x + side * x, pixel_center(pixels_per_point, c.y) + y);
            let mut points = vec![at(-7.0, -2.5), at(3.0, -2.5)];
            points.extend((1..12).map(|k| {
                let angle = (-90.0 + 15.0 * k as f32).to_radians();
                at(3.0 + 4.0 * angle.cos(), 1.5 + 4.0 * angle.sin())
            }));
            points.extend([at(3.0, 5.5), at(-2.0, 5.5)]);
            painter.line(points, stroke);
            painter.line(vec![at(-3.5, -6.0), at(-7.0, -2.5), at(-3.5, 1.0)], stroke);
        }
        Icon::Palette => {
            // As `sidebar.right`: 17 points wide and 13 tall, the panel's edge 5.5 from the
            // right.
            let px = |x: f32| pixel_center(pixels_per_point, c.x + x);
            let py = |y: f32| pixel_center(pixels_per_point, c.y + y);
            let outline = Rect::from_min_max(pos2(px(-8.5), py(-6.5)), pos2(px(8.5), py(6.5)));
            painter.rect_stroke(outline, CornerRadius::same(2), stroke, StrokeKind::Middle);
            painter.vline(
                px(3.0),
                Rangef::new(outline.top(), outline.bottom()),
                stroke,
            );
        }
        Icon::Graphical => {
            // Two boxes 4.5 points square over each other, a bar 8 points wide between.
            for dy in [-4.5, 4.5] {
                placeholder(painter, c + vec2(0.0, dy), stroke);
            }
            let y = pixel_center(pixels_per_point, c.y);
            painter.hline(Rangef::new(c.x - 4.0, c.x + 4.0), y, stroke);
        }
        Icon::Text => {
            // Two boxes beside each other, a slash 10 points tall between.
            for dx in [-5.5, 5.5] {
                placeholder(painter, c + vec2(dx, 0.0), stroke);
            }
            painter.line_segment([c + vec2(-1.8, 5.0), c + vec2(1.8, -5.0)], stroke);
        }
        Icon::FewerDecimals | Icon::MoreDecimals => {
            // The digits over an arrow 12 points long, 15 tall in all.
            let more = icon == Icon::MoreDecimals;
            painter.text(
                c - vec2(0.0, 3.0),
                egui::Align2::CENTER_CENTER,
                if more { ".00" } else { ".0" },
                egui::FontId::proportional(11.0),
                stroke.color,
            );
            let y = pixel_center(pixels_per_point, c.y + 5.5);
            let to = if more { 1.0 } else { -1.0 };
            painter.hline(Rangef::new(c.x - 6.0, c.x + 6.0), y, stroke);
            let tip = pos2(c.x + 6.0 * to, y);
            let barb = |dy: f32| tip + vec2(-2.5 * to, dy);
            painter.line(vec![barb(-2.5), tip, barb(2.5)], stroke);
        }
        Icon::Plot => {
            // Axes 15 points wide and 13 tall, a wave above them.
            let (left, bottom) = (
                pixel_center(pixels_per_point, c.x - 7.5),
                pixel_center(pixels_per_point, c.y + 6.5),
            );
            let corner = [
                pos2(left, bottom - 13.0),
                pos2(left, bottom),
                pos2(left + 15.0, bottom),
            ];
            painter.line(corner.to_vec(), stroke);
            let wave = cubic(
                c + vec2(-4.5, 2.5),
                c + vec2(-1.0, -12.5),
                c + vec2(2.5, 11.5),
                c + vec2(7.0, -5.0),
            );
            painter.line(wave.collect(), stroke);
        }
        Icon::ZoomLevel => {}
        Icon::ZoomOut | Icon::ZoomIn => {
            // The lens and its handle span 15 points, centered on `c`.
            let radius = 6.0;
            let lens = c + vec2(-1.5, -1.5);
            painter.circle_stroke(lens, radius, stroke);
            let along = vec2(FRAC_1_SQRT_2, FRAC_1_SQRT_2);
            painter.line_segment(
                [lens + along * (radius + 0.5), c + vec2(7.5, 7.5)],
                Stroke::new(stroke.width * 1.6, stroke.color),
            );
            let lens = pos2(
                pixel_center(pixels_per_point, lens.x),
                pixel_center(pixels_per_point, lens.y),
            );
            painter.hline(Rangef::new(lens.x - 3.0, lens.x + 3.0), lens.y, stroke);
            if icon == Icon::ZoomIn {
                painter.vline(lens.x, Rangef::new(lens.y - 3.0, lens.y + 3.0), stroke);
            }
        }
        Icon::Menu => {
            // Three lines 16 points wide, 5 apart.
            let line = Rangef::new(c.x - 8.0, c.x + 8.0);
            for dy in [-5.0, 0.0, 5.0] {
                painter.hline(line, pixel_center(pixels_per_point, c.y + dy), stroke);
            }
        }
    }
}

/// Adds a quarter circle to `points`, around `center` with `radius`, clockwise on the
/// screen from `from` degrees (0 to the right, 90 down).
fn corner(points: &mut Vec<Pos2>, center: Pos2, radius: f32, from: f32) {
    const STEPS: usize = 6;
    points.extend((0..=STEPS).map(|k| {
        let angle = (from + 90.0 * k as f32 / STEPS as f32).to_radians();
        center + radius * vec2(angle.cos(), angle.sin())
    }));
}

/// Points along the cubic Bézier curve from `a` to `d`, `b` and `c` its control points.
fn cubic(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> impl Iterator<Item = Pos2> {
    const STEPS: usize = 8;
    (0..=STEPS).map(move |k| {
        let t = k as f32 / STEPS as f32;
        let u = 1.0 - t;
        let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let v = [a, b, c, d]
            .iter()
            .zip(weights)
            .fold(Vec2::ZERO, |sum, (p, w)| sum + p.to_vec2() * w);
        v.to_pos2()
    })
}

/// A box 4.5 points square around `c`, as the editor draws an empty place.
fn placeholder(painter: &Painter, c: Pos2, stroke: Stroke) {
    let frame = crisp_frame(painter.pixels_per_point(), c, Vec2::splat(4.5));
    painter.rect_stroke(frame, 0.0, stroke, StrokeKind::Middle);
}

/// A rect about `size` around `c` whose edges lie on pixel centers, as egui puts thin
/// strokes, and which stays centered on `c` (to the nearest half pixel). egui would move each
/// edge to a pixel center on its own, the left one right and the top one up, say, so the
/// icon would sit half a pixel off its button's center.
fn crisp_frame(pixels_per_point: f32, c: Pos2, size: Vec2) -> Rect {
    let half_pixel = |v: f32| (v * pixels_per_point * 2.0).round() / (pixels_per_point * 2.0);
    let center = pos2(half_pixel(c.x), half_pixel(c.y));
    let min = pos2(
        pixel_center(pixels_per_point, center.x - size.x / 2.0),
        pixel_center(pixels_per_point, center.y - size.y / 2.0),
    );
    Rect::from_min_max(min, center + (center - min))
}

/// The pixel center nearest to `v`, in points, where egui puts a thin stroke.
fn pixel_center(pixels_per_point: f32, v: f32) -> f32 {
    ((v * pixels_per_point - 0.5).round() + 0.5) / pixels_per_point
}

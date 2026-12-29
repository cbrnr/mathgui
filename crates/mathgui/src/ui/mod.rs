//! Pieces of the window: the header bar on macOS and its toolbar buttons, the worksheet,
//! the question about unsaved changes and notices, the light and dark looks, push buttons,
//! the egui-drawn menus and windows, the Settings window, the window that lists what the
//! language has built in, and which of the windows is in
//! front.

pub mod built_ins;
pub mod dialogs;
pub mod focus;
pub mod fonts;
pub mod format;
pub mod menus;
pub mod palette;
pub mod picture;
pub mod push_button;
pub mod settings;
pub mod sheet;
pub mod theme;
pub mod title_bar;
pub mod toolbar;

use eframe::egui::{self, Color32, Context, Label, RichText};

/// A description below a setting: dimmed, smaller than the body text (12 points, so it
/// reads as secondary to the label above it, as macOS and Windows write such text in
/// dialogs), and wrapped at the width it has.
pub fn hint(text: &str) -> Label {
    Label::new(RichText::new(text).size(12.0).weak()).wrap()
}

/// `text` as the text of a window's title: as large as body text, as the system's titles
/// are (egui's are headings), in the interface's font.
pub fn title_text(text: &str) -> RichText {
    RichText::new(text).text_style(eframe::egui::TextStyle::Body)
}

/// `text` as the title of `overlay`'s window, which has a close button. egui centers a title
/// between the left edge and the close button, so the title would sit off the window's
/// center by half the button; an empty space as wide as the button before the text puts it
/// back. Where the window (as wide as last frame) has no room for that space, it is left
/// out, so the title is not cut short for it.
///
/// On macOS, where the close button is MathGUI's, at the left ([`OverlayWindow`]), the title
/// keeps the button's room before it, and the balancing space goes after it.
pub fn window_title(ctx: &egui::Context, overlay: Overlay, text: &str) -> egui::Atoms<'static> {
    let style = ctx.global_style();
    // As tall as egui's close button, which is as tall as a heading's row.
    let size = ctx.fonts_mut(|f| f.row_height(&egui::TextStyle::Heading.resolve(&style)));
    let text_width = ctx.fonts_mut(|f| {
        let font = egui::TextStyle::Body.resolve(&style);
        f.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
            .size()
            .x
    });
    // The title bar's atoms: a grow, the space, the text, a grow and the close button.
    let needed = text_width + 2.0 * size + 4.0 * style.spacing.item_spacing.x;
    let room = ctx.memory(|m| m.area_rect(overlay.id())).map(|rect| {
        rect.width()
            - f32::from(theme::TITLE_MARGIN.left)
            - f32::from(theme::TITLE_MARGIN.right)
            - 2.0 * style.visuals.window_stroke.width
    });
    let mut balance = egui::Atoms::default();
    if room.is_none_or(|room| room >= needed) {
        balance.push_right(egui::Atom::custom(
            egui::IdSalt::new("title balance"),
            egui::Vec2::splat(size),
        ));
    }
    let mut atoms = egui::Atoms::default();
    if theme::CLOSE_AT_LEFT {
        atoms.push_right(egui::Atom::custom(
            egui::IdSalt::new("title close"),
            egui::Vec2::splat(size),
        ));
        atoms.push_right(title_text(text));
        atoms.extend_right(balance);
    } else {
        atoms.extend_right(balance);
        atoms.push_right(title_text(text));
    }
    atoms
}

/// Showing an [`Overlay`]'s window.
pub trait OverlayWindow<'a> {
    /// Shows the window as `overlay`'s (its id), while `open`, with a close button that
    /// clears `open`: at the left end of its title bar on macOS, as the system's are
    /// ([`theme::CLOSE_AT_LEFT`]), egui's at the right elsewhere. Its title comes from
    /// [`window_title`], which leaves the button room; its title frame is
    /// [`theme::title_frame`], and it doesn't collapse.
    ///
    /// egui has no place for its button but the right, so on macOS the window is shown
    /// without one and MathGUI's is drawn on its title bar. The window fades in and out as
    /// egui's do: MathGUI's button fades in with it, and once closed the window is still
    /// shown, without taking clicks, while everything on its layer fades out.
    fn show_overlay<R>(
        self,
        ctx: &Context,
        overlay: Overlay,
        open: &'a mut bool,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> Option<egui::InnerResponse<Option<R>>>;
}

impl<'a> OverlayWindow<'a> for egui::Window<'a> {
    fn show_overlay<R>(
        self,
        ctx: &Context,
        overlay: Overlay,
        open: &'a mut bool,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> Option<egui::InnerResponse<Option<R>>> {
        let id = overlay.id();
        let window = self
            .id(id)
            .title_frame(theme::title_frame(ctx))
            .collapsible(false);
        if !theme::CLOSE_AT_LEFT {
            return window.open(open).show(ctx, add_contents);
        }
        // As egui fades out a window with its own close button.
        let opacity = ctx.animate_bool_with_easing(
            id.with("mathgui fade-out"),
            *open,
            egui::emath::easing::cubic_out,
        );
        if opacity <= 0.0 {
            return None;
        }
        let closing = !*open;
        // egui measures a window in an invisible frame before it shows it.
        let measured = egui::AreaState::load(ctx, id).is_some_and(|s| s.size.is_some());
        let shown = window.interactable(!closing).show(ctx, add_contents)?;
        if !measured {
            return Some(shown);
        }
        let style = ctx.global_style();
        let rect = shown.response.rect;
        let stroke = style.visuals.window_stroke.width;
        let bar = egui::Rect::from_min_size(
            rect.min + egui::Vec2::splat(stroke),
            egui::vec2(rect.width() - 2.0 * stroke, theme::title_height(ctx)),
        );
        // On the window's layer, after its title bar, so the button is drawn over it and
        // takes the clicks the title bar would (dragging the window).
        let mut ui = egui::Ui::new(
            ctx.clone(),
            id.with("close"),
            egui::UiBuilder::new()
                .layer_id(shown.response.layer_id)
                .max_rect(bar),
        );
        ui.set_clip_rect(rect);
        // Faded in as egui fades in the window.
        if let Some(since) = egui::AreaState::load(ctx, id).and_then(|s| s.last_became_visible_at) {
            let age = ctx.input(|i| (i.time - since) as f32 + i.predicted_dt * 0.5);
            let opacity = egui::remap_clamp(age, 0.0..=style.animation_time, 0.0..=1.0);
            ui.multiply_opacity(egui::emath::easing::quadratic_out(opacity));
        }
        if theme::close_button(&mut ui, bar, &style) {
            *open = false;
        }
        if closing {
            // The window, its title bar and MathGUI's button, all on the window's layer.
            ctx.graphics_mut(|g| {
                let shapes = g.entry(shown.response.layer_id);
                for i in 0..shapes.next_idx().0 {
                    shapes.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                        egui::epaint::shape_transform::adjust_colors(&mut s.shape, move |c| {
                            if *c != Color32::PLACEHOLDER {
                                *c = c.gamma_multiply(opacity);
                            }
                        });
                    });
                }
            });
        }
        Some(shown)
    }
}

/// The windows over the worksheet, which Esc and ⌘W close while active (see
/// [`focus::Windows`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Overlay {
    Settings,
    /// Worksheet Format.
    Format,
    Shortcuts,
    /// Constants, Functions, and Units.
    BuiltIns,
    About,
}

impl Overlay {
    pub const ALL: [Overlay; 5] = [
        Overlay::Settings,
        Overlay::Format,
        Overlay::Shortcuts,
        Overlay::BuiltIns,
        Overlay::About,
    ];

    /// The window's id, which also names its layer, so the one in front can be found.
    pub fn id(self) -> eframe::egui::Id {
        eframe::egui::Id::unique(("mathgui overlay", self))
    }

    /// Puts the window in the middle of the main window each time it opens (`open` turns
    /// true, or it is called again after a frame without), as the system's dialogs are,
    /// wherever it was dragged to before (egui would keep that place, across runs too).
    /// Call it before the window is shown.
    ///
    /// The place is set in egui's memory, by the window's size, so that the window keeps
    /// its pivot (left top) and a resizable one grows toward the dragged edge only; set
    /// from the window's position (`current_pos`) it would be undone, as egui takes a
    /// window moved by its title bar from memory. A window takes a few frames to grow to
    /// its content (one opened for the first time is measured in an invisible frame
    /// first), so it is centered again while its size changes, for a few frames at most.
    pub fn center_on_open(self, ctx: &eframe::egui::Context, open: bool) {
        use eframe::egui::{AreaState, LayerId, Order, Vec2};
        /// Frames after opening in which the window is centered again if its size changed.
        const SETTLE_FRAMES: u8 = 10;
        #[derive(Clone, Copy, Default)]
        struct Centering {
            was_open: bool,
            /// The frame it was last called in.
            frame: u64,
            frames_left: u8,
            size: Option<Vec2>,
        }
        let key = self.id().with("centering");
        let mut centering: Centering = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
        let frame = ctx.cumulative_frame_nr();
        let was_open = centering.was_open && centering.frame + 1 == frame;
        if open && !was_open {
            centering.frames_left = SETTLE_FRAMES;
            centering.size = None;
        }
        centering.was_open = open;
        centering.frame = frame;
        if !open {
            centering.frames_left = 0;
        }
        if centering.frames_left > 0 {
            centering.frames_left -= 1;
            if let Some(mut state) = AreaState::load(ctx, self.id())
                && let Some(size) = state.size
            {
                if centering.size == Some(size) {
                    // Settled; dragging is the user's from here.
                    centering.frames_left = 0;
                } else {
                    centering.size = Some(size);
                    state.set_left_top_pos(ctx.content_rect().center() - size / 2.0);
                    let layer = LayerId::new(Order::Middle, self.id());
                    ctx.memory_mut(|m| m.areas_mut().set_state(layer, state));
                    ctx.request_repaint();
                }
            } else {
                // Not measured yet.
                ctx.request_repaint();
            }
        }
        ctx.data_mut(|d| d.insert_temp(key, centering));
    }

    /// Whether the window shows this frame: while `open`, and as it fades out, drawn last
    /// frame. What only its contents need, such as text measured for its width, is worth
    /// computing only then: egui lays text out again whenever its fonts change.
    pub fn shows(self, ctx: &eframe::egui::Context, open: bool) -> bool {
        let layer = eframe::egui::LayerId::new(eframe::egui::Order::Middle, self.id());
        open || ctx.memory(|m| m.areas().visible_last_frame(&layer))
    }

    /// Brings the window in front of the others, as choosing an open one again does.
    pub fn bring_to_front(self, ctx: &eframe::egui::Context) {
        ctx.move_to_top(eframe::egui::LayerId::new(
            eframe::egui::Order::Middle,
            self.id(),
        ));
    }
}

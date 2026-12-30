//! The result of the formula edited, beside its frame.
//!
//! Inside the frame is only what was typed. The result is to the right of it, in a muted color
//! and whole, also where the formula asks for a unit (`v = km/h` has `3.6 km/h` beside it), and
//! follows the typing. While the text can't be read as a formula, the last result stays,
//! dimmed, so that it doesn't flicker with every key; one that fails has none, but its error.

use eframe::egui::{self, Id, Rect, Sense, Ui, pos2, vec2};
use mathgui_core::typeset;
use mathgui_layout::layout_as;

use super::{Colors, FONT_SIZE, Sheet, Shown, paint_items, text};

/// The gap between the frame and the result, in points at 100 %.
const GAP: f32 = 6.0;

/// The result last shown beside a formula being edited.
pub(super) struct Live {
    /// The formula's id.
    pub id: u64,
    value: String,
    /// Whether the formula can't be read any more as it is now.
    unfinished: bool,
    /// Where it was drawn, on the screen.
    pub rect: Rect,
}

impl Sheet {
    /// Forgets the result beside a formula that is no longer edited.
    pub(super) fn forget_live(&mut self) {
        let edited = self.editing.map(|(id, _)| id);
        self.live.take_if(|live| Some(live.id) != edited);
    }

    /// Draws the result of formula `index`, which is edited, beside its frame `outer`, on its
    /// baseline. Returns the response of the result, which moves and selects the formula as its
    /// frame does.
    pub(super) fn show_live(
        &mut self,
        ui: &Ui,
        index: usize,
        outer: Rect,
        colors: &Colors,
    ) -> Option<egui::Response> {
        self.follow_live(index);
        let look = self.look();
        let region = &self.state.worksheet.regions[index];
        let baseline = self.on_screen(pos2(region.x, region.y)).y;
        let zoom = self.zoom;
        let live = self.live.as_mut()?;
        let row = typeset::result(&live.value, look.imaginary);
        let result = layout_as(&self.fonts.math, &row, FONT_SIZE, look.decimal);
        let origin = pos2(outer.right() + GAP * zoom, baseline);
        let rect = Rect::from_min_max(
            origin - vec2(0.0, result.ascent * zoom),
            origin + vec2(result.width, result.descent) * zoom,
        );
        let color = if live.unfinished || self.outdated {
            colors.unit.gamma_multiply(0.5)
        } else {
            colors.unit
        };
        paint_items(ui.painter(), &result.items, origin, zoom, |_| color);
        live.rect = rect;
        let id = Id::unique(("mathgui live result", live.id));
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let label = format!("Result: {}", live.value);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
        Some(response)
    }

    /// Brings the result beside formula `index` up to date with what was last computed.
    fn follow_live(&mut self, index: usize) {
        let id = self.state.ids[index];
        if text(&self.state.worksheet.regions[index]).trim().is_empty() {
            self.live = None;
            return;
        }
        // Until its text is computed, the last result stays as it is.
        let Some(outcome) = self.outcome(index) else {
            return;
        };
        if outcome.statement.is_none() {
            if let Some(live) = &mut self.live {
                live.unfinished = true;
            }
            return;
        }
        self.live = match self.shown(index) {
            Shown::Value(value) => Some(Live {
                id,
                value,
                unfinished: false,
                rect: Rect::NOTHING,
            }),
            Shown::Error(_) | Shown::Nothing => None,
        };
    }
}

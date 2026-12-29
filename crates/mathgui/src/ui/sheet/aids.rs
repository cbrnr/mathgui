//! Help while a formula is read or edited, which is never exported: where a name comes from,
//! and in text mode the partner of the bracket at the caret.

use eframe::egui::text::CCursor;
use eframe::egui::{self, Color32, Pos2, Rect, RectAlign, Sense, Ui, pos2, vec2};
use mathgui_core::definitions::{Use, definition, uses};
use mathgui_core::marks::{self, Mark};
use mathgui_core::rows::{Caret, Row};
use mathgui_core::worksheet::Content;
use mathgui_core::{parts, typeset};
use mathgui_layout::Formula;

use super::{Colors, EDGE, Sheet, Shown, Typeset, draw_outline, text};

/// How long the caret is on a name before the region that defines it is outlined, in seconds:
/// not at every name typed.
const REST: f64 = 0.5;

/// A name whose definition is shown.
pub(super) struct Named {
    /// The formula it is in.
    id: u64,
    name: String,
    /// The region that defines it.
    definition: usize,
    /// The formula's widget and where the name is on the screen, if it is pointed at: its value
    /// is shown there.
    pointed: Option<(egui::Id, Rect)>,
}

/// The names whose definitions are shown, and what tells when.
#[derive(Default)]
pub(super) struct Names {
    /// In this frame, by the regions drawn so far.
    shown: Vec<Named>,
    /// The formula and the name pointed at in the last frame, if its value was shown.
    last: Option<(u64, String)>,
    /// The formula and the name the caret is on, and since when.
    resting: Option<(u64, String, f64)>,
}

/// A name in a formula, and its rectangle on the screen.
type Placed = (String, Rect);

/// The name of formula `text` that `hit` takes, by what it marks in the formula drawn from
/// `rows` and by the rectangle that is around it, in points from the formula's baseline.
fn name_in(
    rows: &Row,
    text: &str,
    formula: &Formula,
    hit: impl Fn(&Mark, Rect) -> bool,
) -> Option<Placed> {
    uses(text).into_iter().find_map(|Use { name, place }| {
        let mark = marks::exactly(rows, text, &place)?;
        let (left, right, _) = formula.below(&mark)?;
        let row = formula.row_box(&mark.path)?;
        let rect = Rect::from_min_max(pos2(left, row.top), pos2(right, row.bottom));
        hit(&mark, rect).then_some((name, rect))
    })
}

/// Whether `caret` is in or beside what `mark` names.
fn touches(mark: &Mark, caret: &Caret) -> bool {
    let Some(rest) = caret.path.strip_prefix(mark.path.as_slice()) else {
        return false;
    };
    match rest.first() {
        None => (mark.nodes.start..=mark.nodes.end).contains(&caret.offset),
        // In its subscript.
        Some(step) => mark.nodes.contains(&step.node),
    }
}

impl Sheet {
    /// Shows the value of the name that the pointer is on in formula `index`, drawn from `rows`
    /// as `formula` with its baseline's beginning at `origin`, while `response` is pointed at;
    /// and with the caret at `caret`, where the name there is defined.
    pub(super) fn show_names(
        &mut self,
        index: usize,
        rows: &Row,
        formula: &Formula,
        origin: Pos2,
        response: &egui::Response,
        caret: Option<&Caret>,
    ) {
        let zoom = self.zoom;
        let text = text(&self.state.worksheet.regions[index]);
        let pointer = response.hover_pos().map(|p| (p - origin) / zoom);
        let pointed = pointer
            .and_then(|p| name_in(rows, text, formula, |_, rect| rect.contains(p.to_pos2())))
            .map(|(name, rect)| {
                let place = |p: Pos2| origin + p.to_vec2() * zoom;
                (name, Rect::from_min_max(place(rect.min), place(rect.max)))
            });
        let resting = caret
            .and_then(|caret| name_in(rows, text, formula, |mark, _| touches(mark, caret)))
            .map(|(name, _)| name);
        self.name_pointed(index, pointed, response);
        if caret.is_some() {
            self.name_resting(index, resting, &response.ctx);
        }
    }

    /// As [`Sheet::show_names`] in text mode's field `output`, which holds `text`.
    pub(super) fn show_names_in_text(
        &mut self,
        index: usize,
        text: &str,
        output: &egui::text_edit::TextEditOutput,
        focused: bool,
    ) {
        let response: &egui::Response = &output.response.response;
        let chars = |byte: usize| text[..byte].chars().count();
        let names = uses(text).into_iter().map(|Use { name, place }| {
            let place = chars(place.start)..chars(place.end);
            let [from, to] = [place.start, place.end].map(|c| char_rect(output, c));
            (name, place, from.union(to))
        });
        let names: Vec<_> = names.collect();
        let pointer = response.hover_pos();
        let pointed = names
            .iter()
            .find(|(.., rect)| pointer.is_some_and(|p| rect.contains(p)))
            .map(|(name, _, rect)| (name.clone(), *rect));
        self.name_pointed(index, pointed, response);
        if focused {
            let caret = output
                .cursor_range
                .map(|range| usize::from(range.primary.index));
            let at = |place: &std::ops::Range<usize>| {
                caret.is_some_and(|c| (place.start..=place.end).contains(&c))
            };
            let resting = names.iter().find(|(_, place, _)| at(place));
            let resting = resting.map(|(name, ..)| name.clone());
            self.name_resting(index, resting, &response.ctx);
        }
    }

    fn name_pointed(&mut self, index: usize, name: Option<Placed>, response: &egui::Response) {
        let id = self.state.ids[index];
        let Some((name, rect)) = name else {
            return;
        };
        // Once it is shown, small movements on the name leave it.
        let stays = self.names.last.as_ref() == Some(&(id, name.clone()));
        let pressed = response.ctx.input(|i| i.pointer.any_down());
        if pressed || !(stays || egui::Tooltip::should_show_tooltip(response, false)) {
            return;
        }
        if let Some(definition) = definition(&self.state.worksheet, index, &name) {
            self.names.shown.push(Named {
                id,
                name,
                definition,
                pointed: Some((response.id, rect)),
            });
        }
    }

    fn name_resting(&mut self, index: usize, name: Option<String>, ctx: &egui::Context) {
        let id = self.state.ids[index];
        let Some(name) = name else {
            self.names.resting = None;
            return;
        };
        let now = ctx.input(|i| i.time);
        let since = match &self.names.resting {
            Some((i, n, since)) if (*i, n) == (id, &name) => *since,
            _ => now,
        };
        self.names.resting = Some((id, name.clone(), since));
        let left = REST - (now - since);
        if left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        } else if let Some(definition) = definition(&self.state.worksheet, index, &name) {
            self.names.shown.push(Named {
                id,
                name,
                definition,
                pointed: None,
            });
        }
    }

    /// Outlines the regions that define the names found while the regions were drawn, and shows
    /// the value of the one pointed at above it, unless `covered` by something else.
    pub(super) fn draw_definitions(&mut self, ui: &Ui, colors: &Colors, covered: bool) {
        self.names.last = None;
        for named in std::mem::take(&mut self.names.shown) {
            if covered {
                continue;
            }
            if let Some(drawn) = self.drawn(self.state.ids[named.definition]) {
                let outer = drawn.rect.expand(EDGE * self.zoom);
                draw_outline(ui.painter(), outer, self.zoom, colors.active);
            }
            if let Some((widget, rect)) = named.pointed {
                self.show_definition(ui, &named, widget, rect, colors);
                self.names.last = Some((named.id, named.name));
            }
        }
    }

    /// The tooltip of `widget` at `rect` that says what `named` stands for: a variable's value, a
    /// function's definition. It is above, as an error's message is below.
    fn show_definition(
        &self,
        ui: &Ui,
        named: &Named,
        widget: egui::Id,
        rect: Rect,
        colors: &Colors,
    ) {
        let index = named.definition;
        let outcome = self.outcome(index);
        let value = outcome.and_then(|o| o.defined(self.format_of(index)));
        let notation = self.look().notation();
        let (typeset, label) = match value {
            Some(value) => {
                let label = format!("{} = {value}", named.name);
                let rows = typeset::formula(&format!("{} =", named.name), notation.imaginary);
                let shown = Shown::Value(value);
                (Typeset::math(&self.fonts, &rows, &shown, notation), label)
            }
            None => {
                let Content::Math(text) = &self.state.worksheet.regions[index].content else {
                    return;
                };
                let rows = self.rows_for(self.state.ids[index], text);
                (
                    Typeset::math(&self.fonts, &rows, &Shown::Nothing, notation),
                    text.clone(),
                )
            }
        };
        let id = egui::Id::unique(("mathgui definition", named.id));
        let layer = ui.layer_id();
        egui::Tooltip::always_open(ui.ctx().clone(), layer, widget, rect)
            .popup
            // Its own: with the widget's, it would be missing from the accessibility tree.
            .id(id)
            .align(RectAlign::TOP_START)
            .interactable(false)
            .show(|ui| {
                let (place, response) = ui.allocate_exact_size(typeset.size(), Sense::hover());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, true, label.as_str())
                });
                let inks = self.inks(&Shown::Nothing, colors);
                typeset.paint(ui.painter(), place.min, 1.0, &inks);
            });
    }
}

/// Where the caret is before character `index` of `output`'s text, on the screen.
fn char_rect(output: &egui::text_edit::TextEditOutput, index: usize) -> Rect {
    let rect = output.galley.pos_from_cursor(CCursor::new(index));
    rect.translate(output.galley_pos.to_vec2())
}

/// Marks the bracket beside the caret in text mode's field `output`, which holds `text`, and
/// its partner; one without a partner in the color of errors.
pub(super) fn mark_brackets(
    ui: &Ui,
    output: &egui::text_edit::TextEditOutput,
    text: &str,
    colors: &Colors,
) {
    let caret = output.cursor_range.filter(|range| range.is_empty());
    let caret = caret.map(|range| usize::from(range.primary.index));
    let Some((at, partner)) = caret.and_then(|caret| parts::brackets_at(text, caret)) else {
        return;
    };
    let color = match partner {
        Some(_) => colors.active,
        None => colors.error,
    };
    let mark = |index: usize, color: Color32| {
        let [from, to] = [index, index + 1].map(|c| char_rect(output, c));
        let rect = Rect::from_min_max(from.min, to.max).shrink2(vec2(0.0, 1.0));
        ui.painter()
            .rect_filled(rect, 2.0, color.gamma_multiply(0.3));
    };
    for index in std::iter::once(at).chain(partner) {
        mark(index, color);
    }
}

//! Plots on the page, and the panel they are edited in.
//!
//! A double-click on a plot (its tooltip says so), or Return with it selected, edits it: a panel below it, over
//! whatever is there, lists its formulas with their colors, a line for the next one after them,
//! and what is said about the axes, with what they show by themselves where nothing is. One of
//! these texts is edited at a time (`Sheet::field`), a formula graphically or as text as any
//! other, the rest as text; a click or Tab goes to another, as does a click on the axes' numbers
//! and names in the plot. Return goes to the next formula, and from the empty line at the
//! end leaves the plot; Backspace in an empty formula removes it.
//!
//! At the right of each formula is what the legend says in its place, and a click on its color
//! opens a menu of colors and lines. A right click on the plot has its logarithmic axes, the
//! same scale on both, axes that cross at the origin, and the grid ([`PlotOption`]).
//!
//! The plot follows the typing. While the formula typed can't be drawn, which it can't for
//! most of the time, the plot stays as it was, the curve dimmed.

use std::rc::Rc;

use eframe::egui::{
    self, Color32, Context, CursorIcon, FontId, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, pos2, vec2,
};
use mathgui_core::ast::{Shape, Unit};
use mathgui_core::look::Notation;
use mathgui_core::parse::parse_graph;
use mathgui_core::plot::{COLORS, Curve, Field, Line, Name, Plot, Said, Scale, Traced};
use mathgui_core::print::{tidy, tidy_graph, tidy_unit};
use mathgui_core::rows::Caret;
use mathgui_core::value::format_real;
use mathgui_core::worksheet::{Content, Region};
use mathgui_layout::{Graphic, layout_plot};

use super::{
    Colors, EDGE, FONT_SIZE, MARGIN, Sheet, Shown, Typeset, baseline, caret_to, colored,
    error_tooltip, select_clicked_operand, snap, text_mode_levels, tidy_text,
};
use crate::action::PlotOption;
use crate::settings::FormulaMode;

/// The size of a new plot, in points.
const SIZE: Vec2 = vec2(320.0, 200.0);

/// The panel's least width, and the room between its edge and what is in it.
const WIDTH: f32 = 384.0;
const PADDING: f32 = 8.0;

/// The least height of a formula's line, and the room above and below the formula in it.
const LINE: f32 = 26.0;
const AROUND: f32 = 4.0;

/// The room at the left of a formula, for its color.
const SIGN: f32 = 24.0;

/// The width of a curve's legend text, at the right of its formula.
const LABEL: f32 = 96.0;

/// What the colors are called, in their order.
const COLOR_NAMES: [&str; COLORS as usize] = [
    "Blue", "Orange", "Teal", "Violet", "Ochre", "Pink", "Green", "Red", "Gray",
];

/// The height of the texts about the axes, of what they are called above them, and of the line
/// at the bottom; the room between two of them, and before the first, for the axis's name.
const BOX: f32 = 20.0;
const HEAD: f32 = 16.0;
const GAP: f32 = 6.0;
const AXIS: f32 = 16.0;

/// The size of the panel's small text.
const SMALL: f32 = 12.0;

/// How much of the room each of the texts about an axis has (see [`Said::ALL`]).
const SHARES: [f32; 5] = [0.18, 0.18, 0.18, 0.15, 0.31];

/// What a formula yet to be typed may look like.
const EXAMPLES: &str = "f(x) for x in 0..10,  or  0 -> Z";

/// What a plot pointed at says.
const EDIT_HINT: &str = "Double-click to edit the plot.";

/// How strong the color of a curve is whose formula, as it is now, can't be drawn.
const DIMMED: f32 = 0.35;

/// The plot edited as it was last drawn without an error in the text edited, and what that
/// was found from, to find it again once one of them differs.
pub(super) struct Sound {
    key: (Option<u64>, Option<Field>, [f32; 2], Notation),
    plot: Plot,
    traced: Traced,
    typeset: Rc<Typeset>,
}

/// The id of the text field of `field` of the plot `id`.
pub(super) fn field_id(id: u64, field: Field) -> Id {
    Id::unique(("mathgui plot field", id, field))
}

/// Whether `field` holds a formula, not a unit or a name.
pub(super) fn is_formula(field: Field) -> bool {
    matches!(
        field,
        Field::Curve(_)
            | Field::X(Said::From | Said::To | Said::Step)
            | Field::Y(Said::From | Said::To | Said::Step)
    )
}

/// What `field` is called, for screen readers.
fn name(field: Field) -> String {
    match field {
        Field::Curve(index) => format!("Formula {}", index + 1),
        Field::Label(index) => format!("Legend {}", index + 1),
        Field::X(said) => format!("x Axis {}", title(said)),
        Field::Y(said) => format!("y Axis {}", title(said)),
    }
}

fn title(said: Said) -> &'static str {
    match said {
        Said::From => "From",
        Said::To => "To",
        Said::Step => "Step",
        Said::Unit => "Unit",
        Said::Name => "Name",
    }
}

/// What an axis has for `said` by itself, as it would be typed.
fn automatic(scale: &Scale, said: Said) -> String {
    let quantity = |number: f64, unit: Option<&Unit>| {
        // As many digits as tell it, not all that a common scale gives it.
        let short = format!("{number:.3e}").parse().unwrap_or(number);
        let number = format_real(short);
        match unit {
            Some(unit) => format!("{number} {unit}"),
            None => number,
        }
    };
    match said {
        Said::From => quantity(scale.from, scale.unit.as_ref()),
        Said::To => quantity(scale.to, scale.unit.as_ref()),
        Said::Step => scale.step().map_or_else(
            || "auto".into(),
            |(step, unit)| quantity(step, unit.as_ref()),
        ),
        Said::Unit => scale
            .unit
            .as_ref()
            .map_or_else(|| "none".into(), ToString::to_string),
        Said::Name => match &scale.name {
            Some(Name::Formula(name) | Name::Text(name)) => name.clone(),
            None => "none".into(),
        },
    }
}

/// Whether what is in `field` can be drawn.
fn is_sound(traced: &Traced, field: Option<Field>) -> bool {
    match field {
        Some(Field::Curve(index)) => !matches!(traced.traces.get(index), Some(Some(Err(_)))),
        Some(Field::X(_) | Field::Y(_)) => traced.axis_errors.is_empty(),
        Some(Field::Label(_)) | None => true,
    }
}

fn line_title(line: Line) -> &'static str {
    match line {
        Line::Solid => "Line",
        Line::Dashed => "Dashed Line",
        Line::Points => "Points",
        Line::Both => "Line with Points",
    }
}

/// Draws a piece of a curve in the color and the line it has, `width` long around `middle`.
fn sample(painter: &egui::Painter, middle: Pos2, width: f32, zoom: f32, line: Line, ink: Color32) {
    let half = width / 2.0;
    let stretch = |from: f32, to: f32| {
        let rect = Rect::from_min_max(
            middle + vec2(from, -1.5 * zoom),
            middle + vec2(to, 1.5 * zoom),
        );
        painter.rect_filled(rect, 1.0, ink);
    };
    match line {
        Line::Solid => stretch(-half, half),
        Line::Dashed => {
            stretch(-half, -0.2 * half);
            stretch(0.2 * half, half);
        }
        Line::Points => {
            for at in [-0.7 * half, 0.7 * half] {
                painter.circle_filled(middle + vec2(at, 0.0), 2.2 * zoom, ink);
            }
        }
        Line::Both => {
            stretch(-half, half);
            painter.circle_filled(middle, 3.2 * zoom, ink);
        }
    }
}

/// The text that a click at `at`, in points from the plot's left top corner, means: below the
/// x axis those about it, at the left of the y axis and above the frame those about that one,
/// and in the legend a curve's.
fn field_at(graphic: &Graphic, at: Vec2) -> Option<Field> {
    let entry = graphic.legend.iter().find(|(_, rect)| {
        at.x >= rect.left && at.x <= rect.right && at.y >= rect.top && at.y <= rect.bottom
    });
    if let Some((curve, _)) = entry {
        return Some(Field::Label(*curve));
    }
    let frame = &graphic.frame;
    let numbers = 16.0;
    if at.y < frame.top {
        return Some(Field::Y(Said::Name));
    }
    let [axis_x, axis_y] = graphic.cross;
    // An axis inside the frame has only its numbers beside it.
    let widest = if axis_x > frame.left + 0.5 {
        28.0
    } else {
        f32::INFINITY
    };
    if at.x < axis_x && at.x >= axis_x - widest && at.y <= frame.bottom {
        let upper = at.y < (frame.top + frame.bottom) / 2.0;
        return Some(Field::Y(if upper { Said::To } else { Said::From }));
    }
    if at.y <= axis_y || at.y > axis_y + 2.0 * numbers {
        return None;
    }
    if at.y > axis_y + numbers {
        // There its name is at its end alone.
        let named = axis_y > frame.bottom - 0.5 || at.x > frame.right - 60.0;
        return named.then_some(Field::X(Said::Name));
    }
    let left = at.x < (frame.left + frame.right) / 2.0;
    Some(Field::X(if left { Said::From } else { Said::To }))
}

/// A line of the panel's list, laid out: its formula, if it isn't edited as text, where the
/// line begins below the first one's top, and its height.
struct Listed {
    typeset: Option<Typeset>,
    top: f32,
    height: f32,
}

impl Sheet {
    /// Puts an empty plot at the insertion point, or below the regions, and edits its first
    /// formula.
    pub fn insert_plot(&mut self, ctx: &Context) {
        let at = self
            .point
            .map_or_else(|| self.free_place(), |point| self.picture_place(point));
        let room = self.room_right(at.x);
        let width = SIZE.x.min(snap(pos2(room, 0.0)).x).max(super::LEAST_PLOT.x);
        self.deselect(ctx);
        let id = self.new_id();
        self.group += 1;
        let group = self.group;
        self.change(Some(group), |state| {
            state.worksheet.regions.push(Region {
                rounding: None,
                powers: None,
                highlight: None,
                x: at.x,
                y: at.y,
                content: Content::Plot(Box::new(Plot::new(width, SIZE.y))),
            });
            state.ids.push(id);
        });
        self.edit_field(ctx, id, Field::Curve(0), None);
        // Typing in it is undone with it, as for any region begun.
        self.group = group;
        self.editing = Some((id, group));
    }

    /// Region `index` if it is a plot.
    fn plot(&self, index: usize) -> Option<&Plot> {
        match &self.state.worksheet.regions.get(index)?.content {
            Content::Plot(plot) => Some(plot),
            _ => None,
        }
    }

    /// Changes plot `index` with `change` (see [`Sheet::change`]).
    fn change_plot(&mut self, group: Option<u64>, index: usize, change: impl FnOnce(&mut Plot)) {
        self.change(group, |state| {
            if let Content::Plot(plot) = &mut state.worksheet.regions[index].content {
                change(plot);
            }
        });
    }

    /// The text edited of the plot that is.
    pub fn field(&self) -> Option<Field> {
        self.field
    }

    /// Edits `field` of plot `id`, the caret at `caret` in a formula in graphical mode, or at
    /// the end.
    pub(super) fn edit_field(
        &mut self,
        ctx: &Context,
        id: u64,
        field: Field,
        caret: Option<Caret>,
    ) {
        let mut field = field;
        self.clear_selection();
        self.point = None;
        match (self.editing, self.field) {
            (Some((i, _)), Some(old)) if i == id => {
                if old != field && self.leave_field()
                    // The formula left was empty, and is gone.
                    && let Field::Curve(gone) = old
                {
                    field = match field {
                        Field::Curve(to) if to > gone => Field::Curve(to - 1),
                        Field::Label(to) if to > gone => Field::Label(to - 1),
                        Field::Label(to) if to == gone => Field::Curve(gone),
                        other => other,
                    };
                }
            }
            _ => {
                self.end_header(ctx);
                let ended = self.end_graphical();
                self.ended.extend(ended);
                self.sound = None;
            }
        }
        self.editor = None;
        self.group += 1;
        self.editing = Some((id, self.group));
        self.field = Some(field);
        self.reveal_panel = true;
        let Some(index) = self.index(id) else {
            return;
        };
        self.keep_field(index);
        if matches!(field, Field::Curve(_)) && self.mode_of(id) == FormulaMode::Graphical {
            self.start_graphical(id, caret);
            if let Some(focused) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(focused));
            }
        } else {
            let text_id = self.text_id(id);
            ctx.memory_mut(|m| m.request_focus(text_id));
            caret_to(ctx, text_id, self.edited_text(index).chars().count());
        }
    }

    /// Keeps the field edited among those that plot `index` has, after a change of it.
    pub(super) fn keep_field(&mut self, index: usize) {
        let Some(curves) = self.plot(index).map(|plot| plot.curves.len()) else {
            return;
        };
        if let Some(Field::Curve(curve) | Field::Label(curve)) = self.field
            && curve >= curves
        {
            self.field = Some(Field::Curve(curves));
        }
    }

    /// Tidies the text of the plot edited as the caret leaves it: spaced as it is printed, and
    /// a formula left empty removed. Whether one was.
    fn leave_field(&mut self) -> bool {
        let (Some((id, group)), Some(field)) = (self.editing, self.field) else {
            return false;
        };
        let Some(index) = self.index(id) else {
            return false;
        };
        let text = self.edited_text(index);
        let tidied = match field {
            Field::Curve(_) => tidy_graph(text),
            Field::X(said) | Field::Y(said) => match said {
                Said::From | Said::To | Said::Step => tidy(text),
                Said::Unit => tidy_unit(text),
                Said::Name => None,
            },
            Field::Label(_) => None,
        };
        let tidied = tidied.unwrap_or_else(|| text.trim().to_owned());
        if tidied != text {
            self.put_text(Some(group), index, tidied);
        }
        let Field::Curve(curve) = field else {
            return false;
        };
        let empty = self
            .plot(index)
            .and_then(|plot| plot.curves.get(curve))
            .is_some_and(|curve| curve.formula.is_empty());
        if empty {
            self.change_plot(Some(group), index, |plot| {
                plot.curves.remove(curve);
            });
        }
        empty
    }

    /// Ends the editing of a plot, for [`Sheet::end_graphical`]; whether one was edited.
    pub(super) fn end_field(&mut self) -> bool {
        if self.field.is_none() {
            return false;
        }
        self.leave_field();
        self.field = None;
        self.sound = None;
        true
    }

    /// The keys that go between the texts of the plot edited: Tab and Shift+Tab through all,
    /// Return, Up and Down through its formulas, and Backspace in an empty one.
    pub(super) fn plot_keys(&mut self, ctx: &Context) {
        let (Some((id, _)), Some(field)) = (self.editing, self.field) else {
            return;
        };
        let Some(index) = self.index(id) else {
            return;
        };
        let Some(plot) = self.plot(index) else {
            return;
        };
        let (fields, curves) = (plot.fields(), plot.curves.len());
        let empty = self.edited_text(index).is_empty()
            && self.editor.as_ref().is_none_or(|e| e.root().is_empty());
        // Whether the caret can go up or down in the formula itself.
        let inside = |up: bool| {
            self.editor.as_ref().is_some_and(|editor| {
                let formula = mathgui_layout::layout(&self.fonts.math, editor.root(), FONT_SIZE);
                formula
                    .vertical(editor.root(), editor.caret(), up)
                    .is_some()
            })
        };
        let (up, down) = (!inside(true), !inside(false));
        let pressed = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        // First, as egui takes a key with Shift for the key without, too.
        let previous = pressed(Modifiers::SHIFT, Key::Tab);
        let next = pressed(Modifiers::NONE, Key::Tab);
        if previous || next {
            let at = fields.iter().position(|f| *f == field).unwrap_or(0);
            let step = if previous { fields.len() - 1 } else { 1 };
            let to = fields[(at + step) % fields.len()];
            self.edit_field(ctx, id, to, None);
            return;
        }
        let returned = pressed(Modifiers::NONE, Key::Enter);
        let curve = match field {
            Field::Curve(curve) => curve,
            Field::Label(curve) => {
                if returned {
                    self.edit_field(ctx, id, Field::Curve(curve + 1), None);
                }
                return;
            }
            Field::X(_) | Field::Y(_) => {
                if returned {
                    self.return_from_plot(ctx, id);
                }
                return;
            }
        };
        let shift = ctx.input(|i| i.modifiers.shift);
        if returned && empty && curve >= curves {
            self.return_from_plot(ctx, id);
        } else if returned
            || !shift && down && curve < curves && pressed(Modifiers::NONE, Key::ArrowDown)
        {
            self.edit_field(ctx, id, Field::Curve(curve + 1), None);
        } else if curve > 0
            && (empty && pressed(Modifiers::NONE, Key::Backspace)
                || !shift && up && pressed(Modifiers::NONE, Key::ArrowUp))
        {
            self.edit_field(ctx, id, Field::Curve(curve - 1), None);
        }
    }

    /// Ends the editing of plot `id`, the insertion point below it.
    fn return_from_plot(&mut self, ctx: &Context, id: u64) {
        self.deselect(ctx);
        if self.index(id).is_some() {
            self.returned = Some(id);
        }
    }

    /// The plots a choice of how they are drawn is for: the one edited, or those selected.
    fn chosen(&self) -> Vec<usize> {
        let mut chosen = match self.editing() {
            Some(index) => vec![index],
            None => self.selected(),
        };
        chosen.retain(|&index| self.plot(index).is_some());
        chosen
    }

    /// Whether the plot edited, or all those selected, have `option`; `None` if there is none,
    /// or it isn't theirs to have.
    pub fn plot_option(&self, option: PlotOption) -> Option<bool> {
        let chosen = self.chosen();
        let mut all = (!chosen.is_empty()).then_some(true);
        for index in chosen {
            let plot = self.plot(index)?;
            let on = match option {
                PlotOption::LogX => plot.x.log,
                PlotOption::LogY => plot.y.log,
                PlotOption::Grid => plot.grid,
                // They have no 0.
                PlotOption::Origin if plot.x.log && plot.y.log => return None,
                PlotOption::Origin => plot.origin,
                // Logarithmic axes have no scale in common.
                PlotOption::Equal if plot.x.log || plot.y.log => return None,
                PlotOption::Equal => plot
                    .equal
                    .or_else(|| self.traced(index).map(|traced| traced.equal))
                    .unwrap_or(false),
            };
            all = all.map(|all| all && on);
        }
        all
    }

    /// Gives the plot edited, or those selected, `option`, or takes it from them if all have
    /// it.
    pub fn toggle_plot(&mut self, option: PlotOption) {
        let Some(on) = self.plot_option(option) else {
            return;
        };
        let chosen = self.chosen();
        self.change(None, |state| {
            for index in chosen {
                if let Content::Plot(plot) = &mut state.worksheet.regions[index].content {
                    match option {
                        PlotOption::LogX => plot.x.log = !on,
                        PlotOption::LogY => plot.y.log = !on,
                        PlotOption::Equal => plot.equal = Some(!on),
                        PlotOption::Grid => plot.grid = !on,
                        PlotOption::Origin => plot.origin = !on,
                    }
                }
            }
        });
    }

    /// How the curve `curve` of `plot`, which is edited, is drawn: as last found while its
    /// formula can't be.
    fn line_drawn(&self, plot: &Plot, curve: usize) -> Line {
        let said = plot.curves.get(curve).and_then(|curve| curve.line);
        let found = || match self.sound.as_ref()?.traced.traces.get(curve)? {
            Some(Ok(trace)) => Some(trace.drawing.line()),
            _ => None,
        };
        said.or_else(found).unwrap_or(Line::Solid)
    }

    /// What plot `index` shows, from the newest results: also while only its size and its looks
    /// changed since. None before they are there.
    pub(super) fn traced(&self, index: usize) -> Option<&Traced> {
        let results = self.calculator.latest()?;
        let Content::Plot(then) = &results.worksheet.regions.get(index)?.content else {
            return None;
        };
        if !then.traces_as(self.plot(index)?) {
            return None;
        }
        let mut plots = results.results.plots.iter();
        plots.find(|(i, _)| *i == index).map(|(_, traced)| traced)
    }

    /// Finds [`Sheet::sound`] again for plot `index`, which is edited, if something it goes by
    /// changed.
    fn find_sound(&mut self, index: usize) {
        let Some(plot) = self.plot(index) else {
            return;
        };
        let results = self.calculator.latest().map(|r| r.generation);
        let size = [plot.width, plot.height];
        let key = (results, self.field, size, self.look().notation());
        if self.sound.as_ref().is_some_and(|sound| sound.key == key) {
            return;
        }
        let drawable = self
            .traced(index)
            .filter(|traced| self.sound.is_none() || is_sound(traced, self.field));
        let (plot, traced) = match (drawable, &self.sound) {
            (Some(traced), _) => (plot.clone(), traced.clone()),
            (None, Some(sound)) => {
                let plot = Plot {
                    width: size[0],
                    height: size[1],
                    ..sound.plot.clone()
                };
                (plot, sound.traced.clone())
            }
            (None, None) => return,
        };
        let graphic = layout_plot(&self.fonts, &plot, &traced, self.look().notation());
        self.sound = Some(Sound {
            key,
            typeset: Rc::new(Typeset::Plot(Box::new(graphic), vec2(size[0], size[1]))),
            plot,
            traced,
        });
    }

    /// The color of the curve edited, if it is still drawn as it was before its formula
    /// became one that can't be.
    fn dimmed(&self, index: usize) -> Option<u8> {
        let (Some(Field::Curve(curve)), Some(sound)) = (self.field, &self.sound) else {
            return None;
        };
        let failed = !is_sound(self.traced(index)?, self.field);
        (failed && curve < sound.plot.curves.len()).then(|| sound.plot.color(curve))
    }

    /// Plot `index`, and its outline and corner as a picture's (see
    /// [`Sheet::picture_region`]), but that its corner gives it any size on the grid. Why
    /// something of it can't be drawn is in a tooltip, or while it is edited in its panel. A
    /// double-click edits it.
    pub(super) fn plot_region(&mut self, ui: &mut Ui, index: usize, colors: &Colors) {
        let zoom = self.zoom;
        let id = self.state.ids[index];
        let edited = self.is_plot_edited(id);
        let region = &self.state.worksheet.regions[index];
        let Content::Plot(plot) = &region.content else {
            return;
        };
        let size = vec2(plot.width, plot.height);
        let formulas: Vec<&str> = plot.curves.iter().map(|c| c.formula.trim()).collect();
        let label = format!("Plot: {}", formulas.join("; "));
        let rect = Rect::from_min_size(self.on_screen(pos2(region.x, region.y)), size * zoom);
        self.drawn.push(self.drawn_at(index, rect, rect));
        let mut inks = self.inks(&Shown::Nothing, colors);
        let laid = if edited {
            self.find_sound(index);
            if let Some(color) = self.dimmed(index) {
                let ink = &mut inks.plot.curves[usize::from(color - 1)];
                *ink = ink.gamma_multiply(DIMMED);
            }
            self.sound.as_ref().map(|sound| sound.typeset.clone())
        } else {
            None
        };
        let kept = laid.is_none().then(|| self.laid(index));
        let Some(typeset) = laid.as_deref().or(kept.as_ref().map(|kept| &kept.typeset)) else {
            return;
        };
        if ui.is_rect_visible(rect) {
            typeset.paint(ui.painter(), rect.min, zoom, &inks);
        }
        let errors: Vec<String> = self.traced(index).map(Traced::errors).unwrap_or_default();
        let failed = !errors.is_empty() && !edited;
        let (handle, corner) = self.box_edges(ui, id, rect, &label, failed, colors);
        if edited {
            let stroke = Stroke::new(1.0, colors.active);
            ui.painter()
                .rect_stroke(rect, 0.0, stroke, StrokeKind::Outside);
        } else if failed {
            error_tooltip(&handle, rect, &errors.join("\n"));
        } else {
            // Nothing else tells that a plot can be edited.
            handle.clone().on_hover_text_at_pointer(EDIT_HINT);
        }
        let at = handle.interact_pointer_pos().or(handle.hover_pos());
        let field = at.and_then(|at| match typeset {
            Typeset::Plot(graphic, _) => field_at(graphic, (at - rect.min) / zoom),
            _ => None,
        });
        // One in the legend because it can't be drawn is there to be put right.
        let field = field.map(|field| match field {
            Field::Label(curve) => {
                let drawn = self
                    .traced(index)
                    .is_none_or(|traced| is_sound(traced, Some(Field::Curve(curve))));
                if drawn { field } else { Field::Curve(curve) }
            }
            field => field,
        });
        if edited && field.is_some() && handle.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        if handle.double_clicked() {
            self.field_clicked = Some((id, field.unwrap_or(Field::Curve(0)), None));
        } else if edited && handle.clicked() {
            match field {
                Some(field) => self.field_clicked = Some((id, field, None)),
                None => self.select(id),
            }
        }
        self.drag(&handle, id);
        self.scale(&corner, id, index);
    }

    /// The panel of the plot edited: its formulas, its axes, and at the bottom what is wrong,
    /// or else what the keys do. Without `keys`, which another window has, the text edited
    /// doesn't take the keyboard back.
    pub(super) fn plot_panel(&mut self, ui: &mut Ui, keys: bool, colors: &Colors) {
        let (Some((id, _)), Some(edited)) = (self.editing, self.field) else {
            return;
        };
        let Some(index) = self.index(id) else {
            return;
        };
        let (Some(plot), Some(drawn)) = (self.plot(index).cloned(), self.drawn(id)) else {
            return;
        };
        let zoom = self.zoom;
        let plot_rect = drawn.rect;

        let mut listed = Vec::new();
        let (mut height, mut width) = (0.0_f32, plot.width.max(WIDTH));
        for curve in 0..=plot.curves.len() {
            let field = Field::Curve(curve);
            let rows = match &self.editor {
                Some(editor) if field == edited => Some(editor.root().clone()),
                _ if field == edited => None,
                _ => Some(self.rows_for(id, plot.text(field))),
            };
            let typeset = rows.map(|rows| {
                let notation = if field == edited {
                    self.typed_notation()
                } else {
                    self.look().notation()
                };
                Typeset::math(&self.fonts, &rows, &Shown::Nothing, notation)
            });
            let size = typeset.as_ref().map_or_else(
                || {
                    let font = FontId::monospace(FONT_SIZE * zoom);
                    let text = plot.text(field).to_owned();
                    let galley = ui.painter().layout_no_wrap(text, font, colors.ink);
                    galley.size() / zoom
                },
                Typeset::size,
            );
            let own = (size.y + 2.0 * AROUND).max(LINE);
            listed.push(Listed {
                typeset,
                top: height,
                height: own,
            });
            height += own;
            let label = if curve < plot.curves.len() {
                LABEL + GAP
            } else {
                0.0
            };
            width = width.max(size.x + SIGN + 3.0 * PADDING + label);
        }
        let axes = HEAD + 2.0 * BOX + GAP;
        let size = vec2(width, height + axes + HEAD + 4.0 * PADDING) * zoom;
        let rect = self.panel_rect(plot_rect, size);

        // Over the regions there: they don't see the pointer through it.
        ui.interact(
            rect,
            Id::unique(("mathgui plot panel", id)),
            Sense::click_and_drag(),
        );
        let visuals = ui.visuals();
        let shadow = visuals.popup_shadow.as_shape(rect, 4.0);
        ui.painter().add(shadow);
        ui.painter().rect(
            rect,
            4.0,
            colors.paper,
            Stroke::new(1.0, colors.hover),
            StrokeKind::Inside,
        );
        if std::mem::take(&mut self.reveal_panel) {
            ui.scroll_to_rect(rect.expand(MARGIN), None);
        }

        let inner = rect.shrink(PADDING * zoom);
        for (curve, line) in listed.iter().enumerate() {
            let at = inner.min + vec2(0.0, line.top * zoom);
            let line_rect = Rect::from_min_size(at, vec2(inner.width(), line.height * zoom));
            self.formula_line(ui, id, index, &plot, curve, line, line_rect, keys, colors);
        }

        let top = inner.top() + (height + PADDING) * zoom;
        ui.painter().hline(
            inner.x_range(),
            top - PADDING / 2.0 * zoom,
            Stroke::new(1.0, colors.edge),
        );
        self.axis_texts(
            ui,
            id,
            index,
            pos2(inner.left(), top),
            inner.width(),
            keys,
            colors,
        );

        let errors = self.traced(index).map(|traced| match edited {
            Field::Curve(curve) => match traced.traces.get(curve) {
                Some(Some(Err(error))) => vec![error.clone()],
                _ => traced.errors(),
            },
            Field::X(_) | Field::Y(_) if !traced.axis_errors.is_empty() => {
                traced.axis_errors.clone()
            }
            _ => traced.errors(),
        });
        let error = errors.and_then(|errors| errors.into_iter().next());
        let (text, color) = match error {
            Some(error) => (error, colors.error),
            None => (
                "Return: next formula   Tab: next field   Esc: done".to_owned(),
                colors.unit,
            ),
        };
        let mut job = egui::text::LayoutJob::simple_singleline(
            text,
            FontId::proportional(SMALL * zoom),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(inner.width());
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let at = inner.left_bottom() - vec2(0.0, galley.size().y);
        ui.painter().galley(at, galley, color);
    }

    /// Where the panel goes, `size` large on the screen, for the plot at `plot`: below it, or
    /// above it where the worksheet ends too soon below; on the page as far as it fits.
    fn panel_rect(&self, plot: Rect, size: Vec2) -> Rect {
        let gap = (EDGE + 2.0) * self.zoom;
        let paper = self.paper_rect(self.page_at(plot.min));
        let left = plot.left().min(paper.right() - size.x).max(paper.left());
        let below = plot.bottom() + gap;
        // What the worksheet scrolls over.
        let top = self.paper_rect(0).top() - MARGIN;
        let end = self.paper_rect(self.pages.saturating_sub(1)).bottom() + MARGIN;
        let above = plot.top() - gap - size.y;
        let top = if below + size.y > end && above >= top {
            above
        } else {
            below
        };
        Rect::from_min_size(pos2(left, top), size)
    }

    /// The line of the formula `curve` in the panel of plot `index` (`id`), at `rect` on the
    /// screen: its color and the formula, edited if it is the one that is. After the last one
    /// a line for the next.
    #[expect(clippy::too_many_arguments, reason = "where it is and what it shows")]
    fn formula_line(
        &mut self,
        ui: &mut Ui,
        id: u64,
        index: usize,
        plot: &Plot,
        curve: usize,
        line: &Listed,
        rect: Rect,
        keys: bool,
        colors: &Colors,
    ) {
        let zoom = self.zoom;
        let field = Field::Curve(curve);
        let edited = self.field == Some(field);
        let failed = self
            .traced(index)
            .is_some_and(|traced| !is_sound(traced, Some(field)));
        let sign = Rect::from_min_size(rect.min, vec2(SIGN * zoom, rect.height()));
        let next = curve == plot.curves.len();
        if next && !edited {
            ui.painter().text(
                sign.center() - vec2(PADDING / 2.0 * zoom, 0.0),
                egui::Align2::CENTER_CENTER,
                "+",
                FontId::proportional(FONT_SIZE * zoom),
                colors.unit,
            );
        } else {
            self.color_sign(ui, id, index, plot, curve, sign, colors);
        }
        let mut place = Rect::from_min_max(pos2(sign.right(), rect.top()), rect.max);
        if !next {
            place.max.x -= (LABEL + GAP) * zoom;
            let label = Rect::from_min_max(
                pos2(
                    place.right() + GAP * zoom,
                    rect.center().y - BOX / 2.0 * zoom,
                ),
                pos2(rect.right(), rect.center().y + BOX / 2.0 * zoom),
            );
            let field = Field::Label(curve);
            self.small_text(ui, id, index, field, label, "Legend", keys, colors);
        }
        if edited {
            let outline = place.shrink2(vec2(0.0, 1.0));
            ui.painter().rect_stroke(
                outline,
                2.0 * zoom,
                Stroke::new(1.0, colors.active),
                StrokeKind::Inside,
            );
        }
        let left = place.left() + PADDING / 2.0 * zoom;
        let Some(typeset) = &line.typeset else {
            let field_rect = Rect::from_min_max(
                pos2(left, place.top()),
                pos2(place.right() - PADDING / 2.0 * zoom, place.bottom()),
            );
            let hint = EXAMPLES;
            self.text_field(ui, id, index, field, field_rect, hint, failed, keys, colors);
            return;
        };
        let at = pos2(left, place.center().y - typeset.size().y * zoom / 2.0);
        let shown = if failed {
            Shown::Error(String::new())
        } else {
            Shown::Nothing
        };
        let inks = self.inks(&shown, colors);
        let body = ui.interact(
            place,
            field_id(id, field).with("shown"),
            Sense::click_and_drag(),
        );
        let label = format!("{}: {}", name(field), plot.text(field));
        body.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
        if body.hovered() || body.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        let hint = |text: &str, after: f32| {
            ui.painter().text(
                pos2(left + after * zoom, place.center().y),
                egui::Align2::LEFT_CENTER,
                text,
                FontId::proportional(SMALL * zoom),
                colors.unit,
            );
        };
        if edited {
            if self.editor.as_ref().is_some_and(|e| e.root().is_empty()) {
                hint(EXAMPLES, 1.5 * SMALL);
            }
            self.formula_edited(ui, id, &body, at, typeset, &inks, colors.active);
            return;
        }
        if next {
            hint("Add a formula", 0.0);
        } else {
            typeset.paint(ui.painter(), at, zoom, &inks);
        }
        if body.hovered() {
            ui.painter().rect_stroke(
                place.shrink2(vec2(0.0, 1.0)),
                2.0 * zoom,
                Stroke::new(1.0, colors.hover),
                StrokeKind::Inside,
            );
        }
        if body.clicked() || body.drag_started() {
            let caret = match typeset {
                Typeset::Math { formula, .. } => {
                    let pressed = ui.ctx().input(|i| i.pointer.press_origin());
                    let pressed = pressed.or(body.interact_pointer_pos());
                    pressed.and_then(|p| {
                        let p = (p - at) / zoom;
                        formula.caret_at(p.x, p.y - formula.ascent)
                    })
                }
                _ => None,
            };
            self.field_clicked = Some((id, field, caret));
        }
    }

    /// The color of the curve `curve` of plot `index` (`id`) in `rect`, as its line is drawn: a
    /// click opens the menu of colors and lines.
    #[expect(clippy::too_many_arguments, reason = "where it is and what it shows")]
    fn color_sign(
        &mut self,
        ui: &mut Ui,
        id: u64,
        index: usize,
        plot: &Plot,
        curve: usize,
        rect: Rect,
        colors: &Colors,
    ) {
        let zoom = self.zoom;
        let line = self.line_drawn(plot, curve);
        let color = plot.color(curve);
        let middle = rect.center() - vec2(PADDING / 2.0 * zoom, 0.0);
        let ink = |color: u8| colors.plot.curve(color);
        let Some(now) = plot.curves.get(curve) else {
            // Yet to be typed.
            sample(ui.painter(), middle, 14.0 * zoom, zoom, line, ink(color));
            return;
        };
        let button = Rect::from_center_size(middle, vec2(SIGN - 2.0, LINE - 6.0) * zoom);
        let response = ui.interact(
            button,
            field_id(id, Field::Curve(curve)).with("color"),
            Sense::click(),
        );
        let label = format!("Color and Line {}", curve + 1);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        let popup = egui::Popup::menu(&response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        if response.hovered() || popup.is_open() {
            ui.painter().rect_stroke(
                button,
                2.0 * zoom,
                Stroke::new(1.0, colors.hover),
                StrokeKind::Inside,
            );
        }
        sample(ui.painter(), middle, 14.0 * zoom, zoom, line, ink(color));

        let chosen = popup.show(|ui| {
            let arrows = parse_graph(&now.formula)
                .is_ok_and(|graph| matches!(graph.shape, Shape::Arrows(_)));
            // Arrows have no points along them.
            let lines = if arrows { &Line::ALL[..2] } else { &Line::ALL };
            let mut chosen: Option<Curve> = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (at, name) in (1..=COLORS).zip(COLOR_NAMES) {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    let on = at == color;
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name)
                    });
                    ui.painter().circle_filled(rect.center(), 7.0, ink(at));
                    if on || response.hovered() {
                        let ring = if on {
                            ui.visuals().text_color()
                        } else {
                            colors.hover
                        };
                        ui.painter()
                            .circle_stroke(rect.center(), 9.5, Stroke::new(1.5, ring));
                    }
                    if response.on_hover_text(name).clicked() {
                        chosen = Some(Curve {
                            color: Some(at),
                            ..now.clone()
                        });
                    }
                }
            });
            ui.separator();
            for &kind in lines {
                let on = kind == line || arrows && kind == Line::Solid && line != Line::Dashed;
                if ui
                    .add(egui::Button::selectable(on, line_title(kind)))
                    .clicked()
                {
                    chosen = Some(Curve {
                        line: Some(kind),
                        ..now.clone()
                    });
                }
            }
            ui.separator();
            let own = now.color.is_some() || now.line.is_some();
            if ui
                .add_enabled(own, egui::Button::new("Automatic"))
                .clicked()
            {
                chosen = Some(Curve {
                    color: None,
                    line: None,
                    ..now.clone()
                });
            }
            chosen
        });
        if let Some(chosen) = chosen.and_then(|shown| shown.inner) {
            self.change_plot(None, index, |plot| plot.curves[curve] = chosen);
        }
        response.on_hover_text("Color and Line");
    }

    /// What is said about the axes of plot `index` (`id`), in two lines from `at` on, `width`
    /// wide, each text in a box.
    #[expect(clippy::too_many_arguments, reason = "where it is and what it shows")]
    fn axis_texts(
        &mut self,
        ui: &mut Ui,
        id: u64,
        index: usize,
        at: Pos2,
        width: f32,
        keys: bool,
        colors: &Colors,
    ) {
        let zoom = self.zoom;
        let axes = match self.sound.as_ref().map(|sound| &*sound.typeset) {
            Some(Typeset::Plot(graphic, _)) => graphic.axes.clone(),
            _ => None,
        };
        let font = FontId::proportional(SMALL * zoom);
        let room = width - (AXIS + (Said::ALL.len() - 1) as f32 * GAP) * zoom;
        let small = |ui: &Ui, at: Pos2, text: &str| {
            let align = egui::Align2::LEFT_CENTER;
            ui.painter()
                .text(at, align, text, font.clone(), colors.unit);
        };
        for (line, letter) in ["x", "y"].into_iter().enumerate() {
            let top = at.y + (HEAD + line as f32 * (BOX + GAP)) * zoom;
            small(ui, pos2(at.x, top + BOX / 2.0 * zoom), letter);
            let mut left = at.x + AXIS * zoom;
            for (said, share) in Said::ALL.into_iter().zip(SHARES) {
                let size = vec2(share * room, BOX * zoom);
                let rect = Rect::from_min_size(pos2(left, top), size);
                left = rect.right() + GAP * zoom;
                if line == 0 {
                    let above = pos2(rect.left(), at.y + HEAD / 2.0 * zoom);
                    small(ui, above, title(said));
                }
                let field = if line == 0 {
                    Field::X(said)
                } else {
                    Field::Y(said)
                };
                let hint = axes
                    .as_ref()
                    .map(|axes| automatic(&axes[line], said))
                    .unwrap_or_default();
                self.small_text(ui, id, index, field, rect, &hint, keys, colors);
            }
        }
    }

    /// The text of `field`, about an axis or for the legend, in the box `rect`: edited if it is
    /// the one that is; `hint` where it is empty.
    #[expect(clippy::too_many_arguments, reason = "where it is and what it shows")]
    fn small_text(
        &mut self,
        ui: &mut Ui,
        id: u64,
        index: usize,
        field: Field,
        rect: Rect,
        hint: &str,
        keys: bool,
        colors: &Colors,
    ) {
        let zoom = self.zoom;
        let inner = rect.shrink2(vec2(4.0, 0.0) * zoom);
        let edited = self.field == Some(field);
        let mut outline = colors.edge;
        if edited {
            outline = colors.active;
            self.text_field(ui, id, index, field, inner, hint, false, keys, colors);
        } else {
            let text = self.plot(index).map_or("", |plot| plot.text(field));
            let response = ui.interact(rect, field_id(id, field).with("shown"), Sense::click());
            let label = format!("{}: {text}", name(field));
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
            if response.hovered() {
                outline = colors.hover;
                ui.ctx().set_cursor_icon(CursorIcon::Text);
            }
            let (text, color) = if text.is_empty() {
                (hint, colors.unit)
            } else {
                (text, colors.ink)
            };
            let mut job = egui::text::LayoutJob::simple_singleline(
                text.to_owned(),
                FontId::proportional(SMALL * zoom),
                color,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(inner.width());
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let at = inner.left_center() - vec2(0.0, galley.size().y / 2.0);
            ui.painter().galley(at, galley, color);
            if response.clicked() {
                self.field_clicked = Some((id, field, None));
            }
        }
        ui.painter().rect_stroke(
            rect,
            2.0 * zoom,
            Stroke::new(1.0, outline),
            StrokeKind::Inside,
        );
    }

    /// The text field of `field`, which is edited, in the middle of `rect`; `hint` while it is
    /// empty.
    #[expect(clippy::too_many_arguments, reason = "where it is and what it shows")]
    fn text_field(
        &mut self,
        ui: &mut Ui,
        id: u64,
        index: usize,
        field: Field,
        rect: Rect,
        hint: &str,
        failed: bool,
        keys: bool,
        colors: &Colors,
    ) {
        let ctx = ui.ctx().clone();
        let text_id = field_id(id, field);
        let curve = matches!(field, Field::Curve(_));
        let font = if curve {
            FontId::monospace(FONT_SIZE * self.zoom)
        } else {
            FontId::proportional(SMALL * self.zoom)
        };
        let ink = if failed { colors.error } else { colors.ink };
        let inks = self.inks(&Shown::Nothing, colors);
        let mut text = self.edited_text(index).to_owned();
        if curve && ctx.memory(|m| m.has_focus(text_id)) {
            text_mode_levels(&ctx, text_id, &text, &mut self.levels);
        }
        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap_width: f32| {
            let text = text.as_str();
            if is_formula(field) && !failed {
                let job = colored(text, &font, &inks);
                return ui.fonts_mut(|f| f.layout_job(job));
            }
            ui.fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font.clone(), ink))
        };
        let row = ui.fonts_mut(|f| f.row_height(&font));
        let place = Rect::from_center_size(rect.center(), vec2(rect.width(), row));
        if text.is_empty() {
            let at = pos2(
                place.left() + 3.0 * self.zoom,
                place.top() + baseline(ui, &font),
            );
            let small = FontId::proportional(SMALL * self.zoom);
            let at = at - vec2(0.0, baseline(ui, &small));
            let galley = ui
                .painter()
                .layout_no_wrap(hint.to_owned(), small, colors.unit);
            ui.painter()
                .with_clip_rect(rect.intersect(ui.clip_rect()))
                .galley(at, galley, Color32::PLACEHOLDER);
        }
        let editor = TextEdit::singleline(&mut text)
            .id(text_id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font.clone())
            .text_color(ink)
            .layouter(&mut layouter)
            .desired_width(place.width());
        let builder = egui::UiBuilder::new()
            .max_rect(place)
            .layout(egui::Layout::left_to_right(egui::Align::Min));
        let output = ui.scope_builder(builder, |ui| editor.show(ui)).inner;
        if curve {
            select_clicked_operand(&ctx, &output, &text);
        }
        if is_formula(field) && output.response.response.has_focus() {
            super::aids::mark_brackets(ui, &output, &text, colors);
        }
        let response = &output.response.response;
        if response.changed() {
            if curve {
                tidy_text(&ctx, text_id, &mut text, tidy_graph);
            }
            let group = self.editing.map(|(_, group)| group);
            self.put_text(group, index, text.replace(['\n', '\r'], " "));
        }
        // egui takes the keyboard from it at any press elsewhere; what ends the editing is
        // told by the click.
        if keys && !response.has_focus() && ctx.memory(|m| m.focused().is_none()) {
            ctx.memory_mut(|m| m.request_focus(text_id));
        }
    }
}

//! Selecting regions, and what acts on the regions selected: moving them with the mouse or
//! the arrow keys, arranging them, and removing them.
//!
//! A click on a region's edge (anywhere on a picture) selects it, Shift+click adds or
//! removes it, and a drag on the page's empty space selects every region the rectangle
//! touches, with Shift as well as those selected before. From the keyboard, Esc ends a
//! region's editing and selects it, ⌘A selects all, Tab goes to the next region, and
//! Shift with the arrow keys spans the rectangle from the insertion point.

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Color32, Event, Key, Modifiers, Pos2, Rect, Vec2, pos2, vec2};
use mathgui_core::arrange::{Arrangement, Block, arrange};
use mathgui_core::worksheet::Content;

use crate::menu::ContextMenu;

use super::headers::slot_id;
use super::pages::right;
use super::{Colors, GRID, ROUNDED, Sheet, State, align, draw_outline, snap};

/// The arrow keys, and the step of the grid each goes.
const ARROWS: [(Key, Vec2); 4] = [
    (Key::ArrowLeft, vec2(-GRID, 0.0)),
    (Key::ArrowRight, vec2(GRID, 0.0)),
    (Key::ArrowUp, vec2(0.0, -GRID)),
    (Key::ArrowDown, vec2(0.0, GRID)),
];

/// The rectangle that selects the regions it touches, on the page in points at 100 %.
pub(super) struct Marquee {
    /// The corner it began at.
    from: Pos2,
    /// The corner that moves.
    to: Pos2,
    /// The regions selected before, which stay so.
    kept: Vec<u64>,
    /// Whether the keyboard spans it, from the insertion point, rather than the mouse.
    keyboard: bool,
}

/// Regions being dragged.
pub(super) struct Dragging {
    /// The region under the pointer, by whose place the others move.
    id: u64,
    /// The state before the drag.
    before: State,
    /// The regions' places then, the one under the pointer first.
    from: Vec<(u64, Pos2)>,
    /// Where the pointer was pressed, on the page in points at 100 %.
    pressed: Pos2,
}

/// The steps of the arrow keys pressed with `modifiers` this frame, taking the keys.
pub(super) fn arrow_steps(ctx: &egui::Context, modifiers: Modifiers) -> Vec2 {
    ctx.input_mut(|i| {
        ARROWS
            .into_iter()
            .filter(|(key, _)| i.consume_key(modifiers, *key))
            .fold(Vec2::ZERO, |sum, (_, step)| sum + step)
    })
}

impl Sheet {
    /// The insertion point moved by `step`, on the page.
    pub(super) fn step_point(&self, point: Pos2, step: Vec2) -> Pos2 {
        let right = right(self.page_size());
        (point + step).clamp(Pos2::ZERO, pos2(right, f32::INFINITY))
    }

    /// The regions selected, by their indices, in order.
    pub fn selected(&self) -> Vec<usize> {
        let mut selected: Vec<usize> = self
            .selected
            .iter()
            .filter_map(|&id| self.index(id))
            .collect();
        selected.sort_unstable();
        selected
    }

    pub(super) fn is_selected(&self, id: u64) -> bool {
        self.selected.contains(&id)
    }

    /// Selects the region `id` alone, ending the editing of any other and the insertion
    /// point.
    pub(super) fn select(&mut self, id: u64) {
        self.end_for_selection();
        self.selected = vec![id];
    }

    /// Adds the region `id` to the selection, or takes it out.
    pub(super) fn toggle(&mut self, id: u64) {
        self.end_for_selection();
        if self.is_selected(id) {
            self.selected.retain(|&i| i != id);
        } else {
            self.selected.push(id);
        }
    }

    /// Selects as a click on the region `id` does: alone, or with `shift` with the others.
    pub(super) fn select_clicked(&mut self, id: u64, shift: bool) {
        if shift {
            self.toggle(id);
        } else {
            self.select(id);
        }
    }

    /// Ends graphical editing and takes the insertion point and the rectangle away. A text
    /// field ends by itself, as it loses the keyboard to the click.
    fn end_for_selection(&mut self) {
        let ended = self.end_graphical();
        self.ended.extend(ended);
        self.point = None;
        self.marquee = None;
    }

    /// Selects nothing.
    pub(super) fn clear_selection(&mut self) {
        self.selected.clear();
        self.marquee = None;
    }

    /// Selects everything: in the region edited all its text, otherwise all regions.
    pub fn select_all(&mut self, ctx: &egui::Context) {
        if let Some(editor) = &mut self.editor {
            editor.select_all();
        } else if let Some((id, _)) = self.editing {
            let Some(index) = self.index(id) else {
                return;
            };
            let chars = self.edited_text(index).chars().count();
            let text_id = self.text_id(id);
            let mut state = TextEditState::load(ctx, text_id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(chars),
            )));
            state.store(ctx, text_id);
        } else if let Some(slot) = self.header_edited() {
            let chars = self.header_text(slot).chars().count();
            let mut state = TextEditState::load(ctx, slot_id(slot)).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(chars),
            )));
            state.store(ctx, slot_id(slot));
        } else {
            self.point = None;
            self.marquee = None;
            self.selected = self.state.ids.clone();
        }
    }

    /// What Esc does: ends the editing of a region and selects it, or takes away the
    /// selection or the insertion point.
    pub fn escape(&mut self, ctx: &egui::Context) {
        let edited = self.editing.map(|(id, _)| id);
        self.deselect(ctx);
        self.selected
            .extend(edited.filter(|&id| self.index(id).is_some()));
    }

    /// The page's keys that select, and those of the regions selected; whether they had
    /// this frame's keys, which then aren't the insertion point's.
    pub(super) fn selection_keys(&mut self, ctx: &egui::Context) -> bool {
        // First, as egui takes a key with Shift for the key without, too.
        let span = arrow_steps(ctx, Modifiers::SHIFT);
        if span != Vec2::ZERO {
            self.span(span);
            return true;
        }
        if self.selected().is_empty() {
            self.selected.clear();
            self.leave_empty_marquee(ctx);
            return false;
        }
        let (removed, next, previous, edit) = ctx.input_mut(|i| {
            let delete = i.consume_key(Modifiers::NONE, Key::Delete);
            let backspace = i.consume_key(Modifiers::NONE, Key::Backspace);
            let previous = i.consume_key(Modifiers::SHIFT, Key::Tab);
            let next = i.consume_key(Modifiers::NONE, Key::Tab);
            let edit = i.consume_key(Modifiers::NONE, Key::Enter);
            (delete || backspace, next, previous, edit)
        });
        let step = arrow_steps(ctx, Modifiers::NONE);
        if removed {
            self.remove_selected();
        } else if next || previous {
            self.select_next(next);
        } else if edit {
            if let [index] = self.selected()[..]
                && !matches!(
                    self.state.worksheet.regions[index].content,
                    Content::Picture(_)
                )
            {
                self.clicked = Some((self.state.ids[index], None));
            }
        } else if step != Vec2::ZERO {
            self.marquee = None;
            let from = self.places(&self.selected);
            let to = moved(&self.state, &from, step);
            self.change(None, |state| put(state, &to));
        }
        true
    }

    /// Moves the free corner of the rectangle the keyboard spans, which begins at the
    /// insertion point.
    fn span(&mut self, step: Vec2) {
        if let Some(point) = self.point.take() {
            self.marquee = Some(Marquee {
                from: point,
                to: point,
                kept: Vec::new(),
                keyboard: true,
            });
        }
        if let Some(marquee) = self.marquee.as_ref().filter(|m| m.keyboard) {
            let to = self.step_point(marquee.to, step);
            if let Some(marquee) = &mut self.marquee {
                marquee.to = to;
            }
            self.select_touched();
        }
    }

    /// Goes back from a rectangle of the keyboard's that touches no region to the insertion
    /// point it began at, for the arrow keys and typing.
    fn leave_empty_marquee(&mut self, ctx: &egui::Context) {
        let leaves = ctx.input(|i| {
            i.events.iter().any(|event| match event {
                Event::Text(_) | Event::Paste(_) | Event::PasteImage(_) => true,
                Event::Key { key, pressed, .. } => {
                    *pressed && ARROWS.iter().any(|(arrow, _)| arrow == key)
                }
                _ => false,
            })
        });
        if leaves {
            self.end_empty_marquee();
        }
    }

    /// Puts the insertion point back where a rectangle of the keyboard's that touches no
    /// region began.
    pub(super) fn end_empty_marquee(&mut self) {
        if self.selected.is_empty()
            && let Some(marquee) = self.marquee.take_if(|m| m.keyboard)
        {
            self.point = Some(marquee.from);
        }
    }

    /// Selects the region after the last one selected in the order they are evaluated, or
    /// before it; round from the last to the first.
    fn select_next(&mut self, forward: bool) {
        let order = self.state.worksheet.order();
        let Some(at) = self
            .selected
            .last()
            .and_then(|&id| self.index(id))
            .and_then(|index| order.iter().position(|&i| i == index))
        else {
            return;
        };
        let step = if forward { 1 } else { order.len() - 1 };
        let id = self.state.ids[order[(at + step) % order.len()]];
        self.select(id);
        self.reveal = Some(id);
    }

    /// Removes the regions selected.
    pub(super) fn remove_selected(&mut self) {
        let gone = std::mem::take(&mut self.selected);
        self.marquee = None;
        self.change(None, |state| {
            let mut ids = state.ids.iter();
            state
                .worksheet
                .regions
                .retain(|_| ids.next().is_none_or(|id| !gone.contains(id)));
            state.ids.retain(|id| !gone.contains(id));
        });
    }

    /// Opens the menu of the regions selected where one of region `id`'s `parts` is clicked
    /// with the right button, the region selected alone unless it is among them. A plot has a
    /// menu of its own, which leaves one edited so.
    pub(super) fn right_click(&mut self, id: u64, parts: &[&egui::Response]) {
        if let Some(part) = parts.iter().find(|part| part.secondary_clicked()) {
            let edited = self.is_plot_edited(id);
            if !edited && !self.is_selected(id) {
                self.select(id);
            }
            let menu = match self.is_plot(id) {
                true if edited => ContextMenu::PlotEdited,
                true => ContextMenu::Plot,
                false => ContextMenu::Regions,
            };
            self.menu = part.interact_pointer_pos().map(|at| (at, menu));
        }
    }

    /// Which menu a right click asks for, and where, once.
    pub fn take_menu(&mut self) -> Option<(Pos2, ContextMenu)> {
        self.menu.take()
    }

    /// Aligns or distributes the regions selected, by where they are drawn, results
    /// included.
    pub fn arrange(&mut self, how: Arrangement) {
        let from = self.places(&self.selected);
        let blocks: Vec<Block> = from
            .iter()
            .filter_map(|&(id, at)| {
                let rect = self.page_rect(id)?;
                let content = &self.state.worksheet.regions[self.index(id)?].content;
                Some(Block {
                    left: rect.left(),
                    top: rect.top(),
                    right: rect.right(),
                    bottom: rect.bottom(),
                    baseline: content.size().is_none().then_some(at.y),
                })
            })
            .collect();
        // One not drawn yet can't be measured.
        if blocks.len() != from.len() || from.len() < how.least() {
            return;
        }
        let to: Vec<(u64, Pos2)> = from
            .iter()
            .zip(arrange(&blocks, how, GRID))
            .flat_map(|(&place, (x, y))| moved(&self.state, &[place], vec2(x, y)))
            .collect();
        self.marquee = None;
        self.change(None, |state| put(state, &to));
    }

    /// Where region `id` was last drawn, on the page in points at 100 %.
    pub(super) fn page_rect(&self, id: u64) -> Option<Rect> {
        self.drawn(id).map(|drawn| drawn.on_page)
    }

    /// Selects with a drag of the page, `page`: the regions the rectangle from where it
    /// began to the pointer touches. Before the regions are drawn, by where they were.
    pub(super) fn drag_marquee(&mut self, page: &egui::Response, shift: bool) {
        let primary = egui::PointerButton::Primary;
        let pointer = page.interact_pointer_pos().map(|at| self.place_at(at));
        if page.drag_started_by(primary) {
            let pressed = page.ctx.input(|i| i.pointer.press_origin());
            let pressed = pressed.map(|at| self.place_at(at));
            let kept = if shift {
                self.selected.clone()
            } else {
                Vec::new()
            };
            self.end_for_selection();
            self.marquee = pressed.or(pointer).map(|from| Marquee {
                from,
                to: from,
                kept,
                keyboard: false,
            });
        }
        if page.dragged_by(primary)
            && let Some(pointer) = pointer
            && let Some(marquee) = self.marquee.as_mut().filter(|m| !m.keyboard)
        {
            marquee.to = pointer;
            self.select_touched();
        }
        if page.drag_stopped() {
            self.marquee.take_if(|m| !m.keyboard);
        }
    }

    /// Selects the regions the rectangle touches, and those it keeps.
    fn select_touched(&mut self) {
        let Some(marquee) = &self.marquee else {
            return;
        };
        let rect = Rect::from_two_pos(marquee.from, marquee.to);
        let mut selected = marquee.kept.clone();
        for &id in &self.state.ids {
            if !selected.contains(&id) && self.page_rect(id).is_some_and(|r| r.intersects(rect)) {
                selected.push(id);
            }
        }
        self.selected = selected;
    }

    /// Draws the rectangle that selects.
    pub(super) fn draw_marquee(&self, painter: &egui::Painter, colors: &Colors) {
        if let Some(marquee) = &self.marquee {
            painter.rect(
                Rect::from_two_pos(self.on_screen(marquee.from), self.on_screen(marquee.to)),
                0.0,
                colors.active.gamma_multiply(0.1),
                egui::Stroke::new(1.0, colors.active),
                egui::StrokeKind::Inside,
            );
        }
    }

    /// Draws that a region is selected, over it with the edge around it (`outer`), below its
    /// content.
    pub(super) fn draw_selected(painter: &egui::Painter, outer: Rect, zoom: f32, colors: &Colors) {
        painter.rect_filled(outer, ROUNDED * zoom, tint(colors.active));
        draw_outline(painter, outer, zoom, colors.active);
    }

    /// Draws what the region dragged is in line with.
    pub(super) fn draw_dragged(&self, painter: &egui::Painter, colors: &Colors) {
        if let Some(dragging) = &self.dragging {
            let moving: Vec<u64> = dragging.from.iter().map(|(id, _)| *id).collect();
            self.draw_lines(painter, dragging.id, &moving, colors);
        }
    }

    /// The places of the regions `ids`.
    fn places(&self, ids: &[u64]) -> Vec<(u64, Pos2)> {
        ids.iter()
            .filter_map(|&id| {
                let region = &self.state.worksheet.regions[self.index(id)?];
                Some((id, pos2(region.x, region.y)))
            })
            .collect()
    }

    /// Moves region `id` with a drag of its edge, `handle`, and with it the others selected
    /// if it is: from one place on the grid to the next as the pointer goes, or in
    /// line with what is near (see [`align`]), their distances kept. Undo takes the whole drag back.
    pub(super) fn drag(&mut self, handle: &egui::Response, id: u64) {
        if handle.drag_started_by(egui::PointerButton::Primary) {
            let mut ids = vec![id];
            if self.is_selected(id) {
                ids.extend(self.selected.iter().filter(|&&i| i != id));
            }
            let pressed = handle.ctx.input(|i| i.pointer.press_origin());
            self.dragging = Some(Dragging {
                id,
                before: self.state.clone(),
                from: self.places(&ids),
                pressed: pressed
                    .or(handle.interact_pointer_pos())
                    .map(|at| self.place_at(at))
                    .unwrap_or_default(),
            });
        }
        let Some(dragging) = self.dragging.as_ref().filter(|d| d.id == id) else {
            return;
        };
        if handle.dragged()
            && let Some(pointer) = handle.interact_pointer_pos()
            && let Some((_, at)) = dragging.from.first()
        {
            // By the grid step nearest to where the pointer takes the region dragged, or to
            // what is near there to line up with.
            let want = *at + (self.place_at(pointer) - dragging.pressed);
            let moving: Vec<u64> = dragging.from.iter().map(|(id, _)| *id).collect();
            let by = if align::by_grid(&handle.ctx) {
                snap(want) - *at
            } else {
                self.drag_in_line(id, *at, want, &moving) - *at
            };
            let to = moved(&self.state, &dragging.from, by);
            if self.places(&to.iter().map(|(id, _)| *id).collect::<Vec<_>>()) != to {
                put(&mut self.state, &to);
                self.changed();
            }
        }
        if handle.drag_stopped()
            && let Some(Dragging { before, .. }) = self.dragging.take()
            && self.state != before
        {
            self.history.record(before, None);
        }
    }
}

/// The fill of what is selected.
fn tint(active: Color32) -> Color32 {
    active.gamma_multiply(0.12)
}

/// How far up a region with `content` goes: a formula's or text's baseline stays low enough
/// for its line to be on the page.
pub(super) fn top(content: &Content) -> f32 {
    match content {
        Content::Picture(_) | Content::Plot(_) => 0.0,
        Content::Math(_) | Content::Text(_) => 2.0 * GRID,
    }
}

/// Where the regions at `from` are after moving by `by`, on the grid: all as far as the
/// first of them to reach the page's edge.
pub(super) fn moved(state: &State, from: &[(u64, Pos2)], by: Vec2) -> Vec<(u64, Pos2)> {
    let right = right(state.worksheet.page_size);
    let (mut least, mut most) = (Vec2::splat(f32::NEG_INFINITY), f32::INFINITY);
    for (id, at) in from {
        if let Some(index) = state.ids.iter().position(|i| i == id) {
            let top = top(&state.worksheet.regions[index].content);
            least = least.max(vec2(-at.x, top - at.y));
            most = most.min(right - at.x);
        }
    }
    let by = vec2(by.x.min(most).max(least.x), by.y.max(least.y));
    from.iter().map(|&(id, at)| (id, snap(at + by))).collect()
}

/// Puts regions at the places `to`.
pub(super) fn put(state: &mut State, to: &[(u64, Pos2)]) {
    for (id, at) in to {
        if let Some(index) = state.ids.iter().position(|i| i == id) {
            let region = &mut state.worksheet.regions[index];
            (region.x, region.y) = (at.x, at.y);
        }
    }
}

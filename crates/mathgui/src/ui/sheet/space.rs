//! Inserting and removing space on the page, a line at a time: everything that begins at or
//! below the insertion point's line, up to the next page break, moves down or up, across the
//! page's whole width (see [`mathgui_core::space`] and [`mathgui_core::pages`]).
//!
//! At the insertion point Return inserts a line and Backspace removes one, both taking the
//! insertion point along, and Delete removes one below it. At the top of a page after a page
//! break, Backspace removes the break. The menus' commands also act
//! where a region is edited or regions are selected, from the topmost of them, which moves
//! too.
//!
//! A formula grows up from its baseline as well as down (a fraction, cases): where typing
//! made it reach into a region above, it makes room for itself as its editing ends.

use eframe::egui::{Pos2, Rect, vec2};
use mathgui_core::space::{Block, room};
use mathgui_core::worksheet::Worksheet;

use super::selection::top;
use super::{EDGE, FONT_SIZE, GRID, LINE, Sheet};

impl Sheet {
    /// The line space is inserted or removed at: the insertion point's, or that of the
    /// region edited or the topmost one selected.
    pub(super) fn space_line(&self) -> Option<f32> {
        if let Some(point) = self.point {
            return Some(point.y);
        }
        self.editing()
            .into_iter()
            .chain(self.selected())
            .map(|index| self.state.worksheet.regions[index].y)
            .reduce(f32::min)
    }

    /// Whether there is a place to insert or remove space at.
    pub fn can_space(&self) -> bool {
        self.space_line().is_some()
    }

    /// Moves everything from the insertion point's line on a line down, and the insertion
    /// point with it.
    pub fn insert_space(&mut self) {
        if let Some(at) = self.space_line() {
            self.move_below(at, LINE, self.point.map(|p| p + vec2(0.0, LINE)));
        }
    }

    /// Moves everything from the insertion point's line on up, and the insertion point with
    /// it: a line, or as far as there is room. Where the insertion point has none, removes
    /// the space below it. At the top of a page after a page break, removes the break.
    pub fn remove_space(&mut self) {
        let Some(at) = self.space_line() else {
            return;
        };
        let by = self.space_above(at);
        if self.after_break(at) {
            self.remove_page_break();
        } else if by > 0.0 {
            self.move_below(at, -by, self.point.map(|p| p - vec2(0.0, by)));
        } else {
            self.remove_space_below();
        }
    }

    /// Moves everything below the insertion point up to its line at most, by a line or as
    /// far as there is room.
    pub(super) fn remove_space_below(&mut self) {
        let Some(point) = self.point else {
            return;
        };
        let (moving, staying) = self.blocks(point.y);
        let most = moving.iter().map(|b| b.y - point.y).fold(LINE, f32::min);
        let by = room(&moving, &staying, most, GRID);
        self.move_below(point.y, -by, self.point);
    }

    /// How far what begins at or below the line `at` can move up, with the insertion point.
    fn space_above(&self, at: f32) -> f32 {
        let (mut moving, staying) = self.blocks(at);
        // Low enough on the first page, or the one after the page break before, still for a
        // line of text.
        let worksheet = &self.state.worksheet;
        let (lines, start) = (worksheet.below(at), worksheet.stretch_top(at));
        let mut most = worksheet
            .regions
            .iter()
            .filter(|r| lines.contains(&r.y))
            .map(|r| r.y - top(&r.content) - start)
            .fold(LINE, f32::min);
        if let Some(point) = self.point {
            let caret = self.caret_block(point);
            most = most.min(caret.top - start);
            moving.push(caret);
        }
        room(&moving, &staying, most, GRID)
    }

    /// Moves region `id`, whose typing was the undo group `group`, down with everything
    /// below it, as far as it reaches into regions above or over the top margin. A region it
    /// lies on, whose place its own line of text is in (a picture it labels), stays under it.
    /// Undone with the typing; nothing moves where none was.
    pub(super) fn room_above(&mut self, id: u64, group: u64) {
        let (Some(index), Some(own)) = (self.index(id), self.drawn(id)) else {
            return;
        };
        // A plot's typing changes nothing of its height.
        if self.dragging.is_some() || !self.history.in_group(group) || self.is_plot(id) {
            return;
        }
        let extent = own.extent;
        let region = &self.state.worksheet.regions[index];
        let at = region.y;
        let ascent = -self.caret_rect(Pos2::ZERO).top();
        let line = Rect::from_min_size(
            Pos2::new(region.x, at - ascent),
            vec2(extent.width(), 1.2 * FONT_SIZE),
        );
        let over = self
            .state
            .worksheet
            .regions
            .iter()
            .zip(&self.state.ids)
            .filter(|(other, _)| other.y < at)
            .filter_map(|(_, &other)| Some(self.drawn(other)?.extent))
            .filter(|other| other.x_range().intersects(extent.x_range()) && !other.intersects(line))
            .map(|other| other.bottom() - extent.top())
            .fold(0.0, f32::max);
        let below = if over > 0.0 {
            ((over + EDGE) / GRID).ceil() * GRID
        } else {
            0.0
        };
        let by = below.max(self.over_margin(id));
        if by <= 0.0 {
            return;
        }
        let point = self.point.map(|p| {
            let moves = self.state.worksheet.below(at).contains(&p.y);
            if moves { p + vec2(0.0, by) } else { p }
        });
        let lines = self.point.zip(point).map(|(from, to)| (from.y, to.y));
        self.change(Some(group), |state| {
            state.worksheet.move_below(at, by, lines);
        });
        self.point = point;
    }

    /// The insertion point's caret at `point` as space moves it, with room to type.
    pub(super) fn caret_block(&self, point: Pos2) -> Block {
        let caret = self.caret_rect(point);
        Block {
            left: caret.left(),
            top: caret.top(),
            right: caret.left() + 4.0 * GRID,
            bottom: caret.bottom(),
            y: point.y,
        }
    }

    /// The regions that move with space at the line `at`, and those before it, which stay.
    fn blocks(&self, at: f32) -> (Vec<Block>, Vec<Block>) {
        let moving = self.blocks_in(self.state.worksheet.below(at));
        (moving, self.blocks_in(f32::NEG_INFINITY..at))
    }

    /// Moves the regions that begin at or below the line `at`, up to the next page break,
    /// down by `by`, and the insertion point to `point`.
    fn move_below(&mut self, at: f32, by: f32, point: Option<Pos2>) {
        let lines = self.point.zip(point).map(|(from, to)| (from.y, to.y));
        self.change_pages(|worksheet| {
            worksheet.move_below(at, by, lines);
            point
        });
    }

    /// Moves regions with `change`, which gives the insertion point's place after. Undo
    /// takes both back.
    pub(super) fn change_pages(&mut self, change: impl FnOnce(&mut Worksheet) -> Option<Pos2>) {
        self.state.point = None;
        let mut before = self.state.clone();
        let point = change(&mut self.state.worksheet);
        if self.state != before {
            before.point = self.point;
            self.state.point = point;
            self.history.record(before, None);
            self.changed();
        }
        self.point = point;
        self.marquee = None;
        self.reveal_point = true;
    }
}

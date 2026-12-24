//! Inserting and removing space on the page, a line at a time: everything that begins at or
//! below the insertion point's line moves down or up, across the page's whole width (see
//! [`mathgui_core::space`]).
//!
//! At the insertion point Return inserts a line and Backspace removes one, both taking the
//! insertion point along, and Delete removes one below it. The menus' commands also act
//! where a region is edited or regions are selected, from the topmost of them, which moves
//! too.

use eframe::egui::{Pos2, Rect, vec2};
use mathgui_core::space::{Block, room};

use super::selection::top;
use super::{GRID, Sheet};

/// The space a key press inserts or removes.
const LINE: f32 = 3.0 * GRID;

impl Sheet {
    /// The line space is inserted or removed at: the insertion point's, or that of the
    /// region edited or the topmost one selected.
    fn space_line(&self) -> Option<f32> {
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
    /// the space below it.
    pub fn remove_space(&mut self) {
        let Some(at) = self.space_line() else {
            return;
        };
        let by = self.space_above(at);
        if by > 0.0 {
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
        // Low enough on the page still for a line of text.
        let regions = &self.state.worksheet.regions;
        let mut most = regions
            .iter()
            .filter(|r| r.y >= at)
            .map(|r| r.y - top(&r.content))
            .fold(LINE, f32::min);
        if let Some(point) = self.point {
            let caret = self.caret_rect(point);
            most = most.min(caret.top());
            moving.push(Block {
                left: caret.left(),
                top: caret.top(),
                right: caret.left() + 4.0 * GRID,
                bottom: caret.bottom(),
                y: point.y,
            });
        }
        room(&moving, &staying, most, GRID)
    }

    /// The regions that move with space at the line `at`, and those that stay, as they are
    /// drawn, results included.
    fn blocks(&self, at: f32) -> (Vec<Block>, Vec<Block>) {
        let regions = &self.state.worksheet.regions;
        let extent = |id: u64| self.extents.iter().find(|(i, _)| *i == id);
        regions
            .iter()
            .zip(&self.state.ids)
            .map(|(region, &id)| {
                // One not drawn yet is where it begins.
                let rect = extent(id).map_or(
                    Rect::from_pos(Pos2::new(region.x, region.y)),
                    |(_, rect)| self.on_page(*rect),
                );
                Block {
                    left: rect.left(),
                    top: rect.top(),
                    right: rect.right(),
                    bottom: rect.bottom(),
                    y: region.y,
                }
            })
            .partition(|block| block.moves(at))
    }

    /// Moves the regions that begin at or below the line `at` down by `by`, and the insertion
    /// point to `point`. Undo takes both back.
    fn move_below(&mut self, at: f32, by: f32, point: Option<Pos2>) {
        self.state.point = None;
        let mut before = self.state.clone();
        for region in &mut self.state.worksheet.regions {
            if region.y >= at {
                region.y += by;
            }
        }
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

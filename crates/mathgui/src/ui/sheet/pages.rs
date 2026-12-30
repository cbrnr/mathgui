//! The worksheet's pages on the screen, sheets of paper one below the other, and page
//! breaks.
//!
//! Places on the page go on from one page to the next without the gaps between them (see
//! [`mathgui_core::pages`]); [`Sheet::on_screen`] and [`Sheet::place_at`] lead to the screen
//! and back. A region is drawn from the page it begins on, over the gap where it reaches
//! past the page's end.
//!
//! Insert → Page Break breaks the page at the insertion point's line, or that of the region
//! edited or the topmost one selected; Edit → Remove Page Break, or Backspace at the top of
//! the page after it, takes it back.

use std::ops::Range;

use eframe::egui::{self, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use mathgui_core::look::WorksheetFormat;
use mathgui_core::pages::{MARGIN_Y, Margins, PageSize};
use mathgui_core::space::{Block, room};

use super::{Colors, GRID, LINE, START, Sheet, draw_grid};

/// The gap between two pages, in points at 100 %.
const GAP: f32 = 24.0;

/// The size of a page of `size` on the screen at 100 %.
pub(super) fn paper(size: PageSize) -> Vec2 {
    vec2(size.width(), size.height())
}

/// The furthest right a region or the insertion point goes on a page of `size`: the last
/// line of the grid with room on the page after it.
pub(super) fn right(size: PageSize) -> f32 {
    ((size.width() - GRID) / GRID).floor() * GRID
}

impl Sheet {
    pub fn page_size(&self) -> PageSize {
        self.state.worksheet.page_size
    }

    /// How many pages were last shown.
    pub fn pages(&self) -> usize {
        self.pages
    }

    pub fn margins(&self) -> Margins {
        self.state.worksheet.margins
    }

    /// Gives the worksheet another format. Regions stay where they are across the page.
    pub fn set_format(&mut self, format: WorksheetFormat) {
        self.change(None, |state| state.worksheet.set_format(format));
    }

    /// How wide something put at `x` on the page may be: up to the right margin, or where it
    /// begins in that, up to the page's edge.
    pub(super) fn room_right(&self, x: f32) -> f32 {
        let (_, end) = self.state.worksheet.between_margins();
        if x < end {
            end - x
        } else {
            self.page_size().width() - x - GRID
        }
    }

    /// How many pages are shown: one more once the last one has no room for another line
    /// below its regions as they were last drawn, and as many as the insertion point and page
    /// breaks need.
    pub(super) fn count_pages(&self) -> usize {
        let worksheet = &self.state.worksheet;
        // Where Return goes on on the next page (`room_below`).
        let near = START + LINE;
        let reached = self.drawn.iter().map(|drawn| drawn.extent.bottom());
        let begun = worksheet.regions.iter().map(|r| r.y);
        let bottom = begun.chain(reached).fold(0.0, f32::max);
        let point = self.point.map_or(0.0, |p| p.y);
        let last = worksheet.last_page();
        last.max(worksheet.page_of(bottom + near))
            .max(worksheet.page_of(point))
            + 1
    }

    /// How large `pages` pages and the gaps between them are, in points at 100 %.
    pub(super) fn pages_size(&self, pages: usize) -> Vec2 {
        let paper = paper(self.page_size());
        vec2(paper.x, pages as f32 * (paper.y + GAP) - GAP)
    }

    /// Where `page` is on the screen.
    pub(super) fn paper_rect(&self, page: usize) -> Rect {
        let paper = paper(self.page_size());
        let top = page as f32 * (paper.y + GAP);
        Rect::from_min_size(
            self.pages_at + vec2(0.0, top) * self.zoom,
            paper * self.zoom,
        )
    }

    /// Where a place on the page, in points at 100 %, was last shown on screen.
    pub fn on_screen(&self, at: Pos2) -> Pos2 {
        let worksheet = &self.state.worksheet;
        let page = worksheet.page_of(at.y);
        let on_page = vec2(at.x, at.y - worksheet.page_top(page));
        self.paper_rect(page).min + on_page * self.zoom
    }

    /// The page shown at the height of `at` on the screen, or whose gap below it is.
    pub(super) fn page_at(&self, at: Pos2) -> usize {
        let paper = paper(self.page_size());
        let page = (at.y - self.pages_at.y) / self.zoom / (paper.y + GAP);
        (page.floor().max(0.0) as usize).min(self.pages.saturating_sub(1))
    }

    /// The place on the page, in points at 100 %, at `at` on the screen; the page's end for
    /// the gap below it.
    pub(super) fn place_at(&self, at: Pos2) -> Pos2 {
        let page = self.page_at(at);
        let on_page = (at - self.paper_rect(page).min) / self.zoom;
        let end = self.page_size().length() - 0.01;
        let top = self.state.worksheet.page_top(page);
        pos2(on_page.x, top + on_page.y.min(end))
    }

    /// Whether `at` on the screen is on a page, not beside one or between two.
    pub(super) fn on_paper(&self, at: Pos2) -> bool {
        self.paper_rect(self.page_at(at)).contains(at)
    }

    /// `rect` on the screen, of what begins on the line `y`, on the page in points at 100 %:
    /// as it would be there with no gap below its page.
    pub(super) fn on_page(&self, y: f32, rect: Rect) -> Rect {
        let page = self.state.worksheet.page_of(y);
        let (from, to) = (
            self.paper_rect(page).min,
            self.state.worksheet.page_top(page),
        );
        let place = |at: Pos2| ((at - from) / self.zoom).to_pos2() + vec2(0.0, to);
        Rect::from_min_max(place(rect.min), place(rect.max))
    }

    /// Draws the pages in sight, with their grid if it is shown, and outlined while files are
    /// dragged over them (`dropping`). While regions are dragged or scaled or one is edited, marks
    /// at the corners show the margins.
    pub(super) fn show_pages(&self, ui: &Ui, colors: &Colors, dropping: bool) {
        let sight = ui.clip_rect();
        let in_sight = self.page_at(sight.min)..self.page_at(sight.max) + 1;
        for page in in_sight {
            let paper = self.paper_rect(page);
            draw_paper(ui.painter(), paper, colors);
            if self.grid {
                draw_grid(ui.painter(), paper, self.zoom, colors.grid);
            }
            if self.dragging.is_some() || self.scaling.is_some() || self.editing.is_some() {
                let (start, end) = self.state.worksheet.between_margins();
                let (first, last) = (MARGIN_Y, self.page_size().length() - MARGIN_Y);
                let place = |x, y| paper.min + vec2(x, y) * self.zoom;
                let between = Rect::from_min_max(place(start, first), place(end, last));
                draw_corners(ui.painter(), between, CORNER * self.zoom, colors.margin);
            }
            if dropping {
                ui.painter().rect_stroke(
                    paper,
                    2.0,
                    Stroke::new(2.0, colors.active),
                    StrokeKind::Inside,
                );
            }
        }
    }

    /// Whether region `index`, its result too, reaches over its page's right edge, where the
    /// PDF cuts it off.
    fn is_off_page(&mut self, index: usize) -> bool {
        let region = &self.state.worksheet.regions[index];
        let (left, size) = (region.x, region.content.size());
        let width = size.map_or_else(|| self.laid(index).typeset.size().x, |size| size.0);
        left + width > self.page_size().width()
    }

    /// How many regions reach over their page's right edge, of those that begin on `page`, or of
    /// all.
    pub fn off_page(&mut self, page: Option<usize>) -> usize {
        let regions = self.state.worksheet.regions.iter().enumerate();
        let there: Vec<usize> = regions
            .filter(|(_, r)| page.is_none_or(|page| self.state.worksheet.page_of(r.y) == page))
            .map(|(index, _)| index)
            .collect();
        there
            .into_iter()
            .filter(|&index| self.is_off_page(index))
            .count()
    }

    /// Marks the page's right edge where a region in sight reaches over it.
    pub(super) fn mark_off_page(&mut self, ui: &Ui, colors: &Colors) {
        let sight = ui.clip_rect().y_range();
        for index in 0..self.state.worksheet.regions.len() {
            let Some(rect) = self.region_rect(index) else {
                continue;
            };
            if !sight.intersects(rect.y_range()) || !self.is_off_page(index) {
                continue;
            }
            let edge = self.paper_rect(0).right();
            ui.painter()
                .vline(edge, rect.y_range(), Stroke::new(2.0, colors.error));
            let mark = Rect::from_x_y_ranges(edge - 4.0..=edge + 4.0, rect.y_range());
            let id = Id::unique(("mathgui off page", self.state.ids[index]));
            let label = "Reaches off the page: the PDF cuts it off here";
            let response = ui.interact(mark, id, Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
            response.on_hover_text(label);
        }
    }

    /// Breaks the page at the insertion point's line, or that of the region edited or the
    /// topmost one selected: it and what is below it on the page begin a new one, the
    /// insertion point with them.
    pub fn insert_page_break(&mut self) {
        let Some(at) = self.space_line() else {
            return;
        };
        let worksheet = &self.state.worksheet;
        let page = worksheet.page_of(at);
        let rest = self.blocks_in(at..worksheet.page_top(page + 1));
        // Low enough for what reaches far above its line to begin below the margin, but nothing
        // moves down on its page.
        let above = rest.iter().map(|b| at - b.top + MARGIN_Y);
        let above = above.fold(START, f32::max);
        let on_page = (at - worksheet.page_top(page)).max(2.0 * GRID);
        let margin = ((above / GRID).ceil() * GRID).min(on_page);
        let revealed = self.editing().or_else(|| self.selected().first().copied());
        let point = self.point;
        self.change_pages(|worksheet| {
            let top = worksheet.page_top(page + 1);
            worksheet.insert_break(at, margin);
            point.map(|point| {
                // Above what the page already begins with.
                let first = worksheet
                    .regions
                    .iter()
                    .map(|r| r.y)
                    .filter(|&y| rest.is_empty() && y >= top)
                    .fold(f32::INFINITY, f32::min);
                let y = (top + margin).min(first - LINE).max(top + 2.0 * GRID);
                pos2(point.x, y)
            })
        });
        if point.is_none() {
            self.reveal = revealed.map(|index| self.state.ids[index]);
        }
    }

    /// The page that begins after a page break where space would be inserted.
    fn broken_page(&self) -> Option<usize> {
        let page = self.state.worksheet.page_of(self.space_line()?);
        self.state.worksheet.breaks.contains(&page).then_some(page)
    }

    /// Whether the page with the insertion point, the region edited or the topmost one
    /// selected begins after a page break.
    pub fn can_remove_page_break(&self) -> bool {
        self.broken_page().is_some()
    }

    /// Whether the line `at` is at the top of a page that begins after a page break: where
    /// [`Sheet::insert_page_break`] puts it or higher, with nothing before it.
    pub(super) fn after_break(&self, at: f32) -> bool {
        let worksheet = &self.state.worksheet;
        let page = worksheet.page_of(at);
        let top = worksheet.page_top(page);
        worksheet.breaks.contains(&page)
            && at - top <= START
            && !worksheet.regions.iter().any(|r| (top..at).contains(&r.y))
    }

    /// Takes away the page break before the page of the insertion point (or the region
    /// edited or selected). What is on the page goes on below what is on the page before, as
    /// far as it fits there; the rest stays, from the page's top on.
    pub fn remove_page_break(&mut self) {
        let Some(page) = self.broken_page() else {
            return;
        };
        let worksheet = &self.state.worksheet;
        let top = worksheet.page_top(page);
        let mut moving = self.blocks_in(top..worksheet.page_top(page + 1));
        moving.extend(self.point.map(|point| self.caret_block(point)));
        let staying = self.blocks_in(f32::NEG_INFINITY..top);
        let first = moving.iter().map(|b| b.y).fold(f32::INFINITY, f32::min);
        let up = if moving.is_empty() {
            0.0
        } else {
            let most = first - worksheet.page_top(page - 1) - START;
            // As far below what stays as a line is below another.
            (room(&moving, &staying, most + 2.0 * GRID, GRID) - 2.0 * GRID).max(0.0)
        };
        // The first line with something that would reach into the bottom margin: it stays, and all
        // below it.
        let line = moving
            .iter()
            .filter(|b| b.bottom - up > top - MARGIN_Y)
            .map(|b| b.y)
            .reduce(f32::min);
        let rest = line.map(|line| {
            let blocks = moving.iter().filter(|b| b.y >= line);
            let above = blocks
                .map(|b| line - b.top + MARGIN_Y)
                .fold(START, f32::max);
            let margin = (above / GRID).ceil() * GRID;
            // With nothing gone from above it, it stays where it is.
            let rest_up = if line > first {
                line - top - margin
            } else {
                0.0
            };
            (line, rest_up.max(0.0))
        });
        let point = self.point;
        self.change_pages(|worksheet| {
            worksheet.remove_break(page, up, rest);
            point.map(|point| match rest {
                Some((line, rest_up)) if point.y >= line => point - vec2(0.0, rest_up),
                _ => point - vec2(0.0, up),
            })
        });
    }

    /// The regions that begin on the lines `lines`, as they are drawn, results included.
    pub(super) fn blocks_in(&self, lines: Range<f32>) -> Vec<Block> {
        let regions = &self.state.worksheet.regions;
        regions
            .iter()
            .zip(&self.state.ids)
            .filter(|(region, _)| lines.contains(&region.y))
            .map(|(region, &id)| {
                // One not drawn yet is where it begins.
                let rect = self
                    .drawn(id)
                    .map_or(Rect::from_pos(pos2(region.x, region.y)), |drawn| {
                        drawn.extent
                    });
                Block {
                    left: rect.left(),
                    top: rect.top(),
                    right: rect.right(),
                    bottom: rect.bottom(),
                    y: region.y,
                }
            })
            .collect()
    }
}

/// A sheet of paper at `rect`.
fn draw_paper(painter: &egui::Painter, rect: Rect, colors: &Colors) {
    let shadow = egui::Shadow {
        offset: [0, 2],
        blur: 8,
        spread: 0,
        color: egui::Color32::from_black_alpha(40),
    };
    painter.add(shadow.as_shape(rect, 2.0));
    painter.rect_filled(rect, 2.0, colors.paper);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, colors.edge),
        StrokeKind::Outside,
    );
}

/// The length of the lines that mark a corner between the margins, in points at 100 %.
const CORNER: f32 = 12.0;

/// Marks the corners of `rect` with lines of `length` that go outward from them, so that none
/// crosses what begins at its edges.
fn draw_corners(painter: &egui::Painter, rect: Rect, length: f32, color: egui::Color32) {
    let stroke = Stroke::new(1.0, color);
    for (corner, out) in [
        (rect.left_top(), vec2(-1.0, -1.0)),
        (rect.right_top(), vec2(1.0, -1.0)),
        (rect.left_bottom(), vec2(-1.0, 1.0)),
        (rect.right_bottom(), vec2(1.0, 1.0)),
    ] {
        for along in [vec2(out.x, 0.0), vec2(0.0, out.y)] {
            painter.line_segment([corner, corner + along * length], stroke);
        }
    }
}

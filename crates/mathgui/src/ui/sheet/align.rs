//! Lining regions up as they are placed with the pointer. A region dragged, or the insertion
//! point clicked, near a margin, the left edge of another region on its page or its baseline
//! goes right there rather than to the grid's next step; Alt leaves it to the grid. While
//! regions are dragged, lines show what the one under the pointer is in line with.
//!
//! All there is to line up with is on the grid, and nothing is pulled over another region.

use eframe::egui::{self, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use mathgui_core::pages::MARGIN_Y;
use mathgui_core::worksheet::Content;

use super::{Colors, GRID, Sheet, snap};

/// How near something is pulled into line from, in points at 100 %: from a step and a half of
/// the grid, so that nothing ends up a step beside a line by accident.
const REACH: f32 = 12.0;

/// How far a line's ascent may reach over the top margin without being moved: parentheses do
/// by a hair.
const HAIR: f32 = 2.0;

/// What there is to line up with, on the page in points at 100 %.
struct Lines {
    /// The left margin, and the regions' left edges.
    across: Vec<f32>,
    /// The highest place below the top margin, and the regions' baselines or tops.
    down: Vec<f32>,
}

/// Whether regions with `a` and `b` line up by the same line of theirs: formulas and texts by
/// their baselines, pictures and plots by their tops.
fn alike(a: &Content, b: &Content) -> bool {
    a.size().is_some() == b.size().is_some()
}

/// The one of `lines` nearest to `at`, if it is in reach.
fn nearest(at: f32, lines: &[f32]) -> Option<f32> {
    let near = lines.iter().copied().filter(|l| (l - at).abs() <= REACH);
    near.min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
}

/// Where what is to go to `want` goes: in line across and down, or else one of them, or on
/// the grid, the first of these that is `free`; none if none is.
fn pulled(want: Pos2, lines: &Lines, free: impl Fn(Pos2) -> bool) -> Option<Pos2> {
    let near = snap(want);
    let x = nearest(want.x, &lines.across).unwrap_or(near.x);
    let y = nearest(want.y, &lines.down).unwrap_or(near.y);
    [pos2(x, y), pos2(x, near.y), pos2(near.x, y), near]
        .into_iter()
        .find(|&at| free(at))
}

impl Sheet {
    /// How far below its page's top something that reaches `above` over its line goes at the
    /// highest, to be below the margin.
    fn highest(above: f32) -> f32 {
        ((MARGIN_Y + above - HAIR) / GRID).ceil() * GRID
    }

    /// What there is to line up with on the page of the line `y`, but the regions `but`, for
    /// what reaches `above` over its line; `like` tells the regions it lines up with down the
    /// page.
    fn lines(&self, y: f32, above: f32, but: &[u64], like: impl Fn(&Content) -> bool) -> Lines {
        let worksheet = &self.state.worksheet;
        let page = worksheet.page_of(y);
        let mut lines = Lines {
            across: vec![worksheet.between_margins().0],
            down: vec![worksheet.page_top(page) + Sheet::highest(above)],
        };
        for (region, id) in worksheet.regions.iter().zip(&self.state.ids) {
            if worksheet.page_of(region.y) == page && !but.contains(id) {
                lines.across.push(region.x);
                if like(&region.content) {
                    lines.down.push(region.y);
                }
            }
        }
        lines
    }

    /// Whether `rect`, on the page in points at 100 %, touches no region but those of `but`.
    fn is_free(&self, rect: Rect, but: &[u64]) -> bool {
        let mut others = self.drawn.iter().filter(|drawn| !but.contains(&drawn.id));
        !others.any(|drawn| drawn.extent.intersects(rect))
    }

    /// Where the insertion point goes for a click that asks for `want`: between the margins,
    /// in line with what is near.
    pub(super) fn point_in_line(&self, want: Pos2) -> Pos2 {
        let caret = self.caret_rect(Pos2::ZERO);
        let free = |at: Pos2| {
            let line = Rect::from_min_size(caret.min, vec2(GRID, caret.height()));
            self.is_free(line.translate(at.to_vec2()), &[])
        };
        let worksheet = &self.state.worksheet;
        let page = worksheet.page_of(want.y);
        let lines = self.lines(want.y, -caret.top(), &[], |content| {
            content.size().is_none()
        });
        let (start, end) = worksheet.between_margins();
        let first = worksheet.page_top(page) + Sheet::highest(-caret.top());
        let last = worksheet.lines_between_margins(page).1 - GRID;
        let inside = want.clamp(pos2(start, first), pos2(end, last));
        // Beside a region that begins at the margin it goes into the margin.
        pulled(inside, &lines, free)
            .or_else(|| pulled(want, &lines, free))
            .unwrap_or_else(|| snap(want))
    }

    /// Where region `id`, at `from` before its drag, goes as the pointer has it at `want`,
    /// dragged with the regions `moving`: in line with what is near, in the directions it
    /// moved in.
    pub(super) fn drag_in_line(&self, id: u64, from: Pos2, want: Pos2, moving: &[u64]) -> Pos2 {
        let near = snap(want);
        let (Some(index), Some(drawn)) = (self.index(id), self.drawn(id)) else {
            return near;
        };
        let region = &self.state.worksheet.regions[index];
        // How far it reaches from its place.
        let reach = drawn.extent.translate(-vec2(region.x, region.y));
        let like = |content: &Content| alike(content, &region.content);
        let mut lines = self.lines(want.y, -reach.top(), moving, like);
        let mut want = want;
        if near.x == from.x {
            lines.across.clear();
            want.x = from.x;
        }
        if near.y == from.y {
            lines.down.clear();
            want.y = from.y;
        }
        let free = |at: Pos2| self.is_free(reach.translate(at.to_vec2()), moving);
        // One dragged over another region, as a label onto a picture, goes by the grid.
        pulled(want, &lines, free).unwrap_or(near)
    }

    /// The width, for something at `x` that is to be `width` wide, that ends at the right
    /// margin if that is near.
    pub(super) fn width_in_line(&self, x: f32, width: f32) -> f32 {
        let (_, end) = self.state.worksheet.between_margins();
        if (x + width - end).abs() <= REACH && end > x {
            end - x
        } else {
            width
        }
    }

    /// How far down region `id` has to go for its first line to be below its page's top
    /// margin: 0 if it is, or if it was put into the margin itself.
    pub(super) fn over_margin(&self, id: u64) -> f32 {
        let (Some(index), Some(drawn)) = (self.index(id), self.drawn(id)) else {
            return 0.0;
        };
        let worksheet = &self.state.worksheet;
        let y = worksheet.regions[index].y;
        let on_page = y - worksheet.page_top(worksheet.page_of(y));
        let line = Sheet::highest(-self.caret_rect(Pos2::ZERO).top());
        if on_page < line {
            return 0.0;
        }
        (Sheet::highest(y - drawn.extent.top()) - on_page).max(0.0)
    }

    /// Draws what region `id`, dragged with the regions `moving`, is in line with: a margin,
    /// or the regions on its page with the same left edge, or the same baseline or top.
    pub(super) fn draw_lines(
        &self,
        painter: &egui::Painter,
        id: u64,
        moving: &[u64],
        colors: &Colors,
    ) {
        let (Some(index), Some(own)) = (self.index(id), self.drawn(id)) else {
            return;
        };
        let worksheet = &self.state.worksheet;
        let region = &worksheet.regions[index];
        let page = worksheet.page_of(region.y);
        let others = worksheet.regions.iter().zip(&self.state.ids);
        let others = others
            .filter(|(other, id)| worksheet.page_of(other.y) == page && !moving.contains(id))
            .filter_map(|(other, &id)| Some((other, self.drawn(id)?.extent)));
        let (mut across, mut down) = (None::<Rect>, None::<Rect>);
        for (other, extent) in others {
            if other.x == region.x {
                across = Some(across.unwrap_or(own.extent).union(extent));
            }
            if other.y == region.y && alike(&other.content, &region.content) {
                down = Some(down.unwrap_or(own.extent).union(extent));
            }
        }
        let (start, end) = worksheet.between_margins();
        let (first, last) = worksheet.lines_between_margins(page);
        if region.x == start {
            across = Some(Rect::from_min_max(pos2(start, first), pos2(end, last)));
        }
        // The page's own coordinates, as a line may reach past what is on it.
        let origin = self.paper_rect(page).min;
        let top = worksheet.page_top(page);
        let place = |x: f32, y: f32| origin + vec2(x, y - top) * self.zoom;
        let line = |from: Pos2, to: Pos2| {
            painter.line_segment([from, to], Stroke::new(1.0, colors.active));
        };
        if let Some(rect) = across {
            line(place(region.x, rect.top()), place(region.x, rect.bottom()));
        }
        if let Some(rect) = down {
            line(place(rect.left(), region.y), place(rect.right(), region.y));
        }
        if region.y - top == Sheet::highest(region.y - own.extent.top()) {
            line(place(start, first), place(end, first));
        }
    }
}

/// Whether what is placed with the pointer goes by the grid alone.
pub(super) fn by_grid(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.modifiers.alt)
}

/// `size` made `width` wide, its proportions kept.
pub(super) fn widened(size: Vec2, width: f32) -> Vec2 {
    size * (width / size.x)
}

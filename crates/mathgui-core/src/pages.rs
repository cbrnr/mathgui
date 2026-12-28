//! The pages of a worksheet: their size, page breaks, and what moves with space inserted
//! and removed and with a page break.
//!
//! Regions' places go on from one page to the next: page `k` (from 0) has the lines from
//! `k` times [`PageSize::length`] on. The pages from one page break to the next are a
//! stretch. Space inserted or removed moves only what is in its stretch, so what begins
//! after a page break stays where it is on its page; pages are added before the break as the
//! stretch grows, and removed as it shrinks. None of this changes the order regions are
//! evaluated in.

use std::ops::Range;

use crate::worksheet::Worksheet;

/// The size of a worksheet's pages, upright. Lengths are in points on the page, 96 an inch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PageSize {
    #[default]
    A4,
    Letter,
}

impl PageSize {
    pub const ALL: [PageSize; 2] = [PageSize::A4, PageSize::Letter];

    pub fn label(self) -> &'static str {
        match self {
            PageSize::A4 => "A4",
            PageSize::Letter => "Letter",
        }
    }

    /// The name the file format and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            PageSize::A4 => "a4",
            PageSize::Letter => "letter",
        }
    }

    pub fn from_name(name: &str) -> Option<PageSize> {
        PageSize::ALL.into_iter().find(|s| s.name() == name)
    }

    pub fn width(self) -> f32 {
        match self {
            PageSize::A4 => 794.0,
            PageSize::Letter => 816.0,
        }
    }

    pub fn height(self) -> f32 {
        match self {
            PageSize::A4 => 1123.0,
            PageSize::Letter => 1056.0,
        }
    }

    /// How far below a page's top the next page's lines begin: the page's height in whole
    /// steps of the grid (8 points), so that the grid begins at every page's top.
    pub fn length(self) -> f32 {
        match self {
            PageSize::A4 => 1120.0,
            PageSize::Letter => 1056.0,
        }
    }

    /// The page (from 0) the line `y` is on.
    fn page_of(self, y: f32) -> usize {
        (y / self.length()).floor().clamp(0.0, LAST_PAGE as f32) as usize
    }

    /// The paper's exact width and height in PDF's points, 72 an inch.
    pub fn paper(self) -> (f32, f32) {
        match self {
            PageSize::A4 => (595.276, 841.89),
            PageSize::Letter => (612.0, 792.0),
        }
    }
}

/// The room kept free at the left and the right of a worksheet's pages: new regions, headers
/// and footers begin there. Regions may be moved into it. Those above and below are the same
/// for all, [`MARGIN_Y`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Margins {
    Narrow,
    #[default]
    Normal,
    Wide,
}

impl Margins {
    pub const ALL: [Margins; 3] = [Margins::Narrow, Margins::Normal, Margins::Wide];

    pub fn label(self) -> &'static str {
        match self {
            Margins::Narrow => "Narrow",
            Margins::Normal => "Normal",
            Margins::Wide => "Wide",
        }
    }

    /// The name the file format and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Margins::Narrow => "narrow",
            Margins::Normal => "normal",
            Margins::Wide => "wide",
        }
    }

    pub fn from_name(name: &str) -> Option<Margins> {
        Margins::ALL.into_iter().find(|m| m.name() == name)
    }

    /// How wide each of the two is, in points: whole steps of the grid, so that regions begin
    /// right at the left one.
    pub fn width(self) -> f32 {
        match self {
            Margins::Narrow => 24.0,
            Margins::Normal => 72.0,
            Margins::Wide => 96.0,
        }
    }
}

/// The margin at the top and the bottom of each page: room for the header and the footer. A
/// line of text with its baseline a line further down, 72 points, reaches up to it.
pub const MARGIN_Y: f32 = 56.0;

/// The step of the grid regions are on.
const GRID: f32 = 8.0;

/// The furthest page there is; what is written further down is on it.
pub const LAST_PAGE: usize = 99_999;

/// The pages from one page break to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stretch {
    first: usize,
    /// The page the next page break begins, if there is one.
    end: Option<usize>,
}

impl Worksheet {
    /// The page (from 0) the line `y` is on.
    pub fn page_of(&self, y: f32) -> usize {
        self.page_size.page_of(y)
    }

    /// The left and the right end of the room between the margins, both on the grid: the right
    /// margin is up to a step wider than the left one.
    pub fn between_margins(&self) -> (f32, f32) {
        let margin = self.margins.width();
        let end = self.page_size.width() - margin;
        (margin, (end / GRID).floor() * GRID)
    }

    /// The first and the last line of the room between the margins of `page`.
    pub fn lines_between_margins(&self, page: usize) -> (f32, f32) {
        let top = self.page_top(page);
        (top + MARGIN_Y, top + self.page_size.length() - MARGIN_Y)
    }

    /// The first line of `page`.
    pub fn page_top(&self, page: usize) -> f32 {
        page as f32 * self.page_size.length()
    }

    fn stretch(&self, page: usize) -> Stretch {
        Stretch {
            first: self.breaks.range(..=page).next_back().copied().unwrap_or(0),
            end: self.breaks.range(page + 1..).next().copied(),
        }
    }

    /// The first line after the last page break before the line `at` (or on it).
    pub fn stretch_top(&self, at: f32) -> f32 {
        self.page_top(self.stretch(self.page_of(at)).first)
    }

    /// The lines that move with space inserted or removed at the line `at`: from it to the
    /// next page break.
    pub fn below(&self, at: f32) -> Range<f32> {
        let end = self.stretch(self.page_of(at)).end;
        at..end.map_or(f32::INFINITY, |page| self.page_top(page))
    }

    /// The last page something is on: a region, or the page a break begins.
    pub fn last_page(&self) -> usize {
        self.regions
            .iter()
            .map(|r| self.page_of(r.y))
            .chain(self.breaks.last().copied())
            .max()
            .unwrap_or(0)
    }

    /// Moves the regions that begin at or below the line `at`, up to the next page break,
    /// down by `by` (up if negative). What comes after the break moves by whole pages: down
    /// as the pages before it no longer hold what is there, and up as the last of them, no
    /// longer needed, goes. `point` is the insertion point's line before and after, which
    /// needs its page too.
    pub fn move_below(&mut self, at: f32, by: f32, point: Option<(f32, f32)>) {
        let moving = self.below(at);
        // Told apart before those after the break move.
        let moved = self.regions_in(&moving);
        let Stretch { first, end } = self.stretch(self.page_of(at));
        if let Some(end) = end {
            let last = |by: f32, point: Option<f32>| {
                self.regions
                    .iter()
                    .filter(|r| self.page_of(r.y) >= first && r.y < moving.end)
                    .map(|r| if r.y >= at { r.y + by } else { r.y })
                    .chain(point)
                    .map(|y| self.page_of(y))
                    .fold(first, usize::max)
            };
            let before = last(0.0, point.map(|(before, _)| before));
            let after = last(by, point.map(|(_, after)| after));
            if after >= end {
                self.move_pages(end, (after + 1 - end) as isize);
            } else if before + 1 == end && after < before {
                self.move_pages(end, -((before - after) as isize));
            }
        }
        for index in moved {
            self.regions[index].y += by;
        }
    }

    /// The indices of the regions that begin on the lines `lines`.
    fn regions_in(&self, lines: &Range<f32>) -> Vec<usize> {
        (0..self.regions.len())
            .filter(|&i| lines.contains(&self.regions[i].y))
            .collect()
    }

    /// Moves the pages from `from` on, with their regions and page breaks, down by `by`
    /// pages.
    fn move_pages(&mut self, from: usize, by: isize) {
        let (top, shift) = (self.page_top(from), by as f32 * self.page_size.length());
        for region in self.regions.iter_mut().filter(|r| r.y >= top) {
            region.y += shift;
        }
        self.breaks = std::mem::take(&mut self.breaks)
            .into_iter()
            .map(|page| {
                if page >= from {
                    page.saturating_add_signed(by)
                } else {
                    page
                }
            })
            .collect();
    }

    /// Breaks the page at the line `at`: what begins at or below it on its page moves to a
    /// new page after it, the line `margin` below that page's top, and the pages that follow
    /// move down a page whole. Where nothing on the page begins below the line, the page
    /// that follows begins after the break, unless it does already. Returns the page after
    /// the break.
    pub fn insert_break(&mut self, at: f32, margin: f32) -> usize {
        let new = self.page_of(at) + 1;
        let moved = self.regions_in(&(at..self.page_top(new)));
        if !moved.is_empty() || self.breaks.contains(&new) {
            self.move_pages(new, 1);
        }
        let by = self.page_top(new) + margin - at;
        for index in moved {
            self.regions[index].y += by;
        }
        self.breaks.insert(new);
        new
    }

    /// Takes away the page break `page` begins after. What is on the page moves up by `up`,
    /// which must bring it to the page before. With a `rest`, a line and how far up, what
    /// begins at or below that line stays on the page, moved up by that much; without one,
    /// the pages that follow move up a page.
    pub fn remove_break(&mut self, page: usize, up: f32, rest: Option<(f32, f32)>) {
        if !self.breaks.remove(&page) {
            return;
        }
        for index in self.regions_in(&(self.page_top(page)..self.page_top(page + 1))) {
            let y = &mut self.regions[index].y;
            *y -= match rest {
                Some((line, rest_up)) if *y >= line => rest_up,
                _ => up,
            };
        }
        if rest.is_none() {
            self.move_pages(page + 1, -1);
        }
    }

    /// Gives the pages another size. What begins after a page break stays at its distance
    /// from the page's top, on as many pages as it needs.
    pub fn set_page_size(&mut self, size: PageSize) {
        let old = self.clone();
        self.page_size = size;
        let starts: Vec<usize> = std::iter::once(0)
            .chain(old.breaks.iter().copied())
            .collect();
        self.breaks.clear();
        let mut first = 0;
        for (index, &start) in starts.iter().enumerate() {
            if index > 0 {
                self.breaks.insert(first);
            }
            let shift = self.page_top(first) - old.page_top(start);
            let mut last = first;
            for (region, before) in self.regions.iter_mut().zip(&old.regions) {
                if old.stretch(old.page_of(before.y)).first == start {
                    region.y = before.y + shift;
                    last = last.max(size.page_of(region.y));
                }
            }
            first = last + 1;
        }
    }
}

//! The worksheet as a PDF file, and a page or regions of it as an SVG file: as they are shown, in
//! light mode's colors, without the grid and what editing shows.

use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use mathgui_core::headers::{Edge, Side, Slot, Values};
use mathgui_core::worksheet::{Content, Picture};

use super::{Colors, EDGE, ROUNDED, Sheet, Shown, Typeset};
use crate::pdf::{self, Piece};
use crate::svg;

/// The most pages a file gets: a region moved far down by hand in a worksheet's file would
/// ask for any number.
const MOST_PAGES: usize = 2000;

/// A region, header or footer laid out for the file: its place on the page, and what is there.
struct Placed<'a> {
    /// The page it begins on.
    page: usize,
    rect: Rect,
    /// The color of its background, if it is highlighted.
    highlight: Option<Color32>,
    looks: Looks<'a>,
}

enum Looks<'a> {
    Typeset(Typeset, Box<super::Inks>),
    Picture(&'a Picture),
}

/// What an SVG file shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    /// These regions, by their ids, and nothing around them.
    Regions(Vec<u64>),
    /// All of a page, counted from 0.
    Page(usize),
}

/// The room around regions in an SVG file, for ink that reaches out of its box.
const ROOM: f32 = 2.0;

impl Sheet {
    /// The worksheet as a PDF file titled `title`, its headers and footers too, with the results
    /// last computed (see [`Sheet::calculated`]). A region that reaches past its page's end goes on
    /// on the next, so nothing of it is lost. Pages at the end with nothing on them are left out.
    /// Why not, if it can't be written.
    pub fn pdf(&self, title: &str) -> Result<Vec<u8>, String> {
        let colors = Colors::light(Color32::BLACK);
        let placed = self.placed_regions(|_| true, &colors);
        let last = self.last_used(placed.iter().map(|p| p.rect.bottom()));
        if last >= MOST_PAGES {
            return Err(format!("it has more than {MOST_PAGES} pages"));
        }
        let headers: Vec<Vec<Placed<'_>>> = (0..=last)
            .map(|page| self.placed_headers(page, last, title, &colors))
            .collect();
        let pages: Vec<Vec<Piece<'_>>> = (0..=last)
            .map(|page| self.page_pieces(page, &headers[page], &placed))
            .collect();
        pdf::write(title, self.page_size(), &pages)
    }

    /// What an SVG file shows if it is exported now: the regions selected, or else the page in
    /// sight.
    pub fn svg_subject(&self) -> Subject {
        let selected = self.selected();
        if selected.is_empty() {
            return Subject::Page(self.page_in_sight().min(self.last_drawn()));
        }
        let ids = selected.into_iter().map(|index| self.state.ids[index]);
        Subject::Regions(ids.collect())
    }

    /// `subject` as an SVG file titled `title`, with the results last computed, as
    /// [`Sheet::pdf`] shows it: a page on white, regions on nothing. `None` if none of the
    /// regions are there anymore.
    pub fn svg(&self, title: &str, subject: &Subject) -> Option<String> {
        let colors = Colors::light(Color32::BLACK);
        match subject {
            Subject::Page(page) => {
                let placed = self.placed_regions(|_| true, &colors);
                let last = self.last_used(placed.iter().map(|p| p.rect.bottom()));
                let headers = self.placed_headers(*page, last.max(*page), title, &colors);
                let size = self.page_size();
                let paper = Rect::from_min_size(Pos2::ZERO, vec2(size.width(), size.height()));
                let pieces = self.page_pieces(*page, &headers, &placed);
                Some(svg::write(title, paper, Some(Color32::WHITE), &pieces))
            }
            Subject::Regions(ids) => {
                let placed = self.placed_regions(|id| ids.contains(&id), &colors);
                let extent = placed.iter().map(Placed::extent).reduce(Rect::union)?;
                let up = extent.min.to_vec2() - Vec2::splat(ROOM);
                let view = Rect::from_min_size(Pos2::ZERO, extent.size() + Vec2::splat(2.0 * ROOM));
                let pieces = pieces(placed.iter(), up);
                Some(svg::write(title, view, None, &pieces))
            }
        }
    }

    /// The regions whose ids are `wanted`, laid out in `colors`.
    fn placed_regions(&self, wanted: impl Fn(u64) -> bool, colors: &Colors) -> Vec<Placed<'_>> {
        let worksheet = &self.state.worksheet;
        let regions = worksheet.regions.iter().enumerate();
        let wanted = regions.filter(|(index, _)| wanted(self.state.ids[*index]));
        let placed = wanted.map(|(index, region)| {
            let at = pos2(region.x, region.y);
            let page = worksheet.page_of(region.y);
            match &region.content {
                Content::Picture(picture) => Placed {
                    page,
                    rect: Rect::from_min_size(at, vec2(picture.width, picture.height)),
                    highlight: None,
                    looks: Looks::Picture(picture),
                },
                Content::Math(_) | Content::Text(_) | Content::Plot(_) => {
                    let shown = self.shown(index);
                    let typeset = self.typeset(index, &shown);
                    let at = at - vec2(0.0, typeset.baseline());
                    Placed {
                        page,
                        rect: Rect::from_min_size(at, typeset.size()),
                        highlight: region.highlight.map(|color| colors.highlight(color)),
                        looks: Looks::Typeset(typeset, Box::new(self.inks(&shown, colors))),
                    }
                }
            }
        });
        placed.collect()
    }

    /// What is drawn on `page`: its `headers`, and those of the regions `placed` that reach onto
    /// it, above them as on the screen.
    fn page_pieces<'a>(
        &self,
        page: usize,
        headers: &'a [Placed<'a>],
        placed: &'a [Placed<'a>],
    ) -> Vec<Piece<'a>> {
        let size = self.page_size();
        // The paper is a little longer than its lines.
        let past = size.height() - size.length();
        let top = self.state.worksheet.page_top(page);
        let on_page = |p: &&Placed<'_>| {
            let reaches = p.rect.bottom() - past > top && p.rect.top() < top + size.length();
            p.page == page || reaches
        };
        let shown = headers.iter().chain(placed.iter().filter(on_page));
        pieces(shown, vec2(0.0, top))
    }

    /// The header and footer of `page` in a worksheet called `title` whose last page is `last`.
    fn placed_headers(
        &self,
        page: usize,
        last: usize,
        title: &str,
        colors: &Colors,
    ) -> Vec<Placed<'_>> {
        let values = Values {
            page: page + 1,
            pages: last + 1,
            title,
            date: &super::headers::today(),
        };
        let top = vec2(0.0, self.state.worksheet.page_top(page));
        Edge::ALL
            .into_iter()
            .flat_map(|edge| Side::ALL.map(|side| Slot { edge, side }))
            .filter_map(|slot| {
                let (at, typeset) = self.lay_header(slot, &values)?;
                Some(Placed {
                    page,
                    rect: Rect::from_min_size(at + top, typeset.size()),
                    highlight: None,
                    looks: Looks::Typeset(typeset, Box::new(self.inks(&Shown::Nothing, colors))),
                })
            })
            .collect()
    }
}

/// What is drawn of `placed` on a page that begins `up` below the first: the backgrounds of what
/// is highlighted, and all else over them.
fn pieces<'a>(placed: impl Iterator<Item = &'a Placed<'a>> + Clone, up: Vec2) -> Vec<Piece<'a>> {
    let highlights = placed.clone().filter_map(|p| {
        let rect = p.extent().translate(-up);
        Some(Piece::Box(rect, ROUNDED, p.highlight?))
    });
    highlights
        .chain(placed.clone().flat_map(|p| p.pieces(up)))
        .collect()
}

impl Placed<'_> {
    /// Where it is, with its background if it has one.
    fn extent(&self) -> Rect {
        match self.highlight {
            Some(_) => self.rect.expand(EDGE),
            None => self.rect,
        }
    }

    /// What is drawn on a page that begins `up` below the first.
    fn pieces(&self, up: Vec2) -> Vec<Piece<'_>> {
        let rect = self.rect.translate(-up);
        match &self.looks {
            Looks::Picture(picture) => vec![Piece::Picture(rect, picture)],
            Looks::Typeset(typeset, inks) => {
                let mut pieces: Vec<Piece<'_>> = typeset
                    .parts(inks)
                    .into_iter()
                    .map(|part| Piece::Items(rect.min + part.offset, part.items, part.colors))
                    .collect();
                if let Typeset::Text(text) = typeset {
                    pieces.extend(text.links.iter().map(|link| {
                        let r = &link.rect;
                        let link_rect =
                            Rect::from_min_max(pos2(r.left, r.top), pos2(r.right, r.bottom));
                        Piece::Link(link_rect.translate(rect.min.to_vec2()), link.url.as_str())
                    }));
                }
                pieces
            }
        }
    }
}

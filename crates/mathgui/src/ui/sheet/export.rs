//! The worksheet as a PDF file: its pages as they are shown, in light mode's colors, without
//! the grid and what editing shows.

use eframe::egui::{Color32, Rect, Vec2, pos2, vec2};
use mathgui_core::headers::{Edge, Side, Slot, Values};
use mathgui_core::worksheet::{Content, Picture};

use super::{Colors, Sheet, Shown, Typeset};
use crate::pdf::{self, Piece};

/// The most pages a file gets: a region moved far down by hand in a worksheet's file would
/// ask for any number.
const MOST_PAGES: usize = 2000;

/// A region, header or footer laid out for the file: its place on the page, and what is there.
struct Placed<'a> {
    /// The page it begins on.
    page: usize,
    rect: Rect,
    looks: Looks<'a>,
}

enum Looks<'a> {
    Typeset(Typeset, super::Inks),
    Picture(&'a Picture),
}

impl Sheet {
    /// The worksheet as a PDF file titled `title`, its headers and footers too, with the results last computed (see
    /// [`Sheet::calculated`]). A region that reaches past its page's end goes on on the next,
    /// so nothing of it is lost. Pages at the end with nothing on them are left out. Why not,
    /// if it can't be written.
    pub fn pdf(&self, title: &str) -> Result<Vec<u8>, String> {
        let worksheet = &self.state.worksheet;
        let colors = Colors::light(Color32::BLACK);
        let mut placed = Vec::new();
        for (index, region) in worksheet.regions.iter().enumerate() {
            let at = pos2(region.x, region.y);
            let page = worksheet.page_of(region.y);
            placed.push(match &region.content {
                // Not drawn yet.
                Content::Plot(_) => continue,
                Content::Picture(picture) => Placed {
                    page,
                    rect: Rect::from_min_size(at, vec2(picture.width, picture.height)),
                    looks: Looks::Picture(picture),
                },
                Content::Math(_) | Content::Text(_) => {
                    let shown = self.shown(index);
                    let typeset = self.typeset(index, &shown);
                    let at = at - vec2(0.0, typeset.baseline());
                    Placed {
                        page,
                        rect: Rect::from_min_size(at, typeset.size()),
                        looks: Looks::Typeset(typeset, self.inks(&shown, &colors)),
                    }
                }
            });
        }
        let size = self.page_size();
        // The paper is a little longer than its lines.
        let past = size.height() - size.length();
        let on_page = |p: &Placed<'_>, page: usize| {
            let top = worksheet.page_top(page);
            let reaches = p.rect.bottom() - past > top && p.rect.top() < top + size.length();
            p.page == page || reaches
        };
        let last = self.last_used(placed.iter().map(|p| p.rect.bottom()));
        if last >= MOST_PAGES {
            return Err(format!("it has more than {MOST_PAGES} pages"));
        }
        let date = super::headers::today();
        let headers: Vec<Vec<Placed<'_>>> = (0..=last)
            .map(|page| {
                let values = Values {
                    page: page + 1,
                    pages: last + 1,
                    title,
                    date: &date,
                };
                self.placed_headers(page, &values, &colors)
            })
            .collect();
        let pages: Vec<Vec<Piece<'_>>> = (0..=last)
            .map(|page| {
                let up = vec2(0.0, worksheet.page_top(page));
                let regions = placed.iter().filter(|p| on_page(p, page));
                // Below the regions, as on the screen.
                headers[page]
                    .iter()
                    .chain(regions)
                    .flat_map(|p| p.pieces(up))
                    .collect()
            })
            .collect();
        pdf::write(title, size, &pages)
    }

    /// The header and footer of `page`, with `values`.
    fn placed_headers(&self, page: usize, values: &Values<'_>, colors: &Colors) -> Vec<Placed<'_>> {
        let top = vec2(0.0, self.state.worksheet.page_top(page));
        Edge::ALL
            .into_iter()
            .flat_map(|edge| Side::ALL.map(|side| Slot { edge, side }))
            .filter_map(|slot| {
                let (at, typeset) = self.lay_header(slot, values)?;
                Some(Placed {
                    page,
                    rect: Rect::from_min_size(at + top, typeset.size()),
                    looks: Looks::Typeset(typeset, self.inks(&Shown::Nothing, colors)),
                })
            })
            .collect()
    }
}

impl Placed<'_> {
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

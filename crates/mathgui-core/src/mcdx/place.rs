//! Where the regions of an imported worksheet go.

use super::GRID;
use crate::pages::PageSize;
use crate::worksheet::{Content, Region, Worksheet};

/// The size of a region as it is shown, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measured {
    pub width: f32,
    pub height: f32,
    /// How far its first baseline lies below its top; 0 for a picture or a plot, which are
    /// placed by their top.
    pub baseline: f32,
}

/// The space kept at the left and right of the page and at the top and bottom of each.
const MARGIN_X: f32 = 24.0;
const MARGIN_Y: f32 = 40.0;
/// The space kept between a region and the one below it.
const GAP: f32 = 4.0;

/// The space between regions that were beside the page, in the lines they are put in.
const BETWEEN: f32 = 2.0 * GRID;

fn up(value: f32) -> f32 {
    (value / GRID).ceil() * GRID
}

/// Whether the file has `region`, not yet placed, beside a page of `size`, at its right.
pub(super) fn is_beside(region: &Region, size: PageSize) -> bool {
    region.x + MARGIN_X >= size.width()
}

/// Places the regions of a `row` across a page of `page`: where they were, but beside one
/// another, further to the left where they would reach over the page's edge. Those with no
/// room, and those that were beside the page, go into lines of their own. How many regions
/// each line holds.
fn across(row: &mut [(&mut Region, Measured)], page: PageSize) -> Vec<usize> {
    let end = page.width() - MARGIN_X;
    let mut lines = vec![0];
    let mut right = 0.0_f32;
    // Whether this is a line of its own, no longer where the regions were.
    let mut own = false;
    for (region, size) in row {
        let empty = lines.last() == Some(&0);
        let x = if own {
            up(right + BETWEEN)
        } else {
            let leftmost = up(right + GAP).max(MARGIN_X);
            let last = ((end - size.width) / GRID).floor() * GRID;
            up(region.x + MARGIN_X).min(last).max(leftmost)
        };
        let full = !empty && x + size.width > end;
        if full || (!own && is_beside(region, page)) {
            own = true;
            region.x = MARGIN_X;
            if !empty {
                lines.push(0);
            }
        } else {
            region.x = x;
        }
        right = region.x + size.width;
        if let Some(count) = lines.last_mut() {
            *count += 1;
        }
    }
    lines
}

/// Places the regions of `worksheet`, just imported: where the file has them, on the grid.
/// Regions that were at one height stay a row, but those beside the page, where nothing is
/// printed, go into lines below it. A row moves down, with all after it, where it
/// would overlap a region above or reach over the end of its page. The order of evaluation
/// stays that of the file. `measured` holds the size of each region, in order.
pub fn place(worksheet: &mut Worksheet, measured: &[Measured]) {
    let page = worksheet.page_size;
    let length = page.length();
    let mut regions: Vec<(&mut Region, Measured)> = worksheet
        .regions
        .iter_mut()
        .zip(measured.iter().copied())
        .collect();
    // The boxes placed: left, right and bottom.
    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
    // How far rows moved down, and the last place regions are evaluated by.
    let mut shift = 0.0_f32;
    let mut last = 0.0_f32;
    for row in regions.chunk_by_mut(|(a, _), (b, _)| b.y - a.y < 1.0) {
        let top = row[0].0.y + MARGIN_Y;
        let mut rest = &mut *row;
        // Where the row's line before ends.
        let mut above_line = f32::MIN;
        for count in across(rest, page) {
            let (row, after) = rest.split_at_mut(count);
            rest = after;
            let above = row.iter().map(|(_, s)| s.baseline).fold(0.0, f32::max);
            let height = row
                .iter()
                .map(|(_, s)| above - s.baseline + s.height)
                .fold(0.0, f32::max);
            // Down: below what overlaps across.
            let mut y = (top + shift).max(above_line);
            for (region, size) in row.iter() {
                for &(left, right, bottom) in &placed {
                    if region.x < right && left < region.x + size.width {
                        y = y.max(bottom + GAP);
                    }
                }
            }
            // On one page, if it fits on one.
            let end = ((y / length).floor() + 1.0) * length;
            if y + height > end - MARGIN_Y && height <= length - 2.0 * MARGIN_Y {
                y = end + MARGIN_Y;
            }
            y = up(y);
            shift = shift.max(y - top);
            let baseline = up(y + above).max(last + GRID);
            for (region, size) in row {
                region.y = match region.content {
                    Content::Math(_) | Content::Text(_) => baseline,
                    Content::Picture(_) | Content::Plot(_) => y.max(last + GRID),
                };
                // A picture takes no part in the evaluation.
                if !matches!(region.content, Content::Picture(_)) {
                    last = last.max(region.y);
                }
                let bottom = region.y - size.baseline + size.height;
                above_line = above_line.max(bottom + GAP);
                placed.push((region.x, region.x + size.width, bottom));
            }
        }
    }
}

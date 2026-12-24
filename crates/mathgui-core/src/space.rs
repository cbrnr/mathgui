//! Inserting and removing space on the page: everything that begins at or below a line moves
//! down or up together, across the page's whole width. A region that begins above the line
//! stays, even where it reaches past it. The order regions are evaluated in never changes.

/// A region, or the insertion point's caret, as space moves it: its edges on the page, in
/// points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// Where it begins: a formula's or text's (first) baseline, a picture's top edge.
    pub y: f32,
}

impl Block {
    /// Whether it moves with the space inserted or removed at the line `at`.
    pub fn moves(&self, at: f32) -> bool {
        self.y >= at
    }
}

/// How much two blocks may overlap, for rounding.
const TOUCHING: f32 = 0.01;

/// How far up `moving` can go, at most by `most`, in whole steps of `grid`: until one of
/// them would overlap one of `staying`, or no longer begin below it.
pub fn room(moving: &[Block], staying: &[Block], most: f32, grid: f32) -> f32 {
    let room = moving
        .iter()
        .flat_map(|m| staying.iter().map(move |s| (m, s)))
        .map(|(m, s)| {
            let below = m.y - s.y - grid;
            let beside = m.left >= s.right || m.right <= s.left;
            if beside {
                below
            } else {
                below.min(m.top - s.bottom)
            }
        })
        .fold(most, f32::min);
    ((room + TOUCHING) / grid).floor().max(0.0) * grid
}

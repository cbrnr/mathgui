//! Arranging regions on the page: aligning their edges, centers or baselines, and
//! distributing them with equal gaps. Regions stay on the grid, so what can't meet exactly
//! (right edges, centers) comes as close as a step of the grid allows.

/// A way to arrange regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Arrangement {
    /// Left edges at the leftmost one.
    Left,
    /// Centers, left to right, at the widest region's.
    Center,
    /// Right edges at the rightmost one.
    Right,
    /// Baselines at the topmost one; a picture stands on it.
    Baselines,
    /// Top edges at the topmost one.
    Top,
    /// Centers, top to bottom, at the tallest region's.
    Middle,
    /// Bottom edges at the lowest one.
    Bottom,
    /// Equal gaps left to right, between the outermost regions.
    Horizontally,
    /// Equal gaps top to bottom, between the outermost regions. Regions on one baseline
    /// are a row, which stays together.
    Vertically,
}

impl Arrangement {
    pub const ALL: [Arrangement; 9] = [
        Arrangement::Left,
        Arrangement::Center,
        Arrangement::Right,
        Arrangement::Baselines,
        Arrangement::Top,
        Arrangement::Middle,
        Arrangement::Bottom,
        Arrangement::Horizontally,
        Arrangement::Vertically,
    ];

    /// How many regions it takes: with fewer there is nothing to arrange.
    pub fn least(self) -> usize {
        match self {
            Arrangement::Horizontally | Arrangement::Vertically => 3,
            _ => 2,
        }
    }
}

/// A region as it is arranged: its edges on the page, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// The (first) baseline of a formula or text; none for a picture.
    pub baseline: Option<f32>,
}

/// How far each of `blocks` moves, right and down, to be arranged as `how` says: whole
/// steps of `grid`.
pub fn arrange(blocks: &[Block], how: Arrangement, grid: f32) -> Vec<(f32, f32)> {
    let across = |moves: Vec<f32>| moves.into_iter().map(|x| (x, 0.0)).collect();
    let down = |moves: Vec<f32>| moves.into_iter().map(|y| (0.0, y)).collect();
    let xs: Vec<Span> = blocks.iter().map(|b| Span(b.left, b.right)).collect();
    let ys: Vec<Span> = blocks.iter().map(|b| Span(b.top, b.bottom)).collect();
    let starts = |spans: &[Span]| to_edge(spans.iter().map(|s| s.0), f32::min, grid);
    let ends = |spans: &[Span]| to_edge(spans.iter().map(|s| s.1), f32::max, grid);
    match how {
        Arrangement::Left => across(starts(&xs)),
        Arrangement::Center => across(to_center(&xs, grid)),
        Arrangement::Right => across(ends(&xs)),
        Arrangement::Baselines => down(to_baseline(blocks, grid)),
        Arrangement::Top => down(starts(&ys)),
        Arrangement::Middle => down(to_center(&ys, grid)),
        Arrangement::Bottom => down(ends(&ys)),
        Arrangement::Horizontally => across(distribute(&xs, grid)),
        Arrangement::Vertically => down(distribute_rows(blocks, grid)),
    }
}

/// Where a region begins and ends in one direction.
#[derive(Clone, Copy)]
struct Span(f32, f32);

impl Span {
    fn size(self) -> f32 {
        self.1 - self.0
    }

    fn center(self) -> f32 {
        (self.0 + self.1) / 2.0
    }
}

/// The whole steps of `grid` nearest to `by`; halfway between two, the smaller move, so
/// that arranging again moves nothing.
fn steps(by: f32, grid: f32) -> f32 {
    let steps = (by.abs() / grid - 0.5).ceil().max(0.0);
    steps * grid * by.signum()
}

/// Moves `edges` to the outermost of them, which `outer` picks of two. Edges already as
/// close to one of them as the grid allows stay, so that arranging again moves nothing.
fn to_edge(
    edges: impl Iterator<Item = f32> + Clone,
    outer: impl Fn(f32, f32) -> f32,
    grid: f32,
) -> Vec<f32> {
    let near = |to: f32| edges.clone().all(|e| (e - to).abs() <= grid / 2.0 + 1e-2);
    let target = edges.clone().reduce(outer).unwrap_or_default();
    if edges.clone().any(near) {
        return edges.map(|_| 0.0).collect();
    }
    edges.map(|e| steps(target - e, grid)).collect()
}

/// Moves the centers of `spans` to that of the largest, which stays.
fn to_center(spans: &[Span], grid: f32) -> Vec<f32> {
    let largest = spans
        .iter()
        .copied()
        .reduce(|a, b| if b.size() > a.size() { b } else { a });
    let target = largest.map_or(0.0, Span::center);
    spans
        .iter()
        .map(|s| steps(target - s.center(), grid))
        .collect()
}

/// Moves baselines to the topmost one, and pictures to stand on it; pictures alone, to the
/// topmost bottom edge.
fn to_baseline(blocks: &[Block], grid: f32) -> Vec<f32> {
    let Some(target) = blocks.iter().filter_map(|b| b.baseline).reduce(f32::min) else {
        return to_edge(blocks.iter().map(|b| b.bottom), f32::min, grid);
    };
    blocks
        .iter()
        .map(|b| steps(target - b.baseline.unwrap_or(b.bottom), grid))
        .collect()
}

/// Makes the gaps between `spans` equal, in the order of their centers. The first to begin
/// and the last to end stay.
fn distribute(spans: &[Span], grid: f32) -> Vec<f32> {
    let mut moves = vec![0.0; spans.len()];
    let indices = 0..spans.len();
    let Some(first) = indices
        .clone()
        .min_by(|&a, &b| spans[a].0.total_cmp(&spans[b].0))
    else {
        return moves;
    };
    let Some(last) = indices
        .clone()
        .filter(|&i| i != first)
        .max_by(|&a, &b| spans[a].1.total_cmp(&spans[b].1))
    else {
        return moves;
    };
    let mut between: Vec<usize> = indices.filter(|&i| i != first && i != last).collect();
    between.sort_by(|&a, &b| spans[a].center().total_cmp(&spans[b].center()));
    let taken: f32 = between.iter().map(|&i| spans[i].size()).sum();
    let gap = (spans[last].0 - spans[first].1 - taken) / (between.len() + 1) as f32;
    let mut at = spans[first].1 + gap;
    for i in between {
        moves[i] = steps(at - spans[i].0, grid);
        at += spans[i].size() + gap;
    }
    moves
}

/// Makes the gaps between rows equal: the regions on one baseline together, and each
/// picture on its own.
fn distribute_rows(blocks: &[Block], grid: f32) -> Vec<f32> {
    let mut rows: Vec<(Option<f32>, Span)> = Vec::new();
    let row_of: Vec<usize> = blocks
        .iter()
        .map(|block| {
            let row = rows
                .iter()
                .position(|(baseline, _)| baseline.is_some() && *baseline == block.baseline);
            match row {
                Some(row) => {
                    let span = &mut rows[row].1;
                    *span = Span(span.0.min(block.top), span.1.max(block.bottom));
                    row
                }
                None => {
                    rows.push((block.baseline, Span(block.top, block.bottom)));
                    rows.len() - 1
                }
            }
        })
        .collect();
    let spans: Vec<Span> = rows.into_iter().map(|(_, span)| span).collect();
    let moves = distribute(&spans, grid);
    row_of.into_iter().map(|row| moves[row]).collect()
}

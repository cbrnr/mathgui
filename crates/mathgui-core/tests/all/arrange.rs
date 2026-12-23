//! Arranging regions: where aligned edges, centers and baselines meet, equal gaps, and that
//! regions stay on the grid.

use mathgui_core::arrange::{Arrangement, Block, arrange};
use proptest::prelude::*;

const GRID: f32 = 8.0;

/// A formula `ascent` above and `descent` below its baseline.
fn formula(x: f32, y: f32, width: f32, ascent: f32, descent: f32) -> Block {
    Block {
        left: x,
        top: y - ascent,
        right: x + width,
        bottom: y + descent,
        baseline: Some(y),
    }
}

fn picture(x: f32, y: f32, width: f32, height: f32) -> Block {
    Block {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
        baseline: None,
    }
}

/// `blocks` after they are arranged.
fn arranged(blocks: &[Block], how: Arrangement) -> Vec<Block> {
    blocks
        .iter()
        .zip(arrange(blocks, how, GRID))
        .map(|(b, (x, y))| Block {
            left: b.left + x,
            top: b.top + y,
            right: b.right + x,
            bottom: b.bottom + y,
            baseline: b.baseline.map(|b| b + y),
        })
        .collect()
}

#[test]
fn left_edges_and_baselines_meet_exactly() {
    let blocks = [
        formula(80.0, 104.0, 50.0, 11.0, 4.0),
        formula(72.0, 96.0, 90.0, 25.0, 13.0),
        picture(200.0, 40.0, 64.0, 40.0),
    ];
    let left = arranged(&blocks, Arrangement::Left);
    assert!(left.iter().all(|b| b.left == 72.0), "{left:?}");
    // A picture stands on the baseline.
    let row = arranged(&blocks, Arrangement::Baselines);
    assert_eq!(row[0].baseline, Some(96.0));
    assert_eq!(row[1].baseline, Some(96.0));
    assert_eq!(row[2].bottom, 96.0);
}

#[test]
fn the_widest_region_stays_when_centers_meet() {
    let blocks = [
        formula(72.0, 72.0, 32.0, 11.0, 4.0),
        formula(160.0, 104.0, 128.0, 11.0, 4.0),
    ];
    let centered = arranged(&blocks, Arrangement::Center);
    assert_eq!((centered[0].left, centered[1].left), (208.0, 160.0));
}

#[test]
fn gaps_are_equal_between_the_outermost_regions() {
    let blocks = [
        picture(400.0, 0.0, 40.0, 40.0),
        picture(0.0, 0.0, 80.0, 40.0),
        picture(88.0, 0.0, 40.0, 40.0),
        picture(104.0, 0.0, 80.0, 40.0),
    ];
    // 400 − 80 − 40 − 80 is 200, in three gaps of 66.7, on the grid.
    let spread = arranged(&blocks, Arrangement::Horizontally);
    let lefts: Vec<f32> = spread.iter().map(|b| b.left).collect();
    assert_eq!(lefts, [400.0, 0.0, 144.0, 256.0]);
}

#[test]
fn regions_on_one_baseline_stay_a_row_as_rows_are_distributed() {
    let row = |y: f32| {
        [
            formula(72.0, y, 40.0, 11.0, 5.0),
            formula(300.0, y, 60.0, 19.0, 13.0),
        ]
    };
    let blocks = [row(80.0), row(120.0), row(240.0)].concat();
    let spread = arranged(&blocks, Arrangement::Vertically);
    let baselines: Vec<f32> = spread.iter().filter_map(|b| b.baseline).collect();
    assert_eq!(baselines, [80.0, 80.0, 160.0, 160.0, 240.0, 240.0]);
}

/// Regions on the grid, of any size.
fn blocks() -> impl Strategy<Value = Vec<Block>> {
    let block = (
        0..90i32,
        5..200i32,
        10..300i32,
        (10..60i32, 3..40i32),
        any::<bool>(),
    )
        .prop_map(|(x, y, width, (above, below), text)| {
            let (x, y) = (x as f32 * GRID, y as f32 * GRID);
            let (width, above, below) = (width as f32, above as f32, below as f32);
            if text {
                formula(x, y, width, above, below)
            } else {
                picture(x, y, width, above + below)
            }
        });
    proptest::collection::vec(block, 2..8)
}

proptest! {
    #[test]
    fn regions_stay_on_the_grid(blocks in blocks()) {
        for how in Arrangement::ALL {
            for (x, y) in arrange(&blocks, how, GRID) {
                prop_assert_eq!((x % GRID, y % GRID), (0.0, 0.0));
            }
        }
    }

    #[test]
    fn aligned_edges_are_within_half_a_step(blocks in blocks()) {
        type Edge = fn(&Block) -> f32;
        let edges: [(Arrangement, Edge); 7] = [
            (Arrangement::Left, |b| b.left),
            (Arrangement::Center, |b| (b.left + b.right) / 2.0),
            (Arrangement::Right, |b| b.right),
            (Arrangement::Baselines, |b| b.baseline.unwrap_or(b.bottom)),
            (Arrangement::Top, |b| b.top),
            (Arrangement::Middle, |b| (b.top + b.bottom) / 2.0),
            (Arrangement::Bottom, |b| b.bottom),
        ];
        for (how, edge) in edges {
            let after = arranged(&blocks, how);
            let near = |to: f32| after.iter().all(|b| (edge(b) - to).abs() <= GRID / 2.0);
            prop_assert!(
                after.iter().any(|b| near(edge(b))) || near(blocks.iter().filter_map(|b| b.baseline).fold(f32::INFINITY, f32::min)),
                "{:?}: {:?}", how, after
            );
        }
    }

    #[test]
    fn aligning_again_moves_nothing(blocks in blocks()) {
        for how in &Arrangement::ALL[..7] {
            let once = arranged(&blocks, *how);
            prop_assert_eq!(&arranged(&once, *how), &once, "{:?}", how);
        }
    }

    #[test]
    fn distributing_keeps_the_outermost_regions(blocks in blocks()) {
        type Start = fn(&Block) -> f32;
        let ways: [(Arrangement, Start); 2] = [
            (Arrangement::Horizontally, |b| b.left),
            (Arrangement::Vertically, |b| b.top),
        ];
        for (how, start) in ways {
            let first = blocks.iter().map(start).fold(f32::INFINITY, f32::min);
            let after = arranged(&blocks, how);
            prop_assert!(
                blocks.iter().zip(&after).any(|(b, a)| b == a && start(b) == first),
                "{:?}: {:?}", how, after
            );
        }
    }
}

//! Inserting and removing space: what moves, and how far up it can go.

use mathgui_core::space::{Block, room};
use proptest::prelude::*;

const GRID: f32 = 8.0;
const LINE: f32 = 24.0;

/// A line of text, `width` wide.
fn line(x: f32, y: f32, width: f32) -> Block {
    Block {
        left: x,
        top: y - 11.0,
        right: x + width,
        bottom: y + 4.0,
        y,
    }
}

/// The blocks that move at the line `at`, and those that stay.
fn split(blocks: &[Block], at: f32) -> (Vec<Block>, Vec<Block>) {
    blocks.iter().partition(|b| b.moves(at))
}

fn shifted(block: Block, by: f32) -> Block {
    Block {
        top: block.top + by,
        bottom: block.bottom + by,
        y: block.y + by,
        ..block
    }
}

#[test]
fn space_is_removed_up_to_the_region_above() {
    let above = [line(72.0, 72.0, 100.0)];
    // 15 points high each, on the grid: 16 below is the closest.
    let room_at = |y| room(&[line(72.0, y, 100.0)], &above, LINE, GRID);
    assert_eq!(room_at(200.0), LINE);
    assert_eq!(room_at(104.0), 16.0);
    assert_eq!(room_at(88.0), 0.0);
    // Overlapping already.
    assert_eq!(room_at(80.0), 0.0);
}

#[test]
fn a_region_beside_another_stays_below_its_line() {
    let above = [line(72.0, 72.0, 100.0)];
    assert_eq!(room(&[line(300.0, 88.0, 50.0)], &above, LINE, GRID), 8.0);
}

#[test]
fn a_tall_region_beside_leaves_room() {
    let tall = Block {
        bottom: 300.0,
        ..line(72.0, 72.0, 100.0)
    };
    let beside = line(300.0, 200.0, 50.0);
    assert_eq!(room(&[beside], &[tall], LINE, GRID), LINE);
    // One below it, touching it, keeps all that moves with it from rising.
    let below = line(72.0, 312.0, 100.0);
    assert_eq!(room(&[beside, below], &[tall], LINE, GRID), 0.0);
}

/// Regions on the grid, of any size.
fn blocks() -> impl Strategy<Value = Vec<Block>> {
    let block = (0..90i32, 5..60i32, 10..300i32, 0..60i32, 3..80i32).prop_map(
        |(x, y, width, above, below)| {
            let (x, y) = (x as f32 * GRID, y as f32 * GRID);
            Block {
                left: x,
                top: y - above as f32,
                right: x + width as f32,
                bottom: y + below as f32,
                y,
            }
        },
    );
    proptest::collection::vec(block, 0..10)
}

/// The blocks' indices in the order they are evaluated.
fn order(blocks: &[Block]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..blocks.len()).collect();
    order.sort_by(|&a, &b| {
        let key = |i: usize| (blocks[i].y, blocks[i].left);
        key(a).partial_cmp(&key(b)).expect("numbers")
    });
    order
}

/// How far two blocks overlap from top to bottom, if they do at all.
fn overlap(a: &Block, b: &Block) -> f32 {
    if a.left >= b.right || b.left >= a.right {
        return 0.0;
    }
    (a.bottom.min(b.bottom) - a.top.max(b.top)).max(0.0)
}

proptest! {
    #[test]
    fn removing_space_keeps_the_order_and_the_grid_and_overlaps_nothing(
        blocks in blocks(), at in 0..70i32
    ) {
        let at = at as f32 * GRID;
        let (moving, staying) = split(&blocks, at);
        let by = room(&moving, &staying, LINE, GRID);
        prop_assert!((0.0..=LINE).contains(&by) && by % GRID == 0.0, "{}", by);
        let after: Vec<Block> = blocks
            .iter()
            .map(|&b| if b.moves(at) { shifted(b, -by) } else { b })
            .collect();
        prop_assert_eq!(order(&after), order(&blocks));
        for i in 0..blocks.len() {
            for j in 0..i {
                prop_assert!(
                    overlap(&after[i], &after[j]) <= overlap(&blocks[i], &blocks[j]) + 0.01
                );
            }
        }
    }

    #[test]
    fn space_inserted_can_be_removed_again(blocks in blocks(), at in 0..70i32) {
        let at = at as f32 * GRID;
        let (moving, staying) = split(&blocks, at);
        prop_assume!(moving.iter().all(|m| staying.iter().all(|s| overlap(m, s) == 0.0)));
        let down: Vec<Block> = moving.iter().map(|&b| shifted(b, LINE)).collect();
        prop_assert_eq!(room(&down, &staying, LINE, GRID), LINE);
    }

    #[test]
    fn inserting_space_keeps_the_order(blocks in blocks(), at in 0..70i32) {
        let at = at as f32 * GRID;
        let after: Vec<Block> = blocks
            .iter()
            .map(|&b| if b.moves(at) { shifted(b, LINE) } else { b })
            .collect();
        prop_assert_eq!(order(&after), order(&blocks));
    }
}

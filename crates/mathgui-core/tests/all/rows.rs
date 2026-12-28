//! The caret's moves through the editing tree, and typing at it.

use mathgui_core::rows::{Caret, CaseRows, Node, Row, Step};
use proptest::prelude::*;

/// `x^2/(1+y)=`: a fraction with a superscript in its numerator.
fn sample() -> Row {
    Row::new(vec![
        Node::Frac {
            num: Row::new(vec![Node::Char('x'), Node::Sup(Row::chars("2"))]),
            den: Row::chars("1+y"),
        },
        Node::Char('='),
    ])
}

fn caret(path: &[(usize, usize)], offset: usize) -> Caret {
    Caret {
        path: path
            .iter()
            .map(|&(node, child)| Step { node, child })
            .collect(),
        offset,
    }
}

#[test]
fn moving_right_visits_each_place_in_reading_order() {
    let expected = vec![
        caret(&[], 0),
        caret(&[(0, 0)], 0),
        caret(&[(0, 0)], 1),
        caret(&[(0, 0), (1, 0)], 0),
        caret(&[(0, 0), (1, 0)], 1),
        caret(&[(0, 0)], 2),
        caret(&[(0, 1)], 0),
        caret(&[(0, 1)], 1),
        caret(&[(0, 1)], 2),
        caret(&[(0, 1)], 3),
        caret(&[], 1),
        caret(&[], 2),
    ];
    assert_eq!(sample().carets(), expected);
}

#[test]
fn the_ends_stop_the_caret() {
    let row = sample();
    assert_eq!(Caret::start().left(&row), None);
    assert_eq!(Caret::end(&row).right(&row), None);
}

#[test]
fn a_caret_outside_the_formula_does_not_move() {
    let row = sample();
    let lost = caret(&[(5, 0)], 0);
    assert_eq!(lost.right(&row), None);
    assert_eq!(lost.left(&row), None);
}

#[test]
fn typing_puts_characters_at_the_caret() {
    let mut row = sample();
    let mut at = caret(&[(0, 1)], 3);
    assert!(at.insert(&mut row, 'z'));
    assert!(at.insert(&mut row, '2'));
    assert_eq!(row.row_at(&at.path), Some(&Row::chars("1+yz2")));
    assert_eq!(at.offset, 5);
}

#[test]
fn backspace_removes_characters_and_enters_structures() {
    let mut row = sample();
    let mut at = caret(&[(0, 0)], 2);
    // Before it, the superscript: the caret goes into it.
    assert!(at.backspace(&mut row));
    assert_eq!(at, caret(&[(0, 0), (1, 0)], 1));
    assert!(at.backspace(&mut row));
    assert_eq!(row.row_at(&at.path), Some(&Row::default()));
    // At the start of the formula, nothing to remove.
    let mut start = Caret::start();
    assert!(!start.backspace(&mut row));
}

fn tree() -> impl Strategy<Value = Row> {
    let leaf = prop::collection::vec(prop::char::range('a', 'e').prop_map(Node::Char), 0..3)
        .prop_map(Row::new);
    leaf.prop_recursive(4, 40, 4, |inner| {
        prop::collection::vec(
            prop_oneof![
                prop::char::range('a', 'e').prop_map(Node::Char),
                (inner.clone(), inner.clone()).prop_map(|(num, den)| Node::Frac { num, den }),
                inner.clone().prop_map(Node::Sup),
                inner.clone().prop_map(Node::Sqrt),
                inner.clone().prop_map(Node::Paren),
                inner.clone().prop_map(Node::Index),
                prop::collection::vec(inner.clone(), 4).prop_map(|rows| {
                    let [from, to, of, by] = <[Row; 4]>::try_from(rows).unwrap_or_default();
                    Node::Integral { from, to, of, by }
                }),
                (inner.clone(), inner.clone()).prop_map(|(by, of)| Node::Derivative { by, of }),
                (1..3usize, prop::collection::vec(inner.clone(), 4)).prop_map(
                    |(columns, elements)| {
                        Node::Matrix(elements.chunks(columns).map(<[_]>::to_vec).collect())
                    }
                ),
                prop::collection::vec((inner.clone(), inner), 1..3).prop_map(|cases| {
                    Node::Cases(
                        cases
                            .into_iter()
                            .map(|(value, condition)| CaseRows { value, condition })
                            .collect(),
                    )
                }),
            ],
            0..4,
        )
        .prop_map(Row::new)
    })
}

/// Rows in the tree, and nodes in them.
fn count(row: &Row) -> (usize, usize) {
    row.nodes
        .iter()
        .fold((1, row.len()), |(rows, nodes), node| {
            (0..node.child_count())
                .filter_map(|i| node.child(i))
                .map(count)
                .fold((rows, nodes), |(r, n), (cr, cn)| (r + cr, n + cn))
        })
}

proptest! {
    /// Each place is visited once: a row of n nodes has n + 1.
    #[test]
    fn every_place_once(row in tree()) {
        let carets = row.carets();
        let (rows, nodes) = count(&row);
        prop_assert_eq!(carets.len(), rows + nodes);
        let unique: std::collections::HashSet<_> = carets.iter().collect();
        prop_assert_eq!(unique.len(), carets.len());
        prop_assert_eq!(carets.last(), Some(&Caret::end(&row)));
    }

    /// Left undoes right.
    #[test]
    fn left_reverses_right(row in tree()) {
        let carets = row.carets();
        for pair in carets.windows(2) {
            prop_assert_eq!(pair[1].left(&row), Some(pair[0].clone()));
        }
    }
}

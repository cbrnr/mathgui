//! Where in a formula as it is drawn an error is, from the place in its text that the parser or
//! the evaluator gives: the two write the same formula differently (`1/0` is a fraction, whose
//! tree reads `((1)/(0))`).

use std::ops::Range;

use crate::parse::parse_placed;
use crate::rows::{Row, Step, Written};

/// Neighboring nodes of a row to mark: the row's path from the formula's, and which of its
/// nodes; none of them for an empty row, which is marked itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub path: Vec<Step>,
    pub nodes: Range<usize>,
}

/// What to mark in `rows`, the formula `text` as it is drawn, for the error at the bytes
/// `place` of the text; all of it where that can't be told. `None` for an empty formula.
pub fn mark(rows: &Row, text: &str, place: &Range<usize>) -> Option<Mark> {
    if rows.is_empty() {
        return None;
    }
    exactly(rows, text, place).or(Some(Mark {
        path: Vec::new(),
        nodes: 0..rows.len(),
    }))
}

/// What says in `rows`, the formula `text` as it is drawn, what the bytes `place` of the text
/// do; `None` where that can't be told.
pub fn exactly(rows: &Row, text: &str, place: &Range<usize>) -> Option<Mark> {
    let (linear, written) = rows.linear_places();
    let place = moved(text, place, &linear)?;
    find(rows, &mut Vec::new(), &written, &place)
}

/// The bytes of `text` to mark for an error at `place`: where something is missing, what is
/// before it, or else after it. `None` where there is nothing.
pub fn solid(text: &str, place: &Range<usize>) -> Option<Range<usize>> {
    if !text.get(place.clone())?.trim().is_empty() {
        return Some(place.clone());
    }
    let is_solid = |(_, c): &(usize, char)| !c.is_whitespace();
    let before = text[..place.start].char_indices().rev().find(is_solid);
    let after = || {
        text.char_indices()
            .find(|c| c.0 >= place.end && is_solid(c))
    };
    let (at, c) = before.or_else(after)?;
    Some(at..at + c.len_utf8())
}

/// The bytes of `linear` that say what those at `place` in `text` do, the same formula.
fn moved(text: &str, place: &Range<usize>, linear: &str) -> Option<Range<usize>> {
    let there = match (parse_placed(text), parse_placed(linear)) {
        _ if text == linear => place.clone(),
        (Ok(from), Ok(to)) => {
            let ((from, places), (to, there)) = (from.split(), to.split());
            if from != to {
                return None;
            }
            let index = places.iter().position(|p| p == place)?;
            there.get(index)?.clone()
        }
        // It fails for the same reason, elsewhere.
        (Err(_), Err(error)) => error.span,
        _ => return None,
    };
    solid(linear, &there)
}

/// The nodes of `row`, at `path`, that `place` in the text `written` is about: those it is in,
/// or the one inside whose own rows it is.
fn find(
    row: &Row,
    path: &mut Vec<Step>,
    written: &[Written],
    place: &Range<usize>,
) -> Option<Mark> {
    let mut hit = written
        .iter()
        .filter(|w| w.path == *path)
        .filter(|w| w.bytes.start < place.end && place.start < w.bytes.end);
    let first = hit.next()?;
    if row.is_empty() {
        return Some(Mark {
            path: path.clone(),
            nodes: 0..0,
        });
    }
    let nodes = hit.fold(first.node..first.node + 1, |nodes, w| {
        nodes.start.min(w.node)..nodes.end.max(w.node + 1)
    });
    // A placeholder can stand after the last node: the first value missing in `k=`.
    let nodes = nodes.start.min(row.len() - 1)..nodes.end.min(row.len());
    if nodes.len() == 1 {
        let node = &row.nodes[nodes.start];
        for child in 0..node.child_count() {
            path.push(Step {
                node: nodes.start,
                child,
            });
            let inside = written.iter().filter(|w| w.path == *path);
            let bytes = inside
                .map(|w| w.bytes.clone())
                .reduce(|all, bytes| all.start.min(bytes.start)..all.end.max(bytes.end));
            let found = node
                .child(child)
                .filter(|_| bytes.is_some_and(|b| b.start <= place.start && place.end <= b.end))
                .and_then(|row| find(row, path, written, place));
            path.pop();
            if found.is_some() {
                return found;
            }
        }
    }
    Some(Mark {
        path: path.clone(),
        nodes,
    })
}

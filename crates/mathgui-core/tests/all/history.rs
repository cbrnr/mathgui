//! Undo and redo: which states they go back to, and how changes of one group join.

use mathgui_core::history::History;

#[test]
fn undo_and_redo_walk_back_and_forth() {
    let mut history = History::new();
    assert!(!history.can_undo());
    history.record(0, None);
    history.record(1, None);
    // Now 2.
    assert_eq!(history.undo(2), Some(1));
    assert_eq!(history.undo(1), Some(0));
    assert_eq!(history.undo(0), None);
    assert_eq!(history.redo(0), Some(1));
    assert_eq!(history.redo(1), Some(2));
    assert_eq!(history.redo(2), None);
    assert!(history.can_undo());
}

#[test]
fn a_new_change_forgets_what_was_undone() {
    let mut history = History::new();
    history.record(0, None);
    assert_eq!(history.undo(1), Some(0));
    assert!(history.can_redo());
    history.record(0, None);
    assert!(!history.can_redo());
    assert_eq!(history.redo(5), None);
}

#[test]
fn changes_of_one_group_are_undone_together() {
    let mut history = History::new();
    history.record("", Some(1));
    history.record("a", Some(1));
    history.record("ab", Some(1));
    // A change of another group is a step of its own.
    history.record("abc", Some(2));
    assert_eq!(history.undo("abcd"), Some("abc"));
    assert_eq!(history.undo("abc"), Some(""));
    assert_eq!(history.undo(""), None);
}

#[test]
fn a_group_ends_with_undo_or_when_asked() {
    let mut history = History::new();
    history.record(0, Some(1));
    history.end_group();
    history.record(1, Some(1));
    assert_eq!(history.undo(2), Some(1));
    // Typing on after an undo starts a new step.
    history.record(1, Some(1));
    history.record(3, Some(1));
    assert_eq!(history.undo(4), Some(1));
    assert_eq!(history.undo(1), Some(0));
}

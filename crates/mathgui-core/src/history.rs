//! Undo and redo over snapshots of a document: each change records the state before it.
//! Changes recorded in one group (the typing in one region, say) are undone together.

/// How many changes can be undone.
const LIMIT: usize = 500;

/// The states before the changes that can be undone, and after the ones undone.
#[derive(Clone, Debug)]
pub struct History<T> {
    undo: Vec<T>,
    redo: Vec<T>,
    /// The group of the last recorded change, which later changes of the same group join.
    group: Option<u64>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            group: None,
        }
    }
}

impl<T> History<T> {
    pub fn new() -> History<T> {
        History::default()
    }

    /// Records a change made to `before`. With a `group`, a change of the same group as the
    /// last one recorded joins it: undoing goes back to the state before the first. A new
    /// change can't be redone after: what was undone is forgotten.
    pub fn record(&mut self, before: T, group: Option<u64>) {
        self.redo.clear();
        if group.is_some() && group == self.group && !self.undo.is_empty() {
            return;
        }
        self.group = group;
        self.undo.push(before);
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
    }

    /// The state before the last change, given the state `now`, which redo goes back to;
    /// `None` with nothing to undo.
    pub fn undo(&mut self, now: T) -> Option<T> {
        let before = self.undo.pop()?;
        self.redo.push(now);
        self.group = None;
        Some(before)
    }

    /// The state after the last change undone, given the state `now`; `None` with nothing
    /// to redo.
    pub fn redo(&mut self, now: T) -> Option<T> {
        let after = self.redo.pop()?;
        self.undo.push(now);
        self.group = None;
        Some(after)
    }

    /// Ends the group of the last change: the next change of the same group is undone on
    /// its own.
    pub fn end_group(&mut self) {
        self.group = None;
    }

    /// Whether the last change recorded was one of `group`, which another would join.
    pub fn in_group(&self, group: u64) -> bool {
        self.group == Some(group)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Forgets every change (a document opened in place of another).
    pub fn clear(&mut self) {
        *self = History::default();
    }
}

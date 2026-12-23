//! The structural editor of graphical mode: a formula's editing tree with its caret and
//! selection, and what each key does to them.
//!
//! - Characters go in at the caret. `/` makes a fraction of the operand before the caret
//!   (the selection, if there is one; after a number, its unit: `5m/s` is 5 m/s), the
//!   caret in its denominator; `^` a superscript and
//!   `_` a subscript, the caret in them; `√` a square root and `(` parentheses, around the
//!   selection if there is one (`sqrt(` is a root too); `)` leaves the parentheses or root
//!   the caret is in; `:` is the define sign, `≔`, and `@` the angle
//!   sign, `∠`, of a number in polar form, which `/` takes whole (`5∠30°`).
//! - A backslash command (`\alpha`, see [`crate::commands`]) is typed as it is written;
//!   the first character after it that is no letter turns it into its character. A Space
//!   ending it does nothing else.
//! - A script (`x²`, `v_max`) is left by typing an operator at its end, so `x^2+1` typed
//!   as text mode reads it is x² + 1. A subscript is part of a name, so anything but a
//!   letter or digit leaves it. Fractions, roots and parentheses hold what is typed in them
//!   until the caret leaves them.
//! - Space widens the selection a level at a press: the operand at the caret, then the
//!   product, sum, equation or definition it is part of, by the operators' precedence, then
//!   its whole row, then the structure around the row, and so on up to the whole formula
//!   (see [`crate::parts`]). After an operator it does nothing. What is typed next acts on a selection Space made: an
//!   operator goes after it (`*` and `∠` put parentheses around more than one operand), a letter
//!   or digit too, so `x := 3` typed with its spaces is x ≔ 3. Typing replaces a selection
//!   made otherwise (Shift with the arrows, ⌘A).
//! - `=` goes at the end of the formula, which it evaluates; after `≔` it is part of it.
//! - Backspace removes the character before the caret; at the start of a structure's row,
//!   it takes the structure apart, keeping what it held (a fraction just made of `x` goes
//!   back to `x`). Delete removes the character after the caret.
//!
//! The selection is a range of nodes in the caret's row, from an anchor to the caret. A
//! drag selects from where it began to the pointer, in the row both are in or around; a
//! double-click the operand under the pointer ([`Editor::select_operand`]).

use crate::commands::{ANGLE, command};
use crate::parts::{self, Kind, word};
use crate::rows::{Caret, Node, Row, Step};
use crate::typeset::DEFINE;

/// A formula being edited: its tree, the caret and the selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Editor {
    root: Row,
    caret: Caret,
    /// The other end of the selection, an offset in the caret's row; none without one.
    anchor: Option<usize>,
    /// Whether Space made the selection, which what is typed then acts on.
    widened: bool,
    /// Where the selection [`Editor::select_to`] made began, with that selection.
    origin: Option<(Caret, Selection)>,
}

/// A range of nodes in one row: the row's path and the nodes from `start` to `end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub path: Vec<Step>,
    pub start: usize,
    pub end: usize,
}

/// Characters that leave a superscript when typed at its end: the operators that bind
/// less tightly than a power.
const LEAVES_SUP: &[char] = &[
    '+', '-', '\u{2212}', '*', '\u{B7}', '\u{D7}', '/', '\u{F7}', '=', ',', ':', DEFINE, ANGLE, '@',
];

impl Editor {
    /// Editing `root`, the caret at its end.
    pub fn new(root: Row) -> Editor {
        let caret = Caret::end(&root);
        Editor {
            root,
            caret,
            anchor: None,
            widened: false,
            origin: None,
        }
    }

    pub fn root(&self) -> &Row {
        &self.root
    }

    pub fn caret(&self) -> &Caret {
        &self.caret
    }

    /// Puts the caret at `caret`, if it is a place in the formula, without a selection.
    pub fn set_caret(&mut self, caret: Caret) {
        if self
            .root
            .row_at(&caret.path)
            .is_some_and(|row| caret.offset <= row.len())
        {
            self.caret = caret;
            self.anchor = None;
        }
    }

    /// Selects from where the selection began (the caret without one) to `caret`: in the
    /// row both are in, or the structures they are in, in the row around them both.
    pub fn select_to(&mut self, caret: Caret) {
        if self.root.row_at(&caret.path).is_none() {
            return;
        }
        let from = match &self.origin {
            Some((origin, made)) if self.selection().as_ref() == Some(made) => origin.clone(),
            _ => Caret {
                path: self.caret.path.clone(),
                offset: self.anchor.unwrap_or(self.caret.offset),
            },
        };
        let selection = parts::between(&from, &caret);
        if selection.start == selection.end {
            self.set_caret(caret);
            return;
        }
        // The caret at the end the pointer is at: where each lies in the selection's row.
        let depth = selection.path.len();
        let at = |c: &Caret| c.path.get(depth).map_or(c.offset, |s| s.node);
        let forward = at(&caret) >= at(&from);
        let (anchor, offset) = if forward {
            (selection.start, selection.end)
        } else {
            (selection.end, selection.start)
        };
        self.caret = Caret {
            path: selection.path.clone(),
            offset,
        };
        self.anchor = Some(anchor);
        self.widened = false;
        self.origin = Some((from, selection));
    }

    /// Selects the operand at `caret`, after it if `after`, as a double-click does (see
    /// [`parts::operand_at`]): typing replaces it, as any selection of the mouse, and Space
    /// widens from it. Without one there, puts the caret at `caret`.
    pub fn select_operand(&mut self, caret: Caret, after: bool) {
        let operand = parts::operand_at(&self.root, &caret, after);
        self.set_caret(caret);
        if let Some(operand) = operand {
            self.caret.path = operand.path;
            self.select(operand.start, operand.end);
            self.widened = false;
        }
    }

    /// The selection, if it holds any nodes.
    pub fn selection(&self) -> Option<Selection> {
        let anchor = self.anchor?;
        (anchor != self.caret.offset && anchor <= self.row().len()).then(|| Selection {
            path: self.caret.path.clone(),
            start: anchor.min(self.caret.offset),
            end: anchor.max(self.caret.offset),
        })
    }

    /// Selects nodes `start` to `end` of the caret's row, the caret at `end`.
    fn select(&mut self, start: usize, end: usize) {
        self.anchor = Some(start);
        self.caret.offset = end;
        self.widened = true;
    }

    /// The selected nodes as a row of their own.
    pub fn selected(&self) -> Option<Row> {
        let selection = self.selection()?;
        let row = self.root.row_at(&selection.path)?;
        Some(Row::new(row.nodes[selection.start..selection.end].to_vec()))
    }

    /// The caret's row.
    fn row(&self) -> &Row {
        // The caret is always in the tree: every change keeps it there.
        self.root.row_at(&self.caret.path).unwrap_or(&self.root)
    }

    fn row_mut(&mut self) -> Option<&mut Row> {
        self.root.row_at_mut(&self.caret.path)
    }

    /// Takes the selected nodes out, the caret where they were; whether there were any.
    fn take_selection(&mut self) -> Option<Vec<Node>> {
        let selection = self.selection();
        self.anchor = None;
        let selection = selection?;
        self.caret.offset = selection.start;
        let row = self.row_mut()?;
        Some(row.nodes.drain(selection.start..selection.end).collect())
    }

    /// Removes the selection; whether there was one.
    pub fn delete_selection(&mut self) -> bool {
        self.take_selection().is_some()
    }

    /// Types `text`, a character at a time, as [`Editor::type_char`] does.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.type_char(c);
        }
    }

    /// Types `c` at the caret, by the rules in the module's description.
    pub fn type_char(&mut self, c: char) {
        if !c.is_ascii_alphabetic() && self.end_command(c) {
            return;
        }
        match c {
            '/' | '\u{F7}' => self.fraction(),
            '^' | '_' | '√' | '(' => {
                if self.selection().is_none() {
                    self.leave_scripts(c);
                }
                match c {
                    '^' => self.superscript(),
                    '_' => self.subscript(),
                    '√' => self.root_sign(),
                    _ => self.parens(),
                }
            }
            ')' => self.close(),
            ' ' => self.widen(),
            ':' => self.insert(DEFINE),
            '@' => self.insert(ANGLE),
            '\n' | '\r' | '\t' => {}
            c => self.insert(c),
        }
    }

    /// Ends the backslash command written just before the caret, if there is one, as `c`
    /// is typed: its character takes its place. Whether that took `c` too, a Space.
    fn end_command(&mut self, c: char) -> bool {
        if self.anchor.is_some() {
            return false;
        }
        let offset = self.caret.offset;
        let nodes = &self.row().nodes;
        let mut start = offset;
        while start > 0 && matches!(nodes[start - 1], Node::Char(l) if l.is_ascii_alphabetic()) {
            start -= 1;
        }
        if start == 0 || start == offset || nodes[start - 1] != Node::Char('\\') {
            return false;
        }
        let name: String = nodes[start..offset]
            .iter()
            .filter_map(|n| match n {
                Node::Char(c) => Some(*c),
                _ => None,
            })
            .collect();
        let Some(letter) = command(&name) else {
            return false;
        };
        self.caret.offset = start - 1;
        if let Some(row) = self.row_mut() {
            row.nodes.drain(start - 1..offset);
        }
        self.insert(letter);
        c == ' '
    }

    /// Puts `c` at the caret, in place of the selection.
    pub fn insert(&mut self, c: char) {
        if c == '=' {
            self.anchor = None;
            self.caret = Caret::end(&self.root);
            if !matches!(self.root.nodes.last(), Some(Node::Char('=' | DEFINE))) {
                self.put(vec![Node::Char('=')]);
            }
            return;
        }
        match self.selection() {
            Some(selection) if self.widened => {
                self.anchor = None;
                self.caret.offset = selection.end;
                // A sum, or more, multiplied goes in parentheses; a product needs none. A
                // magnitude does unless it is an operand, or one with its unit.
                let loosest = match c {
                    '*' | '\u{B7}' | '\u{D7}' | '\u{22C5}' => Some(Kind::Sum),
                    ANGLE => Some(Kind::Polar),
                    _ => None,
                };
                let loose = match parts::kind_of(self.row(), selection.start, selection.end) {
                    Some(kind) => loosest.is_some_and(|loosest| kind <= loosest),
                    None => {
                        loosest.is_some()
                            && operand_start(self.row(), selection.end) != selection.start
                    }
                };
                if loose {
                    self.anchor = Some(selection.start);
                    self.parens();
                    self.caret.path.pop();
                    self.caret.offset = selection.start + 1;
                }
            }
            _ => {
                self.take_selection();
            }
        }
        self.leave_scripts(c);
        self.put(vec![Node::Char(c)]);
    }

    /// Puts `row`'s nodes at the caret, in place of the selection, the caret after them.
    pub fn insert_row(&mut self, row: Row) {
        self.take_selection();
        self.put(row.nodes);
    }

    fn put(&mut self, nodes: Vec<Node>) {
        let offset = self.caret.offset;
        let count = nodes.len();
        if let Some(row) = self.row_mut() {
            row.nodes.splice(offset..offset, nodes);
            self.caret.offset += count;
        }
    }

    /// Leaves the scripts that `c`, typed at their end, doesn't belong in.
    fn leave_scripts(&mut self, c: char) {
        while let Some(step) = self.caret.path.last().copied() {
            let row = self.row();
            if row.is_empty() || self.caret.offset < row.len() {
                return;
            }
            let parent = &self.caret.path[..self.caret.path.len() - 1];
            let leaves = match self
                .root
                .row_at(parent)
                .and_then(|r| r.nodes.get(step.node))
            {
                Some(Node::Sub(_)) => !c.is_alphanumeric(),
                Some(Node::Sup(_)) => LEAVES_SUP.contains(&c),
                _ => false,
            };
            if !leaves {
                return;
            }
            self.caret.path.pop();
            self.caret.offset = step.node + 1;
            self.anchor = None;
        }
    }

    /// Makes a fraction of the operand before the caret, or of the selection, the caret in
    /// its denominator; with nothing before the caret, an empty one, the caret in its
    /// numerator.
    pub fn fraction(&mut self) {
        let num = match self.take_selection() {
            Some(nodes) => nodes,
            None => {
                self.leave_scripts('/');
                let end = self.caret.offset;
                let start =
                    polar_start(self.row(), end).unwrap_or_else(|| operand_start(self.row(), end));
                self.caret.offset = start;
                match self.row_mut() {
                    Some(row) => row.nodes.drain(start..end).collect(),
                    None => Vec::new(),
                }
            }
        };
        // Parentheses that only grouped the numerator are the fraction bar's job now.
        let num = match <[Node; 1]>::try_from(num) {
            Ok([Node::Paren(inner)]) => inner.nodes,
            Ok([node]) => vec![node],
            Err(nodes) => nodes,
        };
        let child = if num.is_empty() { 0 } else { 1 };
        self.wrap(
            Node::Frac {
                num: Row::new(num),
                den: Row::default(),
            },
            child,
            0,
        );
    }

    /// Puts `node` at the caret and the caret into its row `child`, at `offset`.
    fn wrap(&mut self, node: Node, child: usize, offset: usize) {
        let at = self.caret.offset;
        let Some(row) = self.row_mut() else {
            return;
        };
        row.nodes.insert(at, node);
        self.caret.path.push(Step { node: at, child });
        self.caret.offset = offset;
        self.anchor = None;
    }

    /// A superscript after the caret, the caret in it. A selection is raised, in
    /// parentheses unless it is one operand.
    pub fn superscript(&mut self) {
        if let Some(selection) = self.selection() {
            let one = operand_start(self.row(), selection.end) == selection.start;
            if !one {
                self.parens();
                self.caret.path.pop();
                self.caret.offset = selection.start + 1;
            } else {
                self.caret.offset = selection.end;
            }
            self.anchor = None;
        }
        self.wrap(Node::Sup(Row::default()), 0, 0);
    }

    /// A subscript at the caret, the caret in it.
    pub fn subscript(&mut self) {
        if let Some(selection) = self.selection() {
            self.caret.offset = selection.end;
            self.anchor = None;
        }
        self.wrap(Node::Sub(Row::default()), 0, 0);
    }

    /// A square root at the caret, the caret in it; around the selection, the caret at its
    /// end.
    pub fn root_sign(&mut self) {
        self.around(Node::Sqrt);
    }

    /// Parentheses at the caret, the caret in them; around the selection, the caret at its
    /// end. After `sqrt`, a square root instead.
    pub fn parens(&mut self) {
        let offset = self.caret.offset;
        let name = self.selection().is_none() && offset >= 4 && {
            let nodes = &self.row().nodes;
            let written = nodes[offset - 4..offset]
                .iter()
                .map(|n| match n {
                    Node::Char(c) => *c,
                    _ => '\0',
                })
                .eq("sqrt".chars());
            let alone = offset == 4 || !matches!(nodes[offset - 5], Node::Char(c) if word(c));
            written && alone
        };
        if name {
            self.caret.offset -= 4;
            if let Some(row) = self.row_mut() {
                row.nodes.drain(offset - 4..offset);
            }
            return self.root_sign();
        }
        self.around(Node::Paren);
    }

    fn around(&mut self, make: fn(Row) -> Node) {
        let inner = self.take_selection().unwrap_or_default();
        let count = inner.len();
        self.wrap(make(Row::new(inner)), 0, count);
    }

    /// Leaves the innermost parentheses or root the caret is in, the caret after them.
    pub fn close(&mut self) {
        self.anchor = None;
        let mut path = self.caret.path.clone();
        while let Some(step) = path.pop() {
            if let Some(Node::Paren(_) | Node::Sqrt(_)) =
                self.root.row_at(&path).and_then(|r| r.nodes.get(step.node))
            {
                self.caret = Caret {
                    path,
                    offset: step.node + 1,
                };
                return;
            }
        }
    }

    /// Widens the selection a level: see [`crate::parts`]. Right after an operator,
    /// nothing.
    pub fn widen(&mut self) {
        let (start, end) = match self.selection() {
            Some(s) => (s.start, s.end),
            None => (self.caret.offset, self.caret.offset),
        };
        if let Some(wider) = parts::widen(&self.root, &self.caret.path, start, end) {
            self.caret.path = wider.path;
            self.select(wider.start, wider.end);
        }
    }

    /// Moves the caret one place left, into and out of structures; with a selection, to its
    /// start. With `extend`, widens the selection by a node instead, in the caret's row.
    pub fn left(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.caret.offset);
            self.widened = false;
            self.caret.offset = self.caret.offset.saturating_sub(1);
            return;
        }
        if let Some(selection) = self.selection() {
            self.anchor = None;
            self.caret.offset = selection.start;
            return;
        }
        self.anchor = None;
        if let Some(caret) = self.caret.left(&self.root) {
            self.caret = caret;
        }
    }

    /// Moves the caret one place right, as [`Editor::left`] does left.
    pub fn right(&mut self, extend: bool) {
        if extend {
            let len = self.row().len();
            self.anchor.get_or_insert(self.caret.offset);
            self.widened = false;
            self.caret.offset = (self.caret.offset + 1).min(len);
            return;
        }
        if let Some(selection) = self.selection() {
            self.anchor = None;
            self.caret.offset = selection.end;
            return;
        }
        self.anchor = None;
        if let Some(caret) = self.caret.right(&self.root) {
            self.caret = caret;
        }
    }

    /// To the start of the caret's row, or of the formula if it is there already.
    pub fn home(&mut self) {
        self.anchor = None;
        if self.caret.offset > 0 {
            self.caret.offset = 0;
        } else {
            self.caret = Caret::start();
        }
    }

    /// To the end of the caret's row, or of the formula if it is there already.
    pub fn end(&mut self) {
        self.anchor = None;
        let len = self.row().len();
        if self.caret.offset < len {
            self.caret.offset = len;
        } else {
            self.caret = Caret::end(&self.root);
        }
    }

    /// Selects the whole formula.
    pub fn select_all(&mut self) {
        self.caret = Caret::end(&self.root);
        self.anchor = Some(0);
        self.widened = false;
    }

    /// Removes the selection, or the character before the caret; see the module's
    /// description for structures.
    pub fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        let offset = self.caret.offset;
        if offset > 0 {
            let before = &self.row().nodes[offset - 1];
            if matches!(before, Node::Char(_)) || all_empty(before) {
                if let Some(row) = self.row_mut() {
                    row.nodes.remove(offset - 1);
                    self.caret.offset -= 1;
                }
            } else {
                self.left(false);
            }
            return;
        }
        let Some(step) = self.caret.path.last().copied() else {
            return;
        };
        let parent = self.caret.path[..self.caret.path.len() - 1].to_vec();
        let Some(node) = self
            .root
            .row_at(&parent)
            .and_then(|r| r.nodes.get(step.node))
        else {
            return;
        };
        // What the structure leaves in its place, and where the caret goes in it; `None`
        // to keep it and move left.
        let kept: Option<(Vec<Node>, usize)> = match node {
            Node::Frac { num, den } => match (step.child, num.is_empty(), den.is_empty()) {
                (_, true, _) => Some((den.nodes.clone(), 0)),
                (_, false, true) => Some((num.nodes.clone(), num.len())),
                _ => None,
            },
            Node::Char(_) => None,
            Node::Sup(row) | Node::Sub(row) | Node::Sqrt(row) | Node::Paren(row) => {
                Some((row.nodes.clone(), 0))
            }
        };
        match kept {
            Some((nodes, caret)) => {
                self.caret = Caret {
                    path: parent,
                    offset: step.node,
                };
                if let Some(row) = self.row_mut() {
                    row.nodes.splice(step.node..step.node + 1, nodes);
                    self.caret.offset += caret;
                }
            }
            None => self.left(false),
        }
    }

    /// Removes the selection, or the character after the caret; a structure after it with
    /// nothing in it goes too, and the caret goes into one that holds something.
    pub fn delete(&mut self) {
        if self.delete_selection() {
            return;
        }
        let offset = self.caret.offset;
        match self.row().nodes.get(offset) {
            Some(node) if matches!(node, Node::Char(_)) || all_empty(node) => {
                if let Some(row) = self.row_mut() {
                    row.nodes.remove(offset);
                }
            }
            Some(_) => self.right(false),
            None => {
                // At the end of a structure's row: an empty structure goes.
                let Some(step) = self.caret.path.last().copied() else {
                    return;
                };
                let parent = self.caret.path[..self.caret.path.len() - 1].to_vec();
                let empty = self
                    .root
                    .row_at(&parent)
                    .and_then(|r| r.nodes.get(step.node))
                    .is_some_and(all_empty);
                if empty {
                    self.caret = Caret {
                        path: parent,
                        offset: step.node,
                    };
                    if let Some(row) = self.row_mut() {
                        row.nodes.remove(step.node);
                    }
                } else {
                    self.right(false);
                }
            }
        }
    }
}

/// Whether `node` is a structure with nothing in its rows.
fn all_empty(node: &Node) -> bool {
    node.child_count() > 0
        && (0..node.child_count()).all(|i| node.child(i).is_none_or(Row::is_empty))
}

/// Where the number in polar form that ends at `end` in `row` starts, if one does.
fn polar_start(row: &Row, end: usize) -> Option<usize> {
    let before = Row::new(row.nodes[..end].to_vec());
    parts::parts(&before)
        .iter()
        .filter(|p| p.kind == Kind::Polar && p.end == end)
        .map(|p| p.start)
        .min()
}

/// Where the operand that ends at `end` in `row` starts: a name or number with its scripts,
/// a structure with its scripts, a call with its name, a unit after its number (the `m` of
/// `5m`). `end` if there is none.
fn operand_start(row: &Row, end: usize) -> usize {
    let nodes = &row.nodes;
    let mut i = end;
    while i > 0 && matches!(nodes[i - 1], Node::Sup(_) | Node::Sub(_)) {
        i -= 1;
    }
    match i.checked_sub(1).map(|j| &nodes[j]) {
        Some(Node::Char(c)) if word(*c) => {
            while i > 0 && matches!(nodes[i - 1], Node::Char(c) if word(c)) {
                i -= 1;
            }
        }
        Some(Node::Paren(_)) => {
            i -= 1;
            while i > 0 && matches!(nodes[i - 1], Node::Char(c) if word(c)) {
                i -= 1;
            }
        }
        Some(Node::Frac { .. } | Node::Sqrt(_)) => i -= 1,
        _ => {}
    }
    // A unit after its number is an operand of its own: `5m/s` is 5 m/s.
    let units = crate::units::unit_nodes(row);
    if i < end && units[end - 1] {
        while i < end && !units[i] {
            i += 1;
        }
    }
    // Scripts with nothing before them to belong to are an operand of their own.
    if i == end { end } else { i }
}

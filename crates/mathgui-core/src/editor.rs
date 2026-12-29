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
//! - Space sets words apart, as in text mode: it leaves a script, and stays in the tree
//!   after an operand (`5 m`) until an operator follows, which needs none.
//! - Shift with Up widens the selection a level at a press ([`Editor::widen`]): the operand
//!   at the caret, then the product, sum, equation or definition it is part of, by the
//!   operators' precedence, then its whole row, then the structure around the row, and so on
//!   up to the whole formula (see [`crate::parts`]). Shift with Down goes back.
//! - Typing replaces the selection, but for `/`, `^`, `(`, `[`, `√` and `{`, which take it in.
//! - `=` goes at the end of the formula, which it evaluates; after `≔` it is part of it.
//! - `{` starts a piecewise definition: a case with its value and condition, and a last one
//!   that holds otherwise; `;` goes to the next case, making one where there is none to
//!   fill, and `}` leaves them, dropping those left empty at the end. The words that
//!   text mode writes work here too: `if` after a value goes to its condition, `otherwise`
//!   makes its case the last, and `and`, `or` and `not` join conditions. A word ends with
//!   a Space or an operator. In a condition `=` compares, `<=`, `>=`
//!   and `!=` become `≤`, `≥` and `≠`, and all of them leave fractions, roots and scripts.
//! - `!` is a factorial, in the row it is typed in; in a condition `!=` is `≠`, and `n! =`,
//!   with a space, compares a factorial.
//! - `[` after an operand is the index of an element (`v[1]`), and elsewhere a matrix: `,`
//!   goes to the next element of the row, making a column where there is none to fill, `;`
//!   to the next row, and `]` leaves the brackets, dropping the rows and columns left empty
//!   at the end. `.` before `+`, `-`, `*`, and `/` makes them ⊕, ⊖, ⊙, and ⊘, for each
//!   element, and `..` is the sign of a range. `for` in a matrix and `step` in a range leave
//!   the fraction before them.
//! - `∑` and `∏` (the palette's; `sum(k^2 for k in 1..n)` is typed as text mode writes it)
//!   make a sum and a product, the caret below the sign, for `k=1`; the selection is what is
//!   added up. `∈` or the word `in` there takes away the upper limit left empty (`k∈v`), and
//!   `=` brings it back. What is added up goes as far as a product: an operator that binds
//!   less, typed at its end, leaves it. An operator that binds more, typed after a sum, puts
//!   the sum in parentheses.
//! - `∫` makes an integral, the caret at its lower limit, then the upper one, what is
//!   integrated and the variable after `d`; `∂` a derivative, the caret at the variable below
//!   the bar, where `^2` gives its order. The selection is what they are of. What a derivative
//!   is of ends as what a sum adds up does.
//! - In a plot's formula ([`Editor::for_plot`]) `->` is an arrow, `→`, which leaves fractions,
//!   roots and scripts, and a `for` belongs to the whole formula.
//! - Backspace removes the character before the caret; at the start of a structure's row,
//!   it takes the structure apart, keeping what it held (a fraction just made of `x` goes
//!   back to `x`). Delete removes the character after the caret.
//!
//! The selection is a range of nodes in the caret's row, from an anchor to the caret. A
//! drag selects from where it began to the pointer, in the row both are in or around; a
//! double-click the operand under the pointer ([`Editor::select_operand`]).

use crate::ast::Big;
use crate::commands::{
    self, ANGLE, ARROW, DERIVATIVE_KEY, EACH_MINUS, EACH_OVER, EACH_PLUS, EACH_TIMES, ELEMENT_OF,
    INTEGRAL, RANGE, TRANSPOSE, command,
};
use crate::parts::{self, Kind, Levels, word};
use crate::rows::{
    CONDITION_WORDS, Caret, CaseRows, LOOP_FUNCTIONS, LOOP_WORDS, Node, OTHERWISE, Row, Step,
};
use crate::typeset::DEFINE;

/// A formula being edited: its tree, the caret and the selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Editor {
    root: Row,
    caret: Caret,
    /// The other end of the selection, an offset in the caret's row; none without one.
    anchor: Option<usize>,
    /// Where the selection [`Editor::select_to`] made began, with that selection.
    origin: Option<(Caret, Selection)>,
    /// The selections [`Editor::widen`] went through.
    levels: Levels<Selection>,
    /// Whether it is a plot's formula.
    plot: bool,
}

/// A range of nodes in one row: the row's path and the nodes from `start` to `end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub path: Vec<Step>,
    pub start: usize,
    pub end: usize,
}

/// Characters that leave a superscript when typed at its end: the operators that bind
/// less tightly than a power, and Space.
const LEAVES_SUP: &[char] = &[
    ' ', '+', '-', '\u{2212}', '*', '\u{B7}', '\u{D7}', '/', '\u{F7}', '=', ',', ':', DEFINE,
    ANGLE, '@', '<', '>', '\u{2260}', '\u{2264}', '\u{2265}', EACH_TIMES, EACH_OVER, EACH_PLUS,
    EACH_MINUS, RANGE, ARROW,
];

/// Characters that leave what a sum adds up when typed at its end, after an operand: the
/// operators that bind less tightly than a product.
const LEAVES_TERMS: &[char] = &[
    '+', '-', '\u{2212}', '=', ',', DEFINE, '<', '>', '\u{2260}', '\u{2264}', '\u{2265}',
    EACH_PLUS, EACH_MINUS, RANGE, ARROW,
];

/// Characters after which a sign belongs to an operand: `2*-1`.
const BEFORE_SIGN: &[char] = &[
    '*', '\u{B7}', '\u{D7}', ANGLE, EACH_TIMES, EACH_OVER, EACH_PLUS, EACH_MINUS, '+', '-',
    '\u{2212}',
];

/// Characters that would go on with a sum before them, which they are to follow whole.
const AFTER_TERMS: &[char] = &[
    '*', '\u{B7}', '\u{D7}', '^', '[', '@', ANGLE, EACH_TIMES, EACH_OVER, TRANSPOSE, '.',
];

/// Characters that would seem to go on with an integral's variable before them: `dx²`.
const AFTER_VARIABLE: &[char] = &['^', '[', TRANSPOSE, '.'];

impl Editor {
    /// Editing `root`, the caret at its end.
    pub fn new(root: Row) -> Editor {
        let caret = Caret::end(&root);
        Editor {
            root,
            caret,
            anchor: None,
            origin: None,
            levels: Levels::default(),
            plot: false,
        }
    }

    /// Editing `root`, a formula of a plot (see [`crate::parse::parse_graph`]).
    pub fn for_plot(root: Row) -> Editor {
        Editor {
            plot: true,
            ..Editor::new(root)
        }
    }

    /// Whether it edits a plot's formula.
    pub fn is_plots(&self) -> bool {
        self.plot
    }

    pub fn root(&self) -> &Row {
        &self.root
    }

    pub fn caret(&self) -> &Caret {
        &self.caret
    }

    /// Whether the caret is after a command still being typed: `\alph`.
    pub fn is_typing_command(&self) -> bool {
        let row = self.root.row_at(&self.caret.path);
        let before = row.map(|row| &row.nodes[..self.caret.offset.min(row.len())]);
        let text = before.into_iter().flatten().map(|node| match node {
            Node::Char(c) => *c,
            _ => ' ',
        });
        commands::is_typing(&text.collect::<String>())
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
        self.origin = Some((from, selection));
    }

    /// Selects the operand at `caret`, after it if `after`, as a double-click does (see
    /// [`parts::operand_at`]): typing replaces it, as any selection of the mouse, and Shift
    /// with Up widens from it. Without one there, puts the caret at `caret`.
    pub fn select_operand(&mut self, caret: Caret, after: bool) {
        let operand = parts::operand_at(&self.root, &caret, after);
        self.set_caret(caret);
        if let Some(operand) = operand {
            self.caret.path = operand.path;
            self.anchor = Some(operand.start);
            self.caret.offset = operand.end;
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
        if !word(c) && (self.end_word(c) || self.end_loop_word(c) || self.end_in(c)) {
            return;
        }
        self.join(c);
        self.group_terms(c);
        if self.dotted_operator(c) || self.arrow(c) {
            return;
        }
        match c {
            ',' | ';' if self.element().is_some() => self.next_element(c == ';'),
            '[' => self.brackets(),
            ']' => self.close_brackets(),
            '{' => self.cases(),
            ';' if self.case().is_some() => self.next_case(),
            '}' => self.close_cases(),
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
            ' ' => self.space(),
            ':' => self.insert(DEFINE),
            '@' => self.insert(ANGLE),
            '\u{2211}' => self.big(Big::Sum),
            '\u{220F}' => self.big(Big::Product),
            INTEGRAL => self.integral(),
            DERIVATIVE_KEY => self.derivative(),
            '=' | ELEMENT_OF if self.limits(c) => {}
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

    /// Makes the `.` before the caret and `c` the operator they spell, ⊕, ⊖, ⊙, ⊘, or ‥;
    /// whether they do.
    fn dotted_operator(&mut self, c: char) -> bool {
        let Some(sign) = parts::dotted_sign(Some(&c)) else {
            return false;
        };
        let Some(at) = self.caret.offset.checked_sub(1) else {
            return false;
        };
        if self.selection().is_some() || self.row().nodes[at] != Node::Char('.') {
            return false;
        }
        if let Some(row) = self.row_mut() {
            row.nodes.remove(at);
        }
        self.caret.offset = at;
        self.insert(sign);
        true
    }

    /// Puts an arrow into a plot's formula: for `→`, and for `>` in place of the `-` before the
    /// caret. It goes after the fractions, roots, scripts and sums the caret is at the end of.
    /// Whether it did.
    fn arrow(&mut self, c: char) -> bool {
        if !self.plot || !matches!(c, '>' | ARROW) {
            return false;
        }
        if c == '>' {
            let minus = self.caret.offset.checked_sub(1);
            let Some(at) = minus.filter(|&at| self.row().nodes[at] == Node::Char('-')) else {
                return false;
            };
            if self.selection().is_some() {
                return false;
            }
            if let Some(row) = self.row_mut() {
                row.nodes.remove(at);
            }
            self.caret.offset = at;
        } else {
            self.take_selection();
        }
        self.leave_structures();
        self.put(vec![Node::Char(ARROW)]);
        true
    }

    /// A sum or product at the caret, the caret below its sign; the selection is what it
    /// joins.
    pub fn big(&mut self, big: Big) {
        let of = Row::new(self.take_selection().unwrap_or_default());
        self.leave_scripts(' ');
        let node = Node::Big {
            big,
            below: Row::default(),
            above: Some(Row::default()),
            of,
        };
        self.wrap(node, 0, 0);
    }

    /// An integral at the caret, the caret at its lower limit; the selection is what is
    /// integrated.
    pub fn integral(&mut self) {
        let of = Row::new(self.take_selection().unwrap_or_default());
        self.leave_scripts(' ');
        let node = Node::Integral {
            from: Row::default(),
            to: Row::default(),
            of,
            by: Row::default(),
        };
        self.wrap(node, 0, 0);
    }

    /// A derivative at the caret, of the selection, the caret at its variable.
    pub fn derivative(&mut self) {
        let of = Row::new(self.take_selection().unwrap_or_default());
        self.leave_scripts(' ');
        let by = Row::default();
        self.wrap(Node::Derivative { by, of }, 0, 0);
    }

    /// Puts `c`, `=` or `∈`, into the lower limit the caret is in, and gives the sign the
    /// upper limit that goes with it; whether it did. A second one means something else.
    fn limits(&mut self, c: char) -> bool {
        let depth = self.caret.path.len();
        let is_limit = |depth: usize| {
            let step = self.caret.path[depth];
            let row = self.root.row_at(&self.caret.path[..depth]);
            let node = row.and_then(|row| row.nodes.get(step.node));
            step.child == 0 && matches!(node, Some(Node::Big { .. }))
        };
        // Perhaps from the end of a subscript, `k_1=1`.
        let Some(depth) = (depth.saturating_sub(2)..depth)
            .rev()
            .find(|&d| is_limit(d))
        else {
            return false;
        };
        let limit = self.root.row_at(&self.caret.path[..=depth]);
        let signs = [Node::Char('='), Node::Char(ELEMENT_OF)];
        if limit.is_none_or(|row| row.nodes.iter().any(|n| signs.contains(n))) {
            return false;
        }
        self.take_selection();
        self.leave_scripts(c);
        if self.caret.path.len() != depth + 1 {
            return false;
        }
        self.put(vec![Node::Char(c)]);
        let node = self.caret.path[depth].node;
        let row = self.root.row_at_mut(&self.caret.path[..depth]);
        if let Some(Node::Big { above, .. }) = row.and_then(|row| row.nodes.get_mut(node)) {
            if c == '=' {
                above.get_or_insert_default();
            } else if above.as_ref().is_some_and(Row::is_empty) {
                *above = None;
            }
        }
        true
    }

    /// Makes the word `in` just before the caret, in a lower limit, the sign `∈`, as `c` is
    /// typed. Whether that took `c` too, a Space.
    fn end_in(&mut self, c: char) -> bool {
        let Some(start) = self.word_before("in").filter(|&start| start > 0) else {
            return false;
        };
        let in_limit = matches!(self.around_caret(), Some(Node::Big { .. }))
            && self.caret.path.last().is_some_and(|step| step.child == 0);
        if self.anchor.is_some() || !in_limit {
            return false;
        }
        let depth = self.caret.path.len();
        self.take_word(start, depth);
        if !self.limits(ELEMENT_OF) {
            self.put(Row::chars(" in").nodes);
            return false;
        }
        c == ' '
    }

    /// Puts the sum, product, derivative or integral just before the caret in parentheses where
    /// `c`, typed after it, would seem to go on with its terms or its variable: `(∑k)·2`.
    fn group_terms(&mut self, c: char) {
        let Some(at) = self.caret.offset.checked_sub(1) else {
            return;
        };
        if self.selection().is_some() {
            return;
        }
        if let Some(node) = self.row_mut().map(|row| &mut row.nodes[at])
            && match node {
                Node::Big { .. } | Node::Derivative { .. } => AFTER_TERMS.contains(&c),
                Node::Integral { .. } => AFTER_VARIABLE.contains(&c),
                _ => false,
            }
        {
            *node = Node::Paren(Row::new(vec![node.clone()]));
        }
    }

    /// The matrix whose element the caret is in, perhaps in a fraction or a script of it:
    /// how many steps of its path lead to the row that holds it.
    fn element(&self) -> Option<usize> {
        let path = &self.caret.path;
        for depth in (0..path.len()).rev() {
            let row = self.root.row_at(&path[..depth])?;
            match row.nodes.get(path[depth].node)? {
                Node::Matrix(_) => return Some(depth),
                node if goes_on(node, path[depth].child) => {}
                _ => return None,
            }
        }
        None
    }

    /// The row whose loop a `for` at the caret begins, in a matrix or the parentheses of
    /// `sum(…)`, or all of a plot's formula: how many steps of the caret's path lead to it.
    fn loops(&self) -> Option<usize> {
        let path = &self.caret.path;
        for depth in (0..path.len()).rev() {
            let row = self.root.row_at(&path[..depth])?;
            let at = path[depth].node;
            match row.nodes.get(at)? {
                Node::Matrix(_) => return Some(depth + 1),
                Node::Paren(_) => {
                    let named = |name: &&str| {
                        let name = Row::chars(name).nodes;
                        let start = at.checked_sub(name.len());
                        start.is_some_and(|start| {
                            row.nodes[start..at] == name
                                && !matches!(
                                    start.checked_sub(1).map(|i| &row.nodes[i]),
                                    Some(Node::Char(c)) if word(*c)
                                )
                        })
                    };
                    return LOOP_FUNCTIONS.iter().any(named).then_some(depth + 1);
                }
                node if goes_on(node, path[depth].child) => {}
                _ => return None,
            }
        }
        self.plot.then_some(0)
    }

    /// The rows of the matrix `depth` steps down the caret's path, to change.
    fn matrix_mut(&mut self, depth: usize) -> Option<&mut Vec<Vec<Row>>> {
        let node = self.caret.path[depth].node;
        let row = self.root.row_at_mut(&self.caret.path[..depth])?;
        match row.nodes.get_mut(node)? {
            Node::Matrix(rows) => Some(rows),
            _ => None,
        }
    }

    /// The index of an element after an operand, else a matrix, whose first element takes
    /// the selection.
    fn brackets(&mut self) {
        let selected = self.selection().is_some();
        if !selected {
            self.leave_scripts('[');
        }
        let before = self.caret.offset.checked_sub(1);
        let index = !selected && before.is_some_and(|i| parts::takes_index(&self.row().nodes[i]));
        self.around(if index {
            Node::Index
        } else {
            |element| Node::Matrix(vec![vec![element]])
        });
    }

    /// Goes to the next element of the matrix: in the row, or the first of the next row if
    /// `down`. Where that is filled already, or there is none, a new column or row is made.
    fn next_element(&mut self, down: bool) {
        let Some(depth) = self.element() else {
            return;
        };
        let child = self.caret.path[depth].child;
        let Some(rows) = self.matrix_mut(depth) else {
            return;
        };
        let columns = rows[0].len();
        let (row, column) = (child / columns, child % columns);
        let next = if down {
            if rows
                .get(row + 1)
                .is_none_or(|next| next.iter().any(|e| !e.is_empty()))
            {
                rows.insert(row + 1, vec![Row::default(); columns]);
            }
            (row + 1) * columns
        } else {
            if rows[row].get(column + 1).is_none_or(|e| !e.is_empty()) {
                for row in rows.iter_mut() {
                    row.insert(column + 1, Row::default());
                }
            }
            row * rows[0].len() + column + 1
        };
        self.enter_child(depth, next, false);
    }

    /// Leaves the innermost brackets the caret is in, the caret after them; a matrix without
    /// the rows and columns at its end that nothing was typed into.
    fn close_brackets(&mut self) {
        let path = &self.caret.path;
        let Some(depth) = (0..path.len()).rev().find(|&depth| {
            let row = self.root.row_at(&path[..depth]);
            matches!(
                row.and_then(|r| r.nodes.get(path[depth].node)),
                Some(Node::Matrix(_) | Node::Index(_))
            )
        }) else {
            return;
        };
        if let Some(rows) = self.matrix_mut(depth) {
            while rows.len() > 1 && rows.last().is_some_and(|r| r.iter().all(Row::is_empty)) {
                rows.pop();
            }
            while rows[0].len() > 1 && rows.iter().all(|r| r.last().is_some_and(Row::is_empty)) {
                rows.iter_mut().for_each(|r| {
                    r.pop();
                });
            }
        }
        self.anchor = None;
        self.caret.offset = self.caret.path[depth].node + 1;
        self.caret.path.truncate(depth);
    }

    /// Takes out the column or the row of the matrix `depth` steps down the caret's path
    /// whose first element the caret is in, if nothing was typed into it; whether it did.
    fn remove_blank_elements(&mut self, depth: usize) -> bool {
        let child = self.caret.path[depth].child;
        let Some(rows) = self.matrix_mut(depth) else {
            return false;
        };
        if rows.iter().flatten().all(Row::is_empty) {
            return false;
        }
        let columns = rows[0].len();
        let (row, column) = (child / columns, child % columns);
        let before = if columns > 1 && rows.iter().all(|r| r[column].is_empty()) {
            for row in rows.iter_mut() {
                row.remove(column);
            }
            (row * (columns - 1) + column).checked_sub(1)
        } else if rows.len() > 1 && column == 0 && rows[row].iter().all(Row::is_empty) {
            rows.remove(row);
            (row * columns).checked_sub(1)
        } else {
            return false;
        };
        self.enter_child(depth, before.unwrap_or(0), before.is_some());
        true
    }

    /// The innermost piecewise definition the caret is in: how many steps of its path lead
    /// to the row that holds it.
    fn case(&self) -> Option<usize> {
        let path = &self.caret.path;
        (0..path.len()).rev().find(|&depth| {
            let row = self.root.row_at(&path[..depth]);
            matches!(
                row.and_then(|r| r.nodes.get(path[depth].node)),
                Some(Node::Cases(_))
            )
        })
    }

    /// Whether the caret is in a case's condition, however deep.
    fn in_condition(&self) -> bool {
        self.case()
            .is_some_and(|depth| self.caret.path[depth].child % 2 == 1)
    }

    /// The cases of the piecewise definition `depth` steps down the caret's path, to change.
    fn cases_mut(&mut self, depth: usize) -> Option<&mut Vec<CaseRows>> {
        let node = self.caret.path[depth].node;
        let row = self.root.row_at_mut(&self.caret.path[..depth])?;
        match row.nodes.get_mut(node)? {
            Node::Cases(cases) => Some(cases),
            _ => None,
        }
    }

    /// Puts the caret into row `child` of the structure `depth` steps down its
    /// path: at the row's end if `end`, else at its start.
    fn enter_child(&mut self, depth: usize, child: usize, end: bool) {
        self.anchor = None;
        self.caret.path.truncate(depth + 1);
        self.caret.path[depth].child = child;
        self.caret.offset = if end { self.row().len() } else { 0 };
    }

    /// Ends the word of a piecewise definition written just before the caret (`if`,
    /// `otherwise`, `and`, `or`, `not`), if there is one, as `c` is typed: see the module's
    /// description. Whether that took `c` too, a Space.
    fn end_word(&mut self, c: char) -> bool {
        let Some(depth) = self.case() else {
            return false;
        };
        if self.anchor.is_some() {
            return false;
        }
        let in_value = self.caret.path[depth].child.is_multiple_of(2);
        let words: &[&str] = if in_value {
            &["if", OTHERWISE]
        } else {
            &CONDITION_WORDS
        };
        let Some((written, start)) = words
            .iter()
            .find_map(|written| Some((*written, self.word_before(written)?)))
        else {
            return false;
        };
        let offset = self.caret.offset;
        if !in_value && self.row().nodes.get(offset) == Some(&Node::Char(' ')) {
            return false;
        }
        // The rows the caret leaves at their ends: up to the case's value for a word after
        // it, up to the condition or its parentheses for one that joins conditions.
        let depth_now = self.caret.path.len();
        let mut keep = depth_now;
        let mut at_end = offset == self.row().len();
        while at_end && keep > depth + 1 {
            let step = self.caret.path[keep - 1];
            let Some(row) = self.root.row_at(&self.caret.path[..keep - 1]) else {
                break;
            };
            if !in_value && matches!(row.nodes.get(step.node), Some(Node::Paren(_))) {
                break;
            }
            keep -= 1;
            at_end = step.node + 1 == row.len();
        }
        // In its place already, a word that joins conditions is typed as any other.
        let stays = if in_value {
            keep > depth + 1 || !at_end
        } else {
            keep == depth_now
        };
        if stays {
            return false;
        }
        self.take_word(start, keep);
        if in_value {
            let child = self.caret.path[depth].child + 1;
            if let Some(case) = self.cases_mut(depth).and_then(|c| c.get_mut(child / 2)) {
                if written == OTHERWISE && case.condition.is_empty() {
                    case.condition = Row::chars(OTHERWISE);
                } else if written == "if" && case.is_otherwise() {
                    case.condition = Row::default();
                }
            }
            self.enter_child(depth, child, written == OTHERWISE);
        } else {
            self.put(Row::chars(&format!(" {written} ")).nodes);
        }
        c == ' '
    }

    /// Takes out the word from `start` to the caret, with the Space before it, and leaves the
    /// structures below the row `keep` steps down the caret's path.
    fn take_word(&mut self, start: usize, keep: usize) {
        let end = self.caret.offset;
        let start = match start.checked_sub(1).map(|i| &self.row().nodes[i]) {
            Some(Node::Char(' ')) => start - 1,
            _ => start,
        };
        if let Some(row) = self.row_mut() {
            row.nodes.drain(start..end);
        }
        self.caret.offset = start;
        if let Some(step) = self.caret.path.get(keep) {
            self.caret.offset = step.node + 1;
            self.caret.path.truncate(keep);
        }
    }

    /// Ends a `for` or a `step` written just before the caret, at the end of a fraction or a
    /// script, as `c` is typed: it goes after them, into the element of the matrix, the
    /// terms of the sum or the range they are part of. Whether that took `c` too, a Space.
    fn end_loop_word(&mut self, c: char) -> bool {
        if self.anchor.is_some() {
            return false;
        }
        let (written, start, keep) = if let Some(start) = self.word_before("for") {
            ("for", start, self.loops())
        } else if let Some(start) = self.word_before("step") {
            ("step", start, self.range())
        } else {
            return false;
        };
        let path = &self.caret.path;
        let Some(keep) = keep.filter(|&keep| keep < path.len()) else {
            return false;
        };
        let at_end = |depth: usize| {
            let row = self.root.row_at(&path[..depth]);
            row.is_some_and(|row| path[depth].node + 1 == row.len())
        };
        if self.caret.offset < self.row().len() || !(keep..path.len()).all(at_end) {
            return false;
        }
        self.take_word(start, keep);
        self.put(Row::chars(&format!(" {written} ")).nodes);
        c == ' '
    }

    /// The row of the range the caret is in, perhaps in a fraction or a script of it: how
    /// many steps of the caret's path lead to it.
    fn range(&self) -> Option<usize> {
        let path = &self.caret.path;
        for depth in (0..=path.len()).rev() {
            let row = self.root.row_at(&path[..depth])?;
            if row.nodes.contains(&Node::Char(RANGE)) {
                return Some(depth);
            }
            let around = depth.checked_sub(1)?;
            let node = self
                .root
                .row_at(&path[..around])?
                .nodes
                .get(path[around].node)?;
            if !goes_on(node, path[around].child) {
                return None;
            }
        }
        None
    }

    /// Where `written` starts if it is the word just before the caret, not the end of a
    /// name nor all of a script (`x_if`).
    fn word_before(&self, written: &str) -> Option<usize> {
        let nodes = &self.row().nodes;
        let start = self.caret.offset.checked_sub(written.len())?;
        if nodes[start..self.caret.offset] != Row::chars(written).nodes {
            return None;
        }
        let alone = match start.checked_sub(1).map(|i| &nodes[i]) {
            Some(Node::Char(c)) => !word(*c),
            Some(_) => true,
            None => !matches!(self.around_caret(), Some(Node::Sup(_) | Node::Sub(_))),
        };
        alone.then_some(start)
    }

    /// The structure whose row the caret is in.
    fn around_caret(&self) -> Option<&Node> {
        let (step, parent) = self.caret.path.split_last()?;
        self.root.row_at(parent)?.nodes.get(step.node)
    }

    /// Sets what is typed next apart from the operand before the caret, after the script the
    /// caret is at the end of; does nothing where no operand is.
    fn space(&mut self) {
        self.take_selection();
        self.leave_scripts(' ');
        let (row, offset) = (self.row(), self.caret.offset);
        if row.nodes.get(offset) == Some(&Node::Char(' ')) {
            self.caret.offset += 1;
            return;
        }
        let after_operand = match offset.checked_sub(1).map(|i| &row.nodes[i]) {
            None => false,
            Some(Node::Char(c)) => word(*c) || matches!(c, '\u{B0}' | '%' | '!'),
            Some(_) => true,
        };
        // Nothing comes after `otherwise`.
        let complete = self.in_condition() && *row == Row::chars(OTHERWISE);
        if after_operand && !complete {
            self.put(vec![Node::Char(' ')]);
        }
    }

    /// Takes out the space before the caret where `c` goes on with the operand before it: an
    /// operator, or the end of a structure. After a word that joins conditions, or one of loops,
    /// it stays.
    fn join(&mut self, c: char) {
        let goes_on = LEAVES_SUP.contains(&c) && c != ' '
            || matches!(c, '!' | '^' | '_' | ')' | '[' | ']' | ';' | '}');
        let Some(at) = self.caret.offset.checked_sub(1) else {
            return;
        };
        if !goes_on || self.selection().is_some() || self.row().nodes[at] != Node::Char(' ') {
            return;
        }
        // `n! =`: without the space, it would be `≠`.
        let factorial = at.checked_sub(1).map(|i| &self.row().nodes[i]) == Some(&Node::Char('!'));
        if c == '=' && factorial && self.in_condition() {
            return;
        }
        let joins = |written: &&str| {
            at.checked_sub(written.len()).is_some_and(|start| {
                self.row().nodes[start..at] == Row::chars(written).nodes
                    && (start == 0
                        || !matches!(self.row().nodes[start - 1], Node::Char(c) if word(c)))
            })
        };
        let in_loop = self.loops().is_some() || self.range().is_some();
        if self.in_condition() && CONDITION_WORDS.iter().any(joins)
            || in_loop && LOOP_WORDS.iter().any(joins)
        {
            return;
        }
        if let Some(row) = self.row_mut() {
            row.nodes.remove(at);
            self.caret.offset = at;
        }
    }

    /// Leaves the fractions, roots, scripts and sums the caret is at the end of.
    fn leave_structures(&mut self) {
        while let Some((step, parent)) = self.caret.path.split_last() {
            let node = self
                .root
                .row_at(parent)
                .and_then(|r| r.nodes.get(step.node));
            let leaves = matches!(
                node,
                Some(Node::Frac { .. } | Node::Sqrt(_) | Node::Sup(_) | Node::Sub(_))
            ) || node.is_some_and(|node| node.is_terms(step.child));
            if !leaves || self.row().is_empty() || self.caret.offset < self.row().len() {
                break;
            }
            let offset = step.node + 1;
            self.caret.path.pop();
            self.caret.offset = offset;
        }
    }

    /// Puts the comparison `c` into the condition the caret is in, after the fraction, root
    /// or script it is at the end of; `=` after `<`, `>` or `!` joins it.
    fn compare(&mut self, c: char) {
        self.take_selection();
        let mut c = c;
        // Up to now the `!` was a factorial of the operand before it.
        if c == '='
            && let Some(at) = self.caret.offset.checked_sub(1)
            && self.row().nodes[at] == Node::Char('!')
        {
            if let Some(row) = self.row_mut() {
                row.nodes.remove(at);
            }
            self.caret.offset = at;
            c = '\u{2260}';
        }
        self.leave_structures();
        let before = self.caret.offset.checked_sub(1);
        let joined = match before.map(|i| &self.row().nodes[i]) {
            Some(Node::Char('<')) => Some('\u{2264}'),
            Some(Node::Char('>')) => Some('\u{2265}'),
            _ => None,
        };
        if let (Some(at), Some(joined), '=') = (before, joined, c) {
            if let Some(row) = self.row_mut() {
                row.nodes[at] = Node::Char(joined);
            }
        } else {
            self.put(vec![Node::Char(c)]);
        }
    }

    /// A piecewise definition at the caret, the caret in its first value, which takes the
    /// selection; its second case holds otherwise.
    pub fn cases(&mut self) {
        let value = Row::new(self.take_selection().unwrap_or_default());
        let count = value.len();
        let first = CaseRows {
            value,
            condition: Row::default(),
        };
        let last = CaseRows {
            value: Row::default(),
            condition: Row::chars(OTHERWISE),
        };
        self.wrap(Node::Cases(vec![first, last]), 0, count);
    }

    /// Goes to the value of the next case: the one after the caret's if it has none yet,
    /// else a new one, which goes before a case that holds otherwise.
    fn next_case(&mut self) {
        let Some(depth) = self.case() else {
            return;
        };
        let index = self.caret.path[depth].child / 2;
        let Some(cases) = self.cases_mut(depth) else {
            return;
        };
        let next = if cases[index].is_otherwise() {
            index
        } else {
            index + 1
        };
        if next == index || cases.get(next).is_none_or(|case| !case.value.is_empty()) {
            cases.insert(next, CaseRows::default());
        }
        self.enter_child(depth, 2 * next, false);
    }

    /// Leaves the innermost piecewise definition the caret is in, the caret after it, and
    /// drops the cases at its end that nothing was typed into.
    fn close_cases(&mut self) {
        let Some(depth) = self.case() else {
            return;
        };
        if let Some(cases) = self.cases_mut(depth) {
            while cases.len() > 1 && cases.last().is_some_and(CaseRows::is_blank) {
                cases.pop();
            }
        }
        self.anchor = None;
        self.caret.offset = self.caret.path[depth].node + 1;
        self.caret.path.truncate(depth);
    }

    /// Puts `c` at the caret, in place of the selection.
    pub fn insert(&mut self, c: char) {
        let compares = matches!(c, '=' | '<' | '>' | '\u{2260}' | '\u{2264}' | '\u{2265}');
        if compares && self.in_condition() {
            return self.compare(c);
        }
        if c == '=' {
            self.anchor = None;
            self.caret = Caret::end(&self.root);
            if !matches!(self.root.nodes.last(), Some(Node::Char('=' | DEFINE))) {
                self.put(vec![Node::Char('=')]);
            }
            return;
        }
        self.take_selection();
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
                Some(node) if node.is_terms(step.child) => {
                    let sign = matches!(c, '+' | '-' | '\u{2212}');
                    let last = row.nodes.last();
                    LEAVES_TERMS.contains(&c)
                        && !(sign && matches!(last, Some(Node::Char(c)) if BEFORE_SIGN.contains(c)))
                }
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
        let now = self.selected_range();
        let wider = parts::widen(&self.root, &now.path, now.start, now.end);
        if let Some(wider) = wider {
            self.levels.widen(now, wider.clone());
            self.select(wider);
        }
    }

    /// Takes the last [`Editor::widen`] back, if the selection is still the one it made.
    pub fn narrow(&mut self) {
        if let Some(narrower) = self.levels.narrow(&self.selected_range()) {
            self.select(narrower);
        }
    }

    /// The selection, or the caret as an empty one.
    fn selected_range(&self) -> Selection {
        self.selection().unwrap_or_else(|| Selection {
            path: self.caret.path.clone(),
            start: self.caret.offset,
            end: self.caret.offset,
        })
    }

    /// Selects `range`, the caret at its end.
    fn select(&mut self, range: Selection) {
        self.set_caret(Caret {
            path: range.path,
            offset: range.end,
        });
        self.anchor = (range.start < range.end).then_some(range.start);
    }

    /// Moves the caret one place left, into and out of structures; with a selection, to its
    /// start. With `extend`, widens the selection by a node instead, in the caret's row.
    pub fn left(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.caret.offset);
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
    }

    /// Removes the selection, or the character before the caret; see the module's
    /// description for structures.
    pub fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        let offset = self.caret.offset;
        if offset > 0 {
            // `otherwise` goes at once, for a condition in its place.
            if self.in_condition()
                && *self.row() == Row::chars(OTHERWISE)
                && offset == self.row().len()
            {
                if let Some(row) = self.row_mut() {
                    row.nodes.clear();
                }
                self.caret.offset = 0;
                return;
            }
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
        if self.remove_blank_elements(parent.len()) {
            return;
        }
        let Some(node) = self
            .root
            .row_at(&parent)
            .and_then(|r| r.nodes.get(step.node))
        else {
            return;
        };
        if let Node::Cases(cases) = node {
            let index = step.child / 2;
            let blank = cases[index].is_blank();
            if blank && cases.len() > 1 && !all_empty(node) {
                let depth = parent.len();
                if let Some(cases) = self.cases_mut(depth) {
                    cases.remove(index);
                }
                match (2 * index).checked_sub(1) {
                    Some(before) => self.enter_child(depth, before, true),
                    None => self.enter_child(depth, 0, false),
                }
                return;
            }
        }
        // What the structure leaves in its place, and where the caret goes in it; `None`
        // to keep it and move left.
        let kept: Option<(Vec<Node>, usize)> = match node {
            Node::Frac { num, den } => match (step.child, num.is_empty(), den.is_empty()) {
                (_, true, _) => Some((den.nodes.clone(), 0)),
                (_, false, true) => Some((num.nodes.clone(), num.len())),
                _ => None,
            },
            Node::Char(_) => None,
            Node::Cases(cases) => match &cases[..] {
                _ if all_empty(node) => Some((Vec::new(), 0)),
                [case] if step.child == 0 && (case.condition.is_empty() || case.is_otherwise()) => {
                    Some((case.value.nodes.clone(), 0))
                }
                _ => None,
            },
            Node::Sup(row)
            | Node::Sub(row)
            | Node::Sqrt(row)
            | Node::Paren(row)
            | Node::Index(row) => Some((row.nodes.clone(), 0)),
            Node::Big { .. } | Node::Integral { .. } | Node::Derivative { .. }
                if all_empty(node) =>
            {
                Some((Vec::new(), 0))
            }
            Node::Integral { from, to, of, by } => {
                let bare = [from, to, by].into_iter().all(Row::is_empty);
                bare.then(|| (of.nodes.clone(), 0))
            }
            Node::Derivative { by, of } => by.is_empty().then(|| (of.nodes.clone(), 0)),
            Node::Big {
                below, above, of, ..
            } => {
                let no_limits = below.is_empty() && above.as_ref().is_none_or(Row::is_empty);
                no_limits.then(|| (of.nodes.clone(), 0))
            }
            Node::Matrix(_) if all_empty(node) => Some((Vec::new(), 0)),
            Node::Matrix(rows) => match &rows[..] {
                [row] if row.len() == 1 => Some((row[0].nodes.clone(), 0)),
                _ => None,
            },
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

/// Whether a word typed at the end of `node`'s row `child` may belong to what `node` is part
/// of: at the end of a fraction, a script or a sum.
fn goes_on(node: &Node, child: usize) -> bool {
    matches!(node, Node::Frac { .. } | Node::Sup(_) | Node::Sub(_)) || node.is_terms(child)
}

/// Whether `node` is a structure with nothing in its rows.
fn all_empty(node: &Node) -> bool {
    if let Node::Cases(cases) = node {
        return cases.iter().all(CaseRows::is_blank);
    }
    node.child_count() > 0
        && (0..node.child_count()).all(|i| node.child(i).is_none_or(Row::is_empty))
}

/// Where the number in polar form that ends at `end` in `row` starts, if one does.
fn polar_start(row: &Row, end: usize) -> Option<usize> {
    let before = Row::new(row.nodes[..end].to_vec());
    parts::parts(&before, false)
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
    while i > 0 && parts::follows_operand(&nodes[i - 1]) {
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
        Some(
            Node::Frac { .. }
            | Node::Sqrt(_)
            | Node::Matrix(_)
            | Node::Big { .. }
            | Node::Integral { .. }
            | Node::Derivative { .. }
            | Node::Cases(_)
            | Node::Char('%' | '\u{B0}'),
        ) => i -= 1,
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

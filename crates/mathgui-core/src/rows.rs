//! The editing tree of a formula, as the graphical editor changes it: a row of nodes, some
//! of which (fractions, scripts, roots, parentheses) hold rows of their own. An empty row
//! is a placeholder, shown as a box to fill. The language's parser reads the AST from it
//! (M1); typing changes it, never the AST directly, so a formula can be incomplete while it
//! is typed.
//!
//! The caret sits between two nodes of a row, at its start or at its end: a path of
//! [`Step`]s from the formula's row down to the row it is in, and its offset there.
//!
//! [`Row::linear`] writes a tree as text mode's syntax, which the parser reads: that is how
//! graphical mode's formulas get their meaning, and how the file keeps them.

use std::ops::Range;

use crate::ast::{Big, DERIVATIVE, Over};
use crate::commands::ELEMENT_OF;
use crate::typeset::DEFINE;

/// What an empty row is written as in text mode's syntax: a box the parser refuses.
pub const PLACEHOLDER: char = '\u{25A0}';

/// A sequence of nodes, laid out side by side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub nodes: Vec<Node>,
}

/// One part of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    /// A character: a letter or digit of a name or number, an operator or a punctuation mark.
    Char(char),
    /// A fraction: the numerator over the denominator.
    Frac { num: Row, den: Row },
    /// A superscript, raised after the node before it.
    Sup(Row),
    /// A subscript, lowered after the node before it: the literal subscript of a name
    /// (`x_1`).
    Sub(Row),
    /// A square root over its row.
    Sqrt(Row),
    /// Parentheses around a row, as tall as it is.
    Paren(Row),
    /// Brackets around the index of an element, after what it is an element of: `v[1]`.
    Index(Row),
    /// The elements of a matrix in brackets, row by row; as many in each, but for text still
    /// being typed.
    Matrix(Vec<Vec<Row>>),
    /// A sum or product with a big sign, `sum(k^2 for k in 1..n)`.
    Big {
        big: Big,
        /// The loop's name and first value, `k=1`, or what it goes through, `k∈v`.
        below: Row,
        /// The loop's last value; none for `k∈v`.
        above: Option<Row>,
        /// What is added up or multiplied.
        of: Row,
    },
    /// An integral, `integral(t^2 for t in 0..1)`.
    Integral {
        from: Row,
        to: Row,
        of: Row,
        /// The variable after the `d`, which is drawn but no part of the row.
        by: Row,
    },
    /// A derivative, `derivative(s(t), t)`.
    Derivative {
        /// The variable below the bar, after a `d` that is drawn but no part of the row, with
        /// the derivative's order as a superscript, `t^2`, which is drawn above the bar too.
        by: Row,
        of: Row,
    },
    /// The cases of a piecewise definition, one below the other after a brace. The `if`
    /// before a condition is drawn, but no part of its row.
    Cases(Vec<CaseRows>),
}

/// The rows of one case of a piecewise definition: `0 if x < 0`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaseRows {
    pub value: Row,
    /// The condition after `if`, or [`OTHERWISE`] alone, without an `if`.
    pub condition: Row,
}

/// The word in place of a condition in the last case of a piecewise definition.
pub const OTHERWISE: &str = "otherwise";

/// The words of loops and ranges: `[t^2 for t in 0..10 step 2]`.
pub const LOOP_WORDS: [&str; 3] = ["for", "in", "step"];

/// The functions of an expression whose `for` is in their parentheses.
pub const LOOP_FUNCTIONS: [&str; 4] = ["sum", "product", "integral", "root"];

/// The words that join conditions.
pub const CONDITION_WORDS: [&str; 3] = ["and", "or", "not"];

impl CaseRows {
    /// Whether the case holds where no other does.
    pub fn is_otherwise(&self) -> bool {
        self.condition == Row::chars(OTHERWISE)
    }

    /// Whether nothing was typed into it.
    pub fn is_blank(&self) -> bool {
        self.value.is_empty() && (self.condition.is_empty() || self.is_otherwise())
    }
}

impl Row {
    pub fn new(nodes: Vec<Node>) -> Row {
        Row { nodes }
    }

    /// A row of plain characters.
    pub fn chars(text: &str) -> Row {
        Row::new(text.chars().map(Node::Char).collect())
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The row at the end of `path`, if the path leads to one.
    pub fn row_at(&self, path: &[Step]) -> Option<&Row> {
        path.iter().try_fold(self, |row, step| {
            row.nodes.get(step.node)?.child(step.child)
        })
    }

    /// Whether the row at the end of `path` is a case's condition, or in its parentheses, or a
    /// lower limit: where `=` shows no value.
    pub fn in_condition(&self, path: &[Step]) -> bool {
        let mut row = self;
        let mut inside = false;
        for step in path {
            let Some(node) = row.nodes.get(step.node) else {
                return false;
            };
            inside = node.is_condition(step.child) || inside && matches!(node, Node::Paren(_));
            match node.child(step.child) {
                Some(child) => row = child,
                None => return false,
            }
        }
        inside
    }

    /// The row at the end of `path`, to change, if the path leads to one.
    pub fn row_at_mut(&mut self, path: &[Step]) -> Option<&mut Row> {
        path.iter().try_fold(self, |row, step| {
            row.nodes.get_mut(step.node)?.child_mut(step.child)
        })
    }

    /// The row as text mode's syntax: a fraction and its parts in parentheses, a superscript
    /// after `^` in parentheses, a subscript after `_`, a root as `sqrt(…)`, a power of ten
    /// after a cross (`1.5×10⁹`, as formulas are typeset) as an exponent (`1.5e9`), `≔` as
    /// `:=`, cases in braces (`{0 if x<0; x otherwise}`), a matrix and an index in brackets, and an empty row as [`PLACEHOLDER`]. Read by the parser, it means what the tree
    /// shows.
    pub fn linear(&self) -> String {
        let mut writer = Writer::default();
        writer.nodes(&self.nodes, 0);
        writer.text
    }

    /// The row as [`Row::linear`] writes it, and where each node in it and in the rows inside
    /// it was written.
    pub(crate) fn linear_places(&self) -> (String, Vec<Written>) {
        let mut writer = Writer {
            written: Some(Vec::new()),
            ..Writer::default()
        };
        writer.nodes(&self.nodes, 0);
        (writer.text, writer.written.unwrap_or_default())
    }

    /// Every caret position in the row and the rows inside it, in the order moving right
    /// visits them.
    pub fn carets(&self) -> Vec<Caret> {
        let mut carets = Vec::new();
        let mut caret = Some(Caret::start());
        while let Some(c) = caret {
            caret = c.right(self);
            carets.push(c);
        }
        carets
    }
}

/// Where a node of a row was written: the row's path, the node's index in it, and its bytes in
/// the text; for an empty row, those of its placeholder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Written {
    pub path: Vec<Step>,
    pub node: usize,
    pub bytes: Range<usize>,
}

/// Writes rows as text mode's syntax.
#[derive(Default)]
struct Writer {
    text: String,
    /// The row being written.
    path: Vec<Step>,
    /// Where the nodes were written, if that is asked for.
    written: Option<Vec<Written>>,
}

impl Writer {
    /// Keeps that `node` of the row being written was written from byte `start` on.
    fn wrote(&mut self, node: usize, start: usize) {
        if let Some(written) = &mut self.written {
            written.push(Written {
                path: self.path.clone(),
                node,
                bytes: start..self.text.len(),
            });
        }
    }

    /// Writes `row`, the row `child` of `node`.
    fn child(&mut self, node: usize, child: usize, row: &Row) {
        self.part(node, child, &row.nodes, 0);
    }

    /// Writes `nodes`, those of the row `child` of `node` from its `first` on.
    fn part(&mut self, node: usize, child: usize, nodes: &[Node], first: usize) {
        self.path.push(Step { node, child });
        self.nodes(nodes, first);
        self.path.pop();
    }

    /// Writes `name` and its `(`, apart from a name before it.
    fn start_call(&mut self, name: &str) {
        if self
            .text
            .ends_with(|c: char| c.is_alphanumeric() || c == '_')
        {
            self.text.push(' ');
        }
        self.text.push_str(name);
        self.text.push('(');
    }

    /// Writes `nodes`, those of a row from its `first` on.
    fn nodes(&mut self, nodes: &[Node], first: usize) {
        if nodes.is_empty() {
            let start = self.text.len();
            self.text.push(PLACEHOLDER);
            self.wrote(first, start);
            return;
        }
        let mut i = 0;
        while i < nodes.len() {
            let at = first + i;
            let start = self.text.len();
            match &nodes[i] {
                Node::Char('\u{D7}') => {
                    if let [Node::Char('1'), Node::Char('0'), Node::Sup(exponent), ..] =
                        &nodes[i + 1..]
                        && exponent
                            .nodes
                            .iter()
                            .all(|n| matches!(n, Node::Char(c) if c.is_ascii_digit() || *c == '-'))
                        && !exponent.is_empty()
                    {
                        self.text.push('e');
                        self.wrote(at, start);
                        let start = self.text.len();
                        self.child(at + 3, 0, exponent);
                        self.wrote(at + 3, start);
                        i += 4;
                        continue;
                    }
                    self.text.push('*');
                }
                Node::Char(DEFINE) => self.text.push_str(":="),
                Node::Char(ELEMENT_OF) => self.text.push_str(" in "),
                // `n!=` would compare in a condition.
                Node::Char('=') if self.text.ends_with('!') => self.text.push_str(" ="),
                Node::Char(c) => self.text.push(*c),
                Node::Frac { num, den } => {
                    self.text.push_str("((");
                    self.child(at, 0, num);
                    self.text.push_str(")/(");
                    self.child(at, 1, den);
                    self.text.push_str("))");
                }
                Node::Sup(row) => {
                    self.text.push_str("^(");
                    self.child(at, 0, row);
                    self.text.push(')');
                }
                Node::Sub(row) => {
                    self.text.push('_');
                    self.child(at, 0, row);
                    // `x_1 y` is two names; `x_1y` would be one.
                    if matches!(nodes.get(i + 1), Some(Node::Char(c)) if c.is_alphanumeric() || *c == '_')
                    {
                        self.text.push(' ');
                    }
                }
                Node::Sqrt(row) => {
                    self.text.push_str("sqrt(");
                    self.child(at, 0, row);
                    self.text.push(')');
                }
                Node::Paren(row) => {
                    self.text.push('(');
                    self.child(at, 0, row);
                    self.text.push(')');
                }
                Node::Index(row) => {
                    self.text.push('[');
                    self.child(at, 0, row);
                    self.text.push(']');
                }
                Node::Matrix(rows) => {
                    self.text.push('[');
                    let mut next = 0;
                    for (i, row) in rows.iter().enumerate() {
                        for (j, element) in row.iter().enumerate() {
                            self.text.push_str(match (i, j) {
                                (0, 0) => "",
                                (_, 0) => "; ",
                                _ => ", ",
                            });
                            self.child(at, next, element);
                            next += 1;
                        }
                    }
                    self.text.push(']');
                }
                Node::Big {
                    big,
                    below,
                    above,
                    of,
                } => {
                    self.start_call(big.name());
                    self.child(at, nodes[i].child_count() - 1, of);
                    self.text.push_str(" for ");
                    let equals = below.nodes.iter().position(|n| *n == Node::Char('='));
                    match (equals, above) {
                        (Some(equals), Some(above)) => {
                            self.part(at, 0, &below.nodes[..equals], 0);
                            self.text.push_str(" in ");
                            self.part(at, 0, &below.nodes[equals + 1..], equals + 1);
                            self.text.push_str("..");
                            self.child(at, 1, above);
                        }
                        // `k∈1` with an upper limit: nothing typed is lost.
                        (None, Some(above)) if !above.is_empty() => {
                            self.child(at, 0, below);
                            self.text.push_str("..");
                            self.child(at, 1, above);
                        }
                        _ => self.child(at, 0, below),
                    }
                    self.text.push(')');
                }
                Node::Integral { from, to, of, by } => {
                    self.start_call(Over::Integral.name());
                    self.child(at, 2, of);
                    self.text.push_str(" for ");
                    self.child(at, 3, by);
                    self.text.push_str(" in ");
                    self.child(at, 0, from);
                    self.text.push_str("..");
                    self.child(at, 1, to);
                    self.text.push(')');
                }
                Node::Derivative { by, of } => {
                    self.start_call(DERIVATIVE);
                    self.child(at, 1, of);
                    self.text.push_str(", ");
                    match by.nodes.split_last() {
                        Some((Node::Sup(order), name)) => {
                            self.part(at, 0, name, 0);
                            self.text.push_str(", ");
                            // The order is in a superscript of the variable.
                            self.path.push(Step { node: at, child: 0 });
                            let start = self.text.len();
                            self.child(name.len(), 0, order);
                            self.wrote(name.len(), start);
                            self.path.pop();
                        }
                        _ => self.child(at, 0, by),
                    }
                    self.text.push(')');
                }
                Node::Cases(cases) => {
                    self.text.push('{');
                    for (n, case) in cases.iter().enumerate() {
                        if n > 0 {
                            self.text.push_str("; ");
                        }
                        self.child(at, 2 * n, &case.value);
                        self.text
                            .push_str(if case.is_otherwise() { " " } else { " if " });
                        self.child(at, 2 * n + 1, &case.condition);
                    }
                    self.text.push('}');
                }
            }
            self.wrote(at, start);
            i += 1;
        }
    }
}

impl Node {
    /// How many rows the node holds.
    pub fn child_count(&self) -> usize {
        match self {
            Node::Char(_) => 0,
            Node::Frac { .. } => 2,
            Node::Sup(_) | Node::Sub(_) | Node::Sqrt(_) | Node::Paren(_) | Node::Index(_) => 1,
            Node::Matrix(rows) => rows.iter().map(Vec::len).sum(),
            Node::Cases(cases) => 2 * cases.len(),
            Node::Big { above, .. } => 2 + usize::from(above.is_some()),
            Node::Integral { .. } => 4,
            Node::Derivative { .. } => 2,
        }
    }

    /// Whether `=` compares or sets a loop's first value in the node's row `index`, and shows
    /// no value: in a case's condition and in a lower limit.
    pub fn is_condition(&self, index: usize) -> bool {
        match self {
            Node::Cases(_) => index % 2 == 1,
            Node::Big { .. } => index == 0,
            _ => false,
        }
    }

    /// Whether the node's row `index` is what a big sign adds up or multiplies, or what a
    /// derivative is of: nothing marks its end.
    pub fn is_terms(&self, index: usize) -> bool {
        matches!(self, Node::Big { .. } | Node::Derivative { .. })
            && index + 1 == self.child_count()
    }

    /// The node's row `index`, in the order the caret visits them.
    pub fn child(&self, index: usize) -> Option<&Row> {
        match (self, index) {
            (Node::Frac { num, .. }, 0) => Some(num),
            (Node::Frac { den, .. }, 1) => Some(den),
            (
                Node::Sup(row)
                | Node::Sub(row)
                | Node::Sqrt(row)
                | Node::Paren(row)
                | Node::Index(row),
                0,
            ) => Some(row),
            (Node::Big { below, .. }, 0) => Some(below),
            (
                Node::Big {
                    above: Some(above), ..
                },
                1,
            ) => Some(above),
            (
                Node::Big {
                    above: Some(_), of, ..
                },
                2,
            )
            | (
                Node::Big {
                    above: None, of, ..
                },
                1,
            ) => Some(of),
            (Node::Integral { from, .. }, 0) => Some(from),
            (Node::Integral { to, .. }, 1) => Some(to),
            (Node::Integral { of, .. }, 2) | (Node::Derivative { of, .. }, 1) => Some(of),
            (Node::Integral { by, .. }, 3) | (Node::Derivative { by, .. }, 0) => Some(by),
            (Node::Matrix(rows), index) => rows.iter().flatten().nth(index),
            (Node::Cases(cases), index) => cases.get(index / 2).map(|case| match index % 2 {
                0 => &case.value,
                _ => &case.condition,
            }),
            _ => None,
        }
    }

    pub fn child_mut(&mut self, index: usize) -> Option<&mut Row> {
        match (self, index) {
            (Node::Frac { num, .. }, 0) => Some(num),
            (Node::Frac { den, .. }, 1) => Some(den),
            (
                Node::Sup(row)
                | Node::Sub(row)
                | Node::Sqrt(row)
                | Node::Paren(row)
                | Node::Index(row),
                0,
            ) => Some(row),
            (Node::Big { below, .. }, 0) => Some(below),
            (
                Node::Big {
                    above: Some(above), ..
                },
                1,
            ) => Some(above),
            (
                Node::Big {
                    above: Some(_), of, ..
                },
                2,
            )
            | (
                Node::Big {
                    above: None, of, ..
                },
                1,
            ) => Some(of),
            (Node::Integral { from, .. }, 0) => Some(from),
            (Node::Integral { to, .. }, 1) => Some(to),
            (Node::Integral { of, .. }, 2) | (Node::Derivative { of, .. }, 1) => Some(of),
            (Node::Integral { by, .. }, 3) | (Node::Derivative { by, .. }, 0) => Some(by),
            (Node::Matrix(rows), index) => rows.iter_mut().flatten().nth(index),
            (Node::Cases(cases), index) => cases.get_mut(index / 2).map(|case| match index % 2 {
                0 => &mut case.value,
                _ => &mut case.condition,
            }),
            _ => None,
        }
    }
}

/// One step down from a row: into row `child` of its node `node`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Step {
    pub node: usize,
    pub child: usize,
}

/// A place between two nodes of a row: the row's path from the formula's, and the number
/// of its nodes before the caret.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Caret {
    pub path: Vec<Step>,
    pub offset: usize,
}

impl Caret {
    /// At the start of the formula.
    pub fn start() -> Caret {
        Caret::default()
    }

    /// At the end of the formula `root`.
    pub fn end(root: &Row) -> Caret {
        Caret {
            path: Vec::new(),
            offset: root.len(),
        }
    }

    /// The caret one place to the right in `root`: past a character, into the first row of
    /// a node that has rows, from the end of a row into the node's next row or past the
    /// node. `None` at the end of the formula, or if the caret isn't in `root`.
    pub fn right(&self, root: &Row) -> Option<Caret> {
        let row = root.row_at(&self.path)?;
        if let Some(node) = row.nodes.get(self.offset) {
            return Some(if node.child_count() > 0 {
                self.enter(0, 0)
            } else {
                Caret {
                    offset: self.offset + 1,
                    ..self.clone()
                }
            });
        }
        let (parent, step) = self.leave()?;
        let node = root.row_at(&parent.path)?.nodes.get(step.node)?;
        Some(if step.child + 1 < node.child_count() {
            parent.enter(step.child + 1, 0)
        } else {
            Caret {
                offset: step.node + 1,
                ..parent
            }
        })
    }

    /// The caret one place to the left in `root`, the reverse of [`right`](Self::right).
    /// `None` at the start of the formula, or if the caret isn't in `root`.
    pub fn left(&self, root: &Row) -> Option<Caret> {
        let row = root.row_at(&self.path)?;
        if self.offset > 0 {
            let before = row.nodes.get(self.offset - 1)?;
            let count = before.child_count();
            return Some(if count > 0 {
                let caret = Caret {
                    offset: self.offset - 1,
                    ..self.clone()
                };
                let last = before.child(count - 1)?.len();
                caret.enter(count - 1, last)
            } else {
                Caret {
                    offset: self.offset - 1,
                    ..self.clone()
                }
            });
        }
        let (parent, step) = self.leave()?;
        if step.child > 0 {
            let node = root.row_at(&parent.path)?.nodes.get(step.node)?;
            let end = node.child(step.child - 1)?.len();
            Some(parent.enter(step.child - 1, end))
        } else {
            Some(parent)
        }
    }

    /// Into row `child` of the node after the caret, at `offset`.
    fn enter(&self, child: usize, offset: usize) -> Caret {
        let mut path = self.path.clone();
        path.push(Step {
            node: self.offset,
            child,
        });
        Caret { path, offset }
    }

    /// The caret before the node whose row the caret is in, and the step into that row;
    /// `None` in the formula's own row.
    fn leave(&self) -> Option<(Caret, Step)> {
        let mut path = self.path.clone();
        let step = path.pop()?;
        Some((
            Caret {
                path,
                offset: step.node,
            },
            step,
        ))
    }

    /// Puts `c` at the caret in `root` and moves the caret past it; whether it could.
    pub fn insert(&mut self, root: &mut Row, c: char) -> bool {
        let Some(row) = root.row_at_mut(&self.path) else {
            return false;
        };
        if self.offset > row.len() {
            return false;
        }
        row.nodes.insert(self.offset, Node::Char(c));
        self.offset += 1;
        true
    }

    /// Removes the character before the caret in `root`; before a node with rows, moves
    /// into its last row instead, as the left arrow does. Whether anything changed.
    pub fn backspace(&mut self, root: &mut Row) -> bool {
        let Some(row) = root.row_at(&self.path) else {
            return false;
        };
        match self.offset.checked_sub(1).and_then(|i| row.nodes.get(i)) {
            Some(Node::Char(_)) => {
                if let Some(row) = root.row_at_mut(&self.path) {
                    row.nodes.remove(self.offset - 1);
                    self.offset -= 1;
                    return true;
                }
                false
            }
            Some(_) => match self.left(root) {
                Some(caret) => {
                    *self = caret;
                    true
                }
                None => false,
            },
            None => false,
        }
    }
}

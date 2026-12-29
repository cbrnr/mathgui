//! Formulas as they are typeset: statements and results turned into the editing tree
//! ([`Row`]) that the layout draws. `/` becomes a fraction, `^` a superscript, `sqrt(x)` a
//! radical, the part of a name after `_` a subscript, and a number from 10⁶ up or below
//! 10⁻⁴ a power of ten, as results show them (`1.5e9` is 1.5×10⁹, with a cross,
//! which tells the tree that it is one number; it is drawn as a product's dot). A unit follows its number (`5m`; the layout sets it apart and
//! upright), the units with powers below 0 under a fraction bar. Parentheses go only where
//! the tree needs them, fewer than in text mode, as a fraction and a superscript already
//! group their parts. A matrix has its elements in rows and columns, `.+` is ⊕, `.-` is ⊖, `.*` is ⊙, `./` is ⊘,
//! and `transpose(A)` a raised T after `A`. An integral has its sign, its limits and a `dt`, and
//! a derivative a `d/dt` before what it is of. The imaginary unit after a number is `i` or `j`, as
//! [`ImaginaryUnit`] says: text mode reads both, so the tree's text reads back either way.

use crate::ast::{
    Condition, Expr, Form, Graph, Index, Loop, Op, Over, Point, Shape, Statement, Unit,
};
use crate::commands::{
    ANGLE, ARROW, EACH_MINUS, EACH_OVER, EACH_PLUS, EACH_TIMES, ELEMENT_OF, RANGE, TRANSPOSE,
};
use crate::parse::{parse, parse_expr, parse_graph, parse_unit};
use crate::print::{condition_tightness, is_scaled, polar_quantity, starts_scaled, takes_index};
use crate::rows::{CaseRows, Node, OTHERWISE, Row};
use crate::units;

/// The define sign: `:=` as one character.
pub const DEFINE: char = '\u{2254}';

/// The letter the imaginary unit is shown as after a number: `i`, as mathematics writes it,
/// or `j`, as electrical engineering does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ImaginaryUnit {
    #[default]
    I,
    J,
}

impl ImaginaryUnit {
    pub const ALL: [ImaginaryUnit; 2] = [ImaginaryUnit::I, ImaginaryUnit::J];

    pub fn letter(self) -> char {
        match self {
            ImaginaryUnit::I => 'i',
            ImaginaryUnit::J => 'j',
        }
    }
}

/// A formula's text typeset: its statement if it parses, or an equation of expressions
/// (`A = π*r^2`, as text regions show it); otherwise its characters as they were typed.
pub fn formula(text: &str, imaginary: ImaginaryUnit) -> Row {
    if let Ok(statement) = parse(text) {
        return self::statement(&statement, imaginary);
    }
    // The `=` in a piecewise definition compares.
    let mut braces = 0;
    let sides: Result<Vec<Expr>, _> = text
        .split(|c| {
            braces += i32::from(c == '{') - i32::from(c == '}');
            c == '=' && braces == 0
        })
        .map(parse_expr)
        .collect();
    match sides {
        Ok(sides) if sides.len() > 1 && !text.contains(":=") => {
            let mut out = Vec::new();
            for (i, side) in sides.iter().enumerate() {
                if i > 0 {
                    out.push(Node::Char('='));
                }
                push_expr(&mut out, side, imaginary);
            }
            Row::new(out)
        }
        _ => Row::chars(text.trim()),
    }
}

/// A statement typeset: `f(x) ≔ x² + 1`, `a =`, `x ≔ 5 m + 3 m =`.
pub fn statement(statement: &Statement, imaginary: ImaginaryUnit) -> Row {
    let mut out = Vec::new();
    match statement {
        Statement::Define {
            name,
            params,
            body,
            shown,
        } => {
            push_name(&mut out, name);
            if !params.is_empty() {
                let mut inner = Vec::new();
                for (i, param) in params.iter().enumerate() {
                    if i > 0 {
                        inner.push(Node::Char(','));
                    }
                    push_name(&mut inner, param);
                }
                out.push(Node::Paren(Row::new(inner)));
            }
            out.push(Node::Char(DEFINE));
            push_expr(&mut out, body, imaginary);
            if let Some(form) = shown {
                push_shown(&mut out, form);
            }
        }
        Statement::Evaluate(expr, form) => {
            push_expr(&mut out, expr, imaginary);
            push_shown(&mut out, form);
        }
        Statement::Expr(expr) => push_expr(&mut out, expr, imaginary),
    }
    Row::new(out)
}

/// The `=` that shows a value, and how it is shown: `∠`, a unit.
fn push_shown(out: &mut Vec<Node>, form: &Form) {
    out.push(Node::Char('='));
    if form.polar {
        out.push(Node::Char(ANGLE));
    }
    if let Some(unit) = &form.unit {
        push_unit(out, unit);
    }
}

/// An expression typeset.
pub fn expr(expr: &Expr, imaginary: ImaginaryUnit) -> Row {
    let mut out = Vec::new();
    push_expr(&mut out, expr, imaginary);
    Row::new(out)
}

/// What a plot's formula draws typeset, without its `for`: `u(t)`, `(U, I)`, `0 → Z`.
pub fn graph(graph: &Graph, imaginary: ImaginaryUnit) -> Row {
    let pair = |out: &mut Vec<Node>, x: &Expr, y: &Expr| {
        let mut inner = Vec::new();
        push_expr(&mut inner, x, imaginary);
        inner.push(Node::Char(','));
        push_expr(&mut inner, y, imaginary);
        out.push(Node::Paren(Row::new(inner)));
    };
    let mut out = Vec::new();
    match &graph.shape {
        Shape::Value(value) => push_expr(&mut out, value, imaginary),
        Shape::Pair(x, y) => pair(&mut out, x, y),
        Shape::Arrows(points) => {
            for (i, point) in points.iter().enumerate() {
                if i > 0 {
                    out.push(Node::Char(ARROW));
                }
                match point {
                    Point::At(value) => push_expr(&mut out, value, imaginary),
                    Point::Pair(x, y) => pair(&mut out, x, y),
                }
            }
        }
    }
    Row::new(out)
}

/// A plot's formula typeset whole, with its `for`, as it is edited; its characters as they were
/// typed if it doesn't parse.
pub fn graph_formula(text: &str, imaginary: ImaginaryUnit) -> Row {
    let Ok(graph) = parse_graph(text) else {
        return Row::chars(text.trim());
    };
    let mut row = self::graph(&graph, imaginary);
    if let Some(each) = &graph.each {
        push_loop(&mut row.nodes, each, imaginary);
    }
    row
}

/// ` for x in v`.
fn push_loop(out: &mut Vec<Node>, each: &Loop, imaginary: ImaginaryUnit) {
    out.extend(Row::chars(" for ").nodes);
    push_name(out, &each.name);
    out.extend(Row::chars(" in ").nodes);
    push_expr(out, &each.values, imaginary);
}

/// A unit typeset, as it is after a number.
pub fn unit(unit: &Unit) -> Row {
    let mut out = Vec::new();
    push_unit(&mut out, unit);
    Row::new(out)
}

/// A result as [`crate::value::format`] writes it typeset: `1.5e9` as 1.5×10⁹, `3 - 4i`
/// with a minus sign, `9.81 m/s^2` with its unit as a fraction.
pub fn result(text: &str, imaginary: ImaginaryUnit) -> Row {
    let (number, unit) = split_result(text);
    let mut out = result_value(number, imaginary).nodes;
    if let Some(unit) = unit {
        push_unit(&mut out, &unit);
    }
    Row::new(out)
}

/// A result typeset without its unit: the number a formula with a display unit shows
/// between `=` and the unit (`50` of `50 km/h`).
pub fn result_value(text: &str, imaginary: ImaginaryUnit) -> Row {
    let number = split_result(text).0;
    if let Some(elements) = number.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        let rows = elements
            .split("; ")
            .map(|row| row.split(", ").map(|e| result(e, imaginary)).collect())
            .collect();
        return Row::new(vec![Node::Matrix(rows)]);
    }
    match number
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
    {
        Some(inner) => Row::new(vec![Node::Paren(result_number(inner, imaginary))]),
        None => result_number(number, imaginary),
    }
}

/// A result in polar form typeset in its parts, for a formula that has the `∠` between them:
/// `138.8∠-43.9° Ω` as its magnitude, its angle in degrees, and its unit if it has one. `None`
/// for a matrix, whose elements each have a `∠`.
pub fn polar_result(text: &str, imaginary: ImaginaryUnit) -> Option<(Row, Row, Option<Row>)> {
    if text.starts_with('[') {
        return None;
    }
    let (magnitude, rest) = text.split_once(ANGLE)?;
    let (angle, unit) = rest.split_once('\u{B0}')?;
    let mut angle = result_number(angle, imaginary);
    angle.nodes.push(Node::Char('\u{B0}'));
    let unit = parse_unit(unit).ok().map(|unit| {
        let mut out = Vec::new();
        push_unit(&mut out, &unit);
        Row::new(out)
    });
    Some((result_number(magnitude, imaginary), angle, unit))
}

/// A result's text split into its number and its unit, if it has one.
fn split_result(text: &str) -> (&str, Option<Unit>) {
    match text.rsplit_once(' ') {
        Some((number, unit)) if parse_unit(unit).is_ok() => (number, parse_unit(unit).ok()),
        _ => match text.strip_suffix('\u{B0}') {
            Some(number) => (number, Some(Unit::named("\u{B0}"))),
            None => (text, None),
        },
    }
}

/// A result's number typeset, an `i` after a number as `imaginary`.
fn result_number(text: &str, imaginary: ImaginaryUnit) -> Row {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_digit() || c == '.' {
            let end = number_end(rest);
            push_number(&mut out, &rest[..end]);
            rest = &rest[end..];
            if let Some(after) = rest.strip_prefix('i') {
                out.push(Node::Char(imaginary.letter()));
                rest = after;
            }
            continue;
        }
        if !c.is_whitespace() {
            out.push(Node::Char(c));
        }
        rest = &rest[c.len_utf8()..];
    }
    Row::new(out)
}

/// A unit typeset: `kg·m` over `s²`; units with powers below 0 alone as `s⁻¹`.
fn push_unit(out: &mut Vec<Node>, unit: &Unit) {
    let product = |factors: &[(String, i32)], sign: i32| {
        let mut row = Vec::new();
        for (i, (name, power)) in factors.iter().enumerate() {
            if i > 0 {
                row.push(Node::Char('*'));
            }
            row.extend(name.chars().map(Node::Char));
            if sign * power != 1 {
                row.push(Node::Sup(Row::chars(&(sign * power).to_string())));
            }
        }
        Row::new(row)
    };
    let split = unit.factors.partition_point(|(_, p)| *p >= 0);
    let (up, down) = unit.factors.split_at(split);
    if up.is_empty() || down.is_empty() {
        out.extend(product(&unit.factors, 1).nodes);
    } else {
        out.push(Node::Frac {
            num: product(up, 1),
            den: product(down, -1),
        });
    }
}

/// How tightly each kind of expression holds together as it is typeset, loosest first: as
/// text mode prints it, but a fraction is as tight as a name, and a number with an exponent
/// is a product.
const SUM: u8 = 1;
const PRODUCT: u8 = 3;
const NEG: u8 = 5;
const POLAR: u8 = 6;
const QUANTITY: u8 = 7;
const POWER: u8 = 8;
const ATOM: u8 = 10;

fn tightness(expr: &Expr) -> u8 {
    match expr {
        Expr::Placed(_, inner) => tightness(inner),
        // Nothing marks where the cases end but the parentheses around them.
        Expr::Piecewise { .. } | Expr::Range(..) => 0,
        Expr::Binary(Op::Add | Op::Sub | Op::EachAdd | Op::EachSub, ..) => SUM,
        Expr::Binary(Op::Mul | Op::EachMul | Op::EachDiv, ..) => PRODUCT,
        // It goes on to the end of the product after its sign.
        Expr::Neg(_) | Expr::Big(..) | Expr::Derivative(..) => NEG,
        Expr::Binary(Op::Polar, ..) => POLAR,
        Expr::Quantity(number, unit) if polar_quantity(number, unit) => POLAR,
        Expr::Quantity(..) => QUANTITY,
        Expr::Number(value) | Expr::Imaginary(value) if shown_number(*value).contains('e') => {
            QUANTITY
        }
        // A power after its `dx` would seem to be that of `x`.
        Expr::Binary(Op::Pow | Op::EachPow, ..) | Expr::Over(Over::Integral, ..) => POWER,
        Expr::Binary(Op::Div, ..)
        | Expr::Number(_)
        | Expr::Imaginary(_)
        | Expr::Name(_)
        | Expr::Factorial(_)
        | Expr::Call(..)
        | Expr::CallEach(..)
        | Expr::Matrix(_)
        | Expr::Loops(..)
        | Expr::Over(Over::Root, ..)
        | Expr::Index(..) => ATOM,
    }
}

fn push_expr(out: &mut Vec<Node>, expr: &Expr, imaginary: ImaginaryUnit) {
    match expr {
        Expr::Placed(_, inner) => push_expr(out, inner, imaginary),
        Expr::Number(value) => push_number(out, &shown_number(*value)),
        Expr::Imaginary(value) => {
            push_number(out, &shown_number(*value));
            out.push(Node::Char(imaginary.letter()));
        }
        Expr::Name(name) => push_name(out, name),
        Expr::Factorial(of) => {
            let bare = tightness(of) == ATOM
                && !matches!(
                    **of,
                    Expr::Imaginary(_) | Expr::Factorial(_) | Expr::Binary(Op::Div, ..)
                );
            if bare {
                push_expr(out, of, imaginary);
            } else {
                out.push(Node::Paren(self::expr(of, imaginary)));
            }
            out.push(Node::Char('!'));
        }
        Expr::Neg(operand) => {
            out.push(Node::Char('-'));
            let min = if is_open(operand) { NEG } else { POLAR };
            push_operand(out, operand, min, false, imaginary);
        }
        Expr::Binary(Op::Div, num, den) => out.push(Node::Frac {
            num: self::expr(num, imaginary),
            den: self::expr(den, imaginary),
        }),
        Expr::Binary(op @ (Op::Pow | Op::EachPow), base, exponent) => {
            // A fraction or a power raised again needs parentheses to say what is raised.
            let bare = match &**base {
                Expr::Binary(Op::Div, ..) => false,
                // Two scripts side by side.
                base if is_transpose(base) => false,
                base => tightness(base) == ATOM,
            };
            if bare {
                push_expr(out, base, imaginary);
            } else {
                out.push(Node::Paren(self::expr(base, imaginary)));
            }
            if *op == Op::EachPow {
                out.push(Node::Char('.'));
            }
            out.push(Node::Sup(self::expr(exponent, imaginary)));
        }
        Expr::Binary(Op::Polar, magnitude, angle) => {
            push_operand(out, magnitude, QUANTITY, false, imaginary);
            out.push(Node::Char(ANGLE));
            let inner = match &**angle {
                Expr::Neg(inner) => inner,
                angle => angle,
            };
            // A unit but an angle's would be read as the whole number's.
            let bare = match inner {
                Expr::Quantity(number, unit) => {
                    units::is_angle(unit)
                        && !matches!(**number, Expr::Matrix(_) | Expr::Loops(..))
                        && !is_scaled(number)
                }
                Expr::Neg(_) | Expr::Factorial(_) => false,
                inner => tightness(inner) >= QUANTITY,
            };
            if bare {
                push_expr(out, angle, imaginary);
            } else {
                out.push(Node::Paren(self::expr(angle, imaginary)));
            }
        }
        Expr::Binary(op, left, right) => {
            let (left_min, right_min, sign) = match op {
                Op::Add => (SUM, SUM + 1, '+'),
                Op::Sub => (SUM, SUM + 1, '-'),
                Op::EachAdd => (SUM, SUM + 1, EACH_PLUS),
                Op::EachSub => (SUM, SUM + 1, EACH_MINUS),
                Op::EachMul => (PRODUCT, PRODUCT + 1, EACH_TIMES),
                Op::EachDiv => (PRODUCT, PRODUCT + 1, EACH_OVER),
                _ => (PRODUCT, PRODUCT + 1, '*'),
            };
            // `(5m)·s`: `5m·s` would be a quantity in m·s. And `(∑k)·s`: `∑k·s` adds up `k·s`.
            let in_product = !matches!(op, Op::Add | Op::Sub | Op::EachAdd | Op::EachSub);
            if *op == Op::Mul && ends_with_quantity(left) && starts_with_unit(right)
                || in_product && ends_with_big(left)
            {
                out.push(Node::Paren(self::expr(left, imaginary)));
            } else {
                push_operand(out, left, left_min, NEG >= left_min, imaginary);
            }
            out.push(Node::Char(sign));
            if *op == Op::EachDiv && starts_scaled(right) {
                out.push(Node::Paren(self::expr(right, imaginary)));
            } else {
                push_operand(out, right, right_min, false, imaginary);
            }
        }
        Expr::Quantity(number, unit) => {
            match &**number {
                Expr::Number(_) | Expr::Imaginary(_) | Expr::Matrix(_) | Expr::Loops(..) => {
                    push_expr(out, number, imaginary);
                }
                inner if polar_quantity(inner, unit) || is_scaled(inner) => {
                    push_expr(out, inner, imaginary);
                }
                inner => out.push(Node::Paren(self::expr(inner, imaginary))),
            }
            push_unit(out, unit);
        }
        Expr::Call(name, args) if name == "sqrt" && args.len() == 1 => {
            out.push(Node::Sqrt(self::expr(&args[0], imaginary)));
        }
        Expr::Call(_, args) if is_transpose(expr) => {
            push_indexed(out, &args[0], imaginary);
            out.push(Node::Char(TRANSPOSE));
        }
        Expr::Call(name, args) => {
            push_name(out, name);
            out.push(Node::Paren(list(args, imaginary)));
        }
        Expr::CallEach(name, args) => {
            push_name(out, name);
            out.push(Node::Char('.'));
            out.push(Node::Paren(list(args, imaginary)));
        }
        Expr::Matrix(rows) => out.push(Node::Matrix(
            rows.iter()
                .map(|row| row.iter().map(|e| self::expr(e, imaginary)).collect())
                .collect(),
        )),
        Expr::Loops(element, loops) => {
            let mut inner = self::expr(element, imaginary).nodes;
            for each in loops {
                push_loop(&mut inner, each, imaginary);
            }
            out.push(Node::Matrix(vec![vec![Row::new(inner)]]));
        }
        Expr::Big(big, term, each) => {
            let mut below = Vec::new();
            push_name(&mut below, &each.name);
            // `k=1` below the sign and `n` above it, or `k∈v` below it.
            let to = match &each.values {
                Expr::Range(from, to, None) => {
                    below.push(Node::Char('='));
                    push_operand(&mut below, from, SUM, true, imaginary);
                    let mut above = Vec::new();
                    push_operand(&mut above, to, SUM, true, imaginary);
                    Some(Row::new(above))
                }
                values => {
                    below.push(Node::Char(ELEMENT_OF));
                    push_expr(&mut below, values, imaginary);
                    None
                }
            };
            let mut of = Vec::new();
            push_operand(&mut of, term, PRODUCT, false, imaginary);
            out.push(Node::Big {
                big: *big,
                below: Row::new(below),
                above: to,
                of: Row::new(of),
            });
        }
        Expr::Over(Over::Integral, of, span) => {
            let end = |end: &Expr| {
                let mut row = Vec::new();
                push_operand(&mut row, end, SUM, true, imaginary);
                Row::new(row)
            };
            let mut by = Vec::new();
            push_name(&mut by, &span.name);
            out.push(Node::Integral {
                from: end(&span.from),
                to: end(&span.to),
                of: self::expr(of, imaginary),
                by: Row::new(by),
            });
        }
        Expr::Over(over, of, span) => {
            let mut inner = self::expr(of, imaginary).nodes;
            let range = Expr::Range(Box::new(span.from.clone()), Box::new(span.to.clone()), None);
            let each = Loop {
                name: span.name.clone(),
                values: range,
            };
            push_loop(&mut inner, &each, imaginary);
            push_name(out, over.name());
            out.push(Node::Paren(Row::new(inner)));
        }
        Expr::Derivative(expr, variable) => {
            let mut by = Vec::new();
            push_name(&mut by, &variable.name);
            if variable.order > 1 {
                by.push(Node::Sup(Row::chars(&variable.order.to_string())));
            }
            let mut of = Vec::new();
            push_operand(&mut of, expr, PRODUCT, false, imaginary);
            out.push(Node::Derivative {
                by: Row::new(by),
                of: Row::new(of),
            });
        }
        Expr::Range(from, to, step) => {
            push_operand(out, from, SUM, true, imaginary);
            out.push(Node::Char(RANGE));
            push_operand(out, to, SUM, true, imaginary);
            if let Some(step) = step {
                out.extend(Row::chars(" step ").nodes);
                push_operand(out, step, SUM, true, imaginary);
            }
        }
        Expr::Index(value, indexes) => {
            push_indexed(out, value, imaginary);
            let mut row = Vec::new();
            for (i, index) in indexes.iter().enumerate() {
                if i > 0 {
                    row.push(Node::Char(','));
                }
                match index {
                    Index::At(expr) => push_expr(&mut row, expr, imaginary),
                    Index::All => row.push(Node::Char(RANGE)),
                }
            }
            out.push(Node::Index(Row::new(row)));
        }
        Expr::Piecewise { cases, otherwise } => {
            let mut rows: Vec<CaseRows> = cases
                .iter()
                .map(|case| {
                    let mut condition = Vec::new();
                    push_condition(&mut condition, &case.condition, 0, imaginary);
                    CaseRows {
                        value: self::expr(&case.value, imaginary),
                        condition: Row::new(condition),
                    }
                })
                .collect();
            if let Some(value) = otherwise {
                rows.push(CaseRows {
                    value: self::expr(value, imaginary),
                    condition: Row::chars(OTHERWISE),
                });
            }
            out.push(Node::Cases(rows));
        }
    }
}

/// Whether `expr` is a transpose, which is drawn as a sign after the matrix.
fn is_transpose(expr: &Expr) -> bool {
    matches!(expr, Expr::Call(name, args) if name == "transpose" && args.len() == 1)
}

/// `value` before an index or the sign of the transpose, in parentheses if it needs them.
fn push_indexed(out: &mut Vec<Node>, value: &Expr, imaginary: ImaginaryUnit) {
    if takes_index(value) && !is_open(value) && !matches!(value, Expr::Over(Over::Integral, ..)) {
        push_expr(out, value, imaginary);
    } else {
        out.push(Node::Paren(self::expr(value, imaginary)));
    }
}

/// `exprs` typeset with commas between them.
fn list(exprs: &[Expr], imaginary: ImaginaryUnit) -> Row {
    let mut out = Vec::new();
    for (i, expr) in exprs.iter().enumerate() {
        if i > 0 {
            out.push(Node::Char(','));
        }
        push_expr(&mut out, expr, imaginary);
    }
    Row::new(out)
}

/// A condition typeset, in parentheses unless it holds together at least `min` tightly: its
/// words with a space on each side, its comparisons as single signs (`≤`).
fn push_condition(out: &mut Vec<Node>, condition: &Condition, min: u8, imaginary: ImaginaryUnit) {
    if condition_tightness(condition) < min {
        let mut inner = Vec::new();
        push_condition(&mut inner, condition, 0, imaginary);
        out.push(Node::Paren(Row::new(inner)));
        return;
    }
    let word = |out: &mut Vec<Node>, word: &str| out.extend(word.chars().map(Node::Char));
    match condition {
        Condition::Compare(first, rest) => {
            push_operand(out, first, SUM, true, imaginary);
            for (comparison, value) in rest {
                out.push(Node::Char(comparison.signs().1));
                push_operand(out, value, SUM, true, imaginary);
            }
        }
        Condition::Not(inner) => {
            word(out, "not ");
            push_condition(out, inner, 3, imaginary);
        }
        Condition::And(left, right) => {
            push_condition(out, left, 2, imaginary);
            word(out, " and ");
            push_condition(out, right, 3, imaginary);
        }
        Condition::Or(left, right) => {
            push_condition(out, left, 1, imaginary);
            word(out, " or ");
            push_condition(out, right, 2, imaginary);
        }
    }
}

/// `operand`, in parentheses unless it holds together at least `min` tightly; a negation
/// only where `neg` allows it.
fn push_operand(out: &mut Vec<Node>, operand: &Expr, min: u8, neg: bool, imaginary: ImaginaryUnit) {
    let bare = match operand {
        Expr::Neg(_) => neg,
        _ => tightness(operand) >= min,
    };
    if bare {
        push_expr(out, operand, imaginary);
    } else {
        out.push(Node::Paren(self::expr(operand, imaginary)));
    }
}

/// Whether `expr`, typeset where it needs no parentheses, may end with a quantity.
fn ends_with_quantity(expr: &Expr) -> bool {
    match expr {
        Expr::Quantity(..) => true,
        Expr::Neg(inner) | Expr::Binary(Op::Mul | Op::EachMul | Op::EachDiv, _, inner) => {
            ends_with_quantity(inner)
        }
        _ => false,
    }
}

/// Whether `expr` typeset goes as far as the product after its sign: a sum or product with a
/// big sign, or a derivative.
fn is_open(expr: &Expr) -> bool {
    matches!(expr, Expr::Big(..) | Expr::Derivative(..))
}

/// Whether `expr`, typeset where it needs no parentheses, ends with a sum, a product with a
/// big sign or a derivative, which would take in a factor after it.
fn ends_with_big(expr: &Expr) -> bool {
    match expr {
        Expr::Big(..) | Expr::Derivative(..) => true,
        Expr::Neg(inner) | Expr::Binary(Op::Mul | Op::EachMul | Op::EachDiv, _, inner) => {
            ends_with_big(inner)
        }
        _ => false,
    }
}

/// Whether `expr` typeset may start with a unit's name, which would go on with a unit
/// before it.
fn starts_with_unit(expr: &Expr) -> bool {
    match expr {
        Expr::Name(name) => units::is_unit(name),
        Expr::Binary(_, left, _)
        | Expr::Quantity(left, _)
        | Expr::Index(left, _)
        | Expr::Factorial(left) => starts_with_unit(left),
        _ => false,
    }
}

/// A name, the part after its first `_` as a subscript.
fn push_name(out: &mut Vec<Node>, name: &str) {
    match name.split_once('_') {
        Some((base, sub)) if !base.is_empty() && !sub.is_empty() => {
            out.extend(base.chars().map(Node::Char));
            out.push(Node::Sub(Row::chars(sub)));
        }
        _ => out.extend(name.chars().map(Node::Char)),
    }
}

/// `value` written with an exponent from 10⁶ up and below 10⁻⁴, plainly between, every
/// digit kept.
fn shown_number(value: f64) -> String {
    if value != 0.0 && !(1e-4..1e6).contains(&value) {
        format!("{value:e}")
    } else {
        format!("{value}")
    }
}

/// A number as text mode writes it, its exponent as a power of ten after a cross.
fn push_number(out: &mut Vec<Node>, text: &str) {
    match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => {
            out.extend(mantissa.chars().map(Node::Char));
            out.extend([Node::Char('\u{D7}'), Node::Char('1'), Node::Char('0')]);
            out.push(Node::Sup(Row::chars(exponent.trim_start_matches('+'))));
        }
        None => out.extend(text.chars().map(Node::Char)),
    }
}

/// Where the number that `text` starts with ends: digits, a point and digits, and an
/// exponent if digits follow its `e`.
fn number_end(text: &str) -> usize {
    let bytes = text.as_bytes();
    let digits = |mut i: usize| {
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let mut end = digits(0);
    if bytes.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        if bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
            end = digits(exponent);
        }
    }
    end
}

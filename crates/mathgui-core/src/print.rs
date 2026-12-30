//! Expressions and statements printed in text mode's syntax, canonically: parentheses only
//! where they are needed, spaces around `+`, `-`, `:=` and `=` and none around `*`, `/`
//! and `^`, a space between a number and its unit (`5 m`). Parsing the printed text gives
//! the same tree.

use std::fmt::{self, Display, Formatter, Write as _};

use crate::ast::{
    Condition, DERIVATIVE, Expr, Form, Graph, Index, Op, Point, Shape, Statement, Unit,
};
use crate::commands::ANGLE;
use crate::units;

impl Display for Expr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Placed(_, inner) => inner.fmt(f),
            Expr::Number(value) => f.write_str(&number(*value)),
            Expr::Imaginary(value) => write!(f, "{}i", number(*value)),
            Expr::Name(name) => f.write_str(name),
            Expr::Factorial(of) => {
                if takes_factorial(of) {
                    write!(f, "{of}!")
                } else {
                    write!(f, "({of})!")
                }
            }
            // `-a*b` would be `(-a)*b`, and `-(-a)` is clearer than `--a`.
            Expr::Neg(operand) => {
                f.write_char('-')?;
                operand_of(f, operand, POLAR, false)
            }
            Expr::Binary(Op::Polar, magnitude, angle) => {
                operand_of(f, magnitude, QUANTITY, false)?;
                f.write_char(ANGLE)?;
                if bare_angle(angle) {
                    write!(f, "{angle}")
                } else {
                    write!(f, "({angle})")
                }
            }
            Expr::Binary(op, left, right) => {
                let (left_min, right_min, text) = match op {
                    Op::Add => (SUM, SUM + 1, " + "),
                    Op::Sub => (SUM, SUM + 1, " - "),
                    Op::Mul => (PRODUCT, PRODUCT + 1, "*"),
                    Op::Div => (PRODUCT, PRODUCT + 1, "/"),
                    Op::EachAdd => (SUM, SUM + 1, " .+ "),
                    Op::EachSub => (SUM, SUM + 1, " .- "),
                    Op::EachMul => (PRODUCT, PRODUCT + 1, " .* "),
                    Op::EachDiv => (PRODUCT, PRODUCT + 1, " ./ "),
                    Op::EachPow => (ATOM, POWER - 1, ".^"),
                    Op::Pow | Op::Polar => (ATOM, POWER - 1, "^"),
                };
                // `(5 m)*s`: `5 m*s` would be a quantity in m·s.
                let joins_unit = matches!(op, Op::Mul | Op::Div)
                    && ends_with_quantity(left, left_min, NEG >= left_min)
                    && starts_with_unit(right, right_min);
                if joins_unit {
                    write!(f, "({left})")?;
                } else {
                    // `-a*b` is `(-a)*b`, but `-a^2` is `-(a^2)`.
                    operand_of(f, left, left_min, NEG >= left_min)?;
                }
                f.write_str(text)?;
                // `2^-1` reads well; `a - -b` and `a*-b` don't.
                let power = matches!(op, Op::Pow | Op::EachPow);
                // `2^((a + b)[1])`: parentheses right after `^` are the exponent. And
                // `4*10^(3 m)`: without them, the unit is that of the whole.
                let over = matches!(op, Op::Div | Op::EachDiv);
                if power && (starts_with_indexed_group(right) || is_signed_quantity(right))
                    || over && starts_scaled(right)
                {
                    return write!(f, "({right})");
                }
                operand_of(f, right, right_min, power && !negated_polar(right))
            }
            // `30°`: the degree sign, alone, follows its number without a space.
            Expr::Quantity(number, unit) => {
                match **number {
                    Expr::Number(_) | Expr::Imaginary(_) | Expr::Matrix(_) | Expr::Loops(..) => {
                        write!(f, "{number}")?;
                    }
                    _ if polar_quantity(number, unit) || is_scaled(number) => {
                        write!(f, "{number}")?;
                    }
                    _ => write!(f, "({number})")?,
                }
                if unit.factors != [("\u{B0}".to_owned(), 1)] {
                    f.write_char(' ')?;
                }
                write!(f, "{unit}")
            }
            Expr::Call(name, args) => {
                write!(f, "{name}(")?;
                list(f, args)?;
                f.write_char(')')
            }
            Expr::CallEach(name, args) => {
                write!(f, "{name}.(")?;
                list(f, args)?;
                f.write_char(')')
            }
            Expr::Matrix(rows) => {
                f.write_char('[')?;
                for (i, row) in rows.iter().enumerate() {
                    if i > 0 {
                        f.write_str("; ")?;
                    }
                    list(f, row)?;
                }
                f.write_char(']')
            }
            Expr::Loops(element, loops) => {
                write!(f, "[{element}")?;
                for each in loops {
                    write!(f, " for {} in {}", each.name, each.values)?;
                }
                f.write_char(']')
            }
            Expr::Big(big, term, each) => write!(
                f,
                "{}({term} for {} in {})",
                big.name(),
                each.name,
                each.values
            ),
            Expr::Over(over, of, span) => {
                write!(f, "{}({of} for {} in ", over.name(), span.name)?;
                operand_of(f, &span.from, SUM, true)?;
                f.write_str("..")?;
                operand_of(f, &span.to, SUM, true)?;
                f.write_char(')')
            }
            Expr::Derivative(of, by) => {
                write!(f, "{DERIVATIVE}({of}, {}", by.name)?;
                if by.order > 1 {
                    write!(f, ", {}", by.order)?;
                }
                f.write_char(')')
            }
            Expr::Range(from, to, step) => {
                operand_of(f, from, SUM, true)?;
                f.write_str("..")?;
                operand_of(f, to, SUM, true)?;
                match step {
                    Some(step) => {
                        f.write_str(" step ")?;
                        operand_of(f, step, SUM, true)
                    }
                    None => Ok(()),
                }
            }
            Expr::Index(value, indexes) => {
                if takes_index(value) {
                    write!(f, "{value}[")?;
                } else {
                    write!(f, "({value})[")?;
                }
                list(f, indexes)?;
                f.write_char(']')
            }
            Expr::Piecewise { cases, otherwise } => {
                f.write_char('{')?;
                for (i, case) in cases.iter().enumerate() {
                    if i > 0 {
                        f.write_str("; ")?;
                    }
                    write!(f, "{} if {}", case.value, case.condition)?;
                }
                if let Some(value) = otherwise {
                    write!(f, "; {value} otherwise")?;
                }
                f.write_char('}')
            }
        }
    }
}

impl Display for Index {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Index::At(expr) => write!(f, "{expr}"),
            Index::All => f.write_str(".."),
        }
    }
}

/// `items` with commas between them.
fn list(f: &mut Formatter<'_>, items: &[impl Display]) -> fmt::Result {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{item}")?;
    }
    Ok(())
}

/// Whether an index can follow `value` without parentheses around it.
pub(crate) fn takes_index(value: &Expr) -> bool {
    matches!(
        value,
        Expr::Name(_)
            | Expr::Call(..)
            | Expr::CallEach(..)
            | Expr::Matrix(_)
            | Expr::Loops(..)
            | Expr::Big(..)
            | Expr::Over(..)
            | Expr::Derivative(..)
            | Expr::Index(..)
    )
}

/// Whether `!` can follow `value` without parentheses around it.
fn takes_factorial(value: &Expr) -> bool {
    matches!(value, Expr::Number(_)) || takes_index(value)
}

/// Whether `expr` starts with parentheses that an index or `!` follows: `(a + b)[1]`.
fn starts_with_indexed_group(expr: &Expr) -> bool {
    match expr {
        Expr::Index(value, _) => !takes_index(value) || starts_with_indexed_group(value),
        Expr::Factorial(of) => !takes_factorial(of) || starts_with_indexed_group(of),
        Expr::Binary(Op::Pow | Op::EachPow, base, _) => starts_with_indexed_group(base),
        _ => false,
    }
}

/// How tightly a condition holds together: `or`, `and`, then `not` and comparisons.
pub(crate) fn condition_tightness(condition: &Condition) -> u8 {
    match condition {
        Condition::Or(..) => 1,
        Condition::And(..) => 2,
        Condition::Not(_) | Condition::Compare(..) => 3,
    }
}

impl Display for Condition {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let part = |f: &mut Formatter<'_>, part: &Condition, min: u8| {
            if condition_tightness(part) >= min {
                write!(f, "{part}")
            } else {
                write!(f, "({part})")
            }
        };
        match self {
            Condition::Compare(first, rest) => {
                write!(f, "{first}")?;
                for (comparison, value) in rest {
                    write!(f, " {} {value}", comparison.signs().0)?;
                }
                Ok(())
            }
            Condition::Not(inner) => {
                f.write_str("not ")?;
                part(f, inner, 3)
            }
            Condition::And(left, right) => {
                part(f, left, 2)?;
                f.write_str(" and ")?;
                part(f, right, 3)
            }
            Condition::Or(left, right) => {
                part(f, left, 1)?;
                f.write_str(" or ")?;
                part(f, right, 2)
            }
        }
    }
}

impl Display for Statement {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Statement::Define {
                name,
                params,
                body,
                shown,
            } => {
                if params.is_empty() {
                    write!(f, "{name} := {body}")?;
                } else {
                    write!(f, "{name}({}) := {body}", params.join(", "))?;
                }
                match shown {
                    Some(form) => write_shown(f, form),
                    None => Ok(()),
                }
            }
            Statement::Evaluate(expr, form) => {
                write!(f, "{expr}")?;
                write_shown(f, form)
            }
            Statement::Expr(expr) => write!(f, "{expr}"),
        }
    }
}

impl Display for Graph {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.shape {
            Shape::Value(value) => write!(f, "{value}")?,
            Shape::Pair(x, y) => write!(f, "({x}, {y})")?,
            Shape::Arrows(points) => {
                for (i, point) in points.iter().enumerate() {
                    if i > 0 {
                        f.write_str(" -> ")?;
                    }
                    match point {
                        Point::At(value) => write!(f, "{value}")?,
                        Point::Pair(x, y) => write!(f, "({x}, {y})")?,
                    }
                }
            }
        }
        match &self.each {
            Some(each) => write!(f, " for {} in {}", each.name, each.values),
            None => Ok(()),
        }
    }
}

/// The `=` that shows a value, and how it is shown: ` =`, ` = km/h`, ` = ∠ kΩ`.
fn write_shown(f: &mut Formatter<'_>, form: &Form) -> fmt::Result {
    f.write_str(" =")?;
    if form.is_plain() {
        return Ok(());
    }
    write!(f, " {form}")
}

impl Display for Form {
    /// `km/h`, `∠`, `∠ kΩ`; nothing for a plain `=`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.polar {
            f.write_char(ANGLE)?;
        }
        if let Some(unit) = &self.unit {
            if self.polar {
                f.write_char(' ')?;
            }
            write!(f, "{unit}")?;
        }
        Ok(())
    }
}

/// Whether `angle` needs no parentheses after `∠`: a name, call, power, or number with no
/// unit but an angle's, perhaps negated.
fn bare_angle(angle: &Expr) -> bool {
    let inner = match angle {
        Expr::Neg(inner) => inner,
        angle => angle,
    };
    match inner {
        // A matrix takes its unit whole: `[1; 2] rad*s`.
        Expr::Quantity(number, unit) => {
            units::is_angle(unit)
                && !matches!(**number, Expr::Matrix(_) | Expr::Loops(..))
                && !is_scaled(number)
        }
        Expr::Number(_)
        | Expr::Imaginary(_)
        | Expr::Name(_)
        | Expr::Call(..)
        | Expr::CallEach(..)
        | Expr::Binary(Op::Pow | Op::EachPow, ..) => true,
        _ => false,
    }
}

/// Whether `number` is one times a power of ten, both written out, which takes a unit
/// without parentheses: `4*10^-3 m`.
pub(crate) fn is_scaled(number: &Expr) -> bool {
    let Expr::Binary(Op::Mul, value, ten) = number else {
        return false;
    };
    let Expr::Binary(Op::Pow, ten, power) = &**ten else {
        return false;
    };
    let power = match &**power {
        Expr::Neg(power) => power,
        power => power,
    };
    matches!(**value, Expr::Number(_))
        && matches!(**ten, Expr::Number(10.0))
        && matches!(*power, Expr::Number(n) if n.fract() == 0.0)
}

/// Whether `expr` begins with a quantity whose number [`is_scaled`], which a `/` before it
/// would split.
pub(crate) fn starts_scaled(expr: &Expr) -> bool {
    match expr {
        Expr::Quantity(number, unit) => {
            is_scaled(number) || polar_quantity(number, unit) && starts_scaled(number)
        }
        Expr::Binary(Op::Polar, magnitude, _) => starts_scaled(magnitude),
        _ => false,
    }
}

/// Whether `expr` is a quantity, perhaps negated.
fn is_signed_quantity(expr: &Expr) -> bool {
    match expr {
        Expr::Neg(inner) => is_signed_quantity(inner),
        expr => matches!(expr, Expr::Quantity(..)),
    }
}

/// Whether `number` in `unit` needs no parentheses though it is no plain number: one in
/// polar form whose angle is a number, in degrees or without a unit (`230∠30° V`).
pub(crate) fn polar_quantity(number: &Expr, unit: &Unit) -> bool {
    let Expr::Binary(Op::Polar, _, angle) = number else {
        return false;
    };
    let angle = match &**angle {
        Expr::Neg(inner) => inner,
        angle => angle,
    };
    let plain = |e: &Expr| matches!(e, Expr::Number(_) | Expr::Imaginary(_));
    let ends = match angle {
        // Other units would run into the one after them as typeset: `radV`.
        Expr::Quantity(value, unit) => plain(value) && unit.factors == [("\u{B0}".to_owned(), 1)],
        angle => plain(angle),
    };
    // A unit that begins with an angle's would be read as the angle's.
    ends && unit.factors.first().is_some_and(|(name, _)| {
        !name.starts_with('\u{B0}') && !units::is_angle(&Unit::named(name))
    })
}

/// Whether `expr` is a negated number in polar form, which an operator before the minus
/// would split: `2^-5∠30°` is `(2^-5)∠30°`.
fn negated_polar(expr: &Expr) -> bool {
    matches!(expr, Expr::Neg(inner) if tightness(inner) == POLAR)
}

/// How tightly each kind of expression holds together, loosest first.
pub(crate) const SUM: u8 = 1;
pub(crate) const PRODUCT: u8 = 3;
pub(crate) const NEG: u8 = 5;
pub(crate) const POLAR: u8 = 6;
pub(crate) const QUANTITY: u8 = 7;
pub(crate) const POWER: u8 = 8;
pub(crate) const ATOM: u8 = 10;

fn tightness(expr: &Expr) -> u8 {
    match expr {
        Expr::Placed(_, inner) => tightness(inner),
        Expr::Range(..) => 0,
        Expr::Binary(Op::Add | Op::Sub | Op::EachAdd | Op::EachSub, ..) => SUM,
        Expr::Binary(Op::Mul | Op::Div | Op::EachMul | Op::EachDiv, ..) => PRODUCT,
        Expr::Neg(_) => NEG,
        Expr::Binary(Op::Polar, ..) => POLAR,
        Expr::Quantity(number, unit) if polar_quantity(number, unit) => POLAR,
        Expr::Quantity(..) => QUANTITY,
        Expr::Binary(Op::Pow | Op::EachPow, ..) => POWER,
        Expr::Number(_)
        | Expr::Imaginary(_)
        | Expr::Name(_)
        | Expr::Factorial(_)
        | Expr::Call(..)
        | Expr::CallEach(..)
        | Expr::Matrix(_)
        | Expr::Loops(..)
        | Expr::Big(..)
        | Expr::Over(..)
        | Expr::Derivative(..)
        | Expr::Index(..)
        | Expr::Piecewise { .. } => ATOM,
    }
}

/// Writes `operand`, in parentheses unless it holds together at least `min` tightly; a
/// negation only where `neg` allows it.
fn operand_of(f: &mut Formatter<'_>, operand: &Expr, min: u8, neg: bool) -> fmt::Result {
    let bare = match operand {
        Expr::Neg(_) => neg,
        _ => tightness(operand) >= min,
    };
    if bare {
        write!(f, "{operand}")
    } else {
        write!(f, "({operand})")
    }
}

/// Whether `operand`, written bare where it holds together at least `min` tightly (a
/// negation where `neg` allows it), ends with a quantity, so that a unit after it would
/// join its unit.
fn ends_with_quantity(operand: &Expr, min: u8, neg: bool) -> bool {
    let bare = match operand {
        Expr::Neg(_) => neg,
        _ => tightness(operand) >= min,
    };
    bare && match operand {
        Expr::Quantity(..) => true,
        Expr::Neg(inner) => ends_with_quantity(inner, POLAR, false),
        // The angle's unit doesn't go on: `5∠30°*s` multiplies by a variable.
        Expr::Binary(Op::Polar, _, angle) => match &**angle {
            Expr::Binary(Op::Pow | Op::EachPow, ..) => ends_with_quantity(angle, POWER, false),
            Expr::Neg(inner) => {
                matches!(**inner, Expr::Binary(Op::Pow | Op::EachPow, ..))
                    && ends_with_quantity(inner, POWER, false)
            }
            _ => false,
        },
        Expr::Binary(op, _, right) => {
            let right_min = match op {
                Op::Add | Op::Sub | Op::EachAdd | Op::EachSub => SUM + 1,
                Op::Mul | Op::Div | Op::EachMul | Op::EachDiv => PRODUCT + 1,
                Op::Pow | Op::EachPow | Op::Polar => POWER - 1,
            };
            let power = matches!(op, Op::Pow | Op::EachPow);
            !(power && starts_with_indexed_group(right))
                && ends_with_quantity(right, right_min, power)
        }
        _ => false,
    }
}

/// Whether `operand`, written where it must hold together at least `min` tightly, starts
/// with what continues a unit after `*` or `/`: a unit's name, not called, or parentheses
/// that hold only units.
fn starts_with_unit(operand: &Expr, min: u8) -> bool {
    if !matches!(operand, Expr::Neg(_)) && tightness(operand) < min {
        return only_units(operand);
    }
    match operand {
        Expr::Name(name) => units::is_unit(name),
        Expr::Binary(_, left, _) => starts_with_unit(left, 0),
        Expr::Index(value, _) => !takes_index(value) && only_units(value),
        Expr::Factorial(of) if takes_factorial(of) => starts_with_unit(of, 0),
        Expr::Factorial(of) => only_units(of),
        Expr::Quantity(inner, unit) if polar_quantity(inner, unit) => starts_with_unit(inner, 0),
        // `(in) °C`: its parentheses come first.
        Expr::Quantity(inner, _) => {
            !matches!(**inner, Expr::Number(_) | Expr::Imaginary(_)) && only_units(inner)
        }
        _ => false,
    }
}

/// Whether `expr` in parentheses would read as a unit: units' names, multiplied, divided
/// and raised to whole numbers.
fn only_units(expr: &Expr) -> bool {
    match expr {
        Expr::Name(name) => units::is_unit(name),
        Expr::Binary(Op::Mul | Op::Div, left, right) => only_units(left) && only_units(right),
        Expr::Binary(Op::Pow, base, exponent) => {
            only_units(base)
                && match &**exponent {
                    Expr::Number(n) => n.fract() == 0.0,
                    Expr::Neg(inner) => matches!(**inner, Expr::Number(n) if n.fract() == 0.0),
                    _ => false,
                }
        }
        _ => false,
    }
}

impl Display for Unit {
    /// `kg*m/s^2`, `kg/(m*s)`; units with powers below 0 only, as `s^-1*A^-1`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let power = |f: &mut Formatter<'_>, name: &str, power: i32| {
            if power == 1 {
                f.write_str(name)
            } else {
                write!(f, "{name}^{power}")
            }
        };
        let split = self.factors.partition_point(|(_, p)| *p >= 0);
        let (up, down) = self.factors.split_at(split);
        if up.is_empty() {
            for (i, (name, p)) in down.iter().enumerate() {
                if i > 0 {
                    f.write_char('*')?;
                }
                power(f, name, *p)?;
            }
            return Ok(());
        }
        for (i, (name, p)) in up.iter().enumerate() {
            if i > 0 {
                f.write_char('*')?;
            }
            power(f, name, *p)?;
        }
        match down {
            [] => Ok(()),
            [(name, p)] => {
                f.write_char('/')?;
                power(f, name, -p)
            }
            _ => {
                f.write_str("/(")?;
                for (i, (name, p)) in down.iter().enumerate() {
                    if i > 0 {
                        f.write_char('*')?;
                    }
                    power(f, name, -p)?;
                }
                f.write_char(')')
            }
        }
    }
}

/// `value` as the shortest text that reads back as the same number: plain, unless that is
/// more than 3 characters longer than with an exponent (`2000`, `0.00001`, but `1e6`,
/// `2.5e-7`).
pub fn number(value: f64) -> String {
    let plain = format!("{value}");
    let exponent = format!("{value:e}");
    if plain.len() > exponent.len() + 3 {
        exponent
    } else {
        plain
    }
}

/// `text` spaced as its statement is printed, where only spaces tell the two apart: the
/// text a formula typed in text mode shows. `None` where the text doesn't parse, or where
/// printing it would change more than its spaces (`x·2`, `(a)`, `1.50`), so nothing
/// typed is ever taken away. `@`, which types `∠`, becomes it.
pub fn tidy(text: &str) -> Option<String> {
    spaced_as(text, &crate::parse::parse(text).ok()?.to_string())
}

/// As [`tidy`], for a plot's formula.
pub fn tidy_graph(text: &str) -> Option<String> {
    spaced_as(text, &crate::parse::parse_graph(text).ok()?.to_string())
}

/// As [`tidy`], for a unit alone, as a plot's axis has one.
pub fn tidy_unit(text: &str) -> Option<String> {
    spaced_as(text, &crate::parse::parse_unit(text).ok()?.to_string())
}

/// `printed`, if only its spaces tell it apart from `text`.
fn spaced_as(text: &str, printed: &str) -> Option<String> {
    let bare = |s: &str| {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| if c == '@' { ANGLE } else { c })
            .collect::<String>()
    };
    (bare(printed) == bare(text)).then(|| printed.to_owned())
}

//! Statements evaluated in order, as a worksheet's math regions are: each sees the
//! definitions before it, and a function's body those before the function.
//!
//! Values carry their dimension: only values of one dimension add, products and quotients
//! multiply and divide units, and a power of a value with a unit needs an exponent that
//! keeps its powers whole (`(4 m^2)^0.5` is 2 m).
//!
//! Of a piecewise definition only the case that holds is evaluated, and of its conditions
//! only what decides: `{1 if x = 0; sin(x)/x otherwise}` has a value at 0. Values that differ
//! by no more than rounding ([`ROUNDING`]) are equal in every comparison.

use std::collections::HashMap;

use num_complex::Complex64;

use crate::ast::{Comparison, Condition, Expr, Form, Op, Statement};
use crate::builtins::{self, Arity, unit_text};
use crate::units;
use crate::value::{Value, format};

/// Why a statement has no value.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum EvalError {
    #[error("{0} is not defined")]
    Undefined(String),
    /// A function uses a name defined only after the function.
    #[error("{function} uses {name}, which is defined below {function}")]
    DefinedBelow { function: String, name: String },
    #[error("{0}")]
    Other(String),
}

fn other(message: impl Into<String>) -> EvalError {
    EvalError::Other(message.into())
}

/// `value`, if it can be shown in `form`: its unit one of the value's dimension.
fn shows(value: Value, form: &Form) -> Result<Value, EvalError> {
    if let Some(unit) = &form.unit {
        let scale = units::scale(unit).ok_or_else(|| other(format!("{unit} is no unit")))?;
        if scale.dim != value.dim {
            return Err(other(format!(
                "the value is in {}, which can't be shown in {unit}",
                unit_text(value.dim)
            )));
        }
    }
    Ok(value)
}

/// The definitions made so far, in order.
#[derive(Debug, Default)]
pub struct Scope {
    definitions: Vec<Definition>,
    /// Where each name is defined, in order.
    by_name: HashMap<String, Vec<usize>>,
}

#[derive(Debug)]
enum Definition {
    Value(Value),
    /// A variable whose value couldn't be computed.
    Failed,
    Function {
        params: Vec<String>,
        body: Expr,
    },
}

/// Where an expression is evaluated: the definitions before `before`, the parameters of
/// the function whose body it is, and that function's name.
#[derive(Clone, Copy)]
struct Context<'a> {
    before: usize,
    params: &'a [(&'a str, Value)],
    function: Option<&'a str>,
}

impl Scope {
    pub fn new() -> Scope {
        Scope::default()
    }

    /// Runs `statement` after the ones before: a definition is made (a variable's value
    /// computed), an evaluation gives its value, and so does a definition that shows it.
    /// A variable whose value fails is still defined, so that what uses it says so.
    pub fn run(&mut self, statement: &Statement) -> Result<Option<Value>, EvalError> {
        let top = Context {
            before: self.definitions.len(),
            params: &[],
            function: None,
        };
        match statement {
            Statement::Define {
                name,
                params,
                body,
                shown,
            } if params.is_empty() => {
                let value = self.eval(body, top);
                let definition = match value {
                    Ok(value) => Definition::Value(value),
                    Err(_) => Definition::Failed,
                };
                self.define(name, definition);
                let value = value?;
                match shown {
                    Some(form) => shows(value, form).map(Some),
                    None => Ok(None),
                }
            }
            Statement::Define {
                name, params, body, ..
            } => {
                let definition = Definition::Function {
                    params: params.clone(),
                    body: body.clone(),
                };
                self.define(name, definition);
                Ok(None)
            }
            Statement::Evaluate(expr, form) => {
                let value = self.eval(expr, top)?;
                shows(value, form).map(Some)
            }
            Statement::Expr(expr) => self.eval(expr, top).map(|_| None),
        }
    }

    fn define(&mut self, name: &str, definition: Definition) {
        let index = self.definitions.len();
        self.definitions.push(definition);
        self.by_name.entry(name.to_owned()).or_default().push(index);
    }

    /// The last definition of `name` before `before`, and its index.
    fn lookup(&self, name: &str, before: usize) -> Option<(usize, &Definition)> {
        let indices = self.by_name.get(name)?;
        let count = indices.partition_point(|&i| i < before);
        let index = *indices.get(count.checked_sub(1)?)?;
        Some((index, &self.definitions[index]))
    }

    /// Why `name` can't be found in `context`.
    fn missing(&self, name: &str, context: Context) -> EvalError {
        match context.function {
            Some(function) if self.by_name.contains_key(name) => EvalError::DefinedBelow {
                function: function.to_owned(),
                name: name.to_owned(),
            },
            _ => EvalError::Undefined(name.to_owned()),
        }
    }

    fn eval(&self, expr: &Expr, context: Context) -> Result<Value, EvalError> {
        match expr {
            Expr::Number(value) => Ok(Value::real(*value)),
            Expr::Imaginary(value) => Ok(Value::number(Complex64::new(0.0, *value))),
            // A value in parentheses takes the unit as a factor: `(5 m) s` is 5 m·s.
            Expr::Quantity(number, unit) => {
                let number = self.eval(number, context)?;
                let scale =
                    units::scale(unit).ok_or_else(|| other(format!("{unit} is no unit")))?;
                if scale.offset != 0.0 && !number.dim.is_none() {
                    return Err(other(format!(
                        "{unit} follows a number without a unit, not one in {}",
                        unit_text(number.dim)
                    )));
                }
                let dim = number
                    .dim
                    .times(scale.dim)
                    .ok_or_else(|| other("the unit's power is too large"))?;
                let value = Value {
                    number: (number.number + scale.offset) * scale.factor,
                    dim,
                };
                finite(value, || "the quantity".into())
            }
            Expr::Name(name) => self.variable(name, context),
            Expr::Neg(operand) => {
                let value = self.eval(operand, context)?;
                finite(
                    Value {
                        number: -value.number,
                        ..value
                    },
                    || "the result".into(),
                )
            }
            Expr::Binary(op, left, right) => {
                let left = self.eval(left, context)?;
                let right = self.eval(right, context)?;
                arithmetic(*op, left, right)
            }
            Expr::Call(name, args) => self.call(name, args, context),
            Expr::Piecewise { cases, otherwise } => {
                for case in cases {
                    if self.holds(&case.condition, context)? {
                        return self.eval(&case.value, context);
                    }
                }
                match otherwise {
                    Some(value) => self.eval(value, context),
                    None => Err(other(
                        "no case holds here; a last case with otherwise would cover the rest",
                    )),
                }
            }
        }
    }

    /// Whether `condition` holds.
    fn holds(&self, condition: &Condition, context: Context) -> Result<bool, EvalError> {
        match condition {
            Condition::Compare(first, rest) => {
                let mut left = self.eval(first, context)?;
                for (comparison, right) in rest {
                    let right = self.eval(right, context)?;
                    if !compare(*comparison, left, right)? {
                        return Ok(false);
                    }
                    left = right;
                }
                Ok(true)
            }
            Condition::Not(inner) => Ok(!self.holds(inner, context)?),
            Condition::And(left, right) => {
                Ok(self.holds(left, context)? && self.holds(right, context)?)
            }
            Condition::Or(left, right) => {
                Ok(self.holds(left, context)? || self.holds(right, context)?)
            }
        }
    }

    /// The value of the variable or constant `name`.
    fn variable(&self, name: &str, context: Context) -> Result<Value, EvalError> {
        if let Some((_, value)) = context.params.iter().find(|(p, _)| *p == name) {
            return Ok(*value);
        }
        match self.lookup(name, context.before) {
            Some((_, Definition::Value(value))) => Ok(*value),
            Some((_, Definition::Failed)) => {
                Err(other(format!("{name} has no value: its definition fails")))
            }
            Some((_, Definition::Function { .. })) => {
                Err(other(format!("{name} is a function: write {name}(…)")))
            }
            None => match builtins::constant(name) {
                Some(value) => Ok(value),
                None if builtins::function(name).is_some() => {
                    Err(other(format!("{name} is a function: write {name}(…)")))
                }
                None if matches!(name, "i" | "j") && !self.by_name.contains_key(name) => {
                    Err(other(format!(
                        "{name} is not defined (the imaginary unit follows a number: 1{name})"
                    )))
                }
                None => Err(self.missing(name, context)),
            },
        }
    }

    /// The value of the function `name` at `args`.
    fn call(&self, name: &str, args: &[Expr], context: Context) -> Result<Value, EvalError> {
        let not_function = || other(format!("{name} is not a function"));
        if context.params.iter().any(|(p, _)| *p == name) {
            return Err(not_function());
        }
        let values = |count: Arity| -> Result<Vec<Value>, EvalError> {
            if !count.allows(args.len()) {
                return Err(other(format!(
                    "{name} takes {}, not {}",
                    count.describe(),
                    args.len()
                )));
            }
            args.iter().map(|arg| self.eval(arg, context)).collect()
        };
        match self.lookup(name, context.before) {
            Some((index, Definition::Function { params, body })) => {
                let values = values(Arity::Exactly(params.len()))?;
                let bound: Vec<(&str, Value)> =
                    params.iter().map(String::as_str).zip(values).collect();
                let inner = Context {
                    before: index,
                    params: &bound,
                    function: Some(name),
                };
                self.eval(body, inner)
            }
            Some(_) => Err(not_function()),
            None => match builtins::function(name) {
                Some((arity, apply)) => {
                    let values = values(arity)?;
                    let value = apply(&values).map_err(EvalError::Other)?;
                    finite(value, || {
                        let args: Vec<String> = values.iter().map(|&v| format(v, None)).collect();
                        format!("{name}({})", args.join(", "))
                    })
                }
                None if builtins::constant(name).is_some() => Err(not_function()),
                None => Err(self.missing(name, context)),
            },
        }
    }
}

/// How far apart two values may be, relative to the larger, and still be equal: `0.1 + 0.2`
/// and `0.3` differ only by rounding.
const ROUNDING: f64 = 1e-12;

/// Whether `left` and `right`, of one dimension, compare as `comparison` says.
fn compare(comparison: Comparison, left: Value, right: Value) -> Result<bool, EvalError> {
    if left.dim != right.dim {
        return Err(other(format!(
            "{} and {} can't be compared",
            unit_text(left.dim),
            unit_text(right.dim)
        )));
    }
    let (a, b) = (left.number, right.number);
    // Halved, so that the difference of the largest numbers stays finite.
    let (half_a, half_b) = (a / 2.0, b / 2.0);
    let equal = (half_a - half_b).norm() <= ROUNDING * half_a.norm().max(half_b.norm());
    if comparison == Comparison::Equal {
        return Ok(equal);
    }
    if comparison == Comparison::NotEqual {
        return Ok(!equal);
    }
    if let Some(value) = [left, right].into_iter().find(|v| v.number.im != 0.0) {
        return Err(other(format!(
            "only real numbers are less or greater than others, not {}",
            format(value, None)
        )));
    }
    Ok(match comparison {
        Comparison::Equal | Comparison::LessEqual => equal || a.re < b.re,
        Comparison::GreaterEqual => equal || a.re > b.re,
        Comparison::Less => !equal && a.re < b.re,
        Comparison::NotEqual | Comparison::Greater => !equal && a.re > b.re,
    })
}

/// `left op right`, exactly real where both are real and the result is, in the units
/// `op` gives.
fn arithmetic(op: Op, left: Value, right: Value) -> Result<Value, EvalError> {
    let zero = Complex64::from(0.0);
    let (a, b) = (left.number, right.number);
    let too_large = || other("the unit's power is too large");
    let (number, dim) = match op {
        Op::Add | Op::Sub => {
            if left.dim != right.dim {
                let verb = if op == Op::Add { "added" } else { "subtracted" };
                return Err(other(format!(
                    "{} and {} can't be {verb}",
                    unit_text(left.dim),
                    unit_text(right.dim)
                )));
            }
            (if op == Op::Add { a + b } else { a - b }, left.dim)
        }
        Op::Mul => (a * b, left.dim.times(right.dim).ok_or_else(too_large)?),
        Op::Div if b == zero => return Err(other("division by zero")),
        Op::Div => {
            let number = if a.im == 0.0 && b.im == 0.0 {
                Complex64::from(a.re / b.re)
            } else {
                a / b
            };
            (number, left.dim.over(right.dim).ok_or_else(too_large)?)
        }
        Op::Polar => {
            if a.im != 0.0 {
                return Err(other(format!(
                    "the magnitude before ∠ is a real number, not {}",
                    format(left, None)
                )));
            }
            if !right.dim.is_none() {
                return Err(other(format!(
                    "an angle is in ° or rad, but this one is in {}",
                    unit_text(right.dim)
                )));
            }
            if b.im != 0.0 {
                return Err(other(format!(
                    "the angle after ∠ is a real number, not {}",
                    format(right, None)
                )));
            }
            (Complex64::from_polar(a.re, b.re), left.dim)
        }
        Op::Pow => {
            if !right.dim.is_none() {
                return Err(other(format!(
                    "an exponent has no unit, but this one is in {}",
                    unit_text(right.dim)
                )));
            }
            let dim = if left.dim.is_none() {
                left.dim
            } else if b.im != 0.0 {
                return Err(other(format!(
                    "{} can only be raised to a real power",
                    unit_text(left.dim)
                )));
            } else {
                left.dim.pow(b.re).ok_or_else(|| {
                    other(format!(
                        "{} to the power {} has no unit with whole powers",
                        unit_text(left.dim),
                        format(right, None)
                    ))
                })?
            };
            (power(a, b)?, dim)
        }
    };
    finite(Value { number, dim }, || "the result".into())
}

/// `base` raised to `exponent`: the real power where it is real, the principal complex one
/// elsewhere (`(-8)^(1/3)` is `1 + 1.73205i`).
fn power(base: Complex64, exponent: Complex64) -> Result<Complex64, EvalError> {
    let zero = Complex64::from(0.0);
    let real = exponent.im == 0.0;
    let whole = real && exponent.re.fract() == 0.0 && exponent.re.abs() <= f64::from(i32::MAX);
    if base == zero {
        return if exponent == zero {
            Ok(Complex64::from(1.0))
        } else if exponent.re > 0.0 {
            Ok(zero)
        } else {
            Err(other("division by zero"))
        };
    }
    Ok(if base.im == 0.0 && real && (base.re >= 0.0 || whole) {
        Complex64::from(base.re.powf(exponent.re))
    } else if whole {
        base.powi(exponent.re as i32)
    } else {
        base.powc(exponent)
    })
}

/// `value` with its imaginary part's sign of zero dropped (so `-0i` takes no other branch
/// than `0i`), unless it is too large or undefined: then why, about `what`.
fn finite(value: Value, what: impl FnOnce() -> String) -> Result<Value, EvalError> {
    let number = value.number;
    if number.re.is_nan() || number.im.is_nan() {
        return Err(other(format!("{} is undefined", what())));
    }
    if number.re.is_infinite() || number.im.is_infinite() {
        return Err(other(format!("{} is too large", what())));
    }
    Ok(Value {
        number: Complex64::new(number.re, number.im + 0.0),
        dim: value.dim,
    })
}

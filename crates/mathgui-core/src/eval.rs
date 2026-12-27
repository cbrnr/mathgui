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
//!
//! Matrices ([`crate::matrix`]) of one shape add, and `*` is the matrix product; `.*`, `./`,
//! `.^` and `f.(v)` go element by element, a number going with each of them.

use std::collections::HashMap;

use num_complex::Complex64;

use crate::ast::{Comparison, Condition, Expr, Form, Op, Statement, Unit};
use crate::builtins::{self, Arity, Function, unit_text};
use crate::matrix::Matrix;
use crate::units;
use crate::value::{Scalar, Value, format};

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
        match value.dim() {
            Some(dim) if dim == scale.dim => {}
            Some(dim) => {
                return Err(other(format!(
                    "the value is in {}, which can't be shown in {unit}",
                    unit_text(dim)
                )));
            }
            None => {
                return Err(other(format!(
                    "the elements have different units, so they can't be shown in {unit}"
                )));
            }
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
                let definition = match &value {
                    Ok(value) => Definition::Value(value.clone()),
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
            Expr::Number(value) => Ok(Scalar::real(*value).into()),
            Expr::Imaginary(value) => Ok(Scalar::number(Complex64::new(0.0, *value)).into()),
            Expr::Quantity(number, unit) => {
                let number = self.eval(number, context)?;
                each(number, |number| in_unit(number, unit))
            }
            Expr::Name(name) => self.variable(name, context),
            Expr::Neg(operand) => each(self.eval(operand, context)?, |value| {
                finite(
                    Scalar {
                        number: -value.number,
                        ..value
                    },
                    || "the result".into(),
                )
            }),
            Expr::Binary(op, left, right) => {
                let left = self.eval(left, context)?;
                let right = self.eval(right, context)?;
                combine(*op, left, right)
            }
            Expr::Call(name, args) => {
                let (callable, values) = self.call(name, args, context)?;
                self.apply(name, &callable, values)
            }
            Expr::CallEach(name, args) => {
                let (callable, values) = self.call(name, args, context)?;
                for_each(&format!("{name}.(…)"), &values, |elements| {
                    let values = elements.iter().map(|&e| e.into()).collect();
                    match self.apply(name, &callable, values)? {
                        Value::Scalar(scalar) => Ok(scalar),
                        value => Err(other(format!(
                            "{name}.(…) needs a number for each element, but {name} gives {}",
                            value.describe()
                        ))),
                    }
                })
            }
            Expr::Matrix(rows) => {
                let columns = rows.first().map_or(0, Vec::len);
                let elements = rows
                    .iter()
                    .flatten()
                    .map(|element| match self.eval(element, context)? {
                        Value::Scalar(scalar) => Ok(scalar),
                        value => Err(other(format!(
                            "an element of a matrix is a number, not {}",
                            value.describe()
                        ))),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Matrix::new(rows.len(), columns, elements).into_value())
            }
            Expr::Index(value, indexes) => {
                let value = self.eval(value, context)?;
                let indexes = indexes
                    .iter()
                    .map(|index| whole_index(&self.eval(index, context)?))
                    .collect::<Result<Vec<_>, _>>()?;
                element(&value, &indexes).map(Value::from)
            }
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
                let mut left = number(self.eval(first, context)?)?;
                for (comparison, right) in rest {
                    let right = number(self.eval(right, context)?)?;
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
            return Ok(value.clone());
        }
        match self.lookup(name, context.before) {
            Some((_, Definition::Value(value))) => Ok(value.clone()),
            Some((_, Definition::Failed)) => {
                Err(other(format!("{name} has no value: its definition fails")))
            }
            Some((_, Definition::Function { .. })) => {
                Err(other(format!("{name} is a function: write {name}(…)")))
            }
            None => match builtins::constant(name) {
                Some(value) => Ok(value.into()),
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

    /// The function `name` and its arguments' values, as many as it takes.
    fn call(
        &self,
        name: &str,
        args: &[Expr],
        context: Context,
    ) -> Result<(Callable<'_>, Vec<Value>), EvalError> {
        let not_function = || other(format!("{name} is not a function"));
        if context.params.iter().any(|(p, _)| *p == name) {
            return Err(not_function());
        }
        let callable = match self.lookup(name, context.before) {
            Some((index, Definition::Function { params, body })) => Callable::Defined {
                index,
                params,
                body,
            },
            Some(_) => return Err(not_function()),
            None => match builtins::function(name) {
                Some(function) => Callable::Builtin(function),
                None if builtins::constant(name).is_some() => return Err(not_function()),
                None => return Err(self.missing(name, context)),
            },
        };
        let arity = match &callable {
            Callable::Defined { params, .. } => Arity::Exactly(params.len()),
            Callable::Builtin(function) => function.arity(),
        };
        if !arity.allows(args.len()) {
            return Err(other(format!(
                "{name} takes {}, not {}",
                arity.describe(),
                args.len()
            )));
        }
        let values = args
            .iter()
            .map(|arg| self.eval(arg, context))
            .collect::<Result<_, _>>()?;
        Ok((callable, values))
    }

    /// What the function `name` gives for `values`.
    fn apply(
        &self,
        name: &str,
        callable: &Callable,
        values: Vec<Value>,
    ) -> Result<Value, EvalError> {
        let value = match *callable {
            Callable::Defined {
                index,
                params,
                body,
            } => {
                let bound: Vec<(&str, Value)> =
                    params.iter().map(String::as_str).zip(values).collect();
                let inner = Context {
                    before: index,
                    params: &bound,
                    function: Some(name),
                };
                return self.eval(body, inner);
            }
            Callable::Builtin(Function::Whole(_, apply)) => {
                apply(&values).map_err(EvalError::Other)?
            }
            Callable::Builtin(Function::Numbers(_, apply)) => {
                let numbers = values
                    .iter()
                    .map(|value| match value {
                        Value::Scalar(scalar) => Ok(*scalar),
                        Value::Matrix(_) => Err(other(format!(
                            "{name} takes a number, not {}; {name}.(…) takes each element",
                            value.describe()
                        ))),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                apply(&numbers).map_err(EvalError::Other)?.into()
            }
        };
        each(value, |value| {
            finite(value, || {
                let args: Vec<String> = values.iter().map(|v| format(v, None)).collect();
                format!("{name}({})", args.join(", "))
            })
        })
    }
}

/// A function to call: a defined one, by its place among the definitions, or a predefined one.
enum Callable<'a> {
    Defined {
        index: usize,
        params: &'a [String],
        body: &'a Expr,
    },
    Builtin(Function),
}

/// What `f` gives for a number, or for each element of a matrix.
fn each(
    value: Value,
    f: impl FnMut(Scalar) -> Result<Scalar, EvalError>,
) -> Result<Value, EvalError> {
    let mut f = f;
    match value {
        Value::Scalar(scalar) => f(scalar).map(Value::from),
        Value::Matrix(matrix) => matrix.map(f).map(Value::Matrix),
    }
}

/// What `f` gives for the elements at each place of `values`, which `what` takes: matrices
/// of one shape, and numbers, which go with each element.
fn for_each(
    what: &str,
    values: &[Value],
    mut f: impl FnMut(&[Scalar]) -> Result<Scalar, EvalError>,
) -> Result<Value, EvalError> {
    let mut shape: Option<&Matrix> = None;
    for value in values {
        let Value::Matrix(matrix) = value else {
            continue;
        };
        match shape {
            Some(shape) if !shape.same_shape(matrix) => {
                return Err(other(format!(
                    "{what} needs vectors or matrices of one shape, not {} and {}",
                    shape.describe(),
                    matrix.describe()
                )));
            }
            _ => shape = Some(matrix),
        }
    }
    let (rows, columns) = shape.map_or((1, 1), |m| (m.rows(), m.columns()));
    let mut at = Vec::with_capacity(values.len());
    let elements = (0..rows * columns)
        .map(|i| {
            at.clear();
            at.extend(values.iter().map(|value| match value {
                Value::Scalar(scalar) => *scalar,
                Value::Matrix(matrix) => matrix.elements()[i],
            }));
            f(&at)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Matrix::new(rows, columns, elements).into_value())
}

/// `number` in `unit`; one with a unit takes this one as a factor: `(5 m) s` is 5 m·s.
fn in_unit(number: Scalar, unit: &Unit) -> Result<Scalar, EvalError> {
    let scale = units::scale(unit).ok_or_else(|| other(format!("{unit} is no unit")))?;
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
    let value = Scalar {
        number: (number.number + scale.offset) * scale.factor,
        dim,
    };
    finite(value, || "the quantity".into())
}

/// `value`, which a comparison needs to be a number.
fn number(value: Value) -> Result<Scalar, EvalError> {
    match value {
        Value::Scalar(scalar) => Ok(scalar),
        value => Err(other(format!(
            "only numbers can be compared, not {}",
            value.describe()
        ))),
    }
}

/// `index` as a whole number from 1, up to rounding.
fn whole_index(index: &Value) -> Result<usize, EvalError> {
    if let Value::Scalar(Scalar { number, dim }) = index
        && dim.is_none()
        && number.im == 0.0
        && number.re.round() >= 1.0
        && (number.re - number.re.round()).abs() <= ROUNDING * number.re
    {
        return Ok(number.re.round() as usize);
    }
    Err(other(format!(
        "an index is a whole number from 1, not {}",
        format(index, None)
    )))
}

/// The element of `value` at `indexes`: its number in a vector, or its row and column.
fn element(value: &Value, indexes: &[usize]) -> Result<Scalar, EvalError> {
    let (rows, columns) = match value {
        Value::Scalar(_) => (1, 1),
        Value::Matrix(matrix) => (matrix.rows(), matrix.columns()),
    };
    let at = match *indexes {
        [row, column] if row <= rows && column <= columns => (row - 1) * columns + column - 1,
        [index] if rows > 1 && columns > 1 => {
            return Err(other(format!(
                "{} needs a row and a column, such as [{index}, 1]",
                value.describe()
            )));
        }
        [index] if index <= rows * columns => index - 1,
        _ => {
            let written: Vec<String> = indexes.iter().map(usize::to_string).collect();
            return Err(other(format!(
                "{} has no element [{}]",
                value.describe(),
                written.join(", ")
            )));
        }
    };
    Ok(value.elements()[at])
}

/// `left op right`: of numbers, matrices, or a number and each element of a matrix.
fn combine(op: Op, left: Value, right: Value) -> Result<Value, EvalError> {
    let elementwise = |op: Op, sign: &str| {
        for_each(sign, &[left.clone(), right.clone()], |e| {
            arithmetic(op, e[0], e[1])
        })
    };
    match (op, &left, &right) {
        (Op::EachMul, ..) => elementwise(Op::Mul, ".*"),
        (Op::EachDiv, ..) => elementwise(Op::Div, "./"),
        (Op::EachPow, ..) => elementwise(Op::Pow, ".^"),
        (_, Value::Scalar(a), Value::Scalar(b)) => arithmetic(op, *a, *b).map(Value::from),
        (Op::Add | Op::Sub, Value::Matrix(a), Value::Matrix(b)) if a.same_shape(b) => {
            a.plus(op, b).map(Value::Matrix).map_err(EvalError::Other)
        }
        (Op::Add | Op::Sub, ..) => {
            let verb = if op == Op::Add { "added" } else { "subtracted" };
            Err(other(format!(
                "{} and {} can't be {verb}",
                left.describe(),
                right.describe()
            )))
        }
        (Op::Mul, Value::Matrix(a), Value::Matrix(b)) => {
            if a.columns() == b.rows() {
                let product = a.times(b).map_err(EvalError::Other)?;
                return Ok(product.into_value());
            }
            let hint = if a.is_vector() && a.same_shape(b) {
                ": write dot(…), cross(…), or .* for each element"
            } else if b.is_vector() && a.columns() == b.columns() {
                "; a column is written with ; as in [1; 2]"
            } else {
                ": the left one needs as many columns as the right one has rows"
            };
            Err(other(format!(
                "{} times {} has no meaning{hint}",
                a.describe(),
                b.describe()
            )))
        }
        (Op::Mul, ..) | (Op::Div, Value::Matrix(_), Value::Scalar(_)) => elementwise(op, "*"),
        (Op::Div, ..) => Err(other(format!(
            "{} can't be divided by {}: write ./ for each element, or A^-1*b with an inverse",
            left.describe(),
            right.describe()
        ))),
        (Op::Pow, Value::Matrix(a), Value::Scalar(n)) => {
            let exponent = n.number.re;
            let whole = n.dim.is_none()
                && n.number.im == 0.0
                && exponent.fract() == 0.0
                && exponent.abs() <= f64::from(i32::MAX);
            if a.rows() != a.columns() || !whole {
                return Err(other(format!(
                    "only a square matrix has powers, and only whole ones, not {} to the power \
                     {}: write .^ for each element",
                    a.describe(),
                    format(&right, None)
                )));
            }
            let power = a.power(exponent as i32).map_err(EvalError::Other)?;
            each(Value::Matrix(power), |e| finite(e, || "the result".into()))
        }
        (Op::Pow, ..) => Err(other(format!(
            "an exponent is a number, not {}: write .^ for each element",
            right.describe()
        ))),
        (Op::Polar, ..) => Err(other("∠ goes between two numbers")),
    }
}

/// How far apart two values may be, relative to the larger, and still be equal: `0.1 + 0.2`
/// and `0.3` differ only by rounding.
const ROUNDING: f64 = 1e-12;

/// Whether `left` and `right`, of one dimension, compare as `comparison` says.
fn compare(comparison: Comparison, left: Scalar, right: Scalar) -> Result<bool, EvalError> {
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
            format(&value.into(), None)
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
pub(crate) fn arithmetic(op: Op, left: Scalar, right: Scalar) -> Result<Scalar, EvalError> {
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
        Op::Mul | Op::EachMul => (a * b, left.dim.times(right.dim).ok_or_else(too_large)?),
        Op::Div | Op::EachDiv if b == zero => return Err(other("division by zero")),
        Op::Div | Op::EachDiv => {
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
                    format(&left.into(), None)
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
                    format(&right.into(), None)
                )));
            }
            (Complex64::from_polar(a.re, b.re), left.dim)
        }
        Op::Pow | Op::EachPow => {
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
                        format(&right.into(), None)
                    ))
                })?
            };
            (power(a, b)?, dim)
        }
    };
    finite(Scalar { number, dim }, || "the result".into())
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
fn finite(value: Scalar, what: impl FnOnce() -> String) -> Result<Scalar, EvalError> {
    let number = value.number;
    if number.re.is_nan() || number.im.is_nan() {
        return Err(other(format!("{} is undefined", what())));
    }
    if number.re.is_infinite() || number.im.is_infinite() {
        return Err(other(format!("{} is too large", what())));
    }
    Ok(Scalar {
        number: Complex64::new(number.re, number.im + 0.0),
        dim: value.dim,
    })
}

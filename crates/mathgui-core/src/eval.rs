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
//! Matrices ([`crate::matrix`]) of one shape add, and `*` is the matrix product; `.+`, `.-`,
//! `.*`, `./`, `.^`, and `f.(v)` go element by element, a number going with each of them.
//!
//! An evaluation can be canceled from another thread ([`Scope::until`]): what repeats itself
//! looks out for that.

mod check;
mod continuous;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use num_complex::Complex64;

use crate::ast::{Big, Comparison, Condition, Expr, Form, Index, Loop, Op, Statement, Unit};
use crate::builtins::{self, Arity, Function, unit_text};
use crate::matrix::{self, Matrix};
use crate::units;
use crate::value::{Scalar, Value, format};

pub(crate) use continuous::{Shared, real};

/// Why a statement has no value, and where in its text.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{reason}")]
pub struct EvalError {
    pub reason: Reason,
    /// The bytes of the text to mark, where the statement was read with its places.
    pub place: Option<Range<usize>>,
}

impl EvalError {
    /// The error at `place`, unless it has one already, further inside.
    fn at(mut self, place: &Range<usize>) -> EvalError {
        self.place.get_or_insert_with(|| place.clone());
        self
    }

    /// The error at `expr`, whose value it is about, unless it has a place already.
    fn about(self, expr: &Expr) -> EvalError {
        match expr {
            Expr::Placed(place, _) => self.at(place),
            _ => self,
        }
    }
}

impl From<Reason> for EvalError {
    fn from(reason: Reason) -> EvalError {
        EvalError {
            reason,
            place: None,
        }
    }
}

/// Why a statement has no value.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Reason {
    #[error("{0} is not defined")]
    Undefined(String),
    /// A function uses a name defined only after the function.
    #[error("{function} uses {name}, which is defined below {function}")]
    DefinedBelow { function: String, name: String },
    /// A function calls itself, which it can't: it isn't defined above its own definition.
    #[error("{0} can't use itself: a function sees only what is defined above it")]
    UsesItself(String),
    /// The evaluation was canceled ([`Scope::until`]).
    #[error("the evaluation was canceled")]
    Canceled,
    #[error("{0}")]
    Other(String),
}

fn other(message: impl Into<String>) -> EvalError {
    Reason::Other(message.into()).into()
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
    /// Whether to stop.
    canceled: Arc<AtomicBool>,
}

#[derive(Clone, Debug)]
pub(crate) enum Definition {
    Value(Value),
    /// A variable whose value couldn't be computed.
    Failed,
    Function {
        params: Vec<String>,
        body: Expr,
    },
}

/// Where an expression is evaluated: the definitions before `before`, the parameters of
/// the function whose body it is and the names of the loops around it, the innermost last,
/// and that function's name.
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

    /// A scope whose evaluations fail with [`Reason::Canceled`] once `canceled` is set.
    pub fn until(canceled: Arc<AtomicBool>) -> Scope {
        Scope {
            canceled,
            ..Scope::default()
        }
    }

    /// Whether to go on.
    fn check(&self) -> Result<(), EvalError> {
        if self.canceled.load(Ordering::Relaxed) {
            return Err(Reason::Canceled.into());
        }
        Ok(())
    }

    /// Which definition `name` stands for after the statements run so far, by its place among
    /// them; none if it has none.
    pub(crate) fn place(&self, name: &str) -> Option<usize> {
        self.by_name.get(name)?.last().copied()
    }

    /// The definition that `name` stands for after the statements run so far.
    pub(crate) fn definition(&self, name: &str) -> Option<&Definition> {
        self.definitions.get(self.place(name)?)
    }

    /// Runs `statement` after the ones before: a definition is made (a variable's value
    /// computed), an evaluation gives its value, and so does a definition that shows it.
    /// A variable whose value fails is still defined, so that what uses it says so; so is a
    /// function whose body has a name that can't be found, or isn't what it is used as.
    pub fn run(&mut self, statement: &Statement) -> Result<Option<Value>, EvalError> {
        self.run_placed(statement, None)
    }

    /// Runs `statement` as [`Scope::run`] does; what it is shown in is at `form_place`.
    pub(crate) fn run_placed(
        &mut self,
        statement: &Statement,
        form_place: Option<&Range<usize>>,
    ) -> Result<Option<Value>, EvalError> {
        let shows = |value, form: &Form| {
            shows(value, form).map_err(|error| match form_place {
                Some(place) => error.at(place),
                None => error,
            })
        };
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
                    // What fails only for some values is marked where it is called.
                    body: body.clone().without_places(),
                };
                let checked = self.check_function(name, params, body);
                self.define(name, definition);
                checked.map(|()| None)
            }
            Statement::Evaluate(expr, form) => {
                let value = self.eval(expr, top)?;
                shows(value, form).map(Some)
            }
            Statement::Expr(expr) => self.eval(expr, top).map(|_| None),
        }
    }

    /// What `expr` gives after the statements run so far, with a value for each of `names`.
    pub(crate) fn value(&self, expr: &Expr, names: &[(&str, Value)]) -> Result<Value, EvalError> {
        self.eval(expr, self.now(names))
    }

    /// The vector, or the number, that `each` goes through after the statements run so far.
    pub(crate) fn values(&self, each: &Loop) -> Result<Value, EvalError> {
        self.loop_values(each, self.now(&[]))
    }

    /// Where an expression after the statements run so far is, with a value for each of `names`.
    fn now<'a>(&self, names: &'a [(&'a str, Value)]) -> Context<'a> {
        Context {
            before: self.definitions.len(),
            params: names,
            function: None,
        }
    }

    /// Defines `name`, as running its statement does.
    pub(crate) fn define(&mut self, name: &str, definition: Definition) {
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
        let reason = match context.function {
            Some(function) if function == name => Reason::UsesItself(name.to_owned()),
            Some(function) if self.by_name.contains_key(name) => Reason::DefinedBelow {
                function: function.to_owned(),
                name: name.to_owned(),
            },
            _ => Reason::Undefined(name.to_owned()),
        };
        reason.into()
    }

    fn eval(&self, expr: &Expr, context: Context) -> Result<Value, EvalError> {
        match expr {
            Expr::Placed(place, inner) => {
                self.eval(inner, context).map_err(|error| error.at(place))
            }
            Expr::Number(value) => Ok(Scalar::real(*value).into()),
            Expr::Imaginary(value) => Ok(Scalar::number(Complex64::new(0.0, *value)).into()),
            Expr::Quantity(number, unit) => {
                let number = self.eval(number, context)?;
                each(number, |number| in_unit(number, unit))
            }
            Expr::Name(name) => self.variable(name, context),
            Expr::Factorial(operand) => factorial(&self.eval(operand, context)?),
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
                let mut count = 0;
                let blocks = rows
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|element| {
                                let block = self.eval(element, context)?.into_matrix();
                                count += block.elements().len();
                                if count > MAX_ELEMENTS {
                                    return Err(too_many().about(element));
                                }
                                Ok(block)
                            })
                            .collect()
                    })
                    .collect::<Result<Vec<Vec<_>>, _>>()?;
                Matrix::joined(&blocks)
                    .map(Matrix::into_value)
                    .map_err(|((i, j), message)| other(message).about(&rows[i][j]))
            }
            Expr::Index(value, indexes) => {
                let value = self.eval(value, context)?;
                let indexes = indexes
                    .iter()
                    .enumerate()
                    .map(|(i, index)| match index {
                        Index::At(index) => whole_indexes(&self.eval(index, context)?)
                            .map_err(|error| error.about(index)),
                        Index::All => Ok((1..=length(&value, i, indexes.len())).collect()),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                elements(&value, &indexes)
            }
            Expr::Big(big, term, each) => self.big(*big, term, each, context),
            Expr::Over(over, of, span) => self.over(*over, of, span, context),
            Expr::Derivative(of, by) => self.derivative(of, by, context),
            Expr::Loops(element, loops) => self.loops(element, loops, context),
            Expr::Range(from, to, step) => {
                let end = |end: &Expr| match self.eval(end, context)? {
                    Value::Scalar(scalar) => Ok(scalar),
                    value => Err(other(format!(
                        "a range goes from one number to another, not {}",
                        value.describe()
                    ))
                    .about(end)),
                };
                let step = step.as_deref().map(end).transpose()?;
                range(end(from)?, end(to)?, step)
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

    /// What `element` gives for each value of its `loops`: a column, or for two a matrix, the
    /// first going down and the second across.
    fn loops(&self, element: &Expr, loops: &[Loop], context: Context) -> Result<Value, EvalError> {
        let values = loops
            .iter()
            .map(|each| self.loop_values(each, context))
            .collect::<Result<Vec<_>, _>>()?;
        let one = Value::from(Scalar::real(0.0));
        let rows = values.first().unwrap_or(&one).elements();
        let columns = values.get(1).map(Value::elements);
        let width = columns.map_or(1, <[Scalar]>::len);
        if rows.len().saturating_mul(width) > MAX_ELEMENTS {
            return Err(too_many());
        }
        let mut params = context.params.to_vec();
        let outer = params.len();
        params.extend(loops.iter().map(|each| (each.name.as_str(), one.clone())));
        let mut elements = Vec::with_capacity(rows.len() * width);
        for row in rows {
            params[outer].1 = (*row).into();
            self.check()?;
            for column in 0..width {
                if let Some(columns) = columns {
                    params[outer + 1].1 = columns[column].into();
                }
                let inner = Context {
                    params: &params,
                    ..context
                };
                match self.eval(element, inner)? {
                    Value::Scalar(scalar) => elements.push(scalar),
                    value => {
                        return Err(other(format!(
                            "for makes an element of each value, a number, not {}",
                            value.describe()
                        ))
                        .about(element));
                    }
                }
            }
        }
        Ok(Matrix::new(rows.len(), width, elements).into_value())
    }

    /// The vector, or the number, that `each` goes through.
    fn loop_values(&self, each: &Loop, context: Context) -> Result<Value, EvalError> {
        let value = self.eval(&each.values, context)?;
        if matches!(&value, Value::Matrix(m) if !m.is_vector()) {
            return Err(other(format!(
                "{} goes through a vector, not {}",
                each.name,
                value.describe()
            ))
            .about(&each.values));
        }
        Ok(value)
    }

    /// What `term` gives for each value of the loop `each`, added up or multiplied from the
    /// first to the last.
    fn big(
        &self,
        big: Big,
        term: &Expr,
        each: &Loop,
        context: Context,
    ) -> Result<Value, EvalError> {
        let values = self.loop_values(each, context)?;
        let mut params = context.params.to_vec();
        let at = params.len();
        params.push((each.name.as_str(), values.clone()));
        let mut joined: Option<Value> = None;
        for &value in values.elements() {
            self.check()?;
            params[at].1 = value.into();
            let inner = Context {
                params: &params,
                ..context
            };
            let next = self.eval(term, inner)?;
            joined = Some(match joined {
                Some(joined) => join(big, joined, next)?,
                None => next,
            });
        }
        joined.ok_or_else(|| other("there is nothing to go through"))
    }

    /// Whether `condition` holds.
    fn holds(&self, condition: &Condition, context: Context) -> Result<bool, EvalError> {
        match condition {
            Condition::Compare(first, rest) => {
                let value = |expr: &Expr| {
                    number(self.eval(expr, context)?).map_err(|error| error.about(expr))
                };
                let mut left = value(first)?;
                for (comparison, expr) in rest {
                    let right = value(expr)?;
                    if !compare(*comparison, left, right).map_err(|error| error.about(expr))? {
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
        if let Some((_, value)) = context.params.iter().rev().find(|(p, _)| *p == name) {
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
                None if builtins::is_function(name) => {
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
        let callable = self.callable(name, args.len(), context)?;
        let values = args
            .iter()
            .map(|arg| self.eval(arg, context))
            .collect::<Result<_, _>>()?;
        Ok((callable, values))
    }

    /// The function `name`, if it takes `count` arguments.
    fn callable(
        &self,
        name: &str,
        count: usize,
        context: Context,
    ) -> Result<Callable<'_>, EvalError> {
        // A number before parentheses is often meant as a factor.
        let not_function = || match count {
            1 => other(format!(
                "{name} is not a function: write {name}*(…) to multiply"
            )),
            _ => other(format!("{name} is not a function")),
        };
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
        if !arity.allows(count) {
            return Err(other(format!(
                "{name} takes {}, not {}",
                arity.describe(),
                count
            )));
        }
        Ok(callable)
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
                self.check()?;
                let bound: Vec<(&str, Value)> =
                    params.iter().map(String::as_str).zip(values).collect();
                let inner = Context {
                    before: index,
                    params: &bound,
                    function: Some(name),
                };
                return self.eval(body, inner);
            }
            Callable::Builtin(Function::Whole(_, apply)) => apply(&values).map_err(other)?,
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
                apply(&numbers).map_err(other)?.into()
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

/// The whole numbers from 1, up to rounding, that `index` holds: one, or those of a vector.
fn whole_indexes(index: &Value) -> Result<Vec<usize>, EvalError> {
    if matches!(index, Value::Matrix(m) if !m.is_vector()) {
        return Err(other(format!(
            "an index is a number or a vector, not {}",
            index.describe()
        )));
    }
    let whole = |&index: &Scalar| {
        let Scalar { number, dim } = index;
        let nearest = number.re.round();
        let is_whole = dim.is_none()
            && number.im == 0.0
            && nearest >= 1.0
            && (number.re - nearest).abs() <= ROUNDING * nearest;
        if is_whole {
            return Ok(nearest as usize);
        }
        Err(other(format!(
            "an index is a whole number from 1, not {}",
            format(&index.into(), None)
        )))
    };
    index.elements().iter().map(whole).collect()
}

/// The largest number whose factorial isn't too large.
const MAX_FACTORIAL: f64 = 170.0;

/// The factorial of `value`, a whole number but for rounding.
fn factorial(value: &Value) -> Result<Value, EvalError> {
    let Value::Scalar(of) = value else {
        return Err(other(format!(
            "! takes a number, not {}: write [n! for n in v]",
            value.describe()
        )));
    };
    let nearest = of.number.re.round();
    let whole = of.dim.is_none()
        && of.number.im == 0.0
        && (0.0..=MAX_FACTORIAL).contains(&nearest)
        && (of.number.re - nearest).abs() <= ROUNDING * nearest;
    if !whole {
        return Err(other(format!(
            "! takes a whole number from 0 to {MAX_FACTORIAL}, not {}",
            format(value, None)
        )));
    }
    let product = (1..=nearest as u32).map(f64::from).product();
    Ok(Scalar::real(product).into())
}

/// How many elements the `i`th of `count` indexes of `value` counts: its rows, its columns, or
/// a vector's elements.
fn length(value: &Value, i: usize, count: usize) -> usize {
    let (rows, columns) = match value {
        Value::Scalar(_) => (1, 1),
        Value::Matrix(matrix) => (matrix.rows(), matrix.columns()),
    };
    match (count, i) {
        (1, _) => rows.max(columns),
        (_, 0) => rows,
        _ => columns,
    }
}

/// The elements of `value` at `indexes`: their numbers in a vector, or their rows and
/// columns.
fn elements(value: &Value, indexes: &[Vec<usize>]) -> Result<Value, EvalError> {
    let matrix = value.clone().into_matrix();
    let first = [1];
    let (rows, columns): (&[usize], &[usize]) = match indexes {
        [rows, columns] => (rows, columns),
        [index] if matrix.rows() == 1 => (&first, index),
        [index] if matrix.columns() == 1 => (index, &first),
        _ => {
            return Err(other(format!(
                "{} needs a row and a column, such as [1, 2]",
                value.describe()
            )));
        }
    };
    let row = rows.iter().find(|&&row| row > matrix.rows());
    let column = columns.iter().find(|&&column| column > matrix.columns());
    if row.is_some() || column.is_some() {
        let row = row.unwrap_or(&rows[0]);
        let column = column.unwrap_or(&columns[0]);
        let place = match indexes.len() {
            1 => row.max(column).to_string(),
            _ => format!("{row}, {column}"),
        };
        return Err(other(format!(
            "{} has no element [{place}]",
            value.describe()
        )));
    }
    let from_0 = |places: &[usize]| places.iter().map(|i| i - 1).collect::<Vec<_>>();
    Ok(matrix.part(&from_0(rows), &from_0(columns)).into_value())
}

/// `left` and `right` added or multiplied, as a sum's terms or a product's factors: a plain 0
/// adds to a value of any unit, as it fits any in a matrix.
fn join(big: Big, left: Value, right: Value) -> Result<Value, EvalError> {
    let zero = |value: &Value| matches!(value, Value::Scalar(s) if s.is_plain_zero());
    match (big, &left, &right) {
        (Big::Sum, _, Value::Scalar(_)) if zero(&left) => Ok(right),
        (Big::Sum, Value::Scalar(_), _) if zero(&right) => Ok(left),
        _ => combine(big.op(), left, right),
    }
}

/// The elements of `value` added up or multiplied, as `sum(v)` and `product(v)` do.
pub(crate) fn join_elements(big: Big, value: &Value) -> Result<Value, EvalError> {
    let mut elements = value.elements().iter().map(|&e| Value::from(e));
    let first = elements
        .next()
        .ok_or_else(|| other("there is no element"))?;
    elements.try_fold(first, |joined, next| join(big, joined, next))
}

/// `left op right`: of numbers, matrices, or a number and each element of a matrix.
fn combine(op: Op, left: Value, right: Value) -> Result<Value, EvalError> {
    let elementwise = |op: Op, sign: &str| {
        for_each(sign, &[left.clone(), right.clone()], |e| {
            arithmetic(op, e[0], e[1])
        })
    };
    match (op, &left, &right) {
        (Op::EachAdd | Op::EachSub, Value::Scalar(a), Value::Scalar(b)) => {
            arithmetic(op, *a, *b).map(Value::from)
        }
        (Op::EachAdd | Op::EachSub, ..) => {
            let sign = if op == Op::EachAdd { ".+" } else { ".-" };
            // A plain 0 fits any unit, as where matrices add.
            for_each(sign, &[left.clone(), right.clone()], |e| {
                matrix::add(op, e[0], e[1]).map_err(other)
            })
        }
        (Op::EachMul, ..) => elementwise(Op::Mul, ".*"),
        (Op::EachDiv, ..) => elementwise(Op::Div, "./"),
        (Op::EachPow, ..) => elementwise(Op::Pow, ".^"),
        (_, Value::Scalar(a), Value::Scalar(b)) => arithmetic(op, *a, *b).map(Value::from),
        (Op::Add | Op::Sub, Value::Matrix(a), Value::Matrix(b)) if a.same_shape(b) => {
            a.plus(op, b).map(Value::Matrix).map_err(other)
        }
        (Op::Add | Op::Sub, ..) => {
            let (verb, sign) = match op {
                Op::Add => ("added", ".+"),
                _ => ("subtracted", ".-"),
            };
            let number = |value: &Value| matches!(value, Value::Scalar(_));
            let hint = if number(&left) || number(&right) {
                format!(": write {sign} for each element")
            } else {
                String::new()
            };
            Err(other(format!(
                "{} and {} can't be {verb}{hint}",
                left.describe(),
                right.describe()
            )))
        }
        (Op::Mul, Value::Matrix(a), Value::Matrix(b)) => {
            if a.columns() == b.rows() {
                let product = a.times(b).map_err(other)?;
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
            let power = a.power(exponent as i32).map_err(other)?;
            each(Value::Matrix(power), |e| finite(e, || "the result".into()))
        }
        (Op::Pow, ..) => Err(other(format!(
            "an exponent is a number, not {}: write .^ for each element",
            right.describe()
        ))),
        (Op::Polar, ..) => Err(other("∠ goes between two numbers")),
    }
}

/// How many elements a range or loops may make, so that a slip such as a tiny step fails at
/// once.
const MAX_ELEMENTS: usize = 1_000_000;

fn too_many() -> EvalError {
    other("that would be more than a million elements")
}

/// The numbers from `from` to `to`, `step` apart (1 without one), in a column. The last is
/// `to` where the steps reach it but for rounding.
fn range(from: Scalar, to: Scalar, step: Option<Scalar>) -> Result<Value, EvalError> {
    // A plain 0 fits the other end's unit: `0..10 m`.
    let dim = if from.is_plain_zero() {
        to.dim
    } else {
        from.dim
    };
    let fits = |end: Scalar| end.dim == dim || end.is_plain_zero();
    let step = match step {
        Some(step) => step,
        None if dim.is_none() => Scalar::real(1.0),
        None => {
            return Err(other(
                "a range with a unit needs a step, such as 0..1 m step 10 cm",
            ));
        }
    };
    if let Some(end) = [from, to].into_iter().find(|&end| !fits(end)) {
        return Err(other(format!(
            "a range can't go from {} to {}",
            unit_text(if fits(from) { dim } else { from.dim }),
            unit_text(end.dim)
        )));
    }
    if step.dim != dim {
        return Err(other(format!(
            "the step is in {}, but the range in {}",
            unit_text(step.dim),
            unit_text(dim)
        )));
    }
    if [from, to, step].iter().any(|v| v.number.im != 0.0) {
        return Err(other("a range goes through real numbers"));
    }
    let (first, last, by) = (from.number.re, to.number.re, step.number.re);
    if by == 0.0 {
        return Err(other("the step of a range can't be 0"));
    }
    let steps = (last - first) / by;
    if steps < 0.0 {
        return Err(other(if by > 0.0 {
            "the range is empty: it ends before it begins; to count down, give a step below 0"
        } else {
            "the range is empty: its step leads away from its end"
        }));
    }
    let whole = steps.round();
    let reached = (steps - whole).abs() <= 1e-9 * whole.max(1.0);
    let count = if reached { whole } else { steps.floor() };
    if count >= MAX_ELEMENTS as f64 {
        return Err(too_many());
    }
    let count = count as usize;
    let elements = (0..=count).map(|i| Scalar {
        number: Complex64::from(if reached && i == count && i > 0 {
            last
        } else {
            first + i as f64 * by
        }),
        dim,
    });
    Ok(Matrix::new(count + 1, 1, elements.collect()).into_value())
}

/// How far apart two values may be, relative to the larger, and still be equal: `0.1 + 0.2`
/// and `0.3` differ only by rounding.
pub(crate) const ROUNDING: f64 = 1e-12;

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
        Op::Add | Op::Sub | Op::EachAdd | Op::EachSub => {
            let adds = matches!(op, Op::Add | Op::EachAdd);
            if left.dim != right.dim {
                let verb = if adds { "added" } else { "subtracted" };
                return Err(other(format!(
                    "{} and {} can't be {verb}",
                    unit_text(left.dim),
                    unit_text(right.dim)
                )));
            }
            (if adds { a + b } else { a - b }, left.dim)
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

//! Integrals, roots and derivatives of expressions: their units, and what is said where there
//! is none. The numbers come from [`crate::numerics`].

use num_complex::Complex64;

use super::{Context, EvalError, ROUNDING, Reason, Scope, other};
use crate::ast::{Expr, Over, Span, Variable};
use crate::builtins::{self, unit_text};
use crate::numerics;
use crate::units::Dim;
use crate::value::{Scalar, Value, format};

/// The dimension that several values share; none yet while they are plain zeros.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Shared(pub Option<Dim>);

impl Shared {
    /// Whether `value` has it too, or gives it.
    pub fn takes(&mut self, value: Scalar) -> Result<(), EvalError> {
        if value.is_plain_zero() {
            return Ok(());
        }
        match self.0 {
            Some(dim) if dim != value.dim => Err(other(format!(
                "its values are in {} here and in {} there",
                unit_text(dim),
                unit_text(value.dim)
            ))),
            _ => {
                self.0 = Some(value.dim);
                Ok(())
            }
        }
    }
}

/// The number of `value` if it is real but for rounding.
pub(crate) fn real(value: Scalar) -> Option<f64> {
    let number = value.number;
    (number.im.abs() <= ROUNDING * number.norm()).then_some(number.re)
}

fn quantity(number: impl Into<Complex64>, dim: Dim) -> Scalar {
    Scalar {
        number: number.into(),
        dim,
    }
}

fn shown(number: f64, dim: Dim) -> String {
    format(&quantity(number, dim).into(), None)
}

fn too_large() -> EvalError {
    other("the unit's power is too large")
}

impl Scope {
    /// The ends of a continuous range after the statements run so far, and their dimension.
    pub(crate) fn ends(&self, from: &Expr, to: &Expr) -> Result<(f64, f64, Dim), EvalError> {
        self.ends_in(from, to, self.now(&[]))
    }

    fn ends_in(
        &self,
        from: &Expr,
        to: &Expr,
        context: Context,
    ) -> Result<(f64, f64, Dim), EvalError> {
        let end = |end: &Expr| {
            let scalar = match self.eval(end, context)? {
                Value::Scalar(scalar) => scalar,
                value => {
                    return Err(other(format!(
                        "a range goes from one number to another, not {}",
                        value.describe()
                    )));
                }
            };
            match real(scalar) {
                Some(number) => Ok((number, scalar)),
                None => Err(other("a range goes through real numbers")),
            }
        };
        let ((from, first), (to, last)) = (end(from)?, end(to)?);
        let mut dim = Shared::default();
        if dim.takes(first).and(dim.takes(last)).is_err() {
            return Err(other(format!(
                "a range can't go from {} to {}",
                unit_text(first.dim),
                unit_text(last.dim)
            )));
        }
        Ok((from, to, dim.0.unwrap_or(Dim::NONE)))
    }

    /// Hands `with` the function that gives the number of `of`, which `what` needs, for a value
    /// of the variable `name` in `dim`.
    fn sampled<T>(
        &self,
        what: &str,
        of: &Expr,
        (name, dim): (&str, Dim),
        context: Context,
        with: impl FnOnce(&mut dyn FnMut(f64) -> Result<Scalar, EvalError>) -> T,
    ) -> T {
        let mut params = context.params.to_vec();
        let at = params.len();
        params.push((name, Scalar::real(0.0).into()));
        with(&mut |x| {
            self.check()?;
            params[at].1 = quantity(x, dim).into();
            let inner = Context {
                params: &params,
                ..context
            };
            match self.eval(of, inner)? {
                Value::Scalar(scalar) => Ok(scalar),
                value => Err(other(format!(
                    "{what} needs a number, not {}; take its elements one by one",
                    value.describe()
                ))),
            }
        })
    }

    pub(super) fn over(
        &self,
        over: Over,
        of: &Expr,
        span: &Span,
        context: Context,
    ) -> Result<Value, EvalError> {
        let (from, to, dim) = self.ends_in(&span.from, &span.to, context)?;
        let by = (span.name.as_str(), dim);
        self.sampled(over.name(), of, by, context, |f| match over {
            Over::Integral => integral(f, from, to, dim),
            Over::Root => root(f, &span.name, from, to, dim),
        })
        .map(Value::from)
    }

    /// The derivative of `of` with respect to `by`, at the value that has.
    pub(super) fn derivative(
        &self,
        of: &Expr,
        by: &Variable,
        context: Context,
    ) -> Result<Value, EvalError> {
        let name = by.name.as_str();
        let at = match self.variable(name, context)? {
            Value::Scalar(scalar) => scalar,
            value => {
                return Err(other(format!(
                    "a derivative is taken where {name} is a number, not {}",
                    value.describe()
                )));
            }
        };
        let Some(x) = real(at) else {
            return Err(other(format!(
                "a derivative is taken where {name} is a real number, not {}",
                format(&at.into(), None)
            )));
        };
        // A variable has one value, which was computed from that of `name` or not: it would
        // give 0 without a word.
        let mut used = Vec::new();
        of.names(&mut |name| used.push(name.to_owned()));
        let constant = used
            .iter()
            .find(|used| builtins::constant(used).is_none() && !builtins::is_function(used));
        if let Some(constant) = constant
            && !used.iter().any(|used| used == name)
        {
            return Err(other(format!(
                "{constant} doesn't change with {name}; make it a function, {constant}({name}) := …"
            )));
        }
        let mut shared = Shared::default();
        let found = self.sampled("a derivative", of, (name, at.dim), context, |f| {
            numerics::derivative(
                |x| {
                    let value = f(x)?;
                    shared.takes(value)?;
                    Ok::<_, EvalError>(value.number)
                },
                x,
                by.order,
            )
        })?;
        let Some(number) = found else {
            return Err(other(format!(
                "it has no derivative at {name} = {}",
                shown(x, at.dim)
            )));
        };
        let mut dim = shared.0.unwrap_or(Dim::NONE);
        for _ in 0..by.order {
            dim = dim.over(at.dim).ok_or_else(too_large)?;
        }
        Ok(quantity(number, dim).into())
    }
}

type Sampled<'a> = &'a mut dyn FnMut(f64) -> Result<Scalar, EvalError>;

/// The integral of `f` from `from` to `to`, in `dim`.
fn integral(f: Sampled, from: f64, to: f64, dim: Dim) -> Result<Scalar, EvalError> {
    let mut shared = Shared::default();
    if from == to {
        // For its unit, if it has a value there.
        match f(from) {
            Err(EvalError {
                reason: Reason::Other(_),
                ..
            }) => {}
            value => shared.takes(value?)?,
        }
    }
    let number = numerics::integral(
        |x| {
            let value = f(x)?;
            shared.takes(value)?;
            Ok::<_, EvalError>(value.number)
        },
        from,
        to,
    )?;
    let Some(number) = number else {
        return Err(other(format!(
            "the integral from {} to {} settles on no value: it may be infinite",
            shown(from, dim),
            shown(to, dim)
        )));
    };
    // Of a plain 0, which has any unit, it is one too.
    match shared.0 {
        Some(own) => Ok(quantity(number, own.times(dim).ok_or_else(too_large)?)),
        None => Ok(Scalar::real(0.0)),
    }
}

/// Where `f`, of `name`, is 0 between `from` and `to`, in `dim`.
fn root(f: Sampled, name: &str, from: f64, to: f64, dim: Dim) -> Result<Scalar, EvalError> {
    let mut shared = Shared::default();
    let mut failed = None;
    let mut found_real = false;
    let found = numerics::root(
        |x| {
            let value = match f(x) {
                Ok(value) => value,
                // It may have no value here and there: `ln(x)` at 0.
                Err(
                    error @ EvalError {
                        reason: Reason::Other(_),
                        ..
                    },
                ) => {
                    failed.get_or_insert(error);
                    return Ok(None);
                }
                Err(error) => return Err(error),
            };
            shared.takes(value)?;
            let number = real(value);
            found_real |= number.is_some();
            Ok(number)
        },
        from,
        to,
    )?;
    match (found, failed) {
        (Some(x), _) => Ok(quantity(x, dim)),
        (None, Some(error)) if !found_real => Err(error),
        (None, _) if !found_real => Err(other("root needs real values, but all are complex")),
        (None, _) => Err(other(format!(
            "no root found: the expression doesn't cross 0 for {name} from {} to {}",
            shown(from, dim),
            shown(to, dim)
        ))),
    }
}

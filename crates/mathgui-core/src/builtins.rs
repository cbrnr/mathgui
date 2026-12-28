//! The predefined constants and functions. Their names are reserved: they can't be defined
//! or be parameters ([`reserved`]).
//!
//! Functions of real arguments give exactly the real function's value where it is real
//! (`sqrt(4)`, `asin(0.5)`), and the principal complex value elsewhere (`sqrt(-4)` is `2i`).
//!
//! Most functions take numbers without a unit (an angle has none: `sin(30°)`). `sqrt`
//! halves a unit's powers; `abs`, `Re`, `Im`, `min`, `max` and `mod` keep the unit, the
//! last three of arguments with one dimension; `arg` and `atan2` give an angle.
//!
//! `transpose`, `det`, `norm`, `dot` and `cross` take vectors and matrices, and so do `min`,
//! `max`, `sum` and `product` (`sum(k^2 for k in 1..n)` is no call, but a sum of its own); the others take numbers, and each element of a vector where a dot says so
//! (`sin.(v)`).

use std::f64::consts::{E, PI};

use num_complex::Complex64;

use crate::ast::{Big, DERIVATIVE, Over};
use crate::eval::join_elements;
use crate::matrix::{Matrix, sum_of_products};
use crate::units::{Dim, default_unit};
use crate::value::{Scalar, Value, format};

/// Whether `name` is predefined, a constant or a function, and so can't be defined.
pub fn reserved(name: &str) -> bool {
    constant(name).is_some() || is_function(name)
}

/// Whether `name` is a predefined function, one that takes no values but an expression
/// (`integral`) among them.
pub fn is_function(name: &str) -> bool {
    function(name).is_some() || Over::named(name).is_some() || name == DERIVATIVE
}

/// The value of the constant `name`: `π` and `e`. The imaginary unit is no name, but
/// written after a number (`1i`, `4j`).
pub fn constant(name: &str) -> Option<Scalar> {
    match name {
        "π" => Some(Scalar::real(PI)),
        "e" => Some(Scalar::real(E)),
        _ => None,
    }
}

/// How many arguments a function takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arity {
    Exactly(usize),
    /// One or two: `log(x)` and `log(x, b)`, `round(x)` and `round(x, n)`.
    OneOrTwo,
    /// One or more: `min` and `max`.
    AtLeastOne,
}

impl Arity {
    pub fn allows(self, count: usize) -> bool {
        match self {
            Arity::Exactly(n) => count == n,
            Arity::OneOrTwo => (1..=2).contains(&count),
            Arity::AtLeastOne => count >= 1,
        }
    }

    /// "1 argument", "1 or 2 arguments", "1 or more arguments".
    pub fn describe(self) -> String {
        match self {
            Arity::Exactly(1) => "1 argument".into(),
            Arity::Exactly(n) => format!("{n} arguments"),
            Arity::OneOrTwo => "1 or 2 arguments".into(),
            Arity::AtLeastOne => "1 or more arguments".into(),
        }
    }
}

/// What gives a function's value for its arguments, or says why it can't.
type Apply<T> = fn(&[T]) -> Result<T, String>;

/// What a function gives for arguments of the number it takes, or why it can't.
#[derive(Clone, Copy, Debug)]
pub enum Function {
    /// Of numbers: `sin`. `sin.(v)` applies it to each element.
    Numbers(Arity, Apply<Scalar>),
    /// Of vectors and matrices as a whole: `det`.
    Whole(Arity, Apply<Value>),
}

impl Function {
    pub fn arity(self) -> Arity {
        match self {
            Function::Numbers(arity, _) | Function::Whole(arity, _) => arity,
        }
    }
}

/// The predefined function `name`.
pub fn function(name: &str) -> Option<Function> {
    use Arity::{AtLeastOne, Exactly};
    let (arity, apply): (Arity, Apply<Value>) = match name {
        "transpose" => (Exactly(1), |a| Ok(matrix(&a[0]).transposed().into_value())),
        "det" => (Exactly(1), |a| {
            let a = matrix(&a[0]);
            if a.rows() != a.columns() {
                return Err(format!("det needs a square matrix, not {}", a.describe()));
            }
            a.determinant().map(Value::from)
        }),
        "norm" => (Exactly(1), |a| norm(&a[0]).map(Value::from)),
        "dot" => (Exactly(2), |a| {
            let [a, b] = vectors("dot", a)?;
            sum_of_products(a.iter().copied().zip(b.iter().copied())).map(Value::from)
        }),
        "cross" => (Exactly(2), cross),
        "min" => (AtLeastOne, |a| extreme("min", a, f64::min)),
        "max" => (AtLeastOne, |a| extreme("max", a, f64::max)),
        "sum" => (Exactly(1), |a| joined(Big::Sum, &a[0])),
        "product" => (Exactly(1), |a| joined(Big::Product, &a[0])),
        _ => {
            let (arity, apply) = number_function(name)?;
            return Some(Function::Numbers(arity, apply));
        }
    };
    Some(Function::Whole(arity, apply))
}

/// The elements of `value` added up or multiplied.
fn joined(big: Big, value: &Value) -> Result<Value, String> {
    join_elements(big, value).map_err(|e| e.to_string())
}

/// `value` as a matrix, a number as one of one element.
fn matrix(value: &Value) -> Matrix {
    match value {
        Value::Scalar(scalar) => Matrix::new(1, 1, vec![*scalar]),
        Value::Matrix(matrix) => matrix.clone(),
    }
}

/// The elements of the two vectors that `name` takes, rows or columns, of one length.
fn vectors<'a>(name: &str, args: &'a [Value]) -> Result<[&'a [Scalar]; 2], String> {
    for arg in args {
        if matches!(arg, Value::Matrix(m) if !m.is_vector()) {
            return Err(format!("{name} needs vectors, not {}", arg.describe()));
        }
    }
    let [a, b] = [args[0].elements(), args[1].elements()];
    if a.len() != b.len() {
        return Err(format!(
            "{name} needs vectors of one length, not of {} and {}",
            a.len(),
            b.len()
        ));
    }
    Ok([a, b])
}

/// The cross product of two vectors of 3, a column unless both are rows.
fn cross(args: &[Value]) -> Result<Value, String> {
    let [a, b] = vectors("cross", args)?;
    if a.len() != 3 {
        return Err(format!(
            "cross needs vectors of 3 elements, not of {}",
            a.len()
        ));
    }
    let minus = |v: Scalar| Scalar {
        number: -v.number,
        ..v
    };
    let element = |i: usize| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        sum_of_products([(a[j], b[k]), (minus(a[k]), b[j])].into_iter())
    };
    let elements = vec![element(0)?, element(1)?, element(2)?];
    let rows = args
        .iter()
        .all(|v| matches!(v, Value::Matrix(m) if m.rows() == 1));
    let (rows, columns) = if rows { (1, 3) } else { (3, 1) };
    Ok(Value::Matrix(Matrix::new(rows, columns, elements)))
}

/// The length of a vector: the root of its elements' squares added up.
fn norm(value: &Value) -> Result<Scalar, String> {
    if matches!(value, Value::Matrix(m) if !m.is_vector()) {
        return Err(format!("norm needs a vector, not {}", value.describe()));
    }
    let dim = value.dim().ok_or("norm needs elements of one unit")?;
    // One by one, so that no square grows too large.
    let length = value
        .elements()
        .iter()
        .fold(0.0, |sum: f64, e| sum.hypot(e.number.norm()));
    Ok(Scalar {
        number: Complex64::from(length),
        dim,
    })
}

/// The predefined function `name` of numbers.
fn number_function(name: &str) -> Option<(Arity, Apply<Scalar>)> {
    use Arity::{Exactly, OneOrTwo};
    let function: (Arity, Apply<Scalar>) = match name {
        "sin" => (Exactly(1), |a| {
            unary("sin", a[0], |z| {
                either(z, f64::sin, |_| true, Complex64::sin)
            })
        }),
        "cos" => (Exactly(1), |a| {
            unary("cos", a[0], |z| {
                either(z, f64::cos, |_| true, Complex64::cos)
            })
        }),
        "tan" => (Exactly(1), |a| {
            unary("tan", a[0], |z| {
                either(z, f64::tan, |_| true, Complex64::tan)
            })
        }),
        "asin" => (Exactly(1), |a| {
            unary("asin", a[0], |z| {
                either(z, f64::asin, |x| x.abs() <= 1.0, Complex64::asin)
            })
        }),
        "acos" => (Exactly(1), |a| {
            unary("acos", a[0], |z| {
                either(z, f64::acos, |x| x.abs() <= 1.0, Complex64::acos)
            })
        }),
        "atan" => (Exactly(1), |a| {
            unary("atan", a[0], |z| {
                either(z, f64::atan, |_| true, Complex64::atan)
            })
        }),
        "atan2" => (Exactly(2), |a| {
            same("atan2", a)?;
            let (y, x) = (real("atan2", a[0])?, real("atan2", a[1])?);
            Ok(Scalar::real(y.atan2(x)))
        }),
        "sinh" => (Exactly(1), |a| {
            unary("sinh", a[0], |z| {
                either(z, f64::sinh, |_| true, Complex64::sinh)
            })
        }),
        "cosh" => (Exactly(1), |a| {
            unary("cosh", a[0], |z| {
                either(z, f64::cosh, |_| true, Complex64::cosh)
            })
        }),
        "tanh" => (Exactly(1), |a| {
            unary("tanh", a[0], |z| {
                either(z, f64::tanh, |_| true, Complex64::tanh)
            })
        }),
        "exp" => (Exactly(1), |a| {
            unary("exp", a[0], |z| {
                either(z, f64::exp, |_| true, Complex64::exp)
            })
        }),
        "ln" => (Exactly(1), |a| {
            ln("ln", plain("ln", a[0])?).map(Scalar::number)
        }),
        "log" => (OneOrTwo, |a| match a {
            [x] => {
                let x = nonzero("log", plain("log", *x)?)?;
                Ok(Scalar::number(either(
                    x,
                    f64::log10,
                    |x| x > 0.0,
                    |z| z.ln() / 10f64.ln(),
                )))
            }
            [x, base] => {
                let x = ln("log", plain("log", *x)?)?;
                let base = ln("log", plain("log", *base)?)?;
                if base == Complex64::from(0.0) {
                    return Err("log to base 1 is undefined".into());
                }
                Ok(Scalar::number(if x.im == 0.0 && base.im == 0.0 {
                    Complex64::from(x.re / base.re)
                } else {
                    x / base
                }))
            }
            _ => unreachable_arity(),
        }),
        "sqrt" => (Exactly(1), |a| {
            let dim = a[0].dim.pow(0.5).ok_or_else(|| {
                format!(
                    "sqrt needs a unit with even powers, not {}",
                    unit_text(a[0].dim)
                )
            })?;
            let number = either(a[0].number, f64::sqrt, |x| x >= 0.0, Complex64::sqrt);
            Ok(Scalar { number, dim })
        }),
        "abs" => (Exactly(1), |a| {
            Ok(Scalar {
                number: Complex64::from(a[0].number.norm()),
                dim: a[0].dim,
            })
        }),
        "arg" => (Exactly(1), |a| Ok(Scalar::real(a[0].number.arg()))),
        "Re" => (Exactly(1), |a| {
            Ok(Scalar {
                number: Complex64::from(a[0].number.re),
                dim: a[0].dim,
            })
        }),
        "Im" => (Exactly(1), |a| {
            Ok(Scalar {
                number: Complex64::from(a[0].number.im),
                dim: a[0].dim,
            })
        }),
        "floor" => (Exactly(1), |a| {
            Ok(Scalar::real(
                real("floor", plain_value("floor", a[0])?)?.floor(),
            ))
        }),
        "ceil" => (Exactly(1), |a| {
            Ok(Scalar::real(
                real("ceil", plain_value("ceil", a[0])?)?.ceil(),
            ))
        }),
        "round" => (OneOrTwo, |a| {
            let x = real("round", plain_value("round", a[0])?)?;
            let digits = match a.get(1) {
                Some(&n) => integer("round", plain_value("round", n)?)?,
                None => 0,
            };
            let scale = 10f64.powi(digits);
            Ok(Scalar::real((x * scale).round() / scale))
        }),
        "mod" => (Exactly(2), |a| {
            let dim = same("mod", a)?;
            let (x, y) = (real("mod", a[0])?, real("mod", a[1])?);
            if y == 0.0 {
                return Err("mod by 0 is undefined".into());
            }
            Ok(Scalar {
                number: Complex64::from(x % y),
                dim,
            })
        }),
        _ => return None,
    };
    Some(function)
}

/// `f` of `v`, which `name` needs without a unit.
fn unary(name: &str, v: Scalar, f: fn(Complex64) -> Complex64) -> Result<Scalar, String> {
    Ok(Scalar::number(f(plain(name, v)?)))
}

/// `v`'s number, which `name` needs without a unit.
fn plain(name: &str, v: Scalar) -> Result<Complex64, String> {
    plain_value(name, v).map(|v| v.number)
}

/// `v`, which `name` needs without a unit.
fn plain_value(name: &str, v: Scalar) -> Result<Scalar, String> {
    if v.dim.is_none() {
        Ok(v)
    } else {
        Err(format!(
            "{name} needs a number without a unit, not {}",
            format(&v.into(), None)
        ))
    }
}

/// The dimension all of `args` have, which `name` needs them to share.
fn same(name: &str, args: &[Scalar]) -> Result<Dim, String> {
    let dim = args.first().map_or(Dim::NONE, |v| v.dim);
    match args.iter().find(|v| v.dim != dim) {
        Some(other) => Err(format!(
            "{name} needs values of one dimension, not {} and {}",
            unit_text(dim),
            unit_text(other.dim)
        )),
        None => Ok(dim),
    }
}

/// A dimension as messages name it: its unit, or "no unit".
pub fn unit_text(dim: Dim) -> String {
    default_unit(dim).map_or_else(|| "no unit".into(), |u| u.to_string())
}

/// `real(x)` for a real `z` where `defined(x)`, else `complex(z)`.
fn either(
    z: Complex64,
    real: fn(f64) -> f64,
    defined: fn(f64) -> bool,
    complex: fn(Complex64) -> Complex64,
) -> Complex64 {
    if z.im == 0.0 && defined(z.re) {
        Complex64::from(real(z.re))
    } else {
        complex(z)
    }
}

/// `v`'s real number, or why `name` can't take it.
fn real(name: &str, v: Scalar) -> Result<f64, String> {
    if v.number.im == 0.0 {
        Ok(v.number.re)
    } else {
        Err(format!(
            "{name} needs a real number, not {}",
            format(&v.into(), None)
        ))
    }
}

/// `v`'s value as a whole number, or why `name` can't take it.
fn integer(name: &str, v: Scalar) -> Result<i32, String> {
    let x = real(name, v)?;
    if x.fract() == 0.0 && x.abs() <= 300.0 {
        Ok(x as i32)
    } else {
        Err(format!(
            "{name} needs a whole number of digits, not {}",
            format(&v.into(), None)
        ))
    }
}

/// `z`, unless it is zero, where `name` is undefined.
fn nonzero(name: &str, z: Complex64) -> Result<Complex64, String> {
    if z == Complex64::from(0.0) {
        Err(format!("{name}(0) is undefined"))
    } else {
        Ok(z)
    }
}

/// The natural logarithm of `z`, for `name`.
fn ln(name: &str, z: Complex64) -> Result<Complex64, String> {
    Ok(either(
        nonzero(name, z)?,
        f64::ln,
        |x| x > 0.0,
        Complex64::ln,
    ))
}

/// The least or greatest (by `pick`) of the real `args`, vectors' elements among them,
/// which have one dimension.
fn extreme(name: &str, args: &[Value], pick: fn(f64, f64) -> f64) -> Result<Value, String> {
    let args: Vec<Scalar> = args.iter().flat_map(Value::elements).copied().collect();
    let dim = same(name, &args)?;
    let mut values = args.iter().map(|&v| real(name, v));
    let first = values.next().unwrap_or(Ok(f64::NAN))?;
    let number = values.try_fold(first, |a, b| Ok::<_, String>(pick(a, b?)))?;
    Ok(Value::Scalar(Scalar {
        number: Complex64::from(number),
        dim,
    }))
}

/// The arity check before every call rules this out.
fn unreachable_arity() -> Result<Scalar, String> {
    Err("wrong number of arguments".into())
}

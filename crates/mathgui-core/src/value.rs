//! Values: complex numbers, exactly real where everything that made them was, with a
//! dimension, and matrices of them; and their text in results.

use num_complex::Complex64;

use crate::ast::{Form, Unit};
use crate::commands::ANGLE;
use crate::matrix::Matrix;
use crate::units::{self, Dim};

/// A number, real or complex, in SI units of its dimension (5 km is 5000 with the dimension
/// of a length).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scalar {
    pub number: Complex64,
    pub dim: Dim,
}

impl Scalar {
    /// A number without dimension.
    pub fn number(number: Complex64) -> Scalar {
        Scalar {
            number,
            dim: Dim::NONE,
        }
    }

    /// A real number without dimension.
    pub fn real(x: f64) -> Scalar {
        Scalar::number(Complex64::from(x))
    }

    /// Whether it is 0 without a unit, which fits any unit in a matrix.
    pub fn is_plain_zero(self) -> bool {
        self.number == Complex64::from(0.0) && self.dim.is_none()
    }
}

/// A value: a number, or a matrix of more than one.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Scalar(Scalar),
    Matrix(Matrix),
}

impl Value {
    /// Its elements: a number is its only one.
    pub fn elements(&self) -> &[Scalar] {
        match self {
            Value::Scalar(scalar) => std::slice::from_ref(scalar),
            Value::Matrix(matrix) => matrix.elements(),
        }
    }

    /// The dimension all its elements have but plain zeros, if they have one.
    pub fn dim(&self) -> Option<Dim> {
        let mut dims = self.elements().iter().filter(|e| !e.is_plain_zero());
        let dim = dims.next().map_or(Dim::NONE, |e| e.dim);
        dims.all(|e| e.dim == dim).then_some(dim)
    }

    /// What messages call it: "a number", "a column vector of 3".
    pub fn describe(&self) -> String {
        match self {
            Value::Scalar(_) => "a number".into(),
            Value::Matrix(matrix) => matrix.describe(),
        }
    }
}

impl From<Scalar> for Value {
    fn from(scalar: Scalar) -> Value {
        Value::Scalar(scalar)
    }
}

/// How many significant digits results show.
const DIGITS: i32 = 6;

/// `value` as a result shows it: its number in `unit`, or else in the unit
/// [`units::default_unit`] gives, then the unit (`9.81 m/s^2`, `(3 - 4i) Ω`). A `unit`
/// whose dimension isn't `value`'s is left out. A matrix has its elements in brackets, the
/// unit after them if they share it (`[1, 2; 3, 4] N`), else each its own; of many rows
/// or columns only the first and the last ones. See [`format_number`].
pub fn format(value: &Value, unit: Option<&Unit>) -> String {
    format_with(value, unit, format_number)
}

/// `value` as a statement that asks for `form` shows it: as [`format`] does, or in polar
/// form (`138.838∠-43.927° Ω`, see [`format_polar`]).
pub fn format_as(value: &Value, form: &Form) -> String {
    let number = if form.polar {
        format_polar
    } else {
        format_number
    };
    format_with(value, form.unit.as_ref(), number)
}

/// `value` in `unit` as [`format`] shows it, its numbers written by `write`.
fn format_with(value: &Value, unit: Option<&Unit>, write: fn(Complex64) -> String) -> String {
    let Some(dim) = value.dim() else {
        // Elements of different units.
        return elements(value, |e| format_with(&e.into(), None, write));
    };
    let scaled = |unit: Unit| units::scale(&unit).map(|scale| (unit, scale));
    let unit = unit
        .cloned()
        .and_then(scaled)
        .filter(|(_, scale)| scale.dim == dim)
        .or_else(|| units::default_unit(dim).and_then(scaled));
    let Some((unit, scale)) = unit else {
        return elements(value, |e| write(e.number));
    };
    let text = elements(value, |e| {
        // A plain 0 fits the others' unit as it is.
        if e.is_plain_zero() && !dim.is_none() {
            write(e.number)
        } else {
            write(e.number / scale.factor - scale.offset)
        }
    });
    // A unit that is only a degree sign follows its number without a space: 30°.
    let space = if unit.to_string() == "\u{B0}" {
        ""
    } else {
        " "
    };
    if text.contains(' ') && matches!(value, Value::Scalar(_)) {
        format!("({text}){space}{unit}")
    } else {
        format!("{text}{space}{unit}")
    }
}

/// How many rows and columns of a matrix a result shows at most, and how many of them are
/// the last ones.
const SHOWN: usize = 10;
const SHOWN_LAST: usize = 2;

/// Which of `count` rows or columns a result shows: all, or the first and the last ones with
/// a `None` for those between.
fn shown_places(count: usize) -> Vec<Option<usize>> {
    if count <= SHOWN {
        return (0..count).map(Some).collect();
    }
    (0..SHOWN - SHOWN_LAST - 1)
        .map(Some)
        .chain([None])
        .chain((count - SHOWN_LAST..count).map(Some))
        .collect()
}

/// The text `write` gives for a number; for a matrix, that of each element, in brackets.
fn elements(value: &Value, write: impl Fn(Scalar) -> String) -> String {
    match value {
        Value::Scalar(scalar) => write(*scalar),
        Value::Matrix(matrix) => {
            let columns = shown_places(matrix.columns());
            let row = |row: Option<usize>| {
                let elements = columns.iter().map(|&column| match (row, column) {
                    (Some(row), Some(column)) => write(matrix.at(row, column)),
                    (Some(_), None) => "\u{2026}".into(),
                    (None, _) => "\u{22EE}".into(),
                });
                elements.collect::<Vec<_>>().join(", ")
            };
            let rows: Vec<String> = shown_places(matrix.rows()).into_iter().map(row).collect();
            format!("[{}]", rows.join("; "))
        }
    }
}

/// `number` as a result shows it, in text mode's syntax: 6 significant digits, trailing
/// zeros dropped, with an exponent from 10⁶ up and below 10⁻⁴ (`1.5e9`); complex as
/// `3 - 4i`, the imaginary unit as `1i`, as text mode reads it. A part smaller than 10⁻¹⁵
/// of the other is rounding noise and left out.
pub fn format_number(number: Complex64) -> String {
    let Complex64 { re, im } = denoised(number);
    let imaginary = |im: f64| format!("{}i", format_real(im));
    match (re, im) {
        (_, 0.0) => format_real(re),
        (0.0, _) => imaginary(im),
        (_, _) if im < 0.0 => format!("{} - {}", format_real(re), imaginary(-im)),
        _ => format!("{} + {}", format_real(re), imaginary(im)),
    }
}

/// `number` by its magnitude and its angle in degrees, above -180 and up to 180:
/// `5∠53.1301°`, as text mode reads it. Rounding noise is left out as in
/// [`format_number`].
pub fn format_polar(number: Complex64) -> String {
    let number = denoised(number);
    format!(
        "{}{ANGLE}{}\u{B0}",
        format_real(number.norm()),
        format_real(number.arg().to_degrees())
    )
}

/// `number` with a part smaller than 10⁻¹⁵ of the other, rounding noise, as 0.
fn denoised(number: Complex64) -> Complex64 {
    let noise = 1e-15 * number.re.abs().max(number.im.abs());
    let clean = |part: f64| if part.abs() <= noise { 0.0 } else { part };
    Complex64::new(clean(number.re), clean(number.im))
}

/// `value` with [`DIGITS`] significant digits (see [`format_number`]).
pub fn format_real(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    // The exponent after rounding: 999999.7 is 1e6.
    let scientific = format!("{value:.*e}", (DIGITS - 1) as usize);
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if (-4..DIGITS).contains(&exponent) {
        let decimals = (DIGITS - 1 - exponent).max(0) as usize;
        trim_zeros(&format!("{value:.decimals$}")).to_owned()
    } else {
        format!("{}e{exponent}", trim_zeros(mantissa))
    }
}

/// `number` without the zeros that end its fraction, and its point if nothing is left after
/// it.
fn trim_zeros(number: &str) -> &str {
    if number.contains('.') {
        number.trim_end_matches('0').trim_end_matches('.')
    } else {
        number
    }
}

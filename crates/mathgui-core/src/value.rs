//! Values: complex numbers, exactly real where everything that made them was, with a
//! dimension, and their text in results.

use num_complex::Complex64;

use crate::ast::{Form, Unit};
use crate::commands::ANGLE;
use crate::units::{self, Dim};

/// A value: a number, real or complex, in SI units of its dimension (5 km is 5000 with
/// the dimension of a length).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub number: Complex64,
    pub dim: Dim,
}

impl Value {
    /// A number without dimension.
    pub fn number(number: Complex64) -> Value {
        Value {
            number,
            dim: Dim::NONE,
        }
    }

    /// A real number without dimension.
    pub fn real(x: f64) -> Value {
        Value::number(Complex64::from(x))
    }
}

/// How many significant digits results show.
const DIGITS: i32 = 6;

/// `value` as a result shows it: its number in `unit`, or else in the unit
/// [`units::default_unit`] gives, then the unit (`9.81 m/s^2`, `(3 - 4i) Ω`). A `unit`
/// whose dimension isn't `value`'s is left out. See [`format_number`].
pub fn format(value: Value, unit: Option<&Unit>) -> String {
    format_with(value, unit, format_number)
}

/// `value` as a statement that asks for `form` shows it: as [`format`] does, or in polar
/// form (`138.838∠-43.927° Ω`, see [`format_polar`]).
pub fn format_as(value: Value, form: &Form) -> String {
    let number = if form.polar {
        format_polar
    } else {
        format_number
    };
    format_with(value, form.unit.as_ref(), number)
}

/// `value` in `unit` as [`format`] shows it, its number written by `write`.
fn format_with(value: Value, unit: Option<&Unit>, write: fn(Complex64) -> String) -> String {
    let unit = match unit {
        Some(unit) => units::scale(unit)
            .filter(|s| s.dim == value.dim)
            .map(|scale| (unit.clone(), scale)),
        None => None,
    }
    .or_else(|| {
        let unit = units::default_unit(value.dim)?;
        let scale = units::scale(&unit)?;
        Some((unit, scale))
    });
    let Some((unit, scale)) = unit else {
        return write(value.number);
    };
    let number = value.number / scale.factor - scale.offset;
    let text = write(number);
    // A unit that is only a degree sign follows its number without a space: 30°.
    let space = if unit.to_string() == "\u{B0}" {
        ""
    } else {
        " "
    };
    if text.contains(' ') {
        format!("({text}){space}{unit}")
    } else {
        format!("{text}{space}{unit}")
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

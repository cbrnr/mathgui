//! Values: complex numbers, exactly real where everything that made them was, with a
//! dimension, and matrices of them; and their text in results.

use num_complex::Complex64;

use crate::ast::{Form, Unit};
use crate::commands::ANGLE;
use crate::look::{Powers, ResultFormat, Rounding};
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

    /// It as a matrix, a number as one of one element.
    pub fn into_matrix(self) -> Matrix {
        match self {
            Value::Scalar(scalar) => Matrix::new(1, 1, vec![scalar]),
            Value::Matrix(matrix) => matrix,
        }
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

/// `value` as a result shows it by default, with 6 significant digits; see
/// [`ResultFormat::value`].
pub fn format(value: &Value, unit: Option<&Unit>) -> String {
    ResultFormat::default().value(value, unit)
}

/// `value` as a statement that asks for `form` shows it by default; see
/// [`ResultFormat::value_as`].
pub fn format_as(value: &Value, form: &Form) -> String {
    ResultFormat::default().value_as(value, form)
}

impl ResultFormat {
    /// `value` as a result shows it: its number in `unit`, or else in the unit
    /// [`units::default_unit`] gives, with a prefix if this has them, then the unit
    /// (`9.81 m/s^2`, `(3 - 4i) Ω`). A `unit` whose dimension isn't `value`'s is left out. A
    /// matrix has its elements in brackets, the unit after them if they share it
    /// (`[1, 2; 3, 4] N`), else each its own; of many rows or columns only the first and the
    /// last ones. See [`ResultFormat::number`].
    pub fn value(&self, value: &Value, unit: Option<&Unit>) -> String {
        self.write(value, unit, ResultFormat::number)
    }

    /// `value` as a statement that asks for `form` shows it: as [`ResultFormat::value`]
    /// does, or in polar form (`138.838∠-43.927° Ω`, see [`ResultFormat::polar`]).
    pub fn value_as(&self, value: &Value, form: &Form) -> String {
        let number = if form.polar {
            ResultFormat::polar
        } else {
            ResultFormat::number
        };
        self.write(value, form.unit.as_ref(), number)
    }

    /// `value` in `unit` as [`ResultFormat::value`] shows it, its numbers written by `write`.
    fn write(
        &self,
        value: &Value,
        unit: Option<&Unit>,
        write: fn(&ResultFormat, Complex64) -> String,
    ) -> String {
        let Some(dim) = value.dim() else {
            // Elements of different units.
            return elements(value, |e| self.write(&e.into(), None, write));
        };
        let scaled = |unit: Unit| units::scale(&unit).map(|scale| (unit, scale));
        let unit = unit
            .cloned()
            .and_then(scaled)
            .filter(|(_, scale)| scale.dim == dim)
            .or_else(|| self.own_unit(value, dim).and_then(scaled));
        let Some((unit, scale)) = unit else {
            return elements(value, |e| write(self, e.number));
        };
        let text = elements(value, |e| {
            // A plain 0 fits the others' unit as it is.
            if e.is_plain_zero() && !dim.is_none() {
                write(self, e.number)
            } else {
                write(self, e.number / scale.factor - scale.offset)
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

    /// The unit `value`, of `dim`, is shown in when none is asked for:
    /// [`units::default_unit`], or, with prefixes, that with the one that puts the largest
    /// element, as it is rounded, between 1 and 1000. A matrix whose smallest element would
    /// be below 0.001 then, and a value beyond the prefixes, have none, nor has any in
    /// scientific notation, whose power of ten says the same.
    fn own_unit(&self, value: &Value, dim: Dim) -> Option<Unit> {
        let plain = units::default_unit(dim)?;
        if !self.prefixes || self.powers == Powers::Scientific {
            return Some(plain);
        }
        let sizes = || value.elements().iter().map(|e| e.number.norm());
        let largest = sizes().fold(0.0, f64::max);
        let smallest = sizes()
            .filter(|&size| size > NOISE * largest)
            .fold(largest, f64::min);
        let prefixed = units::prefixed(&plain);
        let suits = |factor: f64| self.round(largest / factor) < 1000.0;
        let chosen = prefixed
            .iter()
            .find(|(_, factor)| suits(*factor))
            .or(prefixed.last())
            .filter(|(_, factor)| {
                let (from, to) = (smallest / factor, largest / factor);
                let single = matches!(value, Value::Scalar(_));
                self.round(to) >= 1.0 && to < 1e6 && (single || from >= 1e-3)
            });
        Some(chosen.map_or(plain, |(unit, _)| unit.clone()))
    }

    /// `number` as a result shows it, in text mode's syntax: its real part as
    /// [`ResultFormat::real`] writes it, complex as `3 - 4i`, the imaginary unit as `1i`, as
    /// text mode reads it. A part smaller than 10⁻¹⁵ of the other is rounding noise and left
    /// out.
    pub fn number(&self, number: Complex64) -> String {
        let Complex64 { re, im } = denoised(number);
        let imaginary = |im: f64| format!("{}i", self.real(im));
        match (re, im) {
            (_, 0.0) => self.real(re),
            (0.0, _) => imaginary(im),
            (_, _) if im < 0.0 => format!("{} - {}", self.real(re), imaginary(-im)),
            _ => format!("{} + {}", self.real(re), imaginary(im)),
        }
    }

    /// `number` by its magnitude and its angle in degrees, above -180 and up to 180:
    /// `5∠53.1301°`, as text mode reads it. Rounding noise is left out as in
    /// [`ResultFormat::number`]. The angle has no powers of ten but where it is tiny.
    pub fn polar(&self, number: Complex64) -> String {
        let number = denoised(number);
        let angle = ResultFormat {
            powers: Powers::Automatic,
            ..*self
        };
        format!(
            "{}{ANGLE}{}\u{B0}",
            self.real(number.norm()),
            angle.real(number.arg().to_degrees())
        )
    }

    /// `value` rounded: to significant digits, zeros at the end dropped, with an exponent
    /// from 10⁶ up (or where it has more digits than are shown) and below 10⁻⁴ (`1.5e9`); or
    /// to decimal places, all of them shown, with an exponent from 10⁹ up, and to as many
    /// significant digits and one where nothing would be left of it. That is with
    /// [`Powers::Automatic`]; the others have an exponent whenever it isn't 0 (`1.25e4`), or
    /// one of whole threes after a number from 1 to 1000 (`12.5e3`), or none.
    pub fn real(&self, value: f64) -> String {
        match self.rounding {
            Rounding::Digits(_) if value == 0.0 => "0".into(),
            Rounding::Decimals(places) if value == 0.0 => fixed(0.0, places.into()),
            _ if self.powers == Powers::Engineering => self.engineering(value),
            _ if self.powers == Powers::Scientific => self.scientific(value),
            Rounding::Digits(digits) => significant(value, digits.into(), self.written_out()),
            Rounding::Decimals(places) => {
                let decimals = usize::from(places);
                let most = match self.written_out() {
                    true => 10f64.powi(WRITTEN_OUT),
                    false => 1e9,
                };
                if value.abs() >= most {
                    return format!("{value:.decimals$e}");
                }
                let text = fixed(value, decimals);
                if text.parse() == Ok(0.0) {
                    significant(value, decimals + 1, self.written_out())
                } else {
                    text
                }
            }
        }
    }

    /// How many decimal places a result this wrote as `shown` has, to go on from with fewer or
    /// more of them: those of its number with the most. A number with an exponent has those it
    /// would have without (8 of `1.234e-5`), unless it keeps the exponent with decimal places.
    pub fn decimals(&self, shown: &str) -> u8 {
        if let Rounding::Decimals(places) = self.rounding {
            return places;
        }
        let mut most = 0;
        let mut rest = shown;
        while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
            rest = &rest[start..];
            let digits = |text: &str, point: bool| {
                text.find(|c: char| !(c.is_ascii_digit() || point && c == '.'))
                    .unwrap_or(text.len())
            };
            let (number, after) = rest.split_at(digits(rest, true));
            let mut places = number
                .split_once('.')
                .map_or(0, |(_, places)| places.len() as i32);
            rest = after;
            if let Some(after) = after.strip_prefix('e') {
                let sign = usize::from(after.starts_with('-'));
                let end = sign + digits(&after[sign..], false);
                let exponent = after[..end].parse().unwrap_or(0);
                let without = places - exponent;
                let keeps = self.powers != Powers::Automatic
                    || exponent >= 9
                    || without > PLACES_WRITTEN_OUT;
                if !keeps {
                    places = without;
                }
                rest = &after[end..];
            }
            most = most.max(places);
        }
        most.min(Rounding::MOST.into()) as u8
    }

    /// Whether numbers have no exponent but the largest and smallest.
    fn written_out(&self) -> bool {
        self.powers == Powers::Never
    }

    /// `value`, which isn't 0, with one digit before the point.
    fn scientific(&self, value: f64) -> String {
        let text = match self.rounding {
            Rounding::Digits(digits) => format!("{value:.*e}", usize::from(digits.max(1)) - 1),
            Rounding::Decimals(places) => format!("{value:.*e}", usize::from(places)),
        };
        let Some((mantissa, exponent)) = text.split_once('e') else {
            return text;
        };
        let mantissa = match self.rounding {
            Rounding::Digits(_) => trim_zeros(mantissa),
            Rounding::Decimals(_) => mantissa,
        };
        match exponent {
            "0" => mantissa.to_owned(),
            exponent => format!("{mantissa}e{exponent}"),
        }
    }

    /// `value`, which isn't 0, in engineering notation.
    fn engineering(&self, value: f64) -> String {
        // The exponent of the value as it is rounded, and the number before it.
        let scientific = match self.rounding {
            Rounding::Digits(digits) => format!("{value:.*e}", usize::from(digits.max(1)) - 1),
            Rounding::Decimals(_) => format!("{value:e}"),
        };
        let Some((mantissa, exponent)) = split_exponent(&scientific) else {
            return scientific;
        };
        let mut power = exponent.div_euclid(3) * 3;
        let shift = exponent.rem_euclid(3);
        let mut number = mantissa * 10f64.powi(shift);
        let text = match self.rounding {
            Rounding::Digits(digits) => {
                let decimals = (i32::from(digits) - 1 - shift).max(0) as usize;
                trim_zeros(&fixed(number, decimals)).to_owned()
            }
            Rounding::Decimals(places) => {
                if self.round(number.abs()) >= 1000.0 {
                    number /= 1000.0;
                    power += 3;
                }
                fixed(number, places.into())
            }
        };
        if power == 0 {
            text
        } else {
            format!("{text}e{power}")
        }
    }

    /// `value` as near as it is shown.
    fn round(&self, value: f64) -> f64 {
        let text = match self.rounding {
            Rounding::Digits(digits) => format!("{value:.*e}", usize::from(digits.max(1)) - 1),
            Rounding::Decimals(places) => fixed(value, places.into()),
        };
        text.parse().unwrap_or(value)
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

/// `number` as a result shows it by default; see [`ResultFormat::number`].
pub fn format_number(number: Complex64) -> String {
    ResultFormat::default().number(number)
}

/// `value` with 6 significant digits; see [`ResultFormat::real`].
pub fn format_real(value: f64) -> String {
    ResultFormat::default().real(value)
}

/// A part of a number this much smaller than the rest is rounding noise.
const NOISE: f64 = 1e-15;

/// `number` with a part smaller than 10⁻¹⁵ of the other, rounding noise, as 0.
fn denoised(number: Complex64) -> Complex64 {
    let noise = NOISE * number.re.abs().max(number.im.abs());
    let clean = |part: f64| if part.abs() <= noise { 0.0 } else { part };
    Complex64::new(clean(number.re), clean(number.im))
}

/// `value` with this many decimal places.
fn fixed(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}")
}

/// `value`, which isn't 0, with at most `digits` significant digits (see
/// [`ResultFormat::real`]), without an exponent as far as [`WRITTEN_OUT`] if `written_out`.
fn significant(value: f64, digits: usize, written_out: bool) -> String {
    let digits = digits.max(1);
    // The exponent after rounding: 999999.7 is 1e6.
    let scientific = format!("{value:.*e}", digits - 1);
    let Some((_, exponent)) = split_exponent(&scientific) else {
        return scientific;
    };
    let digits = digits as i32;
    let plain = match written_out {
        true => -WRITTEN_OUT..WRITTEN_OUT,
        false => -4..digits.max(PLAIN),
    };
    if plain.contains(&exponent) {
        let decimals = (digits - 1 - exponent).max(0) as usize;
        // Rounded before: of 3 digits, 12345 is 12300.
        let rounded = scientific.parse().unwrap_or(value);
        trim_zeros(&fixed(rounded, decimals)).to_owned()
    } else {
        let mantissa = scientific.split('e').next().unwrap_or(&scientific);
        format!("{}e{exponent}", trim_zeros(mantissa))
    }
}

/// How many digits a whole number has at most without an exponent, if fewer are significant.
const PLAIN: i32 = 6;

/// The power of ten from which on numbers have an exponent even with [`Powers::Never`], and
/// below whose inverse they do.
const WRITTEN_OUT: i32 = 21;

/// A small number with more decimal places than this keeps its exponent (see
/// [`ResultFormat::decimals`]).
const PLACES_WRITTEN_OUT: i32 = 12;

/// `1.5e9` as 1.5 and 9.
fn split_exponent(scientific: &str) -> Option<(f64, i32)> {
    let (mantissa, exponent) = scientific.split_once('e')?;
    Some((mantissa.parse().ok()?, exponent.parse().ok()?))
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

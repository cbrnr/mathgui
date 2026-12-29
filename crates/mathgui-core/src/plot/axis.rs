//! An axis: its limits, its unit and its ticks.

use crate::ast::Unit;
use crate::units::{self, Dim};
use crate::value::format_real;

/// An axis as it is drawn. Its numbers are in its unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    pub from: f64,
    pub to: f64,
    pub log: bool,
    pub unit: Option<Unit>,
    pub name: Option<Name>,
    factor: f64,
    offset: f64,
    /// About how many ticks there is room for.
    count: usize,
}

/// What an axis is called.
#[derive(Clone, Debug, PartialEq)]
pub enum Name {
    /// Of one's own, in Markdown's inline parts.
    Text(String),
    /// What it shows, in text mode's syntax.
    Formula(String),
}

/// A mark on an axis, at a number of its unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    pub at: f64,
    /// Its number, the axis's power of ten taken out.
    pub label: String,
}

impl Scale {
    /// An axis from 0 to 1 (from 1 to 10 if it is logarithmic) for values of `dim`, in `unit`
    /// if it is given, with room for about `count` ticks.
    pub(super) fn new(dim: Dim, unit: Option<Unit>, log: bool, count: usize) -> Scale {
        let unit = unit.or_else(|| units::default_unit(dim));
        let scale = unit.as_ref().and_then(units::scale);
        Scale {
            from: if log { 1.0 } else { 0.0 },
            to: if log { 10.0 } else { 1.0 },
            log,
            unit,
            name: None,
            factor: scale.map_or(1.0, |s| s.factor),
            offset: scale.map_or(0.0, |s| s.offset),
            count,
        }
    }

    /// The number the axis shows for `si`, a value in SI units.
    pub fn shown(&self, si: f64) -> f64 {
        si / self.factor - self.offset
    }

    /// Where `si`, a value in SI units, is on the axis: 0 at its beginning, 1 at its end.
    pub fn place(&self, si: f64) -> f64 {
        self.place_shown(self.shown(si))
    }

    /// Where `number`, in the axis's unit, is on it.
    pub fn place_shown(&self, number: f64) -> f64 {
        if self.log {
            // Not of quotients, which may be larger than any number.
            let from = self.from.log10();
            (number.log10() - from) / (self.to.log10() - from)
        } else {
            (number - self.from) / (self.to - self.from)
        }
    }

    /// How long one SI unit is in the axis's unit.
    pub fn per_unit(&self) -> f64 {
        1.0 / self.factor
    }

    /// Sets the limits from the smallest and the largest number shown, in the axis's unit,
    /// and those given. An automatic one goes outward to a tick unless `exact`.
    pub(super) fn fit(&mut self, data: (f64, f64), given: (Option<f64>, Option<f64>), exact: bool) {
        let (mut from, mut to) = (given.0.unwrap_or(data.0), given.1.unwrap_or(data.1));
        // Something to see on both sides of a single value, or beyond a limit given.
        if self.log {
            if to <= from * (1.0 + 1e-9) {
                match given {
                    (_, None) => to = from * 10.0,
                    _ => from = to / 10.0,
                }
                if given == (None, None) {
                    from /= 10.0;
                }
            }
        } else if to - from <= 1e-9 * from.abs().max(to.abs()) {
            let room = match from.abs().max(to.abs()) {
                0.0 => 1.0,
                size => size / 2.0,
            };
            match given {
                (Some(_), _) => to = from + room,
                (_, Some(_)) => from = to - room,
                _ => (from, to) = (from - room, to + room),
            }
        }
        if !exact {
            let (low, high) = if self.log {
                (power_below(from), power_above(to))
            } else {
                outward(from, to, self.count)
            };
            from = given.0.unwrap_or(low);
            to = given.1.unwrap_or(high);
        }
        (self.from, self.to) = (from, to);
    }

    /// The marks on the axis, and the power of ten that their labels are multiplied by (0 for
    /// none).
    pub fn ticks(&self) -> (Vec<Tick>, i32) {
        if self.log {
            return (self.powers(), 0);
        }
        let step = step(self.from, self.to, self.count);
        let first = (self.from / step - 1e-9).ceil() as i64;
        let last = (self.to / step + 1e-9).floor() as i64;
        let largest = self.from.abs().max(self.to.abs());
        let exponent = largest.log10().floor() as i32;
        let exponent = if (-3..5).contains(&exponent) {
            0
        } else {
            exponent
        };
        let ticks = (first..=last).map(|i| {
            let at = i as f64 * step;
            Tick {
                at,
                label: format_real(at / 10f64.powi(exponent)),
            }
        });
        (ticks.collect(), exponent)
    }

    /// The marks of a logarithmic axis: powers of ten, or 1, 2 and 5 times those if there are
    /// few.
    fn powers(&self) -> Vec<Tick> {
        let count = self.count;
        let (from, to) = (self.from * (1.0 - 1e-9), self.to * (1.0 + 1e-9));
        let (low, high) = (
            self.from.log10().floor() as i32,
            self.to.log10().ceil() as i32,
        );
        let decades = (high - low).max(1);
        let every = (decades as usize).div_ceil(count.max(2)).max(1);
        let few = decades as usize * 3 <= count.max(4);
        let digits: &[f64] = if few { &[1.0, 2.0, 5.0] } else { &[1.0] };
        (low..=high)
            .step_by(every)
            .flat_map(|power| {
                digits
                    .iter()
                    .map(move |digit| (digit * 10f64.powi(power), power))
            })
            .filter(|(at, _)| (from..=to).contains(at))
            .map(|(at, power)| Tick {
                at,
                label: if few {
                    format_real(at)
                } else {
                    format!("1e{power}")
                },
            })
            .collect()
    }
}

/// The limits outward from `from` and `to` that are ticks, of about `count` between them.
fn outward(from: f64, to: f64, count: usize) -> (f64, f64) {
    let mut limits = (from, to);
    // Limits further apart may take longer steps.
    for _ in 0..4 {
        let step = step(limits.0, limits.1, count);
        // Rounding doesn't add a step.
        let next = (
            (from / step + 1e-9).floor() * step,
            (to / step - 1e-9).ceil() * step,
        );
        if next == limits {
            break;
        }
        limits = next;
    }
    limits
}

/// How far ticks are apart if there are about `count` between `from` and `to`: 1, 2 or 5
/// times a power of ten.
fn step(from: f64, to: f64, count: usize) -> f64 {
    let least = (to - from) / count.max(1) as f64;
    let power = 10f64.powf(least.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|digit| digit * power)
        .find(|step| *step >= least * (1.0 - 1e-9))
        .unwrap_or(10.0 * power)
}

/// 1, 2 or 5 times a power of ten, the largest up to `number`.
fn power_below(number: f64) -> f64 {
    let power = 10f64.powf(number.log10().floor());
    [5.0, 2.0, 1.0]
        .into_iter()
        .map(|digit| digit * power)
        .find(|n| *n <= number * (1.0 + 1e-9))
        .unwrap_or(power)
}

/// 1, 2 or 5 times a power of ten, the smallest from `number`.
fn power_above(number: f64) -> f64 {
    let power = 10f64.powf(number.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|digit| digit * power)
        .find(|n| *n >= number * (1.0 - 1e-9))
        .unwrap_or(10.0 * power)
}

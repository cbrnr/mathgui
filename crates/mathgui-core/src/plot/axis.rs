//! An axis: its limits, its unit and its ticks.

use crate::ast::Unit;
use crate::units::{self, Dim};
use crate::value::format_real;

/// How many ticks an axis has at most if its step is given.
pub(super) const MOST_TICKS: usize = 100;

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
    /// How far ticks are apart if that is given, in the axis's unit; on a logarithmic axis, by
    /// what factor.
    given: Option<f64>,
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
    /// Which multiple of the step it is, or on a logarithmic axis which power.
    pub nth: i64,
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
            given: None,
        }
    }

    /// Has its ticks `step` apart, in SI units, or by that factor if it is logarithmic.
    pub(super) fn set_step(&mut self, step: f64) {
        self.given = Some(if self.log { step } else { step / self.factor });
    }

    /// Whether how far its ticks are apart is given.
    pub fn is_step_given(&self) -> bool {
        self.given.is_some()
    }

    /// Whether the step given makes too many ticks, so that the axis has its own.
    pub(super) fn is_too_fine(&self) -> bool {
        self.given.is_some() && self.given_between(self.from, self.to).is_none()
    }

    /// The step given, unless it makes too many ticks between `from` and `to`.
    fn given_between(&self, from: f64, to: f64) -> Option<f64> {
        self.given.filter(|step| {
            let steps = if self.log {
                (to.log10() - from.log10()) / step.log10()
            } else {
                (to - from) / step
            };
            steps <= MOST_TICKS as f64
        })
    }

    /// How far ticks are apart between `from` and `to` on an axis that isn't logarithmic.
    fn apart(&self, from: f64, to: f64) -> f64 {
        let given = self.given_between(from, to);
        given.unwrap_or_else(|| step(from, to, self.count))
    }

    /// How far its ticks are apart and the unit of that, as the step would be given; none for a
    /// logarithmic axis whose ticks aren't by one factor. A temperature's is in K, as 5 °C is
    /// not how far two temperatures are apart.
    pub fn step(&self) -> Option<(f64, Option<Unit>)> {
        if self.log {
            let step = self.given_between(self.from, self.to);
            let (few, every) = self.decades();
            return step
                .or_else(|| (!few).then(|| 10f64.powi(every as i32)))
                .map(|factor| (factor, None));
        }
        let step = self.apart(self.from, self.to);
        if self.offset == 0.0 {
            return Some((step, self.unit.clone()));
        }
        let dim = self.unit.as_ref().and_then(units::scale)?.dim;
        Some((step * self.factor, units::default_unit(dim)))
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
                self.outward_powers(from, to)
            } else {
                outward(from, to, |from, to| self.apart(from, to))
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
        let step = self.apart(self.from, self.to);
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
                nth: i,
                label: format_real(at / 10f64.powi(exponent)),
            }
        });
        (ticks.collect(), exponent)
    }

    /// The limits outward from `from` and `to` on a logarithmic axis: powers of the factor
    /// given, or 1, 2 or 5 times powers of ten.
    fn outward_powers(&self, from: f64, to: f64) -> (f64, f64) {
        let powers = self.given_between(from, to).map(|factor| {
            let power = |number: f64| number.log10() / factor.log10();
            let first = (power(from) + 1e-9).floor();
            let last = (power(to) - 1e-9).ceil().max(first + 1.0);
            (factor.powf(first), factor.powf(last))
        });
        // A large factor may go beyond any number.
        powers
            .filter(|(low, high)| low.is_normal() && high.is_finite())
            .unwrap_or_else(|| (power_below(from), power_above(to)))
    }

    /// The powers of ten below and above its limits.
    fn around(&self) -> (i32, i32) {
        (
            self.from.log10().floor() as i32,
            self.to.log10().ceil() as i32,
        )
    }

    /// Whether a logarithmic axis goes through so few powers of ten that there are ticks between
    /// them, and else every how many of them it has a tick.
    fn decades(&self) -> (bool, usize) {
        let (low, high) = self.around();
        let decades = (high - low).max(1) as usize;
        let every = decades.div_ceil(self.count.max(2)).max(1);
        (decades * 3 <= self.count.max(4), every)
    }

    /// The marks of a logarithmic axis: powers of the factor given; else powers of ten, or 1, 2
    /// and 5 times those if there are few.
    fn powers(&self) -> Vec<Tick> {
        let (from, to) = (self.from * (1.0 - 1e-9), self.to * (1.0 + 1e-9));
        if let Some(factor) = self.given_between(self.from, self.to) {
            let power = |number: f64| number.log10() / factor.log10();
            let first = (power(self.from) - 1e-9).ceil() as i64;
            let last = (power(self.to) + 1e-9).floor() as i64;
            // How many powers of ten a step is, if it is whole ones.
            let tens = factor.log10();
            let whole = (tens - tens.round()).abs() < 1e-9;
            let tens = tens.round() as i64;
            let short = [first, last].iter().all(|n| (-3..=3).contains(&(n * tens)));
            return (first..=last)
                .map(|nth| {
                    let at = factor.powf(nth as f64);
                    let power = nth * tens;
                    let label = if whole && !short {
                        format!("1e{power}")
                    } else {
                        format_real(at)
                    };
                    Tick { at, nth, label }
                })
                .collect();
        }
        let (low, high) = self.around();
        let (few, every) = self.decades();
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
                nth: i64::from(power),
                label: if few {
                    format_real(at)
                } else {
                    format!("1e{power}")
                },
            })
            .collect()
    }
}

/// The limits outward from `from` and `to` that are ticks, as far apart as `step` says for
/// limits.
fn outward(from: f64, to: f64, step: impl Fn(f64, f64) -> f64) -> (f64, f64) {
    let mut limits = (from, to);
    // Limits further apart may take longer steps.
    for _ in 0..4 {
        let step = step(limits.0, limits.1);
        // Rounding doesn't add a step.
        let first = (from / step + 1e-9).floor();
        // Next to a step far larger than they are apart, both limits are at one tick.
        let last = (to / step - 1e-9).ceil().max(first + 1.0);
        let next = (first * step, last * step);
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

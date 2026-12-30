//! Units: their names and what they are in SI, dimensions, and the unit a result is shown in
//! when none is asked for.
//!
//! A unit is written after a number (`5 m`, `9.81 m/s^2`), so its names are not names of
//! the language: `m`, `s` and `A` stay free for variables. The SI units and the units used
//! with them take a prefix (`km`, `µs`, `kWh`; `u` is micro too, `um`); `°C` and `°F` are
//! temperatures (`20 °C` is 293.15 K) and stand alone. Angles have no dimension: `rad` is 1,
//! `deg` and `°` are π/180. `%` is 1/100.
//!
//! Amounts of data have a dimension of their own, so that they don't mix with plain numbers.
//! `B` and `bit` take the prefixes from kilo up, powers of 1000 as anywhere, and alone the
//! binary ones, powers of 1024: `kB` is 1000 B, `KiB` 1024 B. There is no `KB`, which some
//! write for either, nor `dB`, which would be read as decibel.

use std::f64::consts::PI;

use crate::ast::Unit;
use crate::commands::{ANGLE, EACH_OVER, TRANSPOSE};
use crate::rows::{Node, Row};
use crate::value::format_real;

/// The powers of the base units a quantity has: the seven of the SI, m, kg, s, A, K, mol, and
/// cd, and the byte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Dim(pub [i32; BASES]);

/// How many base units there are.
const BASES: usize = 8;

/// The base units, in the order of a [`Dim`]'s powers.
const BASE: [&str; BASES] = ["m", "kg", "s", "A", "K", "mol", "cd", "B"];

/// The order base units are written in when a result is shown in them: kg·m/s².
const SHOWN_ORDER: [usize; BASES] = [7, 1, 0, 2, 3, 4, 5, 6];

/// The largest power of a base unit a quantity can have.
const MAX_POWER: i64 = 1000;

impl Dim {
    /// No dimension: a plain number.
    pub const NONE: Dim = Dim([0; BASES]);

    pub fn is_none(self) -> bool {
        self == Dim::NONE
    }

    /// The dimension of a product; `None` if a power grows too large.
    pub fn times(self, other: Dim) -> Option<Dim> {
        self.combine(other, 1)
    }

    /// The dimension of a quotient; `None` if a power grows too large.
    pub fn over(self, other: Dim) -> Option<Dim> {
        self.combine(other, -1)
    }

    fn combine(self, other: Dim, sign: i64) -> Option<Dim> {
        let mut powers = [0; BASES];
        for (i, power) in powers.iter_mut().enumerate() {
            *power = bounded(i64::from(self.0[i]) + sign * i64::from(other.0[i]))?;
        }
        Some(Dim(powers))
    }

    /// The dimension raised to `exponent`; `None` unless every power stays whole (`m^2` to
    /// the 1/2 is m, `m` to the 1/2 is none) and not too large.
    pub fn pow(self, exponent: f64) -> Option<Dim> {
        let mut powers = [0; BASES];
        for (i, power) in powers.iter_mut().enumerate() {
            let raised = f64::from(self.0[i]) * exponent;
            let whole = raised.round();
            if (raised - whole).abs() > 1e-9 || whole.abs() > MAX_POWER as f64 {
                return None;
            }
            *power = whole as i32;
        }
        Some(Dim(powers))
    }
}

/// `power`, if it is not too large.
fn bounded(power: i64) -> Option<i32> {
    (power.abs() <= MAX_POWER).then_some(power as i32)
}

/// What a unit is in SI: a value `x` in it is `(x + offset) * factor` in the SI units of
/// `dim`. Only temperatures in °C and °F have an offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub factor: f64,
    pub dim: Dim,
    pub offset: f64,
}

const fn dim(m: i32, kg: i32, s: i32, a: i32, k: i32, mol: i32, cd: i32) -> Dim {
    Dim([m, kg, s, a, k, mol, cd, 0])
}

const NONE: Dim = Dim::NONE;
const LENGTH: Dim = dim(1, 0, 0, 0, 0, 0, 0);
const MASS: Dim = dim(0, 1, 0, 0, 0, 0, 0);
const TIME: Dim = dim(0, 0, 1, 0, 0, 0, 0);
const AREA: Dim = dim(2, 0, 0, 0, 0, 0, 0);
const VOLUME: Dim = dim(3, 0, 0, 0, 0, 0, 0);
const SPEED: Dim = dim(1, 0, -1, 0, 0, 0, 0);
const FREQUENCY: Dim = dim(0, 0, -1, 0, 0, 0, 0);
const FORCE: Dim = dim(1, 1, -2, 0, 0, 0, 0);
const PRESSURE: Dim = dim(-1, 1, -2, 0, 0, 0, 0);
const ENERGY: Dim = dim(2, 1, -2, 0, 0, 0, 0);
const POWER: Dim = dim(2, 1, -3, 0, 0, 0, 0);
const CHARGE: Dim = dim(0, 0, 1, 1, 0, 0, 0);
const VOLTAGE: Dim = dim(2, 1, -3, -1, 0, 0, 0);
const CAPACITANCE: Dim = dim(-2, -1, 4, 2, 0, 0, 0);
const RESISTANCE: Dim = dim(2, 1, -3, -2, 0, 0, 0);
const CONDUCTANCE: Dim = dim(-2, -1, 3, 2, 0, 0, 0);
const FLUX: Dim = dim(2, 1, -2, -1, 0, 0, 0);
const FLUX_DENSITY: Dim = dim(0, 1, -2, -1, 0, 0, 0);
const INDUCTANCE: Dim = dim(2, 1, -2, -2, 0, 0, 0);
const TEMPERATURE: Dim = dim(0, 0, 0, 0, 1, 0, 0);
const DOSE: Dim = dim(2, 0, -2, 0, 0, 0, 0);
const LUMINOUS: Dim = dim(0, 0, 0, 0, 0, 0, 1);
const ILLUMINANCE: Dim = dim(-2, 0, 0, 0, 0, 0, 1);
const DATA: Dim = Dim([0, 0, 0, 0, 0, 0, 0, 1]);

/// The prefixes a unit takes.
#[derive(Clone, Copy, PartialEq)]
enum Takes {
    Nothing,
    /// [`PREFIXES`].
    All,
    /// Those of [`PREFIXES`] from kilo up, and [`BINARY_PREFIXES`].
    Data,
}

/// A unit's name, its factor and dimension in SI, and the prefixes it takes.
struct Named {
    name: &'static str,
    factor: f64,
    dim: Dim,
    takes: Takes,
}

const fn si(name: &'static str, factor: f64, dim: Dim) -> Named {
    Named {
        name,
        factor,
        dim,
        takes: Takes::All,
    }
}

const fn plain(name: &'static str, factor: f64, dim: Dim) -> Named {
    Named {
        name,
        factor,
        dim,
        takes: Takes::Nothing,
    }
}

const fn data(name: &'static str, factor: f64) -> Named {
    Named {
        name,
        factor,
        dim: DATA,
        takes: Takes::Data,
    }
}

/// The pound in kilograms and the standard acceleration of gravity, for the pound-force.
const POUND: f64 = 0.453_592_37;
const GRAVITY: f64 = 9.806_65;
const INCH: f64 = 0.0254;

/// The units, but for °C and °F (see [`temperature`]).
const UNITS: &[Named] = &[
    // The base units; the kilogram is the gram with its prefix.
    si("m", 1.0, LENGTH),
    si("g", 1e-3, MASS),
    si("s", 1.0, TIME),
    si("A", 1.0, dim(0, 0, 0, 1, 0, 0, 0)),
    si("K", 1.0, TEMPERATURE),
    si("mol", 1.0, dim(0, 0, 0, 0, 0, 1, 0)),
    si("cd", 1.0, LUMINOUS),
    // Derived units.
    si("Hz", 1.0, FREQUENCY),
    si("N", 1.0, FORCE),
    si("Pa", 1.0, PRESSURE),
    si("J", 1.0, ENERGY),
    si("W", 1.0, POWER),
    si("C", 1.0, CHARGE),
    si("V", 1.0, VOLTAGE),
    si("F", 1.0, CAPACITANCE),
    si("\u{3A9}", 1.0, RESISTANCE),
    si("\u{2126}", 1.0, RESISTANCE),
    si("ohm", 1.0, RESISTANCE),
    si("S", 1.0, CONDUCTANCE),
    si("Wb", 1.0, FLUX),
    si("T", 1.0, FLUX_DENSITY),
    si("H", 1.0, INDUCTANCE),
    si("lm", 1.0, LUMINOUS),
    si("lx", 1.0, ILLUMINANCE),
    si("Bq", 1.0, FREQUENCY),
    si("Gy", 1.0, DOSE),
    si("Sv", 1.0, DOSE),
    si("rad", 1.0, NONE),
    plain("sr", 1.0, NONE),
    plain("deg", PI / 180.0, NONE),
    plain("\u{B0}", PI / 180.0, NONE),
    plain("%", 0.01, NONE),
    // Units used with the SI.
    si("L", 1e-3, VOLUME),
    si("l", 1e-3, VOLUME),
    plain("min", 60.0, TIME),
    plain("h", 3600.0, TIME),
    plain("d", 86400.0, TIME),
    plain("t", 1000.0, MASS),
    plain("ha", 1e4, AREA),
    si("bar", 1e5, PRESSURE),
    plain("atm", 101_325.0, PRESSURE),
    plain("mmHg", 133.322_387_415, PRESSURE),
    si("eV", 1.602_176_634e-19, ENERGY),
    si("Wh", 3600.0, ENERGY),
    si("Ah", 3600.0, CHARGE),
    si("cal", 4.184, ENERGY),
    // Amounts of data.
    data("B", 1.0),
    data("bit", 0.125),
    // Imperial and US customary units.
    plain("in", INCH, LENGTH),
    plain("ft", 12.0 * INCH, LENGTH),
    plain("yd", 36.0 * INCH, LENGTH),
    plain("mi", 63_360.0 * INCH, LENGTH),
    plain("nmi", 1852.0, LENGTH),
    plain("lb", POUND, MASS),
    plain("oz", POUND / 16.0, MASS),
    plain("lbf", POUND * GRAVITY, FORCE),
    plain("psi", POUND * GRAVITY / (INCH * INCH), PRESSURE),
    plain("gal", 231.0 * INCH * INCH * INCH, VOLUME),
    plain("mph", 63_360.0 * INCH / 3600.0, SPEED),
    plain("kn", 1852.0 / 3600.0, SPEED),
    plain("hp", 550.0 * 12.0 * INCH * POUND * GRAVITY, POWER),
    plain("BTU", 1_055.055_852_62, ENERGY),
];

/// The prefixes and their factors.
const PREFIXES: &[(&str, f64)] = &[
    ("Q", 1e30),
    ("R", 1e27),
    ("Y", 1e24),
    ("Z", 1e21),
    ("E", 1e18),
    ("P", 1e15),
    ("T", 1e12),
    ("G", 1e9),
    ("M", 1e6),
    ("k", 1e3),
    ("h", 1e2),
    ("da", 1e1),
    ("d", 1e-1),
    ("c", 1e-2),
    ("m", 1e-3),
    ("\u{B5}", 1e-6),
    ("\u{3BC}", 1e-6),
    ("u", 1e-6),
    ("n", 1e-9),
    ("p", 1e-12),
    ("f", 1e-15),
    ("a", 1e-18),
    ("z", 1e-21),
    ("y", 1e-24),
    ("r", 1e-27),
    ("q", 1e-30),
];

/// The binary prefixes and their factors.
const BINARY_PREFIXES: &[(&str, f64)] = &[
    ("Ei", (1_u64 << 60) as f64),
    ("Pi", (1_u64 << 50) as f64),
    ("Ti", (1_u64 << 40) as f64),
    ("Gi", (1_u64 << 30) as f64),
    ("Mi", (1_u64 << 20) as f64),
    ("Ki", (1_u64 << 10) as f64),
];

/// The names [`temperature`] knows.
const TEMPERATURES: [&str; 4] = ["\u{B0}C", "\u{B0}F", "degC", "degF"];

/// °C and °F, also written `degC` and `degF`: temperatures, with an offset.
fn temperature(name: &str) -> Option<Scale> {
    let (factor, offset) = match name {
        "\u{B0}C" | "degC" => (1.0, 273.15),
        "\u{B0}F" | "degF" => (5.0 / 9.0, 459.67),
        _ => return None,
    };
    Some(Scale {
        factor,
        dim: TEMPERATURE,
        offset,
    })
}

/// What the unit `name` is in SI: a unit of [`UNITS`], or one of them that takes a prefix
/// with its prefix, or a temperature.
pub fn lookup(name: &str) -> Option<Scale> {
    let unit = |factor: f64, dim: Dim| Scale {
        factor,
        dim,
        offset: 0.0,
    };
    if let Some(named) = UNITS.iter().find(|u| u.name == name) {
        return Some(unit(named.factor, named.dim));
    }
    if let Some(scale) = temperature(name) {
        return Some(scale);
    }
    let (_, factor, named) = with_prefix(name)?;
    Some(unit(factor * named.factor, named.dim))
}

/// The prefix, its factor and the unit that `name` is made of, if the unit takes the prefix.
fn with_prefix(name: &str) -> Option<(&'static str, f64, &'static Named)> {
    let find = |prefixes: &'static [(&'static str, f64)], takes: fn(Takes, f64) -> bool| {
        prefixes.iter().find_map(|&(prefix, factor)| {
            let rest = name.strip_prefix(prefix)?;
            let named = UNITS.iter().find(|u| u.name == rest)?;
            takes(named.takes, factor).then_some((prefix, factor, named))
        })
    };
    find(PREFIXES, |takes, factor| match takes {
        Takes::Nothing => false,
        Takes::All => true,
        Takes::Data => factor >= 1e3,
    })
    .or_else(|| find(BINARY_PREFIXES, |takes, _| takes == Takes::Data))
}

/// The units' names, all of them, and whether each takes a prefix.
pub fn names() -> impl Iterator<Item = (&'static str, bool)> {
    let units = UNITS.iter().map(|u| (u.name, u.takes != Takes::Nothing));
    units.chain(TEMPERATURES.map(|name| (name, false)))
}

/// The prefixes and their factors.
pub fn prefixes() -> impl Iterator<Item = (&'static str, f64)> {
    PREFIXES.iter().copied()
}

/// The prefixes that only units of data take, and their factors.
pub fn binary_prefixes() -> impl Iterator<Item = (&'static str, f64)> {
    BINARY_PREFIXES.iter().copied()
}

/// The prefix and the unit that `name` is made of: `k` and `Pa` for `kPa`; `None` where it
/// is a unit itself, or none.
pub fn split(name: &str) -> Option<(&'static str, &'static str)> {
    if names().any(|(unit, _)| unit == name) {
        return None;
    }
    with_prefix(name).map(|(prefix, _, named)| (prefix, named.name))
}

/// What one of the unit `name` is in SI units: `0.0254 m` for `in`, `1 kg*m/s^2` for `N`;
/// `None` where that says nothing (a base unit, the radian) and for a temperature with an
/// offset.
pub fn in_si(name: &str) -> Option<String> {
    let Scale {
        factor,
        dim,
        offset,
    } = lookup(name)?;
    if offset != 0.0 || factor == 1.0 && (dim.is_none() || BASE.contains(&name)) {
        return None;
    }
    let number = format_real(factor);
    // A unit that is one of the SI's itself is shown in the base units.
    let unit = if factor == 1.0 {
        base_unit(dim)
    } else {
        default_unit(dim).unwrap_or_else(|| base_unit(dim))
    };
    let space = if unit.factors.is_empty() { "" } else { " " };
    Some(format!("{number}{space}{unit}"))
}

/// Whether `name` is a unit.
pub fn is_unit(name: &str) -> bool {
    lookup(name).is_some()
}

/// Whether `unit` is a unit of an angle, alone: `°`, `deg`, `rad`, `mrad`.
pub fn is_angle(unit: &Unit) -> bool {
    match unit.factors.as_slice() {
        [(name, 1)] => {
            !matches!(name.as_str(), "sr" | "%") && lookup(name).is_some_and(|s| s.dim.is_none())
        }
        _ => false,
    }
}

/// Whether `name` is a unit with an offset, °C or °F, which stands alone.
pub fn has_offset(name: &str) -> bool {
    temperature(name).is_some()
}

/// What `unit` is in SI; `None` if a name is no unit or a power grows too large. A unit
/// with an offset keeps it only where it stands alone (the parser allows it only there).
pub fn scale(unit: &Unit) -> Option<Scale> {
    if let [(name, 1)] = unit.factors.as_slice() {
        return lookup(name);
    }
    let mut total = Scale {
        factor: 1.0,
        dim: Dim::NONE,
        offset: 0.0,
    };
    for (name, power) in &unit.factors {
        let scale = lookup(name)?;
        total.factor *= scale.factor.powi(*power);
        total.dim = total.dim.times(scale.dim.pow(f64::from(*power))?)?;
    }
    Some(total)
}

/// Derived units a result is shown in where its dimension is theirs.
const DERIVED: &[&str] = &[
    "N", "Pa", "J", "W", "C", "V", "F", "\u{3A9}", "S", "Wb", "T", "H",
];

/// The unit a quantity of `dim` is shown in when no other is asked for: a derived SI unit
/// whose dimension it is (`N`, `J`), or else SI base units (`kg*m^2/s`); none for a
/// number without dimension.
pub fn default_unit(dim: Dim) -> Option<Unit> {
    if dim.is_none() {
        return None;
    }
    if let Some(name) = DERIVED
        .iter()
        .find(|n| lookup(n).is_some_and(|s| s.dim == dim))
    {
        return Some(Unit::named(name));
    }
    Some(base_unit(dim))
}

/// `dim` as a unit of the SI base units.
fn base_unit(dim: Dim) -> Unit {
    let factors = SHOWN_ORDER
        .iter()
        .filter(|&&i| dim.0[i] != 0)
        .map(|&i| (BASE[i].to_owned(), dim.0[i]))
        .collect();
    Unit::new(factors)
}

/// The prefixes results are shown with, smallest first: those in steps of a thousand that are
/// common.
const SHOWN_PREFIXES: [&str; 11] = ["f", "p", "n", "\u{B5}", "m", "", "k", "M", "G", "T", "P"];

/// `unit`, one [`default_unit`] gave, with the prefixes a result may have, and what each is
/// in SI, smallest first; none for a unit of several, or with a power. Those nobody writes are
/// left out: times and temperatures have none above 1 (3600 s), lengths none above km, and
/// masses go up to kg; data have none below 1.
pub fn prefixed(unit: &Unit) -> Vec<(Unit, f64)> {
    let [(name, 1)] = unit.factors.as_slice() else {
        return Vec::new();
    };
    let (name, last) = match name.as_str() {
        "kg" => ("g", "k"),
        "m" => ("m", "k"),
        "s" | "K" => (name.as_str(), ""),
        name => (name, "P"),
    };
    let end = SHOWN_PREFIXES.iter().position(|&p| p == last);
    SHOWN_PREFIXES[..=end.unwrap_or(SHOWN_PREFIXES.len() - 1)]
        .iter()
        .filter_map(|prefix| {
            let name = format!("{prefix}{name}");
            let factor = lookup(&name)?.factor;
            Some((Unit::named(&name), factor))
        })
        .collect()
}

/// Which nodes of `row` belong to a unit after a number, as the parser reads them: a unit
/// name right after a number or a `)` (`5m`, `4iΩ`, `(3 - 4i)Ω`), or a fraction or
/// parentheses that hold only units (`5` m over s); then its powers, and units after `*`
/// or `/`. A degree sign (`°`, `°C`) is a unit anywhere, and so is all after `=` that is
/// a unit (`v = km/h`, `Z = ∠ kΩ`). The layout sets units upright, a
/// little apart from their number.
pub fn unit_nodes(row: &Row) -> Vec<bool> {
    unit_roles(row).iter().map(Option::is_some).collect()
}

/// Whose unit a node is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The number's before it, or the one a value is shown in.
    Number,
    /// That of a number in polar form, after its angle: the `V` of `230∠30° V`.
    Polar,
}

/// Which nodes of `row` belong to a unit, as [`unit_nodes`] says, and whose unit it is.
pub fn unit_roles(row: &Row) -> Vec<Option<Role>> {
    unit_roles_in(row, false)
}

/// Whether `nodes` end with a 10 whose `power` belongs to a number: after a cross, or after a
/// number and a product's sign, where the parser reads `4*10^-3 m` as one quantity.
fn ends_scaled(nodes: &[Node], power: &Row) -> bool {
    let before = |end: usize| -> Option<char> {
        match nodes.get(end.checked_sub(1)?)? {
            Node::Char(c) => Some(*c),
            _ => None,
        }
    };
    let spaces = |mut end: usize| {
        while before(end) == Some(' ') {
            end -= 1;
        }
        end
    };
    let digits = |mut end: usize| {
        while before(end).is_some_and(|c| c.is_ascii_digit()) {
            end -= 1;
        }
        end
    };
    let mut end = spaces(nodes.len());
    if before(end) != Some('0') || before(end - 1) != Some('1') {
        return false;
    }
    end = spaces(end - 2);
    match before(end) {
        Some('\u{D7}') => return true,
        Some('*' | '\u{B7}' | '\u{22C5}') => end = spaces(end - 1),
        _ => return false,
    }
    let whole = power.nodes.iter().enumerate().all(|(i, node)| match node {
        Node::Char('-' | '\u{2212}') => i == 0 && power.len() > 1,
        Node::Char(c) => c.is_ascii_digit(),
        _ => false,
    });
    if !whole || power.is_empty() {
        return false;
    }
    // The number before the sign: digits, a point, an exponent.
    let number = |end: usize| {
        let mut start = digits(end);
        if before(start) == Some('.') && before(start - 1) != Some('.') {
            start = digits(start - 1);
        }
        start
    };
    let mut start = number(end);
    if start == end {
        return false;
    }
    let sign = usize::from(matches!(before(start), Some('+' | '-')));
    if matches!(before(start - sign), Some('e' | 'E')) {
        let mantissa = start - sign - 1;
        if number(mantissa) < mantissa {
            start = number(mantissa);
        }
    }
    if before(start).is_some_and(|c| c.is_alphanumeric() || c == '_') {
        return false;
    }
    start = spaces(start);
    while matches!(before(start), Some('-' | '\u{2212}' | '+')) {
        start = spaces(start - 1);
    }
    !matches!(
        before(start),
        Some('/' | '\u{F7}' | '^' | ANGLE | EACH_OVER)
    )
}

/// As [`unit_roles`], in a row that is a case's condition where `condition` says so: there
/// `=` compares, and what follows is a value (`x = m`), not the unit one is shown in.
pub fn unit_roles_in(row: &Row, condition: bool) -> Vec<Option<Role>> {
    let nodes = &row.nodes;
    let char_at = |i: usize| match nodes.get(i) {
        Some(Node::Char(c)) => Some(*c),
        _ => None,
    };
    let letter =
        |i: usize| char_at(i).is_some_and(|c| c.is_alphabetic() || matches!(c, '\u{B0}' | '%'));
    // The end of the unit name that starts at `i`: letters, `°` only first, or `%`.
    let name_end = |i: usize| {
        let mut end = i + 1;
        if char_at(i) == Some('%') {
            return end;
        }
        // `°C` and `°F`; any other letter after `°` is a unit of its own (`30°V`).
        if char_at(i) == Some('\u{B0}') {
            let temperature = matches!(char_at(end), Some('C' | 'F'))
                && !char_at(end + 1).is_some_and(char::is_alphanumeric);
            return end + usize::from(temperature);
        }
        while char_at(end).is_some_and(char::is_alphabetic) {
            end += 1;
        }
        end
    };
    let name = |range: std::ops::Range<usize>| -> String { range.filter_map(char_at).collect() };
    // Whether the letters ending at `end` go on as a longer name, which is no unit: `h_max`
    // (a subscript, or `_` in text mode's text), `m2`.
    let goes_on = |end: usize| {
        matches!(nodes.get(end), Some(Node::Sub(_)))
            || char_at(end).is_some_and(|c| c.is_alphanumeric() || c == '_')
    };
    // A structure holding only units.
    let group = |i: usize| {
        matches!(nodes.get(i), Some(Node::Frac { .. } | Node::Paren(_)))
            && crate::parse::parse_unit(&Row::new(vec![nodes[i].clone()]).linear()).is_ok()
    };
    // Whether the `e` at `i` begins a number's exponent.
    let digit = |i: usize| char_at(i).is_some_and(|c| c.is_ascii_digit());
    let exponent = |i: usize| {
        matches!(char_at(i), Some('e' | 'E'))
            && (digit(i + 1) || matches!(char_at(i + 1), Some('+' | '-')) && digit(i + 2))
    };
    // A structure that may be a unit.
    let child = |i: usize| matches!(nodes.get(i), Some(Node::Frac { .. } | Node::Paren(_)));
    let mut units = vec![None; nodes.len()];
    let mut i = 0;
    // Whether the node before `i` ends a number, and whether it ends a unit.
    let mut after_number = false;
    let mut after_unit = false;
    // Whether the node before `i` is in an angle, after `∠`, and whose unit comes next.
    let mut angle = false;
    let mut role = Some(Role::Number);
    while i < nodes.len() {
        let node = &nodes[i];
        if after_unit {
            if matches!(node, Node::Sup(_)) {
                units[i] = role;
                i += 1;
                continue;
            }
            if matches!(char_at(i), Some('*' | '/' | '\u{B7}' | '\u{22C5}')) {
                let next = i + 1;
                if letter(next) {
                    let end = name_end(next);
                    let called = matches!(
                        nodes.get(end),
                        Some(Node::Paren(_) | Node::Index(_) | Node::Char('.' | TRANSPOSE))
                    );
                    if !called && !goes_on(end) && crate::units::is_unit(&name(next..end)) {
                        units[i..end].iter_mut().for_each(|u| *u = role);
                        i = end;
                        continue;
                    }
                } else if group(next)
                    && !matches!(
                        nodes.get(next + 1),
                        Some(Node::Index(_) | Node::Char(TRANSPOSE))
                    )
                {
                    units[i] = role;
                    units[next] = role;
                    i = next + 1;
                    continue;
                }
            }
            after_unit = false;
        }
        // The unit a value is shown in: `v = km/h`.
        let shown = i + 1 + usize::from(char_at(i + 1) == Some(ANGLE));
        if !condition
            && char_at(i) == Some('=')
            && shown < nodes.len()
            && crate::parse::parse_unit(&Row::new(nodes[shown..].to_vec()).linear()).is_ok()
        {
            role = Some(Role::Number);
            units[shown..].iter_mut().for_each(|u| *u = role);
            break;
        }
        // A degree sign begins a unit wherever it is: `°C` in the palette.
        if !after_number && char_at(i) == Some('\u{B0}') {
            let end = name_end(i);
            units[i..end].iter_mut().for_each(|u| *u = role);
            after_unit = true;
            i = end;
            continue;
        }
        if after_number && angle && (letter(i) && !exponent(i) || child(i)) {
            // The angle's own unit, or else the whole number's.
            if letter(i) {
                let end = match char_at(i) {
                    Some('\u{B0}') => i + 1,
                    _ => name_end(i),
                };
                let own = is_angle(&Unit::named(&name(i..end)));
                if own && (char_at(i) == Some('\u{B0}') || !goes_on(end)) {
                    units[i..end].iter_mut().for_each(|u| *u = role);
                    i = end;
                }
            }
            angle = false;
            role = Some(Role::Polar);
            if i >= nodes.len() {
                break;
            }
        }
        if after_number {
            if letter(i) {
                let end = name_end(i);
                let written = name(i..end);
                // `4iΩ`: the imaginary unit, then a unit; but `4in` is inches.
                let start = match written.strip_prefix(['i', 'j']) {
                    Some(rest) if !is_unit(&written) && is_unit(rest) => i + 1,
                    _ => i,
                };
                if !goes_on(end) && is_unit(&name(start..end)) {
                    units[start..end].iter_mut().for_each(|u| *u = role);
                    after_unit = true;
                    after_number = false;
                    i = end;
                    continue;
                }
            } else if group(i) {
                units[i] = role;
                after_unit = true;
                after_number = false;
                i += 1;
                continue;
            }
        }
        match node {
            // Spaces change nothing.
            Node::Char(' ') => {}
            // `2e5`: the exponent of a number.
            Node::Char('e' | 'E') if after_number && exponent(i) => {
                i += 1;
                while char_at(i + 1).is_some_and(|c| c.is_ascii_digit() || c == '+' || c == '-') {
                    i += 1;
                }
            }
            // A name, digits and all.
            Node::Char(c) if c.is_alphabetic() => {
                while char_at(i + 1).is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    i += 1;
                }
                after_number = false;
            }
            // The point of `sin.(v)` and `v.^2` is no number's.
            Node::Char('.') if !digit(i + 1) && !(i > 0 && digit(i - 1)) => after_number = false,
            Node::Char(c) => {
                after_number = c.is_ascii_digit() || matches!(c, '.' | ')');
                // An angle goes on through its sign and its number, no further.
                let sign =
                    matches!(c, '-' | '\u{2212}' | '+') && i > 0 && char_at(i - 1) == Some(ANGLE);
                angle = *c == ANGLE || angle && (after_number || sign || *c == '\u{D7}');
                if !after_number {
                    role = Some(Role::Number);
                }
            }
            // A power of ten, 1.5×10⁹, or 1.5·10⁹ as typed.
            Node::Sup(power) => after_number = ends_scaled(&nodes[..i], power),
            Node::Paren(_) | Node::Matrix(_) => after_number = true,
            _ => after_number = false,
        }
        i += 1;
    }
    units
}

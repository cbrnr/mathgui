//! What people look up is what the language has.

use std::collections::BTreeSet;

use mathgui_core::eval::Scope;
use mathgui_core::parse::{parse, parse_unit};
use mathgui_core::reference::{
    BINARY_PREFIXES, CONSTANTS, FUNCTIONS, PHYSICAL, PREFIXES, UNITS, printed,
};
use mathgui_core::{builtins, units, value};

#[test]
fn every_unit_and_prefix_is_described_once() {
    let described: Vec<&str> = UNITS
        .iter()
        .flat_map(|group| group.units)
        .flat_map(|unit| unit.names)
        .copied()
        .collect();
    let names: BTreeSet<&str> = units::names().map(|(name, _)| name).collect();
    assert_eq!(described.iter().copied().collect::<BTreeSet<_>>(), names);
    assert_eq!(described.len(), names.len());

    let described: Vec<(&str, f64)> = PREFIXES
        .iter()
        .flat_map(|p| p.names.iter().map(|&name| (name, p.power)))
        .map(|(name, power)| (name, format!("1e{power}").parse().expect("a number")))
        .collect();
    assert_eq!(described, units::prefixes().collect::<Vec<_>>());

    let described: Vec<(&str, f64)> = BINARY_PREFIXES
        .iter()
        .flat_map(|p| p.names.iter().map(|&name| (name, 2f64.powi(p.power))))
        .collect();
    assert_eq!(described, units::binary_prefixes().collect::<Vec<_>>());
}

#[test]
fn names_of_one_unit_mean_the_same() {
    for unit in UNITS.iter().flat_map(|group| group.units) {
        let example = unit.prefixed.and_then(units::split);
        let takes = units::names().find(|(name, _)| *name == unit.names[0]);
        assert_eq!(takes.map(|(_, p)| p), Some(example.is_some()), "{unit:?}");
        assert!(example.is_none_or(|(_, name)| name == unit.names[0]));
        for name in unit.names {
            assert_eq!(units::lookup(name), units::lookup(unit.names[0]), "{name}");
        }
    }
}

/// The words in the source of the built-ins that are written as names.
fn quoted() -> BTreeSet<&'static str> {
    include_str!("../../src/builtins.rs").split('"').collect()
}

#[test]
fn every_constant_and_function_is_described() {
    let functions = || FUNCTIONS.iter().flat_map(|group| group.functions);
    for function in functions() {
        assert!(builtins::is_function(function.name), "{}", function.name);
        assert!(function.usage.starts_with(function.name));
    }
    for constant in CONSTANTS {
        let value = builtins::constant(constant.name).expect("a constant");
        let shown = constant.value.trim_end_matches('…');
        assert!(value.number.re.to_string().starts_with(shown));
    }
    for name in quoted() {
        if builtins::is_function(name) {
            assert!(functions().any(|f| f.name == name), "{name}");
        } else if builtins::constant(name).is_some() {
            assert!(CONSTANTS.iter().any(|c| c.name == name), "{name}");
        }
    }
    for name in ["integral", "root", "derivative"] {
        assert!(functions().any(|f| f.name == name), "{name}");
    }
}

#[test]
fn a_functions_use_is_read_as_written() {
    for function in FUNCTIONS.iter().flat_map(|group| group.functions) {
        let usage = function.usage.replace(", …", "");
        let statement = parse(&usage).unwrap_or_else(|e| panic!("{usage}: {e}"));
        assert_eq!(statement.to_string(), usage);
    }
}

#[test]
fn physical_constants_can_be_defined() {
    let mut scope = Scope::new();
    for constant in PHYSICAL {
        let definition = constant.definition();
        let statement = parse(&definition).unwrap_or_else(|e| panic!("{definition}: {e}"));
        assert_eq!(statement.to_string(), definition);
        scope
            .run(&statement)
            .unwrap_or_else(|e| panic!("{definition}: {e}"));
    }
    // Where one follows from others, they agree.
    let mut ratio = |text: &str| {
        let value = scope
            .run(&parse(text).expect("a formula"))
            .expect("a value");
        let value = value.expect("a value");
        assert!(value.dim().is_some_and(units::Dim::is_none), "{text}");
        value.elements()[0].number.re
    };
    for text in [
        "R/(N_A*k_B) =",
        "F/(N_A*q_e) =",
        "ε_0*μ_0*c^2 =",
        "2*π^5*k_B^4/(15*h^3*c^2*σ) =",
        "m_u*N_A/(1 g/mol) =",
        "m_p/m_e/1836.152673426 =",
    ] {
        assert!((ratio(text) - 1.0).abs() < 2e-9, "{text} {}", ratio(text));
    }
}

#[test]
fn units_are_told_in_si() {
    let si = |name| units::in_si(name);
    assert_eq!(si("in").as_deref(), Some("0.0254 m"));
    assert_eq!(si("N").as_deref(), Some("1 kg*m/s^2"));
    assert_eq!(si("h").as_deref(), Some("3600 s"));
    assert_eq!(si("bit").as_deref(), Some("0.125 B"));
    assert_eq!(si("B"), None);
    assert_eq!(si("m"), None);
    assert_eq!(si("rad"), None);
    assert_eq!(si("°C"), None);
    for (name, _) in units::names() {
        if let Some(text) = si(name) {
            let (number, unit) = text.split_once(' ').unwrap_or((&text, ""));
            let scale = units::lookup(name).expect("a unit");
            assert_eq!(number, value::format_real(scale.factor), "{name}");
            if !unit.is_empty() {
                let unit = units::scale(&parse_unit(unit).expect("a unit")).expect("a unit");
                assert_eq!((unit.factor, unit.dim), (1.0, scale.dim), "{name}");
            }
        }
    }
    assert_eq!(units::split("kPa"), Some(("k", "Pa")));
    assert_eq!(units::split("Pa"), None);
    assert_eq!(units::split("kft"), None);
    assert_eq!(units::split("KiB"), Some(("Ki", "B")));
}

#[test]
fn values_are_printed_with_raised_powers() {
    assert_eq!(printed("6.62607015e-34 J*s"), "6.62607015×10⁻³⁴ J·s");
    assert_eq!(printed("6.02e23 1/mol"), "6.02×10²³ 1/mol");
    assert_eq!(printed("5 W/(m^2*K^4)"), "5 W/(m²·K⁴)");
    assert_eq!(printed("1e30"), "1×10³⁰");
    assert_eq!(printed("1.2*10^-6 N/A^2"), "1.2×10⁻⁶ N/A²");
}

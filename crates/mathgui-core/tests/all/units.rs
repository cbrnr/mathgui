//! Units: their names and prefixes, and which nodes of a formula's tree are units.

use mathgui_core::parse::parse_unit;
use mathgui_core::rows::{Node, Row};
use mathgui_core::units::{Dim, default_unit, lookup, scale, unit_nodes};

/// The factor to SI of the unit `text`.
fn factor(text: &str) -> f64 {
    let unit = parse_unit(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    scale(&unit).map(|s| s.factor).unwrap_or(f64::NAN)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * b.abs()
}

#[test]
fn units_take_their_prefixes() {
    let cases = [
        ("km", 1e3),
        ("kg", 1.0),
        ("mg", 1e-6),
        ("µs", 1e-6),
        ("μs", 1e-6),
        ("us", 1e-6),
        ("dam", 10.0),
        ("hPa", 100.0),
        ("kWh", 3.6e6),
        ("mAh", 3.6),
        ("MΩ", 1e6),
        ("kohm", 1e3),
        ("mL", 1e-6),
        ("km/h", 1.0 / 3.6),
        ("kg*m/s^2", 1.0),
        ("cm^2", 1e-4),
    ];
    for (text, expected) in cases {
        assert!(close(factor(text), expected), "{text}: {}", factor(text));
    }
}

#[test]
fn a_unit_s_own_name_comes_before_a_prefix() {
    let cases = [
        ("Pa", 1.0),
        ("cd", 1.0),
        ("min", 60.0),
        ("mi", 1609.344),
        ("ft", 0.3048),
        ("h", 3600.0),
        ("ha", 1e4),
        ("nmi", 1852.0),
        ("mmHg", 133.322387415),
        ("T", 1.0),
    ];
    for (text, expected) in cases {
        assert!(close(factor(text), expected), "{text}: {}", factor(text));
    }
    // Units outside the SI take no prefix.
    for name in ["kft", "kmin", "mpsi", "k°", "kt", "m°C"] {
        assert!(lookup(name).is_none(), "{name}");
    }
}

#[test]
fn data_take_prefixes_of_1000_and_of_1024_that_differ() {
    let cases = [
        ("B", 1.0),
        ("bit", 0.125),
        ("kB", 1e3),
        ("MB", 1e6),
        ("Mbit", 125e3),
        ("PB", 1e15),
        ("KiB", 1024.0),
        ("GiB", 1_073_741_824.0),
        ("EiB", 1_152_921_504_606_846_976.0),
        ("Mibit", 131_072.0),
    ];
    for (text, expected) in cases {
        assert_eq!(factor(text), expected, "{text}");
    }
    // Neither what is ambiguous, nor a part of a byte, nor binary prefixes of other units.
    for name in [
        "KB", "Kbit", "Kb", "Mb", "b", "dB", "daB", "hB", "mB", "mbit", "kiB", "Kim", "MiHz",
    ] {
        assert!(lookup(name).is_none(), "{name}");
    }
}

#[test]
fn temperatures_have_an_offset() {
    let celsius = lookup("°C").expect("°C");
    assert_eq!((celsius.factor, celsius.offset), (1.0, 273.15));
    assert_eq!(lookup("degF").map(|s| s.offset), Some(459.67));
}

#[test]
fn results_are_shown_in_derived_or_base_units() {
    let shown = |text: &str| {
        let dim = scale(&parse_unit(text).expect("a unit"))
            .expect("a scale")
            .dim;
        default_unit(dim).map(|u| u.to_string())
    };
    assert_eq!(shown("kg*m/s^2"), Some("N".into()));
    assert_eq!(shown("V*A"), Some("W".into()));
    assert_eq!(shown("km/h"), Some("m/s".into()));
    assert_eq!(shown("N*s"), Some("kg*m/s".into()));
    assert_eq!(shown("Hz"), Some("s^-1".into()));
    assert_eq!(shown("A/(kg*s)"), Some("A/(kg*s)".into()));
    assert_eq!(shown("Mbit/s"), Some("B/s".into()));
    assert_eq!(shown("s/GiB"), Some("s/B".into()));
    assert_eq!(shown("rad"), None);
    assert_eq!(default_unit(Dim::NONE), None);
}

#[test]
fn the_nodes_of_a_unit_after_its_number_are_known() {
    let units = |row: &Row| -> String {
        unit_nodes(row)
            .iter()
            .map(|&u| if u { 'u' } else { '.' })
            .collect()
    };
    assert_eq!(units(&Row::chars("5m+m")), ".u..");
    assert_eq!(units(&Row::chars("2.5km*s/x")), "...uuuu..");
    assert_eq!(units(&Row::chars("4iΩ")), "..u");
    assert_eq!(units(&Row::chars("4in")), ".uu");
    assert_eq!(units(&Row::chars("2e5m")), "...u");
    assert_eq!(units(&Row::chars("x2m+2x")), "......");
    assert_eq!(units(&Row::chars("20°C")), "..uu");
    // The unit a value is shown in.
    assert_eq!(units(&Row::chars("v=m")), "..u");
    assert_eq!(units(&Row::chars("v=x")), "...");
    let fraction = Row::new(vec![
        Node::Char('9'),
        Node::Frac {
            num: Row::chars("m"),
            den: Row::new(vec![Node::Char('s'), Node::Sup(Row::chars("2"))]),
        },
        Node::Char('*'),
        Node::Frac {
            num: Row::chars("x"),
            den: Row::chars("y"),
        },
    ]);
    assert_eq!(units(&fraction), ".u..");
    let power = Row::new(vec![
        Node::Char('1'),
        Node::Char('m'),
        Node::Sup(Row::chars("2")),
        Node::Char('/'),
        Node::Char('s'),
    ]);
    assert_eq!(units(&power), ".uuuu");
}

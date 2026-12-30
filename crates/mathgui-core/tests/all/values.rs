//! How results show numbers.

use mathgui_core::look::ResultFormat;
use mathgui_core::parse::parse_expr;
use mathgui_core::value::format_real;
use mathgui_core::worksheet::Worksheet;
use num_complex::Complex64;
use proptest::prelude::*;

#[test]
fn shows_six_significant_digits() {
    let cases = [
        (0.0, "0"),
        (-0.0, "0"),
        (1.0, "1"),
        (-2.5, "-2.5"),
        (1.0 / 3.0, "0.333333"),
        (123456.7, "123457"),
        (999999.7, "1e6"),
        (1234567.0, "1.23457e6"),
        (0.0001, "0.0001"),
        (0.00001234, "1.234e-5"),
        (6.62607015e-34, "6.62607e-34"),
    ];
    for (value, shown) in cases {
        assert_eq!(format_real(value), shown, "{value}");
    }
}

#[test]
fn shows_complex_numbers_without_rounding_noise() {
    assert_eq!(
        ResultFormat::default().number(Complex64::new(3.0, 4.0)),
        "3 + 4i"
    );
    // The imaginary unit as text mode reads it: `i` alone would be a name.
    assert_eq!(
        ResultFormat::default().number(Complex64::new(2.0, -1.0)),
        "2 - 1i"
    );
    assert_eq!(
        ResultFormat::default().number(Complex64::new(0.0, -1.0)),
        "-1i"
    );
    assert_eq!(
        ResultFormat::default().number(Complex64::new(-1.0, 1.2e-16)),
        "-1"
    );
    assert_eq!(
        ResultFormat::default().number(Complex64::new(1e-17, 2.0)),
        "2i"
    );
    assert_eq!(
        ResultFormat::default().number(Complex64::new(1e-20, 0.0)),
        "1e-20"
    );
}

fn format(text: &str) -> ResultFormat {
    ResultFormat::parse(text).expect("a format")
}

#[test]
fn rounds_to_the_digits_or_decimal_places_asked_for() {
    let cases = [
        ("3 digits", 0.123456, "0.123"),
        ("3 digits", 2.5, "2.5"),
        // The digits not shown are zeros, not those of the value.
        ("3 digits", 12345.0, "12300"),
        ("3 digits", 999999.0, "1e6"),
        ("10 digits", 1234567.891, "1234567.891"),
        ("1 digits", 0.96, "1"),
        ("2 decimals", 2.5, "2.50"),
        ("2 decimals", 0.0, "0.00"),
        ("2 decimals", -0.0, "0.00"),
        ("2 decimals", 1234567.891, "1234567.89"),
        ("2 decimals", 6.02214076e23, "6.02e23"),
        // Never 0.00 for what isn't 0.
        ("2 decimals", 0.0034, "0.0034"),
        ("2 decimals", 0.0000034, "3.4e-6"),
        ("0 decimals", 2.7, "3"),
        ("0 decimals", 0.3, "0.3"),
        ("6 digits engineering", 12500.0, "12.5e3"),
        ("6 digits engineering", 125.0, "125"),
        ("6 digits engineering", 0.05, "50e-3"),
        ("6 digits engineering", 999999.9, "1e6"),
        ("2 digits engineering", 123456.0, "120e3"),
        ("2 decimals engineering", 12500.0, "12.50e3"),
        ("2 decimals engineering", 999999.9999, "1.00e6"),
        ("6 digits scientific", 3910.0, "3.91e3"),
        ("6 digits scientific", 0.0235, "2.35e-2"),
        ("6 digits scientific", 25e9, "2.5e10"),
        ("6 digits scientific", 5.0, "5"),
        ("6 digits scientific", 0.0, "0"),
        ("3 digits scientific", 9.999, "1e1"),
        ("2 decimals scientific", 3914.0, "3.91e3"),
        ("2 decimals scientific", 5.0, "5.00"),
        ("6 digits plain", 3910.0, "3910"),
        ("6 digits plain", 16.556e9, "16556000000"),
        ("6 digits plain", 1234567891.0, "1234570000"),
        ("6 digits plain", 0.8e-12, "0.0000000000008"),
        ("2 decimals plain", 16.556e9, "16556000000.00"),
        ("2 decimals plain", 0.8e-12, "0.0000000000008"),
        // Nobody counts this many zeros.
        ("6 digits plain", 6.02214076e23, "6.02214e23"),
        ("2 decimals plain", 6.02214076e23, "6.02e23"),
        ("6 digits plain", 1.5e-22, "1.5e-22"),
    ];
    for (rounding, value, shown) in cases {
        assert_eq!(format(rounding).real(value), shown, "{value}, {rounding}");
    }
    let polar = format("1 decimals engineering").polar(Complex64::new(0.0, 5000.0));
    assert_eq!(polar, "5.0e3\u{2220}90.0\u{B0}");
    let polar = format("6 digits scientific").polar(Complex64::new(0.0, 5000.0));
    assert_eq!(polar, "5e3\u{2220}90\u{B0}");
}

#[test]
fn decimals_go_on_from_what_is_shown() {
    for (rounding, shown, decimals) in [
        ("6 digits", "3.33333", 5),
        ("6 digits", "125 kg*m^2/s^2", 0),
        ("6 digits", "(3 - 4.25i) V", 2),
        ("6 digits", "[1.5, 2; 0.125, 4] m", 3),
        // As they are without an exponent.
        ("6 digits", "1.23457e6", 0),
        ("6 digits", "1.234e-5", 8),
        // These keep it with decimal places.
        ("6 digits", "6.62607e-34", 5),
        ("6 digits", "1.5e12", 1),
        ("6 digits engineering", "12.5e3", 1),
        ("6 digits scientific", "2.35e-2", 2),
        ("2 decimals", "0.0034", 2),
    ] {
        assert_eq!(format(rounding).decimals(shown), decimals, "{shown}");
    }
}

#[test]
fn results_take_the_prefix_that_suits_them() {
    let shown = |format: &str, formula: &str| {
        let text = format!("# mathgui 1\n@results {format}\n@math 0,0\n{formula}\n");
        let report = Worksheet::read(&text).expect("a worksheet").report();
        report
            .trim()
            .rsplit(" = ")
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    let cases = [
        ("12500 N =", "12.5 kN"),
        ("0.0033 A =", "3.3 mA"),
        ("125 N =", "125 N"),
        ("0 V =", "0 V"),
        ("999.9999999 V =", "1 kV"),
        ("0.00000047 F =", "470 nF"),
        // The unit asked for wins.
        ("12500 N = N", "12500 N"),
        // As people write them.
        ("0.005 kg =", "5 g"),
        ("12500 kg =", "12500 kg"),
        ("3600 s =", "3600 s"),
        ("0.02 s =", "20 ms"),
        ("1200 K =", "1200 K"),
        ("384400000 m =", "384400 km"),
        ("1500*1000000 B =", "1.5 GB"),
        ("4 bit =", "0.5 B"),
        // Beyond the prefixes, and units with a power or of several.
        ("1.6e-19 C =", "1.6e-19 C"),
        ("1e25 J =", "1e25 J"),
        ("0.0001 m^2 =", "0.0001 m^2"),
        ("12500 m/s =", "12500 m/s"),
        ("12500 =", "12500"),
        ("(3000 - 4000i) ohm =", "(3 - 4i) k\u{3A9}"),
        ("[1500; 0; 20] V =", "[1.5; 0; 0.02] kV"),
        // One prefix doesn't suit all elements.
        ("[12500; 0.5] N =", "[12500; 0.5] N"),
    ];
    for (formula, result) in cases {
        assert_eq!(shown("6 digits prefixes", formula), result, "{formula}");
    }
    assert_eq!(shown("6 digits", "12500 N ="), "12500 N");
    assert_eq!(shown("2 decimals prefixes", "12500 N ="), "12.50 kN");
    // A power of ten says the same as a prefix, but a unit asked for counts.
    let scientific = "6 digits scientific prefixes";
    assert_eq!(shown(scientific, "13.2 kV ="), "1.32e4 V");
    assert_eq!(shown(scientific, "230 V = kV"), "2.3e-1 kV");
    assert_eq!(shown("6 digits plain prefixes", "13.2 kV ="), "13.2 kV");
}

proptest! {
    /// A result's text reads back, in text mode, as the value to 6 significant digits.
    #[test]
    fn results_read_back_close_to_the_value(value in prop::num::f64::NORMAL) {
        let text = format_real(value.abs());
        let Ok(mathgui_core::ast::Expr::Number(read)) = parse_expr(&text) else {
            return Err(TestCaseError::fail(format!("{text} is not a number")));
        };
        prop_assert!((read - value.abs()).abs() <= 5e-6 * value.abs(), "{} {}", text, value);
    }

    /// So it does in any format, as near as that shows it, and a value that isn't 0 never
    /// shows as 0.
    #[test]
    fn results_of_any_format_read_back(
        // Rounded up, the largest numbers there are would be beyond them.
        value in prop_oneof![prop::num::f64::NORMAL, -1e7..1e7]
            .prop_filter("too large", |value| value.abs() < 9e307),
        digits in 1u8..=12,
        powers in prop::sample::select(vec!["", " scientific", " engineering", " plain"]),
    ) {
        for kind in ["digits", "decimals"] {
            let text = format(&format!("{digits} {kind}{powers}")).real(value);
            let read: f64 = text.parse().expect("a number");
            let near = 0.6 * 10f64.powi(1 - i32::from(digits)) * value.abs();
            let near = if kind == "digits" { near } else { near.max(0.6 * 10f64.powi(-i32::from(digits))) };
            prop_assert!(read != 0.0 && (read - value).abs() <= near, "{} {} {}", text, value, kind);
        }
    }
}

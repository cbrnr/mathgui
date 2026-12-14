//! How results show numbers.

use mathgui_core::parse::parse_expr;
use mathgui_core::value::{format_number, format_real};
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
    assert_eq!(format_number(Complex64::new(3.0, 4.0)), "3 + 4i");
    // The imaginary unit as text mode reads it: `i` alone would be a name.
    assert_eq!(format_number(Complex64::new(2.0, -1.0)), "2 - 1i");
    assert_eq!(format_number(Complex64::new(0.0, -1.0)), "-1i");
    assert_eq!(format_number(Complex64::new(-1.0, 1.2e-16)), "-1");
    assert_eq!(format_number(Complex64::new(1e-17, 2.0)), "2i");
    assert_eq!(format_number(Complex64::new(1e-20, 0.0)), "1e-20");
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
}

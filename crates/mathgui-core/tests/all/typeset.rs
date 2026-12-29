//! Formulas and results typeset as editing trees: fractions, scripts, radicals and the
//! parentheses they still need.

use mathgui_core::ast::Statement;
use mathgui_core::parse::{parse, parse_expr};
use mathgui_core::rows::{Node, Row};
use mathgui_core::typeset::{
    self,
    ImaginaryUnit::{I, J},
};
use proptest::prelude::*;

use crate::syntax::{exprs, forms};

/// `row` written out to compare: `{num/den}`, `^{…}`, `_{…}`, `√{…}`, `(…)`.
fn show(row: &Row) -> String {
    row.nodes
        .iter()
        .map(|node| match node {
            Node::Char(c) => c.to_string(),
            Node::Frac { num, den } => format!("{{{}/{}}}", show(num), show(den)),
            Node::Sup(row) => format!("^{{{}}}", show(row)),
            Node::Sub(row) => format!("_{{{}}}", show(row)),
            Node::Sqrt(row) => format!("√{{{}}}", show(row)),
            Node::Paren(row) => format!("({})", show(row)),
            Node::Index(row) => format!("[{}]", show(row)),
            Node::Matrix(rows) => {
                let rows: Vec<String> = rows
                    .iter()
                    .map(|row| row.iter().map(show).collect::<Vec<_>>().join(","))
                    .collect();
                format!("[{}]", rows.join(";"))
            }
            Node::Big {
                big,
                below,
                above,
                of,
            } => {
                let above = above.as_ref().map(show).unwrap_or_default();
                format!("{}⟨{};{above};{}⟩", big.sign(), show(below), show(of))
            }
            Node::Integral { from, to, of, by } => {
                format!("∫⟨{};{};{};{}⟩", show(from), show(to), show(of), show(by))
            }
            Node::Derivative { by, of } => format!("∂⟨{};{}⟩", show(by), show(of)),
            Node::Cases(cases) => {
                let cases: Vec<String> = cases
                    .iter()
                    .map(|c| format!("{}?{}", show(&c.value), show(&c.condition)))
                    .collect();
                format!("⟨{}⟩", cases.join("|"))
            }
        })
        .collect()
}

fn typeset(text: &str) -> String {
    show(&typeset::formula(text, I))
}

#[test]
fn division_is_a_fraction_and_a_power_a_superscript() {
    assert_eq!(typeset("x^2/(1+y)"), "{x^{2}/1+y}");
    assert_eq!(typeset("(a+b)^(n-1)"), "(a+b)^{n-1}");
    assert_eq!(typeset("sqrt(x+1)"), "√{x+1}");
    assert_eq!(typeset("f(x, y) := x*y"), "f(x,y)≔x*y");
    assert_eq!(typeset("a/b =").chars().last(), Some('='));
}

#[test]
fn a_fraction_groups_its_parts_without_parentheses() {
    assert_eq!(typeset("a*(b/c)"), "a*{b/c}");
    assert_eq!(typeset("-(a/b)"), "-{a/b}");
    // A fraction raised needs them, to say what is raised.
    assert_eq!(typeset("(a/b)^2"), "({a/b})^{2}");
    assert_eq!(typeset("(a^b)^c"), "(a^{b})^{c}");
    // Where the tree needs them, they stay.
    assert_eq!(typeset("a - (b + c)"), "a-(b+c)");
    assert_eq!(typeset("a*(b*c)"), "a*(b*c)");
}

#[test]
fn a_name_has_its_subscript_and_a_number_its_power_of_ten() {
    assert_eq!(typeset("v_max^2"), "v_{max}^{2}");
    assert_eq!(typeset("2*x^2"), "2*x^{2}");
    assert_eq!(typeset("1.5e9"), "1.5×10^{9}");
    // As results show them: from 10⁶ up and below 10⁻⁴ with an exponent.
    assert_eq!(
        typeset("1.5e5 + 2e6 + 0.00001"),
        "150000+2×10^{6}+1×10^{-5}"
    );
    assert_eq!(typeset("-2.5e-7"), "-2.5×10^{-7}");
    // An equation, as text regions show them.
    assert_eq!(typeset("A = π*r^2"), "A=π*r^{2}");
    // Text that doesn't parse is shown as it was typed.
    assert_eq!(typeset(" 1 +* 2 "), "1 +* 2");
}

#[test]
fn results_are_typeset() {
    assert_eq!(show(&typeset::result("1.5e9", I)), "1.5×10^{9}");
    assert_eq!(show(&typeset::result("3 - 4i", I)), "3-4i");
    assert_eq!(show(&typeset::result("-2.5e-7 + i", I)), "-2.5×10^{-7}+i");
}

#[test]
fn a_unit_follows_its_number_over_a_fraction_bar() {
    assert_eq!(typeset("5 m"), "5m");
    assert_eq!(typeset("9.81 m/s^2"), "9.81{m/s^{2}}");
    assert_eq!(typeset("1 kg*m/(s^2*A)"), "1{kg*m/s^{2}*A}");
    assert_eq!(typeset("2 s^-1"), "2s^{-1}");
    assert_eq!(typeset("1.5e9 Hz"), "1.5×10^{9}Hz");
    assert_eq!(typeset("4*10^-3 m"), "4*10^{-3}m");
    assert_eq!(typeset("4i Ω"), "4iΩ");
    assert_eq!(typeset("(3 + 4i) Ω"), "(3+4i)Ω");
    assert_eq!(typeset("(0 °C)*(in) °C"), "(0°C)*(in)°C");
    assert_eq!(typeset("v = km/h"), "v={km/h}");
    // A unit after a quantity's unit would join it.
    assert_eq!(typeset("(5 m)*s"), "(5m)*s");
    assert_eq!(typeset("(5 m)^2"), "(5m)^{2}");
    assert_eq!(typeset("(5 m)/s"), "{5m/s}");
}

#[test]
fn a_number_in_polar_form_is_typeset_on_one_line() {
    assert_eq!(typeset("5∠-30°"), "5∠-30°");
    assert_eq!(typeset("230∠30° V/m"), "230∠30°{V/m}");
    assert_eq!(typeset("5∠(π/4)"), "5∠{π/4}");
    assert_eq!(typeset("5∠(ω*t)"), "5∠(ω*t)");
    assert_eq!(typeset("Z = ∠ kΩ"), "Z=∠kΩ");
    let parts = typeset::polar_result("1.5e9∠-43.9° Ω", I)
        .map(|(magnitude, angle, unit)| (show(&magnitude), show(&angle), unit.map(|u| show(&u))));
    assert_eq!(
        parts,
        Some(("1.5×10^{9}".into(), "-43.9°".into(), Some("Ω".into())))
    );
}

#[test]
fn the_imaginary_unit_is_shown_as_j_when_asked() {
    let rows = typeset::formula("Z := X + 4i*Y", J);
    assert_eq!(
        show(&rows),
        show(&typeset::formula("Z := X + 4j*Y", I)).replace('i', "j")
    );
    // Its text reads back to the same statement.
    assert_eq!(parse(&rows.linear()), parse("Z := X + 4i*Y"));
    assert_eq!(show(&typeset::result("3 - 4i", J)), "3-4j");
    assert_eq!(show(&typeset::result("(3 + 4i) Ω", J)), "(3+4j)Ω");
    assert_eq!(show(&typeset::result("1.5e-7i", J)), "1.5×10^{-7}j");
    // Names stay as they are.
    assert_eq!(
        show(&typeset::formula("i := 2", J)),
        show(&typeset::formula("i := 2", I))
    );
}

#[test]
fn results_are_typeset_with_their_units() {
    assert_eq!(show(&typeset::result("9.81 m/s^2", I)), "9.81{m/s^{2}}");
    assert_eq!(show(&typeset::result("(3 + 4i) Ω", I)), "(3+4i)Ω");
    assert_eq!(show(&typeset::result("90°", I)), "90°");
    assert_eq!(show(&typeset::result("20 °C", I)), "20°C");
    assert_eq!(show(&typeset::result("1.5e-7 kg*m", I)), "1.5×10^{-7}kg*m");
}

#[test]
fn the_define_sign_parses_as_colon_equals() {
    assert_eq!(parse("x ≔ 3"), parse("x := 3"));
}

proptest! {
    /// Typeset expressions mean what they were, written back as text: their parentheses are
    /// enough.
    #[test]
    fn typeset_expressions_read_back_the_same(e in exprs(), j in any::<bool>()) {
        let text = typeset::expr(&e, if j { J } else { I }).linear();
        prop_assert_eq!(parse_expr(&text), Ok(e), "{}", text);
    }

    #[test]
    fn typeset_statements_read_back_the_same(
        body in exprs(),
        kind in 0..4,
        form in forms(),
    ) {
        let statement = match kind {
            0 => Statement::Define {
                name: "f".into(),
                params: vec!["x".into(), "y_1".into()],
                body,
                shown: None,
            },
            1 => Statement::Define {
                name: "v_0".into(),
                params: Vec::new(),
                body,
                shown: Some(form),
            },
            2 => Statement::Evaluate(body, form),
            _ => Statement::Expr(body),
        };
        let text = typeset::statement(&statement, I).linear();
        prop_assert_eq!(parse(&text), Ok(statement), "{}", text);
    }
}

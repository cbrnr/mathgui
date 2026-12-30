//! Evaluation: arithmetic, definitions and their order, functions, built-ins and errors.

use mathgui_core::eval::Scope;
use mathgui_core::look::ResultFormat;
use mathgui_core::parse::parse;
use mathgui_core::value::format;

/// What each line gives, run in order: its value, "ok" for a definition, or the error.
fn run(lines: &[&str]) -> Vec<String> {
    let mut scope = Scope::new();
    lines
        .iter()
        .map(|line| {
            let statement = parse(line).unwrap_or_else(|e| panic!("{line}: {e}"));
            match scope.run(&statement) {
                Ok(Some(value)) => match statement.form() {
                    Some(form) => ResultFormat::default().value_as(&value, form),
                    None => format(&value, None),
                },
                Ok(None) => "ok".into(),
                Err(error) => format!("error: {error}"),
            }
        })
        .collect()
}

/// The value of `expr`, on its own.
fn value(expr: &str) -> String {
    run(&[&format!("{expr} =")]).remove(0)
}

#[test]
fn computes_arithmetic() {
    assert_eq!(value("1 + 2*3"), "7");
    assert_eq!(value("2^10"), "1024");
    assert_eq!(value("-2^2"), "-4");
    assert_eq!(value("(-2)^3"), "-8");
    assert_eq!(value("7/2"), "3.5");
    assert_eq!(value("1/3"), "0.333333");
    assert_eq!(value("2*x"), "error: x is not defined");
    assert_eq!(value("0.1 + 0.2"), "0.3");
    assert_eq!(value("1/1e200"), "1e-200");
}

#[test]
fn definitions_hold_below_them() {
    let shown = run(&["a := 2", "b := 3*a", "b =", "a := 10", "b =", "a ="]);
    assert_eq!(shown, ["ok", "ok", "6", "ok", "6", "10"]);
}

#[test]
fn a_definition_can_show_its_value() {
    let shown = run(&[
        "x := 5 m + 3 m =",
        "x*2 =",
        "v := 36 km/h = m/s",
        "w := v = kg",
        "w =",
        "y := 1/0 =",
    ]);
    assert_eq!(
        shown,
        [
            "8 m",
            "16 m",
            "10 m/s",
            "error: the value is in m/s, which can't be shown in kg",
            "10 m/s",
            "error: division by zero",
        ]
    );
}

#[test]
fn functions_see_what_is_defined_above_them() {
    let shown = run(&[
        "a := 2",
        "f(x) := a*x^2",
        "a := 100",
        "f(3) =",
        "g(x, y) := f(x) + y",
        "g(1, 1) =",
        "h(x) := x*later",
        "later := 1",
        "h(1) =",
    ]);
    assert_eq!(
        shown,
        [
            "ok",
            "ok",
            "ok",
            "18",
            "ok",
            "3",
            "error: later is not defined",
            "ok",
            "error: h uses later, which is defined below h"
        ]
    );
}

#[test]
fn pi_is_a_name_as_any_other() {
    // π is written `\pi`.
    assert_eq!(run(&["pi := 3", "2*pi - 2*\\pi ="]), ["ok", "-0.283185"]);
}

#[test]
fn computes_with_complex_numbers() {
    assert_eq!(value("1i^2"), "-1");
    assert_eq!(value("sqrt(-4)"), "2i");
    assert_eq!(value("(3 + 4i)*(1 - 2i)"), "11 - 2i");
    assert_eq!(value("abs(3 + 4i)"), "5");
    assert_eq!(value("ln(-1)"), "3.14159i");
    assert_eq!(value("(-8)^(1/3)"), "1 + 1.73205i");
    assert_eq!(value("e^(1i*π)"), "-1");
    assert_eq!(value("1/1i"), "-1i");
    assert_eq!(value("Re(2 - 3j) + Im(2 - 3j)"), "-1");
    // `i` and `j` on their own are names, free to define.
    assert_eq!(run(&["i := 2", "4i + i ="]), ["ok", "2 + 4i"]);
    assert_eq!(
        value("2*i"),
        "error: i is not defined (the imaginary unit follows a number: 1i)"
    );
}

#[test]
fn computes_the_built_in_functions() {
    let cases = [
        ("sin(π/6)", "0.5"),
        ("cos(0)", "1"),
        ("atan2(1, 1)*4", "3.14159"),
        ("asin(2)", "1.5708 - 1.31696i"),
        ("exp(1)", "2.71828"),
        ("ln(e^3)", "3"),
        ("log(1000)", "3"),
        ("log(8, 2)", "3"),
        ("floor(log(1000, 10))", "3"),
        ("log(1/125, 5)", "-3"),
        ("sqrt(2)", "1.41421"),
        ("floor(-2.5) + ceil(2.1)", "0"),
        ("round(2.5)", "3"),
        ("round(3.14159, 2)", "3.14"),
        ("mod(7, 3) + mod(-7, 3)", "0"),
        ("min(3, 1, 2) + max(4, 6, 5)", "7"),
        ("sinh(0) + cosh(0) + tanh(0)", "1"),
    ];
    for (expr, shown) in cases {
        assert_eq!(value(expr), shown, "{expr}");
    }
}

#[test]
fn says_why_a_value_fails() {
    let cases = [
        ("1/0", "division by zero"),
        ("0^-1", "division by zero"),
        ("ln(0)", "ln(0) is undefined"),
        ("exp(1000)", "exp(1000) is too large"),
        ("10^400", "the result is too large"),
        ("floor(1i)", "floor needs a real number, not 1i"),
        (
            "round(1, 0.5)",
            "round needs a whole number of digits, not 0.5",
        ),
        ("sin(1, 2)", "sin takes 1 argument, not 2"),
        ("log(1, 2, 3)", "log takes 1 or 2 arguments, not 3"),
        ("sin", "sin is a function: write sin(…)"),
        ("e(2)", "e is not a function: write e*(…) to multiply"),
        ("mod(1, 0)", "mod by 0 is undefined"),
        ("nowhere(1)", "nowhere is not defined"),
    ];
    for (expr, message) in cases {
        assert_eq!(value(expr), format!("error: {message}"), "{expr}");
    }
    assert_eq!(
        run(&["f(x) := 2*x", "f =", "f(1, 2) =", "g(f) := f(1)", "g(2) ="]),
        [
            "ok",
            "error: f is a function: write f(…)",
            "error: f takes 1 argument, not 2",
            "error: f is not a function: write f*(…) to multiply",
            "error: f is not a function: write f*(…) to multiply"
        ]
    );
}

#[test]
fn a_function_is_checked_as_it_is_defined() {
    let above = ["a := 2", "g(x) := x^2", "bad := 1/0"];
    let defined = |definition: &str| run(&[&above[..], &[definition]].concat()).remove(3);
    for (definition, message) in [
        (
            "f(x) := x(2/2)",
            "x is not a function: write x*(…) to multiply",
        ),
        (
            "f(x) := a(x)",
            "a is not a function: write a*(…) to multiply",
        ),
        ("f(x) := x + y", "y is not defined"),
        ("f(x) := h(x)", "h is not defined"),
        ("f(x) := g + x", "g is a function: write g(…)"),
        ("f(x) := g(x, 1)", "g takes 1 argument, not 2"),
        ("f(x) := {0 if x < 0; y otherwise}", "y is not defined"),
        ("f(x) := {0 if x < y; x otherwise}", "y is not defined"),
        ("f(n) := sum(k for k in 1..n) + k", "k is not defined"),
        ("f(n) := [k for k in 1..k]", "k is not defined"),
        ("f(x) := derivative(x^2, t)", "t is not defined"),
        (
            "f(n) := {1 if n < 2; n*f(n - 1) otherwise}",
            "f can't use itself: a function sees only what is defined above it",
        ),
    ] {
        assert_eq!(
            defined(definition),
            format!("error: {message}"),
            "{definition}"
        );
    }
    for definition in [
        "f(x) := a*g(x) + sin(x) + \\pi",
        "f(n) := sum(k^2 for k in 1..n)",
        "f(n) := [i*j for i in 1..n for j in 1..n]",
        "f(b) := integral(t^2 for t in 0..b)",
        "f(x) := derivative(g(x), x)",
        "f(v) := g.(v)[1]",
        // What depends on the values, only a call tells.
        "f(x) := x + 1 m + 1 s",
        "f(x) := bad*x",
        // The function of this name above it.
        "g(x) := g(x) + 1",
    ] {
        assert_eq!(defined(definition), "ok", "{definition}");
    }
}

#[test]
fn a_function_with_an_error_still_gives_what_it_can() {
    let shown = run(&["f(x) := {x if x > 0; y otherwise}", "f(2) =", "f(-1) ="]);
    let missing = "error: y is not defined";
    assert_eq!(shown, [missing, "2", missing]);
}

#[test]
fn a_failed_definition_still_defines_its_name() {
    let shown = run(&["x := 1/0", "x + 1 ="]);
    assert_eq!(
        shown,
        [
            "error: division by zero",
            "error: x has no value: its definition fails"
        ]
    );
}

#[test]
fn computes_with_units() {
    let cases = [
        ("5 km", "5000 m"),
        ("2 kg*9.81 m/s^2", "19.62 N"),
        ("1 kg*1 m^2/1 s^2", "1 J"),
        ("3 V/2 Ω", "1.5 A"),
        ("1 mA*1 kΩ", "1 V"),
        ("1 kWh", "3.6e6 J"),
        ("1 ft + 1 in", "0.3302 m"),
        ("5 m*2 s", "10 m*s"),
        ("6 m/2 s", "3 m/s"),
        ("1/2 s", "0.5 s^-1"),
        ("1 kg/(1 m*1 s)", "1 kg/(m*s)"),
        ("2 m/1 m", "2"),
        ("(4 m^2)^0.5", "2 m"),
        ("(2 m)^-2", "0.25 m^-2"),
        ("sqrt(16 m^2)", "4 m"),
        ("abs(-3 m)", "3 m"),
        ("max(1 m, 50 cm)", "1 m"),
        ("mod(7 m, 3 m)", "1 m"),
        ("atan2(1 m, 1 m)*4", "3.14159"),
        ("sin(30°)", "0.5"),
        ("sin(90 deg)", "1"),
        ("1 rad", "1"),
        ("20 °C", "293.15 K"),
        ("10 °C - 5 °C", "5 K"),
        ("3 Ω + 4i Ω", "(3 + 4i) Ω"),
        ("(3 Ω + 4i Ω)*2 A", "(6 + 8i) V"),
        ("1 µm + 1 um + 1 μm", "3e-6 m"),
        ("(3 + 4i) Ω", "(3 + 4i) Ω"),
        ("(1 + 2) kΩ", "3000 Ω"),
        ("(2 m) s", "2 m*s"),
        ("(10 + 10) °C", "293.15 K"),
    ];
    for (expr, shown) in cases {
        assert_eq!(value(expr), shown, "{expr}");
    }
}

#[test]
fn shows_values_in_the_unit_asked_for() {
    let cases = [
        ("100 km/2 h = km/h", "50 km/h"),
        ("100 km/2 h = mph", "31.0686 mph"),
        ("1 kWh = MJ", "3.6 MJ"),
        ("20 °C = °F", "68 °F"),
        ("300 K = °C", "26.85 °C"),
        ("π/2 = deg", "90 deg"),
        ("π/2 = °", "90°"),
        ("1 N = kg*m/s^2", "1 kg*m/s^2"),
        ("2 = rad", "2 rad"),
    ];
    for (statement, shown) in cases {
        assert_eq!(run(&[statement]), [shown], "{statement}");
    }
}

#[test]
fn says_why_units_do_not_fit() {
    let cases = [
        ("5 m + 3 s", "m and s can't be added"),
        ("5 m - 3", "m and no unit can't be subtracted"),
        ("2^(3 m)", "an exponent has no unit, but this one is in m"),
        (
            "(2 m)^0.5",
            "m to the power 0.5 has no unit with whole powers",
        ),
        ("(2 m)^1i", "m can only be raised to a real power"),
        ("sqrt(2 m)", "sqrt needs a unit with even powers, not m"),
        ("sin(2 m)", "sin needs a number without a unit, not 2 m"),
        (
            "floor(2.5 m)",
            "floor needs a number without a unit, not 2.5 m",
        ),
        (
            "max(1 m, 1 s)",
            "max needs values of one dimension, not m and s",
        ),
        ("(1 m)^1000*1 m", "the unit's power is too large"),
        (
            "(2 m) °C",
            "°C follows a number without a unit, not one in m",
        ),
    ];
    for (expr, message) in cases {
        assert_eq!(value(expr), format!("error: {message}"), "{expr}");
    }
    assert_eq!(
        run(&["v := 3 m/s", "v = kg"]),
        [
            "ok",
            "error: the value is in m/s, which can't be shown in kg"
        ]
    );
}

#[test]
fn units_leave_their_names_free_for_variables() {
    let shown = run(&[
        "m := 2 kg",
        "s := 3 m",
        "m*s =",
        "F(a) := m*a",
        "F(2 m/s^2) =",
    ]);
    assert_eq!(shown, ["ok", "ok", "6 kg*m", "ok", "4 N"]);
}

#[test]
fn computes_with_numbers_in_polar_form() {
    let cases = [
        ("5∠30°", "4.33013 + 2.5i"),
        ("5∠180°", "-5"),
        ("2∠(π/2)", "2i"),
        ("230∠30° V", "(199.186 + 115i) V"),
        ("230 V∠30°", "(199.186 + 115i) V"),
        ("-5∠30°", "-4.33013 - 2.5i"),
        ("floor(5∠0)", "5"),
        (
            "(3 + 4i)∠30°",
            "error: the magnitude before ∠ is a real number, not 3 + 4i",
        ),
        ("5∠2i", "error: the angle after ∠ is a real number, not 2i"),
        (
            "5∠(2 m)",
            "error: an angle is in ° or rad, but this one is in m",
        ),
    ];
    for (expr, shown) in cases {
        assert_eq!(value(expr), shown, "{expr}");
    }
}

#[test]
fn shows_values_in_polar_form() {
    let cases = [
        ("5∠30° = ∠", "5∠30°"),
        ("10∠30°/2∠10° = ∠", "5∠20°"),
        ("(2∠30°)^2 = ∠", "4∠60°"),
        ("3 - 4i = ∠", "5∠-53.1301°"),
        ("-5 = ∠", "5∠180°"),
        // Rounding noise leaves the angle at 180°, not -180°.
        ("5∠-180° = ∠", "5∠180°"),
        ("0 = ∠", "0∠0°"),
        ("(3 + 4i) kΩ = ∠", "5000∠53.1301° Ω"),
        ("(3 + 4i) kΩ = ∠ kΩ", "5∠53.1301° kΩ"),
        (
            "5 m = ∠ s",
            "error: the value is in m, which can't be shown in s",
        ),
    ];
    for (statement, shown) in cases {
        assert_eq!(run(&[statement]), [shown], "{statement}");
    }
}

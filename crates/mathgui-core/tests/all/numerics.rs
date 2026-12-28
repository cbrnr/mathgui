//! Integrals, derivatives and roots: read, printed, evaluated, typeset and typed.

use mathgui_core::editor::Editor;
use mathgui_core::eval::Scope;
use mathgui_core::parse::parse;
use mathgui_core::rows::{Node, Row};
use mathgui_core::typeset::{self, ImaginaryUnit};
use mathgui_core::value::{Value, format};
use proptest::prelude::*;

/// The value of the last of `lines`, evaluated in order, or its error.
fn run(lines: &[&str]) -> Result<Option<Value>, String> {
    let mut scope = Scope::new();
    let mut last = Ok(None);
    for line in lines {
        let statement = parse(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        last = scope.run(&statement).map_err(|e| e.to_string());
    }
    last
}

fn last(lines: &[&str]) -> String {
    match run(lines) {
        Ok(value) => value.map_or(String::new(), |v| format(&v, None)),
        Err(error) => error,
    }
}

fn value(text: &str) -> String {
    last(&[&format!("{text} =")])
}

/// The number the last of `lines` gives, in SI units.
fn number(lines: &[&str]) -> f64 {
    match run(lines) {
        Ok(Some(Value::Scalar(scalar))) => scalar.number.re,
        other => panic!("{lines:?}: {other:?}"),
    }
}

/// Whether what the last of `lines` gives is `expected` to a relative `error`.
fn close(lines: &[&str], expected: f64, error: f64) {
    let found = number(lines);
    assert!(
        (found - expected).abs() <= error * expected.abs(),
        "{lines:?}: {found}, not {expected}"
    );
}

fn error(text: &str) -> String {
    parse(text).expect_err(text).message
}

#[test]
fn prints_and_reads_back() {
    for text in [
        "integral(t^2 for t in 0..10 s)",
        "root(cos(x) - x for x in 0..1) =",
        "derivative(s(t), t)",
        "a(t) := derivative(s(t), t, 2)",
        "2*integral(1/x for x in a..b + 1) + 1",
        "integral(integral(x*y for x in 0..y) for y in 0..1)",
    ] {
        assert_eq!(parse(text).map(|s| s.to_string()).as_deref(), Ok(text));
    }
    assert_eq!(
        parse("derivative(x, x, 1)").map(|s| s.to_string()),
        Ok("derivative(x, x)".into())
    );
}

#[test]
fn says_what_is_wrong() {
    for (text, message) in [
        ("integral()", "integral needs an expression"),
        ("integral(x)", "needs a variable and its range"),
        ("integral(x, 0, 1)", "needs a variable and its range"),
        ("integral(x for x in v)", "a whole range, without a step"),
        ("root(x for x in 0..1 step 0.1)", "without a step"),
        ("integral(x*y for x in 0..1 for y in 0..1)", "has one for"),
        ("integral(x for x in 0..1", "a ) is missing"),
        ("integral := 3", "integral is predefined"),
        ("integral.(x)", "integral is no function of elements"),
        ("derivative(x)", "derivative needs its variable"),
        ("derivative(x, 2)", "the variable is a name"),
        ("derivative(x, π)", "π is predefined"),
        ("derivative(x, x, 5)", "a whole number from 1 to 4"),
        ("derivative(x, x, n)", "a whole number from 1 to 4"),
        // A number is no factor of a variable: `2 m` is two meters.
        ("integral(2 m for m in 0..1)", "m is a parameter here"),
        ("derivative(3 t^2, t)", "t is a parameter here"),
    ] {
        let found = error(text);
        assert!(found.contains(message), "{text}: {found}");
    }
}

#[test]
fn integrates() {
    use std::f64::consts::PI;
    let cases = [
        ("integral(x^2 for x in 0..3)", 9.0),
        ("integral(x^2 for x in 3..0)", -9.0),
        ("integral(sin(x) for x in 0..π)", 2.0),
        ("integral(exp(-x^2) for x in -100..100)", PI.sqrt()),
        // Steps, a corner, poles at an end that have an integral, no value in the middle.
        ("integral({0 if x < 0.3; 1 otherwise} for x in 0..1)", 0.7),
        ("integral(abs(x - 0.3) for x in 0..1)", 0.29),
        ("integral(1/sqrt(x) for x in 0..1)", 2.0),
        ("integral(1/sqrt(1 - x) for x in 0..1)", 2.0),
        ("integral(ln(x) for x in 0..1)", -1.0),
        ("integral(sin(x)/x for x in -1..1)", 1.892_166_140_734_366),
        // A narrow peak, and many waves.
        ("integral(1/(1e-6 + x^2) for x in -1..1)", 3_139.592_654),
        ("integral(sin(x)^2 for x in 0..1000)", 499.767_490_1),
        ("integral(integral(x*y for x in 0..y) for y in 0..1)", 0.125),
    ];
    for (text, expected) in cases {
        close(&[&format!("{text} =")], expected, 2e-8);
    }
    // What cancels is 0, not rounding.
    assert_eq!(value("integral(sin(x) for x in 0..2*π)"), "0");
    let there_and_back = "integral({1 if x < 0.3; -1 if x < 0.6; 0 otherwise} for x in 0..1)";
    assert_eq!(value(there_and_back), "0");
    assert_eq!(value("integral(x for x in 2..2)"), "0");
    assert_eq!(value("integral(exp(1i*x) for x in 0..π)"), "2i");
    let from = &["F(x) := integral(1/t for t in 1..x)", "F(e) ="];
    assert_eq!(last(from), "1");
}

#[test]
fn an_integral_has_the_unit_of_its_area() {
    assert_eq!(value("integral(9.81 m/s^2 for t in 0..2 s)"), "19.62 m/s");
    let piecewise = "integral({0 if t < 1 s; 5 A otherwise} for t in 0..3 s)";
    assert_eq!(value(piecewise), "10 C");
    assert_eq!(value("integral(5 A for t in 1 s..1 s)"), "0 C");
    // Each to its own: the variable is no other one.
    let t = &[
        "t := 7 s",
        "a := 2 m/s^2",
        "v(t) := integral(a for t in 0..t)",
        "v(3 s) =",
    ];
    assert_eq!(last(t), "6 m/s");
}

#[test]
fn an_integral_that_has_no_value_says_so() {
    for text in [
        "integral(1/x for x in 0..1)",
        "integral(1/x^2 for x in 0..1)",
        "integral(1/(x - 0.3) for x in 0..1)",
    ] {
        assert!(
            value(text).contains("settles on no value"),
            "{text}: {}",
            value(text)
        );
    }
    assert!(value("integral([x, 1] for x in 0..1)").contains("needs a number, not a row"));
    assert!(value("integral(x for x in 0 s..1 m)").contains("can't go from s to m"));
    assert!(value("integral(x for x in 0..1i)").contains("real numbers"));
    assert!(
        value("integral({1 m if x < 0.5; 1 s otherwise} for x in 0..1)")
            .contains("its values are in")
    );
    assert!(value("integral(y for x in 0..1)").contains("y is not defined"));
}

#[test]
fn differentiates() {
    let cases = [
        ("x := 3", "x^2", 6.0),
        ("x := 1", "sin(x)", 1f64.cos()),
        ("x := 0", "exp(x)", 1.0),
        ("x := 1e-9", "sin(x)", 1.0),
        ("x := 1e6", "x^2", 2e6),
        ("x := 2", "1/x", -0.25),
        ("x := 1e-3", "sqrt(x)", 0.5 / 1e-3f64.sqrt()),
        ("x := 0", "sin(1e6*x)", 1e6),
        ("x := 0", "sin(2*π*50*x)", 100.0 * std::f64::consts::PI),
        ("x := 1", "ln(x)", 1.0),
        ("x := 1e10", "sin(x)", 1e10f64.cos()),
    ];
    for (at, of, expected) in cases {
        close(&[at, &format!("derivative({of}, x) =")], expected, 1e-8);
    }
    let zero = |at: &str, of: &str| number(&[at, &format!("derivative({of}, x) =")]);
    assert_eq!(zero("x := 0", "x^2"), 0.0);
    assert_eq!(zero("x := 0", "cos(x)"), 0.0);
    assert_eq!(zero("x := 0.5", "{5 if x < 1; x otherwise}"), 0.0);
    assert!(zero("x := π/2", "sin(x)").abs() < 1e-9);
}

#[test]
fn higher_derivatives() {
    let of = |order: u32| format!("derivative(sin(x), x, {order}) =");
    let (sin, cos) = 1f64.sin_cos();
    close(&["x := 1", &of(2)], -sin, 1e-7);
    close(&["x := 1", &of(3)], -cos, 1e-6);
    close(&["x := 1", &of(4)], sin, 1e-5);
    close(&["x := 0", "derivative(cos(x), x, 2) ="], -1.0, 1e-8);
}

#[test]
fn a_derivative_is_a_function_with_units() {
    let s = "s(t) := 0.5*(9.81 m/s^2)*t^2";
    let v = "v(t) := derivative(s(t), t)";
    let a = "a(t) := derivative(s(t), t, 2)";
    assert_eq!(last(&[s, v, "v(2 s) ="]), "19.62 m/s");
    assert_eq!(last(&[s, v, "v(0 s) ="]), "0 m/s");
    assert_eq!(last(&[s, a, "a(2 s) ="]), "9.81 m/s^2");
    // The derivative of an integral is what was integrated.
    let area = "A(x) := integral(cos(t) for t in 0..x)";
    close(&[area, "x := 1", "derivative(A(x), x) ="], 1f64.cos(), 1e-7);
}

#[test]
fn where_there_is_no_derivative_it_says_so() {
    for (at, of) in [
        ("x := 0", "abs(x)"),
        ("x := 2", "abs(x - 2) + x"),
        ("x := 0", "{0 if x < 0; 1 otherwise}"),
        ("x := 0", "sqrt(x)"),
    ] {
        let found = last(&[at, &format!("derivative({of}, x) =")]);
        assert!(found.contains("has no derivative at x ="), "{of}: {found}");
    }
    // The parts of a movement: it has a speed where they meet, but no acceleration.
    let s = "s(t) := {0 if t < 1; (t - 1)^2 otherwise}";
    assert_eq!(last(&[s, "t := 1", "derivative(s(t), t) ="]), "0");
    let second = last(&[s, "t := 1", "derivative(s(t), t, 2) ="]);
    assert!(second.contains("no derivative at t = 1"), "{second}");
    assert_eq!(value("derivative(x^2, x)"), "x is not defined");
    assert!(last(&["x := 0", "derivative(1/x, x) ="]).contains("division by zero"));
    assert!(last(&["x := [1, 2]", "derivative(x, x) ="]).contains("where x is a number"));
    // A variable was computed once, and doesn't change with another one.
    let constant = last(&["x := 3", "y := x^2", "derivative(y, x) ="]);
    assert!(constant.contains("make it a function, y(x)"), "{constant}");
    assert_eq!(last(&["x := 3", "derivative(2*π, x) ="]), "0");
}

#[test]
fn finds_roots() {
    let cases = [
        ("root(cos(x) - x for x in 0..1)", 0.739_085_133_215_160_6),
        ("root(x^2 - 2 for x in 0..2)", 2f64.sqrt()),
        ("root(x^3 for x in -1..2)", 0.0),
        ("root(sin(x) for x in 3..100)", std::f64::consts::PI),
        // From the other end, the last one.
        ("root(sin(x) for x in 10..3)", 3.0 * std::f64::consts::PI),
        // The function has no value at one end, or no real one.
        ("root(ln(x) - 1 for x in 0..5)", std::f64::consts::E),
        ("root(sqrt(x) - 2 for x in -5..5)", 4.0),
        // A pole is no root.
        ("root(tan(x) for x in 1..4)", std::f64::consts::PI),
    ];
    for (text, expected) in cases {
        let found = number(&[&format!("{text} =")]);
        assert!((found - expected).abs() < 1e-7, "{text}: {found}");
    }
    assert_eq!(value("root(sin(x) for x in -1..2)"), "0");
    let i = "i(t) := 2 A*exp(-t/(5 ms))";
    let found = last(&[i, "root(i(t) - 1 A for t in 0..1 s) ="]);
    assert_eq!(found, "0.00346574 s");
}

#[test]
fn without_a_root_it_says_so() {
    for text in [
        "root(x^2 + 1 for x in 0..2)",
        "root(1/(x - 0.3) for x in 0..1)",
        "root({-1 if x < 0.3; 1 otherwise} for x in 0..1)",
    ] {
        assert!(
            value(text).contains("no root found"),
            "{text}: {}",
            value(text)
        );
    }
    assert!(value("root(x + 1i for x in 0..1)").contains("all are complex"));
    assert!(value("root(y for x in 0..1)").contains("y is not defined"));
    assert!(value("root(x/0 for x in 0..1)").contains("division by zero"));
}

fn row(text: &str) -> Row {
    typeset::formula(text, ImaginaryUnit::I)
}

#[test]
fn typeset_with_signs() {
    let integral = Node::Integral {
        from: Row::chars("0"),
        to: Row::chars("b"),
        of: Row::chars("x+1"),
        by: Row::chars("x"),
    };
    // Its `dx` ends it, so a sum needs no parentheses, nor does what follows.
    let text = "integral(x + 1 for x in 0..b)";
    assert_eq!(row(text).nodes, std::slice::from_ref(&integral));
    assert_eq!(row(&format!("{text}*2")).nodes[0], integral);
    assert_eq!(
        row(&format!("{text}^2")).nodes[0],
        Node::Paren(Row::new(vec![integral]))
    );
    let mut by = Row::chars("t");
    by.nodes.push(Node::Sup(Row::chars("2")));
    let of = Row::new(vec![Node::Paren(Row::chars("t+1"))]);
    assert_eq!(
        row("derivative(t + 1, t, 2)").nodes,
        [Node::Derivative { by, of }]
    );
    assert_eq!(
        row("root(x for x in 0..1)").nodes[..4],
        Row::chars("root").nodes
    );
}

/// The text of what `keys` make in the structural editor, `←` and `→` the arrow keys, `⌫`
/// Backspace.
fn text(keys: &str) -> String {
    let mut editor = Editor::default();
    for key in keys.chars() {
        match key {
            '←' => editor.left(false),
            '→' => editor.right(false),
            '⌫' => editor.backspace(),
            key => editor.type_char(key),
        }
    }
    editor.root().linear()
}

#[test]
fn typed_with_signs() {
    assert_eq!(text("∫0→1→x^2+1→x→="), "integral(x^(2)+1 for x in 0..1)=");
    assert_eq!(text("∫0→1→x→x→*2"), "integral(x for x in 0..1)*2");
    assert_eq!(text("∫0→1→x→x→^2"), "(integral(x for x in 0..1))^(2)");
    assert_eq!(text("∫0→1→x→x→/2"), "((integral(x for x in 0..1))/(2))");
    // A sum ends what a derivative is of; the order goes with the variable.
    assert_eq!(text("∂t→t^2+1"), "derivative(t^(2), t)+1");
    assert_eq!(text("∂t^2→→s(t)="), "derivative(s(t), t, 2)=");
    assert_eq!(text("∂t→t→*2"), "(derivative(t, t))*2");
    assert_eq!(text("a∂t→t"), "a derivative(t, t)");
    for empty in ["∫⌫", "∂⌫", "∫→→⌫⌫⌫"] {
        assert_eq!(text(empty), Row::default().linear(), "{empty}");
    }
    assert!(parse(&text("∫0→1→x")).is_err());
}

#[test]
fn the_selection_is_what_they_are_of() {
    for (key, expected) in [
        ('∫', "integral(x^(2) for ■ in ■..■)"),
        ('∂', "derivative(x^(2), ■)"),
    ] {
        let mut editor = Editor::default();
        editor.type_text("x^2");
        editor.select_all();
        editor.type_char(key);
        assert_eq!(editor.root().linear(), expected);
        // Backspace gives it back.
        editor.backspace();
        assert_eq!(editor.root().linear(), "x^(2)");
    }
}

#[test]
fn text_modes_syntax_typed_graphically_means_the_same() {
    for written in [
        "integral(1/x for x in 1..2) =",
        "root(x^2 - 1/x for x in 0.5..2) =",
        "derivative(t^2, t, 2)",
        "f(x) := integral(x^2 for x in 0..x) + 1",
    ] {
        let graphical = text(written);
        assert_eq!(parse(&graphical), parse(written), "{written}: {graphical}");
        assert!(parse(written).is_ok(), "{written}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// The derivative and the integral of a polynomial are what algebra says.
    #[test]
    fn polynomials(a in -9i32..9, b in -9i32..9, c in -9i32..9, x in -50i32..50) {
        let x = f64::from(x) / 10.0;
        let (p, q, r) = (f64::from(a), f64::from(b), f64::from(c));
        let f = format!("f(x) := ({a})*x^2 + ({b})*x + ({c})");
        let at = format!("x := {x}");
        let slope = number(&[&f, &at, "derivative(f(x), x) ="]);
        let expected = 2.0 * p * x + q;
        prop_assert!((slope - expected).abs() < 1e-7, "{slope}, not {expected}");
        let area = number(&[&f, &at, "integral(f(t) for t in 0..x) ="]);
        let expected = p * x.powi(3) / 3.0 + q * x * x / 2.0 + r * x;
        prop_assert!((area - expected).abs() < 1e-8, "{area}, not {expected}");
    }
}

/// How often an integral asks for the values of a function that jumps `jumps` times.
fn asked(jumps: usize) -> usize {
    let mut asked = 0;
    let step = |x: f64| (x * (jumps + 1) as f64).floor();
    let found = mathgui_core::numerics::integral(
        |x| {
            asked += 1;
            Ok::<_, ()>(step(x).into())
        },
        0.0,
        1.0,
    );
    let value = found.expect("no error").expect("a value").re;
    assert!(
        (value - jumps as f64 / 2.0).abs() < 1e-10,
        "{jumps}: {value}"
    );
    asked
}

#[test]
fn jumps_cost_an_integral_little() {
    for jumps in [1, 2, 6, 10] {
        let asked = asked(jumps);
        assert!(asked < 200 + 400 * jumps, "{jumps}: {asked}");
    }
}

proptest! {
    /// Wherever the range ends and the function jumps, near an end or not.
    #[test]
    fn an_integral_of_steps_is_exact(at in 0.0..1.0f64, end in 0.0..1.0f64, near in 0.0..1e-2f64) {
        for at in [at, end - near, near, end / 2.0 + near] {
            let step = |x: f64| Ok::<_, ()>(if x < at { 2.0 } else { -1.0 }.into());
            let found = mathgui_core::numerics::integral(step, 0.0, end);
            let value = found.expect("no error").expect("a value").re;
            let before = at.clamp(0.0, end);
            let expected = 2.0 * before - (end - before);
            prop_assert!((value - expected).abs() < 1e-9, "{at}, {end}: {value}, not {expected}");
        }
    }
}

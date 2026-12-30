//! Text mode's syntax: what formulas mean, how they print, and the errors in those that
//! don't parse.

use mathgui_core::ast::{
    Big, Case, Comparison, Condition, Expr, Form, Index, Loop, MAX_ORDER, Op, Over, Span,
    Statement, Unit, Variable,
};
use mathgui_core::parse::{parse, parse_expr, parse_unit};
use mathgui_core::units::is_angle;
use proptest::prelude::*;

fn expr(text: &str) -> Expr {
    parse_expr(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// `text` as the printer writes what it parses into.
fn canonical(text: &str) -> String {
    expr(text).to_string()
}

fn n(value: f64) -> Expr {
    Expr::Number(value)
}

fn x() -> Expr {
    Expr::name("x")
}

fn pow(base: Expr, exponent: Expr) -> Expr {
    Expr::binary(Op::Pow, base, exponent)
}

/// The message and the text it points at, for text that doesn't parse.
fn error(text: &str) -> (String, String) {
    let error = parse(text).expect_err(text);
    (error.message, text[error.span].to_owned())
}

#[test]
fn operators_bind_in_the_usual_order() {
    assert_eq!(canonical("1+2*3^2"), "1 + 2*3^2");
    assert_eq!(expr("2^3^2"), pow(n(2.0), pow(n(3.0), n(2.0))));
    assert_eq!(expr("-x^2"), -pow(x(), n(2.0)));
    assert_eq!(expr("-2*3"), Expr::binary(Op::Mul, -n(2.0), n(3.0)));
    assert_eq!(expr("2^-1"), pow(n(2.0), -n(1.0)));
    assert_eq!(expr("a-b-c"), expr("(a-b)-c"));
    assert_eq!(expr("a/b/c"), expr("(a/b)/c"));
}

fn unit(text: &str) -> Unit {
    parse_unit(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn quantity(value: f64, unit: &str) -> Expr {
    Expr::quantity(n(value), self::unit(unit))
}

#[test]
fn a_name_after_a_number_is_its_unit() {
    assert_eq!(expr("5 m"), quantity(5.0, "m"));
    assert_eq!(expr("5m"), quantity(5.0, "m"));
    assert_eq!(
        unit("kg*m/s^2"),
        Unit::new(vec![("kg".into(), 1), ("m".into(), 1), ("s".into(), -2)])
    );
    assert_eq!(canonical("9.81 m/s^2"), "9.81 m/s^2");
    assert_eq!(canonical("1 kg/(m*s)"), "1 kg/(m*s)");
    assert_eq!(canonical("1 kg/m/s"), "1 kg/(m*s)");
    assert_eq!(canonical("1 s^-1*kg"), "1 kg/s");
    assert_eq!(canonical("1 s^(-1)"), "1 s^-1");
    assert_eq!(canonical("1 (m/s)^2"), "1 m^2/s^2");
    assert_eq!(canonical("2 kWh"), "2 kWh");
    assert_eq!(canonical("20 °C"), "20 °C");
    assert_eq!(canonical("30°"), "30°");
    assert_eq!(canonical("30 °"), "30°");
    assert_eq!(canonical("4in"), "4 in");
    // A unit binds tighter than any operator.
    assert_eq!(
        expr("1/5 m"),
        Expr::binary(Op::Div, n(1.0), quantity(5.0, "m"))
    );
    assert_eq!(expr("-5 m"), -quantity(5.0, "m"));
    assert_eq!(canonical("(5 m)^2"), "(5 m)^2");
    // The unit goes on through `*` and `/` before units, and only there.
    assert_eq!(
        expr("5 m/2"),
        Expr::binary(Op::Div, quantity(5.0, "m"), n(2.0))
    );
    assert_eq!(
        expr("5 m*x"),
        Expr::binary(Op::Mul, quantity(5.0, "m"), x())
    );
    assert_eq!(
        expr("5 m/(s*x)"),
        Expr::binary(Op::Div, quantity(5.0, "m"), expr("s*x"))
    );
    assert_eq!(
        expr("(5 m)/s"),
        Expr::binary(Op::Div, quantity(5.0, "m"), Expr::name("s"))
    );
    assert_eq!(canonical("(5 m)/s"), "(5 m)/s");
    assert_eq!(canonical("(x*5 m)*s"), "(x*5 m)*s");
    assert_eq!(canonical("(-5 m)*s"), "(-5 m)*s");
    // A unit's name stays free for a variable.
    assert_eq!(expr("m*s"), expr("m*s"));
    assert_eq!(
        parse("m := 2 kg").map(|s| s.to_string()),
        Ok("m := 2 kg".into())
    );
}

#[test]
fn a_number_and_a_unit_are_imaginary_with_i_between() {
    assert_eq!(expr("4iΩ"), Expr::quantity(Expr::Imaginary(4.0), unit("Ω")));
    assert_eq!(canonical("4iΩ"), "4i Ω");
    assert_eq!(canonical("4i m"), "4i m");
    assert_eq!(canonical("4iin"), "4i in");
    assert_eq!(canonical("4i\\Omega"), "4i Ω");
}

#[test]
fn a_unit_follows_parentheses_too() {
    assert_eq!(
        expr("(3 + 4i) Ω"),
        Expr::quantity(expr("3 + 4i"), unit("Ω"))
    );
    assert_eq!(canonical("(3 + 4i)Ω"), "(3 + 4i) Ω");
    assert_eq!(canonical("(x) m/s"), "(x) m/s");
    assert_eq!(canonical("(5 m) s"), "(5 m) s");
    // `(in)` alone would read as a unit after `*`.
    assert_eq!(canonical("(0 °C)*(in) °C"), "(0 °C)*(in) °C");
    // Only right after them: `(5 m)/s` divides by a variable.
    assert_eq!(
        expr("(5 m)/s"),
        Expr::binary(Op::Div, quantity(5.0, "m"), Expr::name("s"))
    );
    assert_eq!(
        error("(a + b)x"),
        (
            "x is no unit; to multiply, write (a + b)*x".into(),
            "x".into()
        )
    );
    assert_eq!(error("f(x)m").0, "an operator is missing before m");
}

#[test]
fn a_number_times_a_power_of_ten_has_one_unit() {
    let scaled = |power: Expr| Expr::binary(Op::Mul, n(4.0), pow(n(10.0), power));
    let length = Expr::quantity(scaled(-n(3.0)), unit("m"));
    for text in ["4*10^-3 m", "4*10^(-3) m", "4·10^−3 m", "(4*10^-3) m"] {
        assert_eq!(expr(text), length, "{text}");
        assert_eq!(canonical(text), "4*10^-3 m");
    }
    assert_eq!(canonical("-2*4*10^3 m/s^2 + 1"), "-2*4*10^3 m/s^2 + 1");
    // As typed without a unit, and where it is one of the exponent.
    assert_eq!(expr("4*10^3"), scaled(n(3.0)));
    assert_eq!(canonical("4*10^(3 m)"), "4*10^(3 m)");
    // What a division takes is said by parentheses.
    assert_eq!(canonical("1/(4*10^3 m)"), "1/(4*10^3 m)");
    // A step is no unit, and a name is none either.
    assert_eq!(canonical("0..4*10^3 step 10"), "0..4*10^3 step 10");
    let (message, _) = error("4*10^3 x");
    assert_eq!(message, "x is no unit; to multiply, write 4*10^3*x");
}

#[test]
fn shows_values_in_a_unit_after_equals() {
    assert_eq!(
        parse("v = km/h"),
        Ok(Statement::Evaluate(
            Expr::name("v"),
            Some(unit("km/h")).into()
        ))
    );
    assert_eq!(
        parse("v=((km)/(h))").map(|s| s.to_string()),
        Ok("v = km/h".into())
    );
    assert_eq!(parse("T = °F").map(|s| s.to_string()), Ok("T = °F".into()));
}

#[test]
fn says_why_a_unit_does_not_parse() {
    let cases = [
        ("2x", "x is no unit; to multiply, write 2*x", "x"),
        ("2π", "π is no unit; to multiply, write 2*π", "π"),
        (
            "3sin(x)",
            "sin is no unit; to multiply, write 3*sin(…)",
            "sin",
        ),
        ("1.5e3 i", "i is no unit; to multiply, write 1.5e3*i", "i"),
        (
            "5 m^x",
            "a unit's power is a whole number, such as m^2",
            "x",
        ),
        (
            "5 m^1.5",
            "a unit's power is a whole number, such as m^2",
            "1.5",
        ),
        (
            "5 °C*m",
            "°C stands alone: it can't be combined with other units or raised to a power \
             (use K)",
            "°C*m",
        ),
        ("°C", "°C is a unit: write it after a number", "°C"),
        (
            "v = 3",
            "= comes only at the end, or before the unit to show the value in; define with :=",
            "=",
        ),
        ("v = km h", "an operator is missing before h", "h"),
        ("v = km/x", "x is no unit", "x"),
        (
            "f(t) := 3t^2",
            "t is a parameter here, but after a number it is a unit; to multiply by the \
             parameter, write 3*t",
            "t",
        ),
        (
            "f(s) := 5 m/s",
            "s is a parameter here, but after a number it is a unit; to use the parameter, \
             write (5 m)/s",
            "s",
        ),
    ];
    for (text, message, at) in cases {
        assert_eq!(error(text), (message.to_owned(), at.to_owned()), "{text}");
    }
    // Where the parameter isn't a unit, or comes without a number, all is well.
    assert!(parse("f(t) := 3*t^2 + 2 s").is_ok());
    assert!(parse("f(x) := (5 m)/x").is_ok());
}

#[test]
fn prints_parentheses_only_where_needed() {
    assert_eq!(canonical("((a+b))*c"), "(a + b)*c");
    assert_eq!(canonical("a-(b+c)"), "a - (b + c)");
    assert_eq!(canonical("(a-b)+c"), "a - b + c");
    assert_eq!(canonical("(-2)^2"), "(-2)^2");
    assert_eq!(canonical("(2^3)^2"), "(2^3)^2");
    assert_eq!(canonical("-(a*b)"), "-(a*b)");
    assert_eq!(canonical("a*-b"), "a*(-b)");
    assert_eq!(canonical("(2*x)^2"), "(2*x)^2");
    assert_eq!(canonical("x^(2*y)"), "x^(2*y)");
    assert_eq!(canonical("f( a ,b )"), "f(a, b)");
    assert_eq!(canonical("0.10"), "0.1");
    assert_eq!(canonical("1e21"), "1e21");
}

#[test]
fn reads_names_and_typeset_operators() {
    assert_eq!(canonical("x_1 + α·v_max"), "x_1 + α*v_max");
    assert_eq!(canonical("6×2÷3−1"), "6*2/3 - 1");
}

#[test]
fn reads_statements() {
    assert_eq!(
        parse("f(x, y) := x*y"),
        Ok(Statement::Define {
            name: "f".into(),
            params: vec!["x".into(), "y".into()],
            body: expr("x*y"),
            shown: None,
        })
    );
    assert_eq!(
        parse("x := 5 m + 3 m ="),
        Ok(Statement::Define {
            name: "x".into(),
            params: Vec::new(),
            body: expr("5 m + 3 m"),
            shown: Some(Form::default()),
        })
    );
    assert_eq!(
        parse("v:=1 m/s=km/h"),
        Ok(Statement::Define {
            name: "v".into(),
            params: Vec::new(),
            body: expr("1 m/s"),
            shown: Some(Some(unit("km/h")).into()),
        })
    );
    assert_eq!(
        parse("v_0 := 3").map(|s| s.to_string()),
        Ok("v_0 := 3".into())
    );
    assert_eq!(
        parse("f(2) ="),
        Ok(Statement::Evaluate(expr("f(2)"), Form::default()))
    );
    assert_eq!(parse("a + b"), Ok(Statement::Expr(expr("a + b"))));
}

#[test]
fn says_why_and_where_text_does_not_parse() {
    let cases = [
        ("", "the formula is empty", ""),
        ("2 +", "a value is missing after +", ""),
        ("2 + * 3", "a value is missing between + and *", "*"),
        ("(1 + 2", "a ) is missing", ""),
        ("1 + 2)", ") has no ( before it", ")"),
        ("a b", "an operator is missing before b", "b"),
        ("2(x + 1)", "an operator is missing before (", "("),
        (
            "x := 3 m = m =",
            "= comes only at the end; define with :=",
            "=",
        ),
        (
            "x := 3 = 4",
            "= comes only at the end, or before the unit to show the value in; define with :=",
            "=",
        ),
        (
            "f(x) := x^2 =",
            "a function has no value to show; evaluate a call such as f(1) =",
            "=",
        ),
        ("x : 3", "write := to define", ":"),
        (
            "2*x := 3",
            "only a name, or a function such as f(x, y), can be defined",
            "2*x",
        ),
        ("f(x, x) := x", "x is a parameter twice", "f(x, x)"),
        ("x :=", "the definition needs a value after :=", ""),
        ("f()", "an argument is missing", ")"),
        ("()", "the parentheses are empty", ")"),
        ("2 $ 3", "$ has no meaning here", "$"),
        (
            "x := 1,5",
            "decimal places follow a point, not a comma: 1.5",
            ",",
        ),
        (
            "2*(1,25 + x)",
            "decimal places follow a point, not a comma: 1.25",
            ",",
        ),
        ("1, 5", ", has no meaning here", ","),
        ("x,5", ", has no meaning here", ","),
        ("f(1 2)", "a , or ) is missing", "2"),
        ("1e999", "the number is too large", "1e999"),
    ];
    for (text, message, at) in cases {
        assert_eq!(error(text), (message.to_owned(), at.to_owned()), "{text}");
    }
}

#[test]
fn reads_greek_letters_written_as_commands() {
    assert_eq!(canonical("2*\\pi*\\Delta_x"), "2*π*Δ_x");
    assert_eq!(expr("v_\\theta"), Expr::name("v_θ"));
    assert_eq!(
        error("\\sqrt(2) ="),
        (
            "\\sqrt is no command (a Greek letter such as \\alpha)".into(),
            "\\sqrt".into()
        )
    );
}

#[test]
fn a_number_with_i_or_j_after_it_is_imaginary() {
    assert_eq!(expr("4i"), Expr::Imaginary(4.0));
    assert_eq!(expr("2.5e3j"), Expr::Imaginary(2500.0));
    assert_eq!(canonical("3 + 4j"), "3 + 4i");
    // A name that only begins with i, and i on its own, are names.
    assert_eq!(expr("i_1 + i"), expr("i_1 + i"));
    assert_eq!(
        error("2i_1"),
        (
            "i_1 is no unit; to multiply, write 2*i_1".into(),
            "i_1".into()
        )
    );
    assert_eq!(expr("4i^2"), pow(Expr::Imaginary(4.0), n(2.0)));
}

#[test]
fn predefined_names_cannot_be_defined() {
    for (text, message) in [
        ("π := 3", "π is predefined and can't be defined"),
        ("e := 3", "e is predefined and can't be defined"),
        ("sin(x) := x", "sin is predefined and can't be defined"),
        ("f(e) := 2*e", "e is predefined and can't be a parameter"),
    ] {
        assert_eq!(
            parse(text).map_err(|e| e.message),
            Err(message.into()),
            "{text}"
        );
    }
}

#[test]
fn refuses_formulas_nested_too_deeply() {
    for text in [
        format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000)),
        format!("{}1", "-".repeat(10_000)),
        format!("2{}", "^2".repeat(10_000)),
    ] {
        assert_eq!(error(&text).0, "the formula is nested too deeply");
    }
}

fn polar(magnitude: Expr, angle: Expr) -> Expr {
    Expr::binary(Op::Polar, magnitude, angle)
}

#[test]
fn an_angle_sign_joins_a_magnitude_and_an_angle() {
    let thirty = polar(n(5.0), quantity(30.0, "°"));
    for text in ["5∠30°", "5@30°", "5\\angle30°", "5 \\angle 30 °"] {
        assert_eq!(expr(text), thirty, "{text}");
    }
    assert_eq!(canonical("5@30°"), "5∠30°");
    assert_eq!(canonical("x\\angle\\phi"), "x∠φ");
    assert_eq!(canonical("5@-30°"), "5∠-30°");
    assert_eq!(canonical("5∠(ω*t)"), "5∠(ω*t)");
    // Tighter than products and signs, less than powers.
    assert_eq!(expr("10∠30°/2∠10°"), expr("(10∠30°)/(2∠10°)"));
    assert_eq!(expr("-5∠30°"), -thirty.clone());
    assert_eq!(expr("2^3∠x^2"), polar(expr("2^3"), expr("x^2")));
    assert_eq!(canonical("(2∠30°)^2"), "(2∠30°)^2");
    // The angle's unit is one name: what follows it is a variable again.
    assert_eq!(
        expr("5∠30°*s"),
        Expr::binary(Op::Mul, thirty, Expr::name("s"))
    );
}

#[test]
fn a_number_in_polar_form_has_its_unit_after_the_angle_or_the_magnitude() {
    let volts = Expr::quantity(polar(n(230.0), quantity(30.0, "°")), unit("V"));
    assert_eq!(expr("230∠30° V"), volts);
    assert_eq!(expr("230∠30°V"), volts);
    assert_eq!(expr("(230∠30°) V"), volts);
    assert_eq!(canonical("(230∠30°) V"), "230∠30° V");
    assert_eq!(canonical("230∠-0.5 V/m"), "230∠-0.5 V/m");
    assert_eq!(
        expr("230 V∠30°"),
        polar(quantity(230.0, "V"), quantity(30.0, "°"))
    );
    // No angle is a temperature: these are coulombs.
    assert_eq!(expr("5∠30°C"), expr("(5∠30°) C"));
}

#[test]
fn says_why_a_polar_form_does_not_parse() {
    let cases = [
        ("5∠", "a value is missing after ∠", ""),
        ("∠30°", "a value is missing before ∠", "∠"),
        (
            "2∠30°^2",
            "to raise a number in polar form, put it in parentheses: (2∠30°)^2",
            "^",
        ),
        ("5∠30° rad", "rad can't be the unit of the magnitude", "rad"),
        (
            "z = ∠ deg",
            "after = ∠ comes the magnitude's unit; the angle is shown in °",
            "deg",
        ),
        ("5∠30x", "x is no unit; to multiply, write 5∠30*x", "x"),
    ];
    for (text, message, at) in cases {
        assert_eq!(error(text), (message.to_owned(), at.to_owned()), "{text}");
    }
}

#[test]
fn shows_values_in_polar_form_after_equals() {
    let printed = |text: &str| parse(text).map(|s| s.to_string());
    assert_eq!(printed("Z=@"), Ok("Z = ∠".into()));
    assert_eq!(printed("Z=∠kΩ"), Ok("Z = ∠ kΩ".into()));
    assert_eq!(printed("Z:=3+4i=∠"), Ok("Z := 3 + 4i = ∠".into()));
}

/// Names, among them `e5`, `i` and `j`, which look like parts of numbers, and units'
/// names, which a variable may have.
fn names() -> impl Strategy<Value = &'static str> + Clone {
    prop::sample::select(vec![
        "x", "y_1", "α", "e", "e5", "E", "sin", "i", "j", "in", "m", "s",
    ])
}

/// Numbers as written: never negative, some printed with an exponent.
fn numbers() -> impl Strategy<Value = f64> + Clone {
    prop_oneof![
        (0u32..1000).prop_map(f64::from),
        (0.0..1e6f64),
        prop::sample::select(vec![0.5, 1e21, 2.5e-7, 1e-300, f64::MAX]),
    ]
}

/// Units as the parser makes them: a temperature or degree alone, or units with whole
/// powers, those not below 0 first.
pub fn units() -> impl Strategy<Value = Unit> + Clone {
    let name = prop::sample::select(vec![
        "m", "km", "s", "kg", "Ω", "in", "h", "µA", "eV", "C", "F", "°", "%",
    ]);
    let power = prop_oneof![1 => Just(1), 1 => -3..=3i32];
    prop_oneof![
        prop::sample::select(vec!["°C", "°F", "°", "deg", "rad", "%"]).prop_map(Unit::named),
        prop::collection::vec((name, power), 1..4).prop_map(|factors| {
            Unit::new(
                factors
                    .into_iter()
                    .map(|(n, p)| (n.to_owned(), p))
                    .collect(),
            )
        }),
    ]
}

/// How values are shown: plainly, in a unit, in polar form (whose unit is no angle's).
pub fn forms() -> impl Strategy<Value = Form> + Clone {
    (any::<bool>(), prop::option::of(units())).prop_map(|(polar, unit)| Form {
        polar,
        unit: unit.filter(|u| !(polar && is_angle(u))),
    })
}

/// Conditions over values from `values`, their chains going one way.
fn conditions(
    values: impl Strategy<Value = Expr> + Clone + 'static,
) -> impl Strategy<Value = Condition> {
    use Comparison::*;
    let chain = prop_oneof![
        prop::sample::subsequence(vec![Equal, Less, LessEqual], 1..3),
        prop::sample::subsequence(vec![Greater, Equal, GreaterEqual], 1..3),
        Just(vec![NotEqual]),
    ];
    let compare =
        (values.clone(), chain, values.clone(), values).prop_map(|(first, chain, a, b)| {
            Condition::Compare(Box::new(first), chain.into_iter().zip([a, b]).collect())
        });
    compare.prop_recursive(2, 6, 2, |inner| {
        let two = (inner.clone(), inner.clone());
        prop_oneof![
            inner.prop_map(|c| Condition::Not(Box::new(c))),
            two.clone()
                .prop_map(|(a, b)| Condition::And(Box::new(a), Box::new(b))),
            two.prop_map(|(a, b)| Condition::Or(Box::new(a), Box::new(b))),
        ]
    })
}

/// Expressions as the parser makes them: numbers not negative, units only after numbers.
pub fn exprs() -> impl Strategy<Value = Expr> {
    let number = prop_oneof![
        numbers().prop_map(Expr::Number),
        numbers().prop_map(Expr::Imaginary),
    ];
    let leaf = prop_oneof![
        number.clone(),
        names().prop_map(Expr::name),
        (number, units()).prop_map(|(number, unit)| Expr::quantity(number, unit)),
        // A power of ten, with a unit after it and without: `4*10^-3 m`.
        (numbers(), -12i32..12, prop::option::of(units())).prop_map(|(value, power, unit)| {
            let size = n(f64::from(power.abs()));
            let ten = pow(n(10.0), if power < 0 { -size } else { size });
            let number = Expr::binary(Op::Mul, n(value), ten);
            match unit {
                Some(unit) => Expr::quantity(number, unit),
                None => number,
            }
        }),
    ];
    leaf.prop_recursive(5, 48, 3, |inner| {
        let op = prop::sample::select(vec![
            Op::Add,
            Op::Sub,
            Op::Mul,
            Op::Div,
            Op::Pow,
            Op::Polar,
            Op::EachAdd,
            Op::EachSub,
            Op::EachMul,
            Op::EachDiv,
            Op::EachPow,
        ]);
        prop_oneof![
            inner.clone().prop_map(|e| -e),
            inner.clone().prop_map(|e| Expr::Factorial(Box::new(e))),
            (op, inner.clone(), inner.clone()).prop_map(|(op, a, b)| Expr::binary(op, a, b)),
            (names(), prop::collection::vec(inner.clone(), 1..3))
                .prop_map(|(f, args)| Expr::Call(f.into(), args)),
            (
                prop::collection::vec((inner.clone(), conditions(inner.clone())), 1..3),
                prop::option::of(inner.clone()),
            )
                .prop_map(|(cases, otherwise)| Expr::Piecewise {
                    cases: cases
                        .into_iter()
                        .map(|(value, condition)| Case { value, condition })
                        .collect(),
                    otherwise: otherwise.map(Box::new),
                }),
            (names(), prop::collection::vec(inner.clone(), 1..3))
                .prop_map(|(f, args)| Expr::CallEach(f.into(), args)),
            inner
                .clone()
                .prop_map(|a| Expr::Call("transpose".into(), vec![a])),
            (1..3usize, prop::collection::vec(inner.clone(), 4)).prop_map(|(columns, mut all)| {
                all.truncate(2 * columns);
                Expr::Matrix(all.chunks(columns).map(<[_]>::to_vec).collect())
            }),
            (
                inner.clone(),
                prop::collection::vec(prop::option::of(inner.clone()), 1..3)
            )
                .prop_map(|(value, indexes)| {
                    let index = |at: Option<Expr>| at.map_or(Index::All, Index::At);
                    Expr::Index(Box::new(value), indexes.into_iter().map(index).collect())
                }),
            (
                inner.clone(),
                prop::sample::subsequence(vec!["i", "x", "step", "v_0"], 1..3),
                prop::collection::vec(inner.clone(), 2),
            )
                .prop_map(|(element, names, values)| {
                    let loops = names.into_iter().zip(values).map(|(name, values)| Loop {
                        name: name.into(),
                        values,
                    });
                    Expr::Loops(Box::new(element), loops.collect())
                }),
            (
                prop::sample::select(Big::ALL.to_vec()),
                inner.clone(),
                prop::sample::select(vec!["i", "n", "v_0"]),
                inner.clone(),
            )
                .prop_map(|(big, term, name, values)| {
                    let name = name.into();
                    Expr::Big(big, Box::new(term), Box::new(Loop { name, values }))
                }),
            (
                prop::sample::select(Over::ALL.to_vec()),
                inner.clone(),
                prop::sample::select(vec!["t", "x", "v_0"]),
                inner.clone(),
                inner.clone(),
            )
                .prop_map(|(over, of, name, from, to)| {
                    let name = name.into();
                    Expr::Over(over, Box::new(of), Box::new(Span { name, from, to }))
                }),
            (
                inner.clone(),
                prop::sample::select(vec!["t", "x", "v_0"]),
                1..=MAX_ORDER,
            )
                .prop_map(|(of, name, order)| {
                    let name = name.into();
                    Expr::Derivative(Box::new(of), Variable { name, order })
                }),
            (
                inner.clone(),
                inner.clone(),
                prop::option::of(inner.clone())
            )
                .prop_map(|(from, to, step)| Expr::Range(
                    Box::new(from),
                    Box::new(to),
                    step.map(Box::new)
                )),
            // A unit after parentheses.
            (inner, units()).prop_map(|(inner, unit)| Expr::quantity(inner, unit)),
        ]
    })
}

proptest! {
    #[test]
    fn printed_expressions_parse_back_the_same(e in exprs()) {
        let text = e.to_string();
        prop_assert_eq!(parse_expr(&text), Ok(e), "{}", text);
    }

    #[test]
    fn printed_statements_parse_back_the_same(
        name in prop::sample::select(vec!["f", "v_0"]),
        params in prop::sample::subsequence(vec!["x", "y", "z"], 0..3),
        body in exprs(),
        kind in 0..4,
        form in forms(),
    ) {
        let statement = match kind {
            0 => Statement::Define {
                name: name.into(),
                params: params.into_iter().map(String::from).collect(),
                body,
                shown: None,
            },
            1 => Statement::Define {
                name: name.into(),
                params: Vec::new(),
                body,
                shown: Some(form),
            },
            2 => Statement::Evaluate(body, form),
            _ => Statement::Expr(body),
        };
        let text = statement.to_string();
        prop_assert_eq!(parse(&text), Ok(statement), "{}", text);
    }

    /// Any text parses or says why not, and the error points into the text.
    #[test]
    fn any_text_parses_or_fails_cleanly(text in "[ -~·−π]{0,40}") {
        if let Err(error) = parse(&text) {
            prop_assert!(error.span.end <= text.len());
            prop_assert!(text.is_char_boundary(error.span.start));
        }
    }
}

#[test]
fn many_quotients_of_quantities_are_not_nested() {
    let element = "5 m/(a + 1)";
    let row = vec![element; 1000].join(", ");
    assert!(parse_expr(&format!("[{row}]")).is_ok());
}

//! Plots: their formulas' syntax, what those are sampled into, the axes' limits and ticks, and
//! the lines a worksheet's file has for them.

use mathgui_core::ast::{Expr, Graph, Loop, Point, Shape};
use mathgui_core::editor::Editor;
use mathgui_core::parse::{parse, parse_graph};
use mathgui_core::parts::widen_text;
use mathgui_core::plot::{Axis, Curve, Drawing, Field, Line, Name, Plot, Said, Trace, Traced};
use mathgui_core::print::{tidy_graph, tidy_unit};
use mathgui_core::rows::{Node, Row};
use mathgui_core::typeset::{self, ImaginaryUnit};
use mathgui_core::worksheet::{Content, Region, Worksheet};
use proptest::prelude::*;

use crate::syntax::exprs;

/// What a plot of `curves` below `definitions` shows, changed by `change`.
fn traced_as(definitions: &[&str], curves: &[&str], change: impl Fn(&mut Plot)) -> Traced {
    let mut plot = Plot::new(320.0, 200.0);
    plot.curves = curves
        .iter()
        .map(|formula| Curve {
            formula: (*formula).into(),
            ..Curve::default()
        })
        .collect();
    change(&mut plot);
    let mut regions: Vec<Region> = definitions
        .iter()
        .enumerate()
        .map(|(i, text)| Region {
            rounding: None,
            powers: None,
            highlight: None,
            x: 0.0,
            y: i as f32,
            content: Content::Math((*text).into()),
        })
        .collect();
    regions.push(Region {
        rounding: None,
        powers: None,
        highlight: None,
        x: 0.0,
        y: 1000.0,
        content: Content::Plot(Box::new(plot)),
    });
    let worksheet = Worksheet {
        regions,
        ..Worksheet::default()
    };
    worksheet.evaluate().plots.remove(0).1
}

fn traced(curves: &[&str]) -> Traced {
    traced_as(&[], curves, |_| {})
}

fn trace(traced: &Traced, index: usize) -> &Trace {
    let trace = traced.traces[index].as_ref().expect("a formula");
    trace.as_ref().unwrap_or_else(|e| panic!("{e}"))
}

fn lines(formula: &str) -> Vec<Vec<[f64; 2]>> {
    match &trace(&traced(&[formula]), 0).drawing {
        Drawing::Lines(lines) => lines.clone(),
        other => panic!("{formula}: {other:?}"),
    }
}

fn error(definitions: &[&str], formula: &str) -> String {
    let traced = traced_as(definitions, &[formula], |_| {});
    match &traced.traces[0] {
        Some(Err(message)) => message.clone(),
        other => panic!("{formula}: {other:?}"),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn reads_and_prints_curves_points_and_arrows() {
    let printed = |text: &str| parse_graph(text).map(|graph| graph.to_string());
    for (text, expected) in [
        ("sin(t)  for t in 0..1", "sin(t) for t in 0..1"),
        ("(a,b)", "(a, b)"),
        ("(f(a, b))", "f(a, b)"),
        ("(a + b)*2", "(a + b)*2"),
        ("0->Z→Z + 1", "0 -> Z -> Z + 1"),
        ("(1, 2) -> [3; 4]", "(1, 2) -> [3; 4]"),
        ("0 -> z for z in Z", "0 -> z for z in Z"),
    ] {
        assert_eq!(printed(text), Ok(expected.into()), "{text}");
    }
    let message = |text: &str| parse_graph(text).expect_err(text).message;
    assert!(message("a, b").contains("(x, y)"));
    assert!(message("(3, 4) N").contains("(3 N, 4 N)"));
    assert!(message("0 -> ").contains("missing after ->"));
    assert!(message("x := 2").contains("define above"));
    // Only in plots.
    assert!(parse("0 -> 3 =").is_err());
    assert!(parse("(1, 2) =").is_err());
}

#[test]
fn a_curve_bends_where_the_function_does_and_ends_with_its_range() {
    let lines = lines("sin(x) for x in 0..10");
    let [line] = &lines[..] else {
        panic!("{} pieces", lines.len());
    };
    assert_eq!((line[0][0], line[line.len() - 1][0]), (0.0, 10.0));
    for pair in line.windows(2) {
        let x = (pair[0][0] + pair[1][0]) / 2.0;
        let y = (pair[0][1] + pair[1][1]) / 2.0;
        // 0.5 points of 200, for values from -1 to 1.
        assert!((x.sin() - y).abs() < 0.005, "at {x}");
    }
}

#[test]
fn a_jump_or_a_pole_breaks_a_curve() {
    let steps = lines("floor(x) for x in 0..3.5");
    assert_eq!(steps.len(), 4);
    for (i, step) in steps.iter().enumerate() {
        assert!(step.iter().all(|p| p[1] == i as f64), "{step:?}");
    }
    assert_eq!(lines("1/x for x in -5..5").len(), 2);
    assert_eq!(lines("tan(x) for x in 0..10").len(), 4);
    // A steep line is none.
    assert_eq!(lines("atan(1000*x) for x in -1..1").len(), 1);
    assert_eq!(lines("abs(x)^(1/3) for x in -1..1").len(), 1);
}

#[test]
fn poles_do_not_flatten_the_rest_of_a_curve() {
    let limits = |formula: &str| {
        let traced = traced(&[formula]);
        (traced.y.from, traced.y.to)
    };
    let (from, to) = limits("tan(x) for x in 0..10");
    assert!((-20.0..-2.0).contains(&from) && (2.0..20.0).contains(&to));
    let (from, _) = limits("ln(x) for x in 0..5");
    assert!((-10.0..-3.0).contains(&from), "{from}");
    // A narrow peak is no pole.
    let (_, to) = limits("1/(1e-6 + (x - 0.3)^2) for x in 0..1");
    assert!(to >= 1e6, "{to}");
}

#[test]
fn a_curve_has_a_gap_where_it_has_no_real_value() {
    let lines = lines("sqrt(x) for x in -1..4");
    let [line] = &lines[..] else {
        panic!("{} pieces", lines.len());
    };
    assert!(line[0][0].abs() < 1e-3, "{:?}", line[0]);
    let traced = traced(&["sqrt(x) for x in -1..4"]);
    assert_eq!((traced.x.from, traced.x.to), (-1.0, 4.0));
    assert!(error(&[], "sqrt(x) for x in -4..-1").contains("abs(z)"));
    assert!(error(&[], "1/0 for x in 0..1").contains("division by zero"));
}

#[test]
fn a_step_or_a_vector_gives_points() {
    let points = |definitions: &[&str], formula: &str| match &trace(
        &traced_as(definitions, &[formula], |_| {}),
        0,
    )
    .drawing
    {
        Drawing::Points(points) => points.clone(),
        other => panic!("{formula}: {other:?}"),
    };
    let squares = [[1.0, 1.0], [2.0, 4.0], [3.0, 9.0]];
    assert_eq!(points(&[], "n^2 for n in 1..3 step 1"), squares);
    let v = ["v := [1; 4; 9]"];
    assert_eq!(points(&v, "v"), squares);
    assert_eq!(points(&v, "([1, 2, 3], v)"), squares);
    assert_eq!(points(&[], "(1, 2)"), [[1.0, 2.0]]);
    assert!(error(&v, "(v, [1; 2])").contains("as many"));
}

#[test]
fn arrows_add_impedances() {
    let definitions = ["R := 30 Ω", "Z_L := 40i Ω"];
    let traced = traced_as(&definitions, &["0 -> R -> R + Z_L", "0 -> R + Z_L"], |_| {});
    assert_eq!(
        trace(&traced, 0).drawing,
        Drawing::Arrows(vec![[[0.0, 0.0], [30.0, 0.0]], [[30.0, 0.0], [30.0, 40.0]]])
    );
    assert_eq!(
        trace(&traced, 1).drawing,
        Drawing::Arrows(vec![[[0.0, 0.0], [30.0, 40.0]]])
    );
    assert!(traced.equal);
    assert_eq!(traced.x.name, Some(Name::Text("Re".into())));
    assert_eq!(traced.y.unit.map(|u| u.to_string()), Some("Ω".into()));
}

#[test]
fn arrows_take_vectors_pairs_and_a_for() {
    let arrows = |definitions: &[&str], formula: &str| match &trace(
        &traced_as(definitions, &[formula], |_| {}),
        0,
    )
    .drawing
    {
        Drawing::Arrows(arrows) => arrows.clone(),
        other => panic!("{formula}: {other:?}"),
    };
    let force = [[[0.0, 0.0], [3.0, 4.0]]];
    assert_eq!(arrows(&["F := [3; 4] N"], "0 -> F"), force);
    assert_eq!(arrows(&[], "0 -> (3 N, 4 N)"), force);
    let phases = ["U := [1; 1i; -1]"];
    assert_eq!(
        arrows(&phases, "0 -> z for z in U"),
        [
            [[0.0, 0.0], [1.0, 0.0]],
            [[0.0, 0.0], [0.0, 1.0]],
            [[0.0, 0.0], [-1.0, 0.0]]
        ]
    );
    // Whole steps, as elsewhere.
    assert_eq!(arrows(&[], "0 -> n for n in 1..3").len(), 3);
    assert!(error(&phases, "0 -> U").contains("for z in v"));
    assert!(error(&["Z := [1i; 2]"], "0 -> Z").contains("for z in v"));
}

#[test]
fn curves_of_a_plot_share_their_units() {
    let traced = traced(&["x for x in 0..1 m", "x for x in 0..1 s"]);
    assert!(matches!(&traced.traces[0], Some(Ok(_))));
    let Some(Err(message)) = &traced.traces[1] else {
        panic!("the second is drawn");
    };
    assert!(message.contains("in s, but the plot's in m"), "{message}");
}

#[test]
fn an_axis_has_the_unit_its_range_is_written_in_or_the_one_chosen() {
    let formula = ["(5 V/s)*t for t in 0..20 ms"];
    let unit = |traced: &Traced| traced.x.unit.as_ref().map(ToString::to_string);
    let automatic = traced_as(&[], &formula, |_| {});
    assert_eq!(unit(&automatic), Some("ms".into()));
    assert!(close(automatic.x.to, 20.0));
    assert_eq!(automatic.x.name, Some(Name::Formula("t".into())));
    let chosen = traced_as(&[], &formula, |plot| plot.x.unit = Some("µs".into()));
    assert!(close(chosen.x.to, 20_000.0));
    let wrong = traced_as(&[], &formula, |plot| plot.x.unit = Some("V".into()));
    assert_eq!(unit(&wrong), Some("ms".into()));
    assert_eq!(wrong.axis_errors.len(), 1);
}

#[test]
fn limits_are_ticks_or_what_is_given() {
    let formula = ["x^2 for x in 0..3"];
    let labels = |traced: &Traced| -> Vec<String> {
        let (ticks, _) = traced.y.ticks();
        ticks.into_iter().map(|tick| tick.label).collect()
    };
    let automatic = traced_as(&["a := 4"], &formula, |_| {});
    assert_eq!(labels(&automatic), ["0", "2", "4", "6", "8", "10"]);
    let given = traced_as(&["a := 4"], &formula, |plot| plot.y.to = Some("2*a".into()));
    assert_eq!((given.y.from, given.y.to), (0.0, 8.0));
    // The y axis has what is seen of the curve.
    let part = traced_as(&["a := 4"], &formula, |plot| plot.x.to = Some("1".into()));
    assert_eq!((part.x.to, part.y.to), (1.0, 1.0));
    let turned = traced_as(&["a := 4"], &formula, |plot| {
        plot.y.from = Some("9".into());
        plot.y.to = Some("a".into());
    });
    assert_eq!((turned.y.from, turned.y.to), (0.0, 10.0));
    assert_eq!(turned.axis_errors.len(), 1);
}

#[test]
fn a_logarithmic_axis_has_powers_of_ten() {
    let bode = traced_as(&[], &["1/(1 + w) for w in 1..1e5"], |plot| {
        plot.x.log = true;
        plot.y.log = true;
    });
    let (ticks, _) = bode.x.ticks();
    let at: Vec<f64> = ticks.iter().map(|tick| tick.at.round()).collect();
    assert_eq!(at, [1.0, 10.0, 100.0, 1e3, 1e4, 1e5]);
    assert!(close(bode.x.place(100.0), 0.4));
    let zero = traced_as(&[], &["w for w in 0..1"], |plot| plot.x.log = true);
    assert!(matches!(&zero.traces[0], Some(Err(e)) if e.contains("above 0")));
}

/// The numbers at the ticks of the y axis.
fn y_labels(traced: &Traced) -> Vec<String> {
    let (ticks, _) = traced.y.ticks();
    ticks.into_iter().map(|tick| tick.label).collect()
}

#[test]
fn ticks_are_as_far_apart_as_the_step_given() {
    let stepped = |formula: &str, step: &str| {
        traced_as(&["a := 1.5"], &[formula], |plot| {
            plot.y.step = Some(step.into());
        })
    };
    let traced = stepped("x^2 for x in 0..3", "2*a");
    assert_eq!(y_labels(&traced), ["0", "3", "6", "9"]);
    assert_eq!(traced.y.step(), Some((3.0, None)));
    // Automatic limits go outward to a tick, also with a step larger than what is shown.
    let traced = stepped("x^2 for x in 0..3", "4");
    assert_eq!((traced.y.from, traced.y.to), (0.0, 12.0));
    let traced = stepped("x^2 for x in 0..3", "20");
    assert_eq!(y_labels(&traced), ["0", "20"]);
    // It has a unit, as limits do, and the axis its own.
    let traced = stepped("x*(1 km) for x in 0..3", "500 m");
    let labels = ["0", "500", "1000", "1500", "2000", "2500", "3000"];
    assert_eq!(y_labels(&traced), labels);
    let time = traced_as(&[], &["t for t in 0..20 ms"], |plot| {
        plot.x.step = Some("0.004 s".into());
    });
    let (ticks, _) = time.x.ticks();
    let at: Vec<f64> = ticks.iter().map(|tick| tick.at.round()).collect();
    assert_eq!(at, [0.0, 4.0, 8.0, 12.0, 16.0, 20.0]);
    // Ticks are at its multiples, not counted from a limit given.
    let traced = traced_as(&[], &["x for x in 0..10"], |plot| {
        plot.y.from = Some("1".into());
        plot.y.step = Some("4".into());
    });
    assert_eq!(y_labels(&traced), ["4", "8", "12"]);
}

#[test]
fn the_step_of_temperatures_is_in_kelvin() {
    let shown = |step: &str| {
        traced_as(&[], &["x*(1 K) + 0 °C for x in 0..30"], |plot| {
            plot.y.unit = Some("°C".into());
            plot.y.step = Some(step.into());
        })
    };
    let traced = shown("10 K");
    assert_eq!(traced.axis_errors, [""; 0]);
    assert_eq!(y_labels(&traced), ["0", "10", "20", "30"]);
    let (step, unit) = traced.y.step().expect("a step");
    assert!(close(step, 10.0));
    assert_eq!(unit.map(|u| u.to_string()).as_deref(), Some("K"));
    let wrong = shown("10 °C");
    assert!(wrong.axis_errors[0].contains("in K, not °C"), "{wrong:?}");
}

#[test]
fn the_step_of_a_logarithmic_axis_is_a_factor() {
    let stepped = |step: &str| {
        traced_as(&[], &["10^x*(1 V) for x in 0..6"], |plot| {
            plot.y.log = true;
            plot.y.step = Some(step.into());
        })
    };
    let traced = stepped("100");
    assert_eq!(y_labels(&traced), ["1e0", "1e2", "1e4", "1e6"]);
    assert_eq!(traced.y.step(), Some((100.0, None)));
    let octaves = traced_as(&[], &["x for x in 1..8"], |plot| {
        plot.y.log = true;
        plot.y.step = Some("2".into());
    });
    assert_eq!(y_labels(&octaves), ["1", "2", "4", "8"]);
    for wrong in ["1", "0.5", "10 V"] {
        let traced = stepped(wrong);
        let [error] = &traced.axis_errors[..] else {
            panic!("{wrong}: {traced:?}");
        };
        assert!(error.contains("a factor above 1"), "{error}");
    }
}

#[test]
fn an_axis_whose_step_is_wrong_has_its_own() {
    let formula = ["x*(1 V) for x in 0..3"];
    let own = traced_as(&[], &formula, |_| {});
    for (step, error) in [
        ("0 V", "above 0"),
        ("-1 V", "above 0"),
        ("2", "but the values in"),
        ("1 mV", "more than 100 ticks"),
        ("[1; 2]", "a step is a number"),
        ("2i", "a step is a real number"),
        ("1 +", "y step: "),
        ("unknown", "unknown"),
    ] {
        let traced = traced_as(&[], &formula, |plot| plot.y.step = Some(step.into()));
        let [said] = &traced.axis_errors[..] else {
            panic!("{step}: {traced:?}");
        };
        assert!(said.contains(error), "{step}: {said}");
        assert_eq!(traced.y.ticks(), own.y.ticks(), "{step}");
    }
}

#[test]
fn axes_have_limits_and_ticks_however_large_or_small_the_values() {
    let numbers = [
        "1.7e308", "-1.7e308", "1e300", "1e249", "-1e249", "1", "0", "1e-249", "1e-300", "5e-324",
    ];
    for a in numbers {
        for b in numbers {
            for step in ["1", "1e-300", "1e240", "1e249"] {
                for log in [false, true] {
                    let traced = traced_as(&[], &[&format!("({a}, {b})")], |plot| {
                        (plot.x.log, plot.y.log) = (log, log);
                        plot.x.step = Some(step.into());
                        plot.y.step = Some(step.into());
                    });
                    for scale in [&traced.x, &traced.y] {
                        assert!(scale.from < scale.to, "{a} {b} {step} {scale:?}");
                        assert!((scale.to - scale.from).is_finite(), "{scale:?}");
                        assert!(scale.ticks().0.len() <= 101, "{scale:?}");
                    }
                }
            }
            for formula in [
                format!("({a}, {b})"),
                format!("([{a}; {b}], [{b}; {a}])"),
                format!("({a}, {b}) -> ({b}, {a})"),
                format!("t for t in {a}..{b}"),
                format!("{a}*t + {b} for t in 0..1"),
            ] {
                for log in [false, true] {
                    for limits in [false, true] {
                        let traced = traced_as(&[], &[&formula], |plot| {
                            (plot.x.log, plot.y.log) = (log, log);
                            if limits {
                                plot.y.from = Some(a.into());
                                plot.x.to = Some(b.into());
                            }
                        });
                        for scale in [&traced.x, &traced.y] {
                            let shown =
                                format!("{formula} log: {log}, limits: {limits}: {scale:?}");
                            assert!(scale.from < scale.to, "{shown}");
                            assert!((scale.to - scale.from).is_finite(), "{shown}");
                            let (ticks, _) = scale.ticks();
                            assert!((1..50).contains(&ticks.len()), "{shown}");
                            for tick in ticks {
                                let place = scale.place_shown(tick.at);
                                assert!((-1e-6..=1.0 + 1e-6).contains(&place), "{shown} {tick:?}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn what_is_too_large_or_too_small_to_draw_is_said() {
    let large = "its values are too large to draw";
    assert_eq!(error(&[], "(1, 1.7e308)"), large);
    assert_eq!(error(&[], "(0, 0) -> (1, -1e300)"), large);
    assert_eq!(
        error(&[], "t for t in 0..1e300"),
        "the range is too large to draw"
    );
    // Beside others it is left out, as what has no value.
    let some = traced(&["([1; 2; 3], [1; 1e300; 3])"]);
    assert_eq!(
        trace(&some, 0).drawing,
        Drawing::Points(vec![[1.0, 1.0], [3.0, 3.0]])
    );
    // Next to nothing is 0, but a logarithmic axis has no 0.
    let small = traced(&["(1, 1e-300)"]);
    assert_eq!(trace(&small, 0).drawing, Drawing::Points(vec![[1.0, 0.0]]));
    let log = traced_as(&[], &["(1, 1e-300)"], |plot| plot.y.log = true);
    assert_eq!(log.errors(), ["its values are too small to draw"]);
    let limit = traced_as(&[], &["(1, 2)"], |plot| plot.y.to = Some("1e300".into()));
    assert_eq!(limit.errors(), ["y to: the limit is too large to draw"]);
}

#[test]
fn a_plot_sees_only_what_is_above_it() {
    let text = "# mathgui 1\n@plot 0,10 100x100\ncurve a*x for x in 0..1\n@math 0,20\na := 2\n";
    let worksheet = Worksheet::read(text).expect("a worksheet");
    let results = worksheet.evaluate();
    let expected = "a is defined only further down";
    assert!(matches!(&results.plots[0].1.traces[0], Some(Err(e)) if e == expected));
}

#[test]
fn a_file_says_only_what_is_not_automatic() {
    let text = "# mathgui 1
@plot 72,400 320x200
curve 0 -> Z_R -> Z
label parts
curve 0 -> (
style dashed 3
curve
x to 40 Ω
x unit Ω
y name Reactance
y log
equal off
grid on
origin on
";
    let worksheet = Worksheet::read(text).expect("a worksheet");
    let Content::Plot(plot) = &worksheet.regions[0].content else {
        panic!("no plot");
    };
    assert_eq!(plot.curves[0].label.as_deref(), Some("parts"));
    assert_eq!(
        (plot.curves[1].line, plot.curves[1].color),
        (Some(Line::Dashed), Some(3))
    );
    assert_eq!(plot.x.to.as_deref(), Some("40 Ω"));
    assert_eq!(worksheet.write(), text);
    for (wrong, message) in [
        ("@plot 1,1\n", "size"),
        ("@plot 1,1 10x10\nlabel a\n", "without a curve"),
        ("@plot 1,1 10x10\nbar 1\n", "nothing a plot has"),
        ("@plot 1,1 10x10\ncurve 1\nstyle 10\n", "no style"),
        ("@plot 1,1 10x10\nx up\n", "about an axis"),
    ] {
        let error = Worksheet::read(&format!("# mathgui 1\n{wrong}")).expect_err(wrong);
        assert!(error.message.contains(message), "{}", error.message);
    }
}

/// Formulas of plots, their variable `t` or none.
fn graphs() -> impl Strategy<Value = Graph> {
    let point = prop_oneof![
        exprs().prop_map(Point::At),
        (exprs(), exprs()).prop_map(|(x, y)| Point::Pair(x, y)),
    ];
    let shape = prop_oneof![
        exprs().prop_map(Shape::Value),
        (exprs(), exprs()).prop_map(|(x, y)| Shape::Pair(x, y)),
        prop::collection::vec(point, 2..4).prop_map(Shape::Arrows),
    ];
    let each = prop::option::of(exprs().prop_map(|values: Expr| Loop {
        name: "t_1".into(),
        values,
    }));
    (shape, each).prop_map(|(shape, each)| Graph { shape, each })
}

#[test]
fn a_plots_formula_typed_graphically_means_the_same() {
    for text in [
        "u(t) for t in 0..20 ms",
        "x^2 for x in v",
        "1/x for x in 1..10 step 2",
        "1/sqrt(1 + x^2) for x in 0..1",
        "0 -> Z_R -> Z_R + Z_L",
        "0 -> 1/2 -> x^2 -> sqrt(2) for x in v",
        "(cos(φ), sin(φ)/2) for φ in 0..2*π",
        "(0, 0) -> (3 N, 4 N)",
        "sum(k*x for k in 1..3) for x in 0..1",
        "230∠30° V -> -5 V",
        "0 -> U for U in [1; 2]",
    ] {
        // The root's parentheses are closed by typing them; a fraction's denominator is left
        // by what comes after.
        let mut editor = Editor::for_plot(Row::default());
        editor.type_text(text);
        let written = editor.root().linear();
        assert_eq!(
            parse_graph(&written),
            parse_graph(text),
            "{text} typed as {written}"
        );
    }
}

#[test]
fn an_arrow_is_a_plots_only() {
    let arrow = Node::Char('→');
    let mut formula = Editor::default();
    formula.type_text("a->b");
    assert!(!formula.root().nodes.contains(&arrow));
    let mut plot = Editor::for_plot(Row::default());
    plot.type_text("a/b->");
    // After the fraction, not in its denominator.
    assert_eq!(plot.root().nodes.last(), Some(&arrow));
    plot.backspace();
    plot.backspace();
    plot.type_text(">");
    assert!(!plot.root().nodes.contains(&arrow));
}

#[test]
fn widening_in_a_plots_formula_takes_an_arrows_end_before_all_of_them() {
    let text = "0 -> a + b for a in v";
    let mut selected = 9..9;
    let mut levels = Vec::new();
    while let Some(wider) = widen_text(text, selected.clone()) {
        levels.push(text[wider.clone()].to_owned());
        selected = wider;
    }
    assert_eq!(levels, ["b", "a + b", "0 -> a + b", text][..]);
}

#[test]
fn a_plots_formula_is_spaced_as_it_is_printed() {
    let tidied = tidy_graph("0->Z->a+b for a in v");
    assert_eq!(tidied.as_deref(), Some("0 -> Z -> a + b for a in v"));
    assert_eq!(tidy_graph("0->"), None);
    // Nothing typed is taken away.
    assert_eq!(tidy_graph("(a)"), None);
    assert_eq!(tidy_unit("m / s").as_deref(), Some("m/s"));
    assert_eq!(tidy_unit("m/"), None);
}

#[test]
fn a_plots_texts_are_read_and_changed_by_their_fields() {
    let mut plot = Plot::new(320.0, 200.0);
    assert!(plot.is_blank());
    plot.set_text(Field::Curve(0), "");
    assert!(plot.curves.is_empty());
    plot.set_text(Field::Curve(0), "x for x in 0..1");
    assert!(!plot.is_blank());
    plot.set_text(Field::Curve(0), " ");
    assert!(plot.is_blank());
    for (i, field) in plot.fields().into_iter().enumerate() {
        plot.set_text(field, &format!("t{i}"));
        assert_eq!(plot.text(field), format!("t{i}"));
    }
    assert_eq!(plot.curves.len(), 2);
    assert_eq!(plot.y.unit.as_deref(), Some("t11"));
    assert_eq!(plot.curves[0].label.as_deref(), Some("t1"));
    plot.set_text(Field::Label(0), "");
    assert_eq!(plot.curves[0].label, None);
    // There is none without a curve.
    plot.set_text(Field::Label(2), "t");
    assert_eq!(plot.text(Field::Label(2)), "");
    assert_eq!(plot.curves.len(), 2);
    plot.set_text(Field::Y(Said::Unit), " ");
    assert_eq!(plot.y.unit, None);
}

#[test]
fn a_curve_is_gray_only_if_it_chooses_so() {
    let mut plot = Plot::new(320.0, 200.0);
    for curve in 0..10 {
        plot.set_text(Field::Curve(curve), "x for x in 0..1");
    }
    let colors: Vec<u8> = (0..10).map(|curve| plot.color(curve)).collect();
    assert_eq!(colors, [1, 2, 3, 4, 5, 6, 7, 8, 1, 2]);
    plot.curves[1].color = Some(9);
    assert_eq!(plot.color(1), 9);
}

#[test]
fn looks_and_size_do_not_change_what_a_plot_is_traced_from() {
    let mut plot = Plot::new(320.0, 200.0);
    plot.set_text(Field::Curve(0), "x for x in 0..1");
    let before = plot.clone();
    plot.set_text(Field::Label(0), "line");
    plot.curves[0].line = Some(Line::Dashed);
    plot.curves[0].color = Some(3);
    (plot.width, plot.grid, plot.origin) = (400.0, true, true);
    assert!(plot.traces_as(&before));
    for (field, text) in [
        (Field::Curve(0), "x for x in 0..2"),
        (Field::Curve(1), "2"),
        (Field::Y(Said::To), "3"),
    ] {
        let mut other = before.clone();
        other.set_text(field, text);
        assert!(!other.traces_as(&before), "{field:?}");
    }
}

proptest! {
    #[test]
    fn a_plots_formula_typeset_reads_as_the_same(graph in graphs()) {
        let row = typeset::graph_formula(&graph.to_string(), ImaginaryUnit::I);
        let written = row.linear();
        prop_assert_eq!(parse_graph(&written), Ok(graph), "{}", written);
    }

    #[test]
    fn printed_formulas_of_plots_read_as_the_same(graph in graphs()) {
        let text = graph.to_string();
        prop_assert_eq!(parse_graph(&text), Ok(graph), "{}", text);
    }

    #[test]
    fn plots_are_written_and_read_back(
        texts in prop::collection::vec("[a-z@#(][ -~]{0,12}[a-z)]", 4),
        line in prop::option::of(prop::sample::select(Line::ALL.to_vec())),
        color in prop::option::of(1u8..=8),
        (log, equal, grid, origin) in any::<(bool, Option<bool>, bool, bool)>(),
    ) {
        let [formula, label, limit, name] = &texts[..] else { unreachable!() };
        let mut plot = Plot::new(320.0, 200.0);
        plot.curves = vec![
            Curve { formula: formula.clone(), label: Some(label.clone()), line, color },
            Curve::default(),
        ];
        plot.y = Axis { from: Some(limit.clone()), step: Some(limit.clone()), name: Some(name.clone()), log, ..Axis::default() };
        (plot.equal, plot.grid, plot.origin) = (equal, grid, origin);
        let region = Region { rounding: None, powers: None, highlight: None, x: 8.0, y: 16.0, content: Content::Plot(Box::new(plot)) };
        let worksheet = Worksheet { regions: vec![region], ..Worksheet::default() };
        prop_assert_eq!(Worksheet::read(&worksheet.write()), Ok(worksheet));
    }

    /// The axes hold every curve that has no pole, and tracing never panics.
    #[test]
    fn any_formula_can_be_traced(graph in graphs(), log in any::<bool>()) {
        let traced = traced_as(&["x := 2", "t_1 := 3"], &[&graph.to_string()], |plot| plot.y.log = log);
        for scale in [&traced.x, &traced.y] {
            prop_assert!(scale.from < scale.to, "{} {:?}", graph, scale);
            prop_assert!(scale.ticks().0.len() < 50);
        }
    }
}

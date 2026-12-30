//! Evaluating a worksheet that changes: only what a change affects is computed again, and an
//! evaluation can be canceled.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mathgui_core::evaluator::{Evaluator, STACK};
use mathgui_core::worksheet::{Content, Region, Worksheet};
use proptest::prelude::*;

/// A worksheet with `formulas` one below the other; those that begin with `for` are plots of `f`.
fn worksheet(formulas: &[&str]) -> Worksheet {
    let mut text = String::from("# mathgui 1\n");
    for (i, formula) in formulas.iter().enumerate() {
        let y = 24 * (i + 1);
        text += &match formula.strip_prefix("plot ") {
            Some(curve) => format!("@plot 72,{y} 200x100\ncurve {curve}\n"),
            None => format!("@math 72,{y}\n{formula}\n"),
        };
    }
    Worksheet::read(&text).expect("a worksheet")
}

/// How many regions `evaluator` computes for `worksheet`, whose results are the right ones.
fn computed(evaluator: &mut Evaluator, worksheet: &Worksheet) -> usize {
    let results = evaluator.evaluate(worksheet, &Arc::default());
    assert_eq!(results.as_ref(), Some(&worksheet.evaluate()));
    evaluator.computed()
}

#[test]
fn a_change_computes_only_what_it_affects() {
    let mut evaluator = Evaluator::default();
    let mut formulas = [
        "a := 2",
        "b := 3",
        "f(x) := a*x",
        "f(1) =",
        "b^2 =",
        "plot f(t) for t in 0..1",
        "plot b*t for t in 0..1",
        "c := f(b) =",
        "c + 1 =",
    ];
    assert_eq!(computed(&mut evaluator, &worksheet(&formulas)), 9);
    assert_eq!(computed(&mut evaluator, &worksheet(&formulas)), 0);
    // f, and with it f(1), its plot, c and c + 1.
    formulas[0] = "a := 4";
    assert_eq!(computed(&mut evaluator, &worksheet(&formulas)), 6);
    // A new spelling of the same is no change.
    formulas[0] = "a:=4";
    assert_eq!(computed(&mut evaluator, &worksheet(&formulas)), 0);
    formulas[8] = "c + 2 =";
    assert_eq!(computed(&mut evaluator, &worksheet(&formulas)), 1);
    // b is defined again below what used it, and above what does now.
    formulas[4] = "b := 5";
    assert_eq!(computed(&mut evaluator, &worksheet(&formulas)), 4);
}

#[test]
fn a_plot_follows_what_its_axes_go_by() {
    for said in ["from", "to", "step"] {
        let sheet = |value: &str| {
            let axis = format!("x + 1 for x in 0..9\nx {said} {value}");
            worksheet(&["a := 1", "b := 3", &format!("plot {axis}")])
        };
        let mut evaluator = Evaluator::default();
        computed(&mut evaluator, &sheet("a"));
        let mut changed = sheet("a");
        changed.regions[0].content = Content::Math("a := 2".into());
        assert_eq!(computed(&mut evaluator, &changed), 2, "{said}");
    }
}

#[test]
fn regions_moved_are_computed_only_where_their_names_change() {
    let mut evaluator = Evaluator::default();
    let before = ["x := 1", "y := 2", "x + 1 =", "y + 1 =", "x := 5"];
    computed(&mut evaluator, &worksheet(&before));
    let apart = ["y := 2", "x := 1", "y + 1 =", "x + 1 =", "x := 5"];
    assert_eq!(computed(&mut evaluator, &worksheet(&apart)), 0);
    let after = ["y := 2", "x := 1", "y + 1 =", "x := 5", "x + 1 ="];
    assert_eq!(computed(&mut evaluator, &worksheet(&after)), 1);
}

#[test]
fn why_something_fails_is_always_up_to_date() {
    let mut evaluator = Evaluator::default();
    let message = |evaluator: &mut Evaluator, formulas: &[&str]| {
        let worksheet = worksheet(formulas);
        let results = evaluator.evaluate(&worksheet, &Arc::default());
        results.expect("results").outcomes[0].result.clone()
    };
    let lines = ["x =", "y := 1"];
    assert_eq!(
        message(&mut evaluator, &lines),
        Err("x is not defined".into())
    );
    let lines = ["x =", "x := 1"];
    assert_eq!(
        message(&mut evaluator, &lines),
        Err("x is defined only further down".into())
    );
}

/// Formulas that take far longer than any test, each in its own way.
const LONG: [&str; 6] = [
    "sum(sum(sin(i*j) for j in 1..900000) for i in 1..900000) =",
    "v := [sum(sin(i*j) for j in 1..900000) for i in 1..900000]",
    "integral(sum(sin(x*k) for k in 1..900000) for x in 0..9) =",
    "root(2 + sum(sin(x*k)/k^2 for k in 1..900000) for x in 0..9) =",
    "g(x) := derivative(sum(sin(x*k)/k^3 for k in 1..900000), x)",
    "plot sum(sin(x*k) for k in 1..900000) for x in 0..9",
];

#[test]
fn an_evaluation_is_canceled_at_once_and_what_it_had_is_kept() {
    for long in LONG {
        let lines = ["a := 1", "b := a + 1 =", long, "g(2) ="];
        let lines = if long.starts_with('g') {
            &lines[..]
        } else {
            &lines[..3]
        };
        let mut evaluator = Evaluator::default();
        let canceled = Arc::new(AtomicBool::new(false));
        let cancel = canceled.clone();
        let other = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            cancel.store(true, Ordering::Relaxed);
        });
        let start = Instant::now();
        let results = evaluator.evaluate(&worksheet(lines), &canceled);
        assert_eq!(results, None, "{long}");
        assert!(start.elapsed() < Duration::from_secs(5), "{long}");
        other.join().expect("the other thread");
        assert_eq!(computed(&mut evaluator, &worksheet(&lines[..2])), 0);
    }
}

fn formulas() -> impl Strategy<Value = Vec<&'static str>> {
    let formula = prop::sample::select(vec![
        "x := 1",
        "x := 2",
        "x := y + 1",
        "y := 3",
        "y := x*2 =",
        "y := 1/0",
        "f(x) := x + y",
        "f(y) := y^2",
        "f(2) =",
        "x + y =",
        "{x if y > 0; f(1) otherwise} =",
        "sum(f(k) for k in 1..x) =",
        "integral(f(x) for x in 0..y) =",
        "x = m",
        "x +",
        "plot f(t) for t in 0..1",
        "plot x*t for t in 0..y",
    ]);
    prop::collection::vec(formula, 0..8)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// However a worksheet changes, it gives what a new one would.
    #[test]
    fn changes_give_what_a_new_worksheet_does(steps in prop::collection::vec(formulas(), 1..5)) {
        let mut evaluator = Evaluator::default();
        for formulas in steps {
            let mut worksheet = worksheet(&formulas);
            // Its regions' order in the file is not that on the page.
            worksheet.regions.reverse();
            worksheet.regions.push(Region::new(0.0, 0.0, Content::Math(String::new())));
            let results = evaluator.evaluate(&worksheet, &Arc::default());
            prop_assert_eq!(results, Some(worksheet.evaluate()), "{:?}", formulas);
        }
    }
}

#[test]
fn a_long_sum_has_a_value_and_a_longer_one_is_refused() {
    let check = || {
        let report =
            |terms: usize| worksheet(&[&(["1"; 1].repeat(terms).join("+") + " =")]).report();
        assert!(report(1000).ends_with(" = 1000\n"));
        assert!(report(50_000).contains("error: the formula is too long"));
        // As are other chains, wherever they are.
        for (start, link, end) in [("v", "⊤", " ="), ("{1 if 1 = 1", " and 1 = 1", "} =")] {
            let long = format!("{start}{}{end}", link.repeat(50_000));
            assert!(
                worksheet(&[&long])
                    .report()
                    .contains("the formula is too long")
            );
        }
        let nested = format!("{}1{}", "(".repeat(100), "+1)".repeat(100));
        assert!(
            worksheet(&[&(nested + " =")])
                .report()
                .ends_with(" = 101\n")
        );
    };
    let thread = std::thread::Builder::new().stack_size(STACK);
    let evaluating = thread.spawn(check).expect("a thread");
    evaluating.join().expect("no overflow");
}

//! Where errors are: in the text, and in the formula as it is drawn.

use mathgui_core::ast::{Expr, Op, Statement};
use mathgui_core::marks::{mark, solid};
use mathgui_core::parse::parse;
use mathgui_core::rows::Row;
use mathgui_core::typeset::{self, ImaginaryUnit::I};
use mathgui_core::worksheet::{Content, Region, Worksheet};
use proptest::prelude::*;

use crate::syntax::exprs;

/// The worksheet with these formulas, one below the other.
fn worksheet(formulas: &[&str]) -> Worksheet {
    let mut worksheet = Worksheet::default();
    for (i, text) in formulas.iter().enumerate() {
        worksheet.regions.push(Region {
            rounding: None,
            powers: None,
            highlight: false,
            x: 72.0,
            y: 72.0 + 24.0 * i as f32,
            content: Content::Math((*text).into()),
        });
    }
    worksheet
}

/// What is marked in the last of `formulas`, which fails: in its text, and in it typeset, as
/// text mode writes it.
fn marked(formulas: &[&str]) -> (String, String) {
    let results = worksheet(formulas).evaluate();
    let outcome = results.outcomes.last().expect("a formula");
    assert!(outcome.result.is_err(), "{formulas:?} fails");
    let text = formulas[formulas.len() - 1];
    let place = outcome.place.clone().expect("a place");
    let rows = typeset::formula(text, I);
    let mark = mark(&rows, text, &place).expect("a mark");
    let row = rows.row_at(&mark.path).expect("a row");
    let nodes = Row::new(row.nodes[mark.nodes].to_vec());
    let in_text = solid(text, &place).expect("something to mark");
    (text[in_text].into(), nodes.linear())
}

fn pair(text: &str, typeset: &str) -> (String, String) {
    (text.into(), typeset.into())
}

#[test]
fn a_name_that_is_not_defined_is_marked() {
    assert_eq!(marked(&["2*h_max + 1 ="]), pair("h_max", "h_max"));
    assert_eq!(marked(&["x := 1/(2 + q)"]), pair("q", "q"));
    assert_eq!(marked(&["2 + g(3) ="]), pair("g", "g"));
    assert_eq!(marked(&["sqrt(q) ="]), pair("q", "q"));
    assert_eq!(marked(&["2^q ="]), pair("q", "q"));
}

#[test]
fn a_sum_of_different_units_is_marked_at_its_sign() {
    assert_eq!(marked(&["1 m + 5 m + 3 s ="]), pair("+", "+"));
    assert_eq!(marked(&["2*(5 m - 3 s) ="]), pair("-", "-"));
}

#[test]
fn a_part_without_a_value_is_marked_as_a_whole() {
    assert_eq!(marked(&["2 + 1/0 ="]), pair("1/0", "((1)/(0))"));
    assert_eq!(marked(&["v := [1; 2]", "3*v[5] ="]), pair("v[5]", "v[5]"));
    assert_eq!(marked(&["v := [1; 2]", "3*v[0] ="]), pair("0", "0"));
    assert_eq!(
        marked(&["{1 if 2 < 1} ="]),
        pair("{1 if 2 < 1}", "{1 if 2<1}")
    );
}

#[test]
fn what_fails_in_a_function_is_marked_where_it_is_called() {
    let formulas = ["f(x) := 1/x", "2 + f(0) ="];
    assert_eq!(marked(&formulas), pair("f", "f"));
}

#[test]
fn what_is_wrong_in_a_function_for_any_value_is_marked_in_it() {
    assert_eq!(marked(&["f(x) := x(2/2)"]), pair("x", "x"));
    assert_eq!(marked(&["f(x) := 1 + x*q"]), pair("q", "q"));
}

#[test]
fn a_unit_the_value_is_not_in_is_marked() {
    assert_eq!(marked(&["5 m = kg"]), pair("kg", "kg"));
    assert_eq!(marked(&["x := 5 m = km/h"]), pair("km/h", "((km)/(h))"));
}

#[test]
fn what_does_not_parse_is_marked() {
    assert_eq!(marked(&["2 $ 3"]), pair("$", "$"));
    // Something is missing after the last character.
    assert_eq!(marked(&["x := 1 +"]), pair("+", "+"));
    assert_eq!(marked(&["x := (1 + 2"]), pair("2", "2"));
}

#[test]
fn an_empty_place_is_marked_itself() {
    let rows = typeset::formula("1/2", I);
    let mut empty = rows.clone();
    if let Some(row) = empty.row_at_mut(&[mathgui_core::rows::Step { node: 0, child: 1 }]) {
        row.nodes.clear();
    }
    let text = empty.linear();
    let error = parse(&text).expect_err("a placeholder");
    let mark = mark(&empty, &text, &error.span).expect("a mark");
    assert_eq!(mark.path.len(), 1);
    assert!(mark.nodes.is_empty());
}

proptest! {
    /// Wherever a sum of different units is put into an expression, it is the one marked, as
    /// typed and as typeset.
    #[test]
    fn the_same_part_is_marked_typeset(around in exprs()) {
        let sum = Expr::binary(Op::Add, Expr::name("zz"), Expr::Number(3.0));
        let whole = Statement::Evaluate(Expr::binary(Op::Mul, around, sum), None.into());
        let text = whole.to_string();
        let at = text.rfind("zz").expect("the name");
        let rows = typeset::formula(&text, I);
        let mark = mark(&rows, &text, &(at..at + 2)).expect("a mark");
        let row = rows.row_at(&mark.path).expect("a row");
        prop_assert_eq!(Row::new(row.nodes[mark.nodes].to_vec()).linear(), "zz", "{}", text);
    }
}

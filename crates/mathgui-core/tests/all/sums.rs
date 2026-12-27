//! Sums and products with a big sign: read, printed, evaluated, typeset and typed.

use mathgui_core::ast::Big;
use mathgui_core::editor::Editor;
use mathgui_core::eval::Scope;
use mathgui_core::parse::parse;
use mathgui_core::parts::widen_text;
use mathgui_core::rows::{Node, Row};
use mathgui_core::typeset::{self, ImaginaryUnit};
use mathgui_core::value::format;

/// What the last of `lines` gives, evaluated in order: its value or its error.
fn last(lines: &[&str]) -> String {
    let mut scope = Scope::new();
    let mut shown = String::new();
    for line in lines {
        let statement = parse(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        shown = match scope.run(&statement) {
            Ok(Some(value)) => format(&value, None),
            Ok(None) => String::new(),
            Err(error) => error.to_string(),
        };
    }
    shown
}

fn value(text: &str) -> String {
    last(&[&format!("{text} =")])
}

fn error(text: &str) -> String {
    parse(text).expect_err(text).message
}

fn row(text: &str) -> Row {
    typeset::formula(text, ImaginaryUnit::I)
}

/// The formula that `keys` make in the structural editor, `←` and `→` the arrow keys, `⌫`
/// Backspace.
fn typed(keys: &str) -> Editor {
    let mut editor = Editor::default();
    for key in keys.chars() {
        match key {
            '←' => editor.left(false),
            '→' => editor.right(false),
            '⌫' => editor.backspace(),
            key => editor.type_char(key),
        }
    }
    editor
}

fn text(keys: &str) -> String {
    typed(keys).root().linear()
}

#[test]
fn prints_and_reads_sums_and_products() {
    for text in [
        "sum(k^2 for k in 1..n)",
        "product(k for k in 1..5) =",
        "sum(x for x in v)",
        "S := sum(1/k^2 for k in 1..n step 2) + 1",
        "sum(sum(i*j for j in 1..i) for i in 1..3)",
        "sum(v)",
        "product([1; 2])[1]",
        "[sum(k for k in 1..n) for n in 1..3]",
        "sum([k for k in 1..3])",
    ] {
        assert_eq!(parse(text).map(|s| s.to_string()).as_deref(), Ok(text));
    }
    assert_eq!(parse("sum(x for x∈v)"), parse("sum(x for x in v)"));
}

#[test]
fn says_what_is_wrong_with_a_sum() {
    for (text, message) in [
        ("sum()", "sum needs a vector"),
        ("sum(k for k)", "after for k comes in"),
        ("sum(k for k in 1..3", "a ) is missing"),
        ("sum(i*j for i in v for j in v)", "sum has one for"),
        ("sum(1, k for k in 1..3)", "for makes a vector in brackets"),
        ("max(k for k in 1..3)", "for makes a vector in brackets"),
        ("sum := 3", "sum is predefined"),
        ("sum(2 m for m in 1..3)", "m is a parameter here"),
    ] {
        let found = error(text);
        assert!(found.contains(message), "{text}: {found}");
    }
}

#[test]
fn adds_up_and_multiplies() {
    assert_eq!(value("sum(k^2 for k in 1..4)"), "30");
    assert_eq!(value("product(k for k in 1..5)"), "120");
    assert_eq!(value("sum(x^2 for x in [3, 4])"), "25");
    assert_eq!(value("sum(sum(i*j for j in 1..i) for i in 1..3)"), "25");
    assert_eq!(value("sum(7 for k in 2..2)"), "7");
    assert_eq!(value("2*sum(k for k in 1..3)^2 + 1"), "73");
    assert_eq!(value("[sum(k for k in 1..n) for n in 1..3]"), "[1; 3; 6]");
    let f = "f(n) := product(k for k in 1..n)";
    assert_eq!(last(&["k := 9", f, "f(4) + k ="]), "33");
    // Matrices too, multiplied in their order.
    assert_eq!(value("sum(k*[1, 2] for k in 1..3)"), "[6, 12]");
    assert_eq!(
        last(&["A := [1, 1; 0, 1]", "product(A for k in 1..3) ="]),
        "[1, 3; 0, 1]"
    );
}

#[test]
fn the_elements_of_a_vector_or_a_matrix() {
    assert_eq!(value("sum([1; 2; 3])"), "6");
    assert_eq!(value("product([2, 3; 4, 5])"), "120");
    assert_eq!(value("sum(4)"), "4");
    assert_eq!(value("sum(1..100)"), "5050");
    assert!(value("sum([1; 2], 3)").contains("takes 1 argument"));
}

#[test]
fn units_add_up() {
    assert_eq!(value("sum(k*(2 m) for k in 1..3)"), "12 m");
    assert_eq!(value("product(k*(1 m) for k in 1..3)"), "6 m^3");
    // A plain 0 fits any unit, as in a matrix.
    assert_eq!(value("sum([5 N; 0; 1 N])"), "6 N");
    assert_eq!(
        value("sum({0 if k = 1; 1 m otherwise} for k in 1..3)"),
        "2 m"
    );
    assert!(value("sum([1 m; 1 s])").contains("can't be added"));
    assert!(value("sum(k for k in 3..1)").contains("the range is empty"));
    assert!(value("sum(k for k in [1, 2; 3, 4])").contains("goes through a vector"));
}

#[test]
fn a_sum_is_typeset_with_a_big_sign() {
    let sum = |below: &str, above: Option<&str>, of: Row| Node::Big {
        big: Big::Sum,
        below: Row::chars(below),
        above: above.map(Row::chars),
        of,
    };
    assert_eq!(
        row("sum(2*k for k in 1..n)").nodes,
        [sum("k=1", Some("n"), Row::chars("2*k"))]
    );
    assert_eq!(
        row("sum(x for x in v)").nodes,
        [sum("x∈v", None, Row::chars("x"))]
    );
    // What it adds up goes as far as a product: a sum needs parentheses.
    let terms = Row::new(vec![Node::Paren(Row::chars("k+1"))]);
    assert_eq!(
        row("sum(k + 1 for k in 1..n)").nodes,
        [sum("k=1", Some("n"), terms)]
    );
    // And so does a sum with a factor after it, but not before it.
    let k = || sum("k=1", Some("n"), Row::chars("k"));
    let after = row("sum(k for k in 1..n)*2").nodes;
    assert_eq!(after[0], Node::Paren(Row::new(vec![k()])));
    let around = row("2*sum(k for k in 1..n) + 1").nodes;
    assert_eq!(around[2..], [k(), Node::Char('+'), Node::Char('1')]);
    assert_eq!(row("sum(v)").nodes[..3], Row::chars("sum").nodes);
}

#[test]
fn a_sum_is_typed_with_its_sign() {
    // Below the sign first, then above it, then what it adds up; `+` leaves it.
    let sum = "S:=∑k=1→n→k^2+1";
    assert_eq!(text(sum), "S:=sum(k^(2) for k in 1..n)+1");
    // `in` and `∈` need no upper limit.
    assert_eq!(text("∑x in v→2*x"), "sum(2*x for x in v)");
    assert_eq!(text("∏x∈v→x"), "product(x for x in v)");
    // `=` brings it back.
    assert_eq!(text("∑x∈⌫=1→3→x"), "sum(x for x in 1..3)");
    assert_eq!(text("∑k_1=1→3→k_1"), "sum(k_1 for k_1 in 1..3)");
    // A sign after an operator is the operand's.
    assert_eq!(text("∑k=1→3→k*-1"), "sum(k*-1 for k in 1..3)");
    // `=` in what is added up evaluates.
    assert_eq!(text("∑k=1→3→k="), "sum(k for k in 1..3)=");
    // After it, a factor or a power is the whole sum's.
    assert_eq!(text("∑k=1→3→k→*2"), "(sum(k for k in 1..3))*2");
    assert_eq!(text("∑k=1→3→k→^2"), "(sum(k for k in 1..3))^(2)");
    assert_eq!(text("∑k=1→3→k→/2"), "((sum(k for k in 1..3))/(2))");
    // A name before it stays apart.
    assert_eq!(text("a∑k=1→3→k"), "a sum(k for k in 1..3)");
    // Empty, it is no formula yet, and Backspace takes it away.
    assert!(parse(&text("∑")).is_err());
    assert_eq!(typed("∑⌫").root(), &Row::default());
}

#[test]
fn the_selection_is_what_a_sum_adds_up() {
    let mut editor = typed("k^2");
    editor.select_all();
    for key in "∑k=1→n".chars() {
        match key {
            '→' => editor.right(false),
            key => editor.type_char(key),
        }
    }
    assert_eq!(editor.root().linear(), "sum(k^(2) for k in 1..n)");
}

#[test]
fn text_modes_syntax_typed_graphically_means_the_same() {
    for written in [
        "sum(k^2 for k in 1..n)",
        "sum(1/k for k in 1..n step 2) =",
        "2*product(a/b^2 for a in v) + 1",
        "sum(sum(1/j for j in 1..i) for i in 1..3)",
        "sum(v)",
    ] {
        let graphical = text(written);
        assert_eq!(parse(&graphical), parse(written), "{written}: {graphical}");
        assert!(parse(written).is_ok(), "{written}");
    }
    // Only in a sum is `for` taken out of a fraction.
    assert_eq!(text("(a/for "), "(((a)/(for )))");
}

#[test]
fn widening_goes_through_a_sum() {
    let written = "1 + sum(k^2 for k in 1..n)";
    let mut range = 8..8;
    let mut selected = Vec::new();
    while let Some(wider) = widen_text(written, range.clone()).filter(|w| *w != range) {
        selected.push(&written[wider.clone()]);
        range = wider;
    }
    assert_eq!(
        selected,
        [
            "k^2",
            "k^2 for k in 1..n",
            "sum(k^2 for k in 1..n)",
            written
        ]
    );
    // Graphically: a limit, then the sum.
    let mut editor = typed("1+∑k=1");
    let mut selected = Vec::new();
    for _ in 0..4 {
        editor.widen();
        selected.push(editor.selected().expect("a selection").len());
    }
    assert_eq!(selected, [1, 3, 1, 3]);
}

/// Long sums keep nothing but what is added up so far.
#[test]
fn long_sums_are_quick() {
    let start = std::time::Instant::now();
    assert_eq!(value("sum(1/k^2 for k in 1..200000)"), "1.64493");
    assert!(start.elapsed().as_secs() < 5);
}

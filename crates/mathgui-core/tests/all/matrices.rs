//! Vectors and matrices: read, printed, evaluated, typeset and typed.

use mathgui_core::ast::{Expr, Op};
use mathgui_core::editor::Editor;
use mathgui_core::eval::Scope;
use mathgui_core::look::ResultFormat;
use mathgui_core::parse::{parse, parse_expr};
use mathgui_core::parts::{unit_chars, widen_text};
use mathgui_core::print::tidy;
use mathgui_core::rows::{Node, Row};
use mathgui_core::typeset::{self, ImaginaryUnit};
use mathgui_core::value::format;
use proptest::prelude::*;

/// What the last of `lines` gives, evaluated in order: its value or its error.
fn last(lines: &[&str]) -> String {
    let mut scope = Scope::new();
    let mut shown = String::new();
    for line in lines {
        let statement = parse(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        shown = match scope.run(&statement) {
            Ok(Some(value)) => match statement.form() {
                Some(form) => ResultFormat::default().value_as(&value, form),
                None => format(&value, None),
            },
            Ok(None) => String::new(),
            Err(error) => error.to_string(),
        };
    }
    shown
}

/// The value of `text`, on its own.
fn value(text: &str) -> String {
    last(&[&format!("{text} =")])
}

fn error(text: &str) -> String {
    parse(text).expect_err(text).message
}

#[test]
fn prints_and_reads_matrices() {
    for text in [
        "[1, 2; 3, 4]",
        "v := [1; 2; 3] m",
        "A[1, 2] =",
        "f(v) := v[1]*v[n + 1]",
        "a .* b ./ c",
        "a .+ b*c .- (d - 1)",
        "(a + b).^2",
        "2.^v",
        "sin.(v)^2",
        "transpose(A)*A",
        "(a + b)[1]",
        "2^((a + b)[1])",
        "{[1; 2] if x > 0; [3; 4] otherwise}",
        "[{1 if x > 0; 2 otherwise}; 3]",
        "F = kN",
    ] {
        assert_eq!(parse(text).map(|s| s.to_string()).as_deref(), Ok(text));
    }
    // A point before an operator is the operator's, not the number's.
    assert_eq!(
        parse_expr("2.*v"),
        Ok(Expr::binary(
            Op::EachMul,
            Expr::Number(2.0),
            Expr::name("v")
        ))
    );
    assert_eq!(parse_expr("2.5*v"), parse_expr("2.5 * v"));
    // The signs formulas are typeset with.
    assert_eq!(parse_expr("a⊙b⊘c"), parse_expr("a .* b ./ c"));
    assert_eq!(parse_expr("a⊕b⊖c"), parse_expr("a .+ b .- c"));
    assert_eq!(parse_expr("2.+v"), parse_expr("2 .+ v"));
    assert_eq!(parse_expr("A⊤*B"), parse_expr("transpose(A)*B"));
    assert_eq!(tidy("[1,2;3,4]").as_deref(), Some("[1, 2; 3, 4]"));
}

#[test]
fn says_what_is_wrong_with_a_matrix() {
    for (text, message) in [
        ("[]", "the matrix is empty"),
        ("[1, 2; 3]", "row 2 has fewer elements"),
        ("[1; 2, 3]", "row 2 has more elements"),
        ("[1, 2", "a ] is missing"),
        ("[1, ]", "a value is missing between , and ]"),
        ("v[]", "an index is missing"),
        ("A[1, 2, 3]", "a row and a column, no more"),
        ("v[1] := 3", "a vector is defined as a whole"),
        ("A^(2)[1]", "put what is before it"),
        ("3[1]", "put what is before it"),
        ("1]", "] has no ["),
        ("1; 2", "belongs in a matrix"),
    ] {
        let found = error(text);
        assert!(found.contains(message), "{text}: {found}");
    }
}

#[test]
fn a_dot_adds_to_each_element() {
    assert_eq!(value("[1; 2] .+ 1"), "[2; 3]");
    assert_eq!(value("1 .- [1, 2]"), "[0, -1]");
    assert_eq!(value("[1; 2] .+ [3; 4]"), "[4; 6]");
    assert_eq!(value("[1 m; 0] .+ 2 m"), "[3; 2] m");
    assert_eq!(value("2 .+ 3"), "5");
    assert!(value("[1 m; 2 m] .+ 1 s").contains("can't be added"));
    assert!(value("0 .+ 1 s").contains("can't be added"));
    assert!(value("[1; 2] .- [1, 2]").contains(".- needs vectors or matrices of one shape"));
    assert!(value("[1; 2] + 1").ends_with("can't be added: write .+ for each element"));
    assert!(value("1 - [1; 2]").ends_with("can't be subtracted: write .- for each element"));
    assert!(value("[1; 2] + [1, 2]").ends_with("can't be added"));
}

#[test]
fn vectors_and_matrices_are_put_together() {
    let v = "v := [1; 2]";
    assert_eq!(last(&[v, "[v; 3] ="]), "[1; 2; 3]");
    assert_eq!(last(&[v, "[0; v; v] ="]), "[0; 1; 2; 1; 2]");
    assert_eq!(last(&[v, "[v, v] ="]), "[1, 1; 2, 2]");
    assert_eq!(last(&[v, "[v] ="]), "[1; 2]");
    assert_eq!(
        last(&["A := [1, 2; 3, 4]", "[A, [5; 6]] ="]),
        "[1, 2, 5; 3, 4, 6]"
    );
    assert_eq!(
        last(&["A := [1, 2; 3, 4]", "[A, A; [0, 0, 0], 9] ="]),
        "[1, 2, 1, 2; 3, 4, 3, 4; 0, 0, 0, 9]"
    );
    assert_eq!(last(&[v, "[1..3; v] ="]), "[1; 2; 3; 1; 2]");
    assert_eq!(value("[[1 m; 2 m]; 0]"), "[1; 2; 0] m");
    let wrong = last(&[v, "[v, 1..3] ="]);
    assert_eq!(
        wrong,
        "a column vector of 3 can't be beside a column vector of 2: they need the same number of rows"
    );
    assert!(last(&[v, "[1, v] ="]).contains("a column vector of 2 can't be beside a number"));
    let wrong = last(&["[1, 2; 3, 4] =", "[[1, 2]; 3] ="]);
    assert!(
        wrong.contains("a row with 1 column can't be below one with 2"),
        "{wrong}"
    );
}

#[test]
fn data_has_a_mean_a_deviation_and_a_count() {
    assert_eq!(value("mean([2; 4; 9])"), "5");
    assert_eq!(value("mean([1 m, 2 m])"), "1.5 m");
    assert_eq!(value("mean(3)"), "3");
    assert_eq!(value("stdev([2; 4; 4; 4; 5; 5; 7; 9])"), "2.13809");
    assert_eq!(value("stdev([1 m; 3 m])"), "1.41421 m");
    assert_eq!(value("count([1, 2; 3, 4])"), "4");
    assert_eq!(value("count(1..10)"), "10");
    assert_eq!(value("count(5)"), "1");
    assert!(value("mean([1 m; 1 s])").contains("mean needs elements of one unit"));
    assert!(value("stdev([1])").contains("at least 2 elements"));
    assert!(value("stdev([1; 2i])").contains("a real number"));
}

#[test]
fn a_table_is_interpolated_between_its_points() {
    let table = ["T := [0 K; 10 K; 30 K]", "R := [100 Ω; 104 Ω; 110 Ω]"];
    let at = |x: &str| last(&[table[0], table[1], &format!("interp({x}, T, R) =")]);
    assert_eq!(at("5 K"), "102 Ω");
    assert_eq!(at("20 K"), "107 Ω");
    for (x, r) in [("0", "100 Ω"), ("10 K", "104 Ω"), ("30 K", "110 Ω")] {
        assert_eq!(at(x), r);
    }
    // An end missed only by rounding.
    assert_eq!(value("interp(0.1 + 0.2, [0; 0.3], [1; 2])"), "2");
    assert_eq!(
        at("31 K"),
        "31 K is outside the table, which goes from 0 K to 30 K"
    );
    assert!(at("-1 K").contains("is outside the table"));
    assert!(at("5 m").contains("the unit of the table's, K, not m"));
    assert!(at("T").contains("[interp(x, X, Y) for x in v]"));
    assert!(value("interp(1, [0; 2; 1], [1; 2; 3])").contains("ascending"));
    assert!(value("interp(1, [0; 2], [1; 2; 3])").contains("of one length"));
    assert!(value("interp(1, [0, 1; 2, 3], [1; 2; 3; 4])").contains("needs vectors"));
    let f = "f(t) := interp(t, T, R)";
    let with = |line: &str| last(&[table[0], table[1], f, line]);
    assert_eq!(with("f.([5 K; 20 K]) ="), "[102; 107] Ω");
    // Its kinks don't trouble an integral, nor a root: 1020 K·Ω and 2140 K·Ω.
    assert_eq!(with("integral(f(t) for t in 0 K..30 K)/(1 K) ="), "3160 Ω");
    assert_eq!(with("root(f(t) - 107 Ω for t in 0 K..30 K) ="), "20 K");
}

#[test]
fn commas_go_across_and_semicolons_down() {
    assert_eq!(value("[1, 2, 3]*[4; 5; 6]"), "32");
    assert_eq!(value("[1; 2]*[3, 4]"), "[3, 4; 6, 8]");
    assert_eq!(value("transpose([1, 2; 3, 4])"), "[1, 3; 2, 4]");
    assert_eq!(value("transpose([1, 2])"), "[1; 2]");
    assert_eq!(value("[1, 2; 3, 4]*[1; 1]"), "[3; 7]");
}

#[test]
fn elements_count_from_1() {
    let a = "A := [1, 2; 3, 4]";
    let v = "v := [5; 6; 7]";
    assert_eq!(last(&[a, "A[2, 1] ="]), "3");
    assert_eq!(last(&[v, "v[3] ="]), "7");
    assert_eq!(last(&[v, "v[3, 1] ="]), "7");
    assert_eq!(last(&["v := [5, 6, 7]", "v[2] ="]), "6");
    // An index computed, off only by rounding.
    assert_eq!(last(&[v, "v[0.3/0.1] ="]), "7");
    assert!(last(&[v, "v[0] ="]).contains("a whole number from 1, not 0"));
    assert!(last(&[v, "v[4] ="]).contains("a column vector of 3 has no element [4]"));
    assert!(last(&[a, "A[3, 1] ="]).contains("no element [3, 1]"));
    assert!(last(&[a, "A[1] ="]).contains("needs a row and a column"));
}

#[test]
fn a_dot_means_for_each_element() {
    assert_eq!(value("[1; 2] .* [3; 4]"), "[3; 8]");
    assert_eq!(value("[2; 4] ./ [1; 8]"), "[2; 0.5]");
    assert_eq!(value("1 ./ [1; 2]"), "[1; 0.5]");
    assert_eq!(value("[1, 2; 3, 4].^2"), "[1, 4; 9, 16]");
    assert_eq!(value("2.^[1; 2]"), "[2; 4]");
    assert_eq!(value("sqrt.([4; 9])"), "[2; 3]");
    let f = "f(x, n) := {x^n if x > 1; 0 otherwise}";
    assert_eq!(last(&[f, "f.([1; 2; 3], 2) ="]), "[0; 4; 9]");
    // Of numbers alone, a number.
    assert_eq!(value("2 .* 3"), "6");
    assert!(value("sin([1; 2])").contains("sin.(…) takes each element"));
    assert!(value("[1; 2] .* [1, 2]").contains("of one shape"));
    assert!(last(&["g(x) := [x; x]", "g.([1; 2]) ="]).contains("a number for each element"));
}

#[test]
fn a_function_of_ones_own_gets_the_whole_vector() {
    let f = "f(v) := v[1] + v[2]";
    assert_eq!(last(&[f, "f([3; 4]) ="]), "7");
}

#[test]
fn a_number_goes_with_each_element_where_it_scales_only() {
    assert_eq!(value("2*[1; 2]"), "[2; 4]");
    assert_eq!(value("[2; 4]/2"), "[1; 2]");
    assert_eq!(value("-[2; 4]"), "[-2; -4]");
    assert_eq!(value("[1; 2] - [3; 1]"), "[-2; 1]");
    assert!(value("[1; 2] + 1").contains("a column vector of 2 and a number can't be added"));
    assert!(value("[1; 2] + [1, 2]").contains("can't be added"));
    assert!(value("1/[1; 2]").contains("write ./"));
    assert!(value("2^[1; 2]").contains("write .^"));
}

#[test]
fn a_product_that_fits_not_says_what_would() {
    assert!(value("[1; 2]*[3; 4]").contains("write dot(…), cross(…), or .*"));
    assert!(value("[1, 2; 3, 4]*[1, 2]").contains("a column is written with ;"));
    assert!(value("[1, 2; 3, 4]*[1; 2; 3]").contains("as many columns"));
}

#[test]
fn products_and_lengths_of_vectors() {
    assert_eq!(value("dot([1; 2; 3], [4; 5; 6])"), "32");
    assert_eq!(value("dot([1, 2], [3; 4])"), "11");
    assert_eq!(value("cross([1; 0; 0], [0; 1; 0])"), "[0; 0; 1]");
    assert_eq!(value("cross([1, 2, 3], [4, 5, 6])"), "[-3, 6, -3]");
    assert_eq!(value("norm([3 m; 4 m])"), "5 m");
    assert_eq!(value("norm([3 + 4i; 0])"), "5");
    assert_eq!(value("max([1; 5; 3])"), "5");
    assert_eq!(value("min([1 m, 2 m], 50 cm)"), "0.5 m");
    assert!(value("cross([1; 2], [3; 4])").contains("3 elements"));
    assert!(value("dot([1; 2], [1; 2; 3])").contains("one length"));
}

#[test]
fn determinants_inverses_and_powers() {
    assert_eq!(value("det([1, 2; 3, 4])"), "-2");
    assert_eq!(value("det([0, 1; 1, 0])"), "-1");
    // Rounding leaves no determinant that isn't there.
    assert_eq!(value("det([0.1, 0.2; 0.3, 0.6])"), "0");
    assert_eq!(value("det([1e-9, 0; 0, 1e9])"), "1");
    assert_eq!(value("[2, 0; 0, 4]^-1"), "[0.5, 0; 0, 0.25]");
    assert_eq!(value("[1, 1; 0, 1]^5"), "[1, 5; 0, 1]");
    assert_eq!(value("[1, 2; 3, 4]^0"), "[1, 0; 0, 1]");
    assert_eq!(value("[1i, 0; 0, 1]^-1"), "[-1i, 0; 0, 1]");
    assert!(value("[1, 2; 2, 4]^-1").contains("no inverse"));
    assert!(value("[1, 2; 3, 4]^0.5").contains("only a square matrix has powers"));
    assert!(value("[1; 2]^2").contains("only a square matrix has powers"));
    assert!(value("det([1, 2])").contains("a square matrix, not a row vector of 2"));
}

#[test]
fn elements_have_units_of_their_own() {
    assert_eq!(value("[1; 2] m"), "[1; 2] m");
    assert_eq!(value("[1 m; 20 cm]"), "[1; 0.2] m");
    assert_eq!(value("[20; 30] °C"), "[293.15; 303.15] K");
    assert_eq!(value("[1 m, 2 s]"), "[1 m, 2 s]");
    assert_eq!(last(&["F := [1; 2] kN", "F = kN"]), "[1; 2] kN");
    assert!(last(&["[1 m; 2 s] = m"]).contains("different units"));
    assert!(value("[1 m; 2 m] + [1 s; 2 s]").contains("can't be added"));
    // A beam's stiffness: forces and moments from a deflection and a rotation.
    let k = "K := [12 N/m, 6 N; 6 N, 4 N*m]";
    assert_eq!(last(&[k, "K*[1 m; 2] ="]), "[24 N; 14 J]");
    assert_eq!(last(&[k, "K^-1*[24 N; 14 N*m] ="]), "[1 m; 2]");
    assert_eq!(last(&[k, "det(K) = N^2"]), "12 N^2");
    assert!(value("det([1 m, 1 s; 1 m, 1 m])").contains("don't go together"));
}

#[test]
fn a_plain_0_fits_any_unit() {
    let k = "K := [5 N, 0; 0, 2 N]";
    assert_eq!(last(&[k, "K ="]), "[5, 0; 0, 2] N");
    assert_eq!(last(&[k, "K*[1 m; 1 m] ="]), "[5; 2] J");
    assert_eq!(last(&[k, "K + K ="]), "[10, 0; 0, 4] N");
    assert_eq!(last(&[k, "det(K) = N^2"]), "10 N^2");
    assert_eq!(last(&[k, "(K^-1)[1, 1] = N^-1"]), "0.2 N^-1");
    assert_eq!(last(&[k, "K^-1 = N^-1"]), "[0.2, 0; 0, 0.5] N^-1");
}

proptest! {
    /// A matrix times its inverse is the identity, for well-conditioned matrices.
    #[test]
    fn an_inverse_undoes_its_matrix(
        numbers in prop::collection::vec(-1.0..1.0f64, 9),
        scale in prop::sample::select(vec![1e-6, 1.0, 1e9]),
    ) {
        let rows: Vec<String> = numbers
            .chunks(3)
            .enumerate()
            .map(|(i, row)| {
                let cells: Vec<String> = row
                    .iter()
                    .enumerate()
                    .map(|(j, x)| format!("({:?})", (x + if i == j { 4.0 } else { 0.0 }) * scale))
                    .collect();
                cells.join(", ")
            })
            .collect();
        let a = format!("A := [{}]", rows.join("; "));
        let near = |i: usize, j: usize| {
            let expected = u8::from(i == j);
            let off = format!("{{0 if abs((A*A^-1)[{i}, {j}] - {expected}) < 1e-12; 1 otherwise}} =");
            last(&[&a, &off])
        };
        for i in 1..=3 {
            for j in 1..=3 {
                prop_assert_eq!(near(i, j), "0");
            }
        }
    }
}

#[test]
fn matrices_are_typeset_as_trees() {
    let row = |text: &str| typeset::formula(text, ImaginaryUnit::I);
    let chars = Row::chars;
    assert_eq!(
        row("[1, 2; a/b, 4]").nodes,
        [Node::Matrix(vec![
            vec![chars("1"), chars("2")],
            vec![
                Row::new(vec![Node::Frac {
                    num: chars("a"),
                    den: chars("b")
                }]),
                chars("4")
            ],
        ])]
    );
    assert_eq!(row("transpose(A)"), chars("A⊤"));
    assert_eq!(row("a .* b"), chars("a⊙b"));
    assert_eq!(
        row("v[1]").nodes,
        [Node::Char('v'), Node::Index(chars("1"))]
    );
    // Results, with the unit all elements share, and with one for each.
    let result = |text: &str| typeset::result(text, ImaginaryUnit::I);
    assert_eq!(
        result("[1; 2] m").nodes,
        [
            Node::Matrix(vec![vec![chars("1")], vec![chars("2")]]),
            Node::Char('m')
        ]
    );
    assert_eq!(
        result("[1 m, 2 s]").nodes,
        [Node::Matrix(vec![vec![chars("1m"), chars("2s")]])]
    );
}

/// The formula that `keys` make in the structural editor, as text.
fn typed(keys: &str) -> String {
    let mut editor = Editor::default();
    editor.type_text(keys);
    editor.root().linear()
}

#[test]
fn text_modes_syntax_typed_graphically_means_the_same() {
    for text in [
        "A := [1, 2; 3, 4]",
        "[1; 2; 3] m =",
        "[1 m, 2 s; x^2, v_1]",
        "v[1] + A[1, n + 1]*f(x)[2] =",
        "v_1[2]",
        "[f(a, b), (c)]",
        "a .* b ./ c",
        "v .+ 1 .- x^2 .+ -a",
        "[v, w; 0, [1, 2]]",
        "x^2 .* y",
        "v.^2 + 1",
        "sin.(v)",
        "[{1 if x > 0; 2 otherwise}; 3]",
        "{[1; 2] if x > 0; [3; 4] otherwise}",
        "A⊤*A",
    ] {
        let graphical = typed(text);
        assert_eq!(parse(&graphical), parse(text), "{text}: {graphical}");
        assert!(parse(text).is_ok(), "{text}");
    }
    // A comma in a denominator goes to the next element, one in a call doesn't.
    assert_eq!(typed("[1/2,3]"), "[((1)/(2)), 3]");
    // What was left empty at the end goes.
    assert_eq!(typed("[1,2;"), "[1, 2; ■, ■]");
    assert_eq!(typed("[1,2;]"), "[1, 2]");
}

#[test]
fn a_condition_in_parentheses_takes_calls_for_each_element() {
    assert_eq!(
        value("{1 if not (abs.(-2) < 1 and 1 = 1); 0 otherwise}"),
        "1"
    );
}

#[test]
fn rows_and_columns_are_made_where_the_caret_is() {
    let mut editor = Editor::default();
    editor.type_text("[1,2;3,4]");
    // Into the 4, then after the 1.
    editor.left(false);
    for _ in 0..6 {
        editor.left(false);
    }
    editor.type_text(",9");
    assert_eq!(editor.root().linear(), "[1, 9, 2; 3, ■, 4]");
    editor.type_text(";7");
    assert_eq!(editor.root().linear(), "[1, 9, 2; 7, ■, ■; 3, ■, 4]");
    // Backspace takes back a row or a column left empty, and the matrix last.
    editor.backspace();
    editor.backspace();
    assert_eq!(editor.root().linear(), "[1, 9, 2; 3, ■, 4]");
    let mut editor = Editor::default();
    editor.type_text("2*[1,2;3");
    for expected in ["[1, 2; ■, ■]", "[1, 2]", "[1, ■]", "[1]", "[■]", ""] {
        editor.backspace();
        assert_eq!(editor.root().linear(), format!("2*{expected}"));
    }
}

#[test]
fn a_selection_becomes_the_first_element() {
    let mut editor = Editor::default();
    editor.type_text("a+b");
    editor.select_all();
    editor.type_text("[;c");
    assert_eq!(editor.root().linear(), "[a+b; c]");
}

/// What each widening selects in text mode's `text`, the caret at `|`.
fn widened(text: &str) -> Vec<String> {
    let at = text.chars().take_while(|&c| c != '|').count();
    let text = text.replace('|', "");
    let mut range = at..at;
    let mut selected = Vec::new();
    while let Some(wider) = widen_text(&text, range.clone()).filter(|w| *w != range) {
        selected.push(text.chars().take(wider.end).skip(wider.start).collect());
        range = wider;
    }
    selected
}

#[test]
fn widening_goes_from_an_element_to_its_matrix() {
    assert_eq!(
        widened("A := 2*[1, a + b|; 3, 4]"),
        [
            "b",
            "a + b",
            "[1, a + b; 3, 4]",
            "2*[1, a + b; 3, 4]",
            "A := 2*[1, a + b; 3, 4]"
        ]
    );
    assert_eq!(widened("2*v[i|, 1]"), ["i", "i, 1", "v[i, 1]", "2*v[i, 1]"]);
    assert_eq!(
        widened("a + sin.(v)| .* w"),
        ["sin.(v)", "sin.(v) .* w", "a + sin.(v) .* w"]
    );
}

#[test]
fn units_are_found_around_matrices() {
    let units = |text: &str| -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        unit_chars(text)
            .into_iter()
            .map(|r| chars[r].iter().collect())
            .collect()
    };
    assert_eq!(units("[1 m, 2; 3, 4] kN + m"), ["m", "kN"]);
    assert_eq!(units("sin.(m)"), [""; 0]);
    assert_eq!(units("5 m .* s"), ["m"]);
    assert_eq!(units("5 m*s[1]"), ["m"]);
}

#[test]
fn a_product_with_too_many_elements_is_refused() {
    let v = "[1 for i in 1..2000]";
    let refused = "that would be more than a million elements";
    assert_eq!(value(&format!("{v}*transpose({v})")), refused);
    assert_eq!(
        value(&format!("[1, 2; 3, 4][{v}, 1]*transpose({v})")),
        refused
    );
    assert_eq!(value(&format!("[1, 2; 3, 4][{v}, {v}]")), refused);
}

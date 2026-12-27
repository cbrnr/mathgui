//! Ranges and loops: read, printed, evaluated, typeset and typed.

use mathgui_core::editor::Editor;
use mathgui_core::eval::Scope;
use mathgui_core::parse::{parse, parse_expr};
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

#[test]
fn prints_and_reads_ranges_and_loops() {
    for text in [
        "0..10",
        "t := 0..10 step 0.1",
        "-1..1 step 1/n",
        "0 m..10 m step 5 cm =",
        "(0..10)/2",
        "(0..10) m",
        "[t^2 for t in 0..10]",
        "[i*j for i in 1..3 for j in 1..4] =",
        "[x for x in [1; 2; 3]] m",
        "A[1..2, 1]",
        "v[2..4]",
        "A[1, ..]",
        "A[.., 2] =",
        "2*v[..]",
        "f(n) := [k^2 for k in 1..n]",
        // Only where they are read are they words.
        "step := 5",
        "0..step step step",
        "x := 5 in",
    ] {
        assert_eq!(parse(text).map(|s| s.to_string()).as_deref(), Ok(text));
    }
    // The range binds least.
    assert_eq!(parse_expr("1..n+1"), parse_expr("1..(n + 1)"));
    assert_eq!(parse_expr("0.5..2"), parse_expr("0.5 .. 2"));
    assert_eq!(parse_expr("0‥3"), parse_expr("0..3"));
}

#[test]
fn says_what_is_wrong_with_a_range_or_a_loop() {
    for (text, message) in [
        ("0..", "a value is missing after .."),
        ("0..1..2", "a range has two ends"),
        ("0..1 step", "a value is missing after step"),
        ("[t for]", "after for comes a name"),
        ("[t for t]", "after for t comes in"),
        ("[t for t in ]", "a value is missing between in and ]"),
        ("[1, t for t in 0..1]", "for follows a single element"),
        ("[1 for a in b for a in c]", "a is used by two for"),
        ("[1 for a in v for b in v for c in v]", "no more than two"),
        ("[1 for sin in v]", "sin is predefined"),
        ("A[..3, 1]", "a range begins with a number"),
        ("[1, ..]", "a value is missing between , and .."),
        ("t for t in 0..1", "for belongs in brackets"),
        ("for := 3", "not a name"),
        // The name would be read as meters.
        ("[2 m for m in 1..3]", "m is a parameter here"),
    ] {
        let found = error(text);
        assert!(found.contains(message), "{text}: {found}");
    }
}

#[test]
fn a_range_is_a_column_up_to_its_end() {
    assert_eq!(value("0..3"), "[0; 1; 2; 3]");
    assert_eq!(value("0..1 step 0.4"), "[0; 0.4; 0.8]");
    assert_eq!(value("0.5..3"), "[0.5; 1.5; 2.5]");
    assert_eq!(value("3..1 step -1"), "[3; 2; 1]");
    assert_eq!(value("2..2"), "2");
    // Its steps reach its end though each is rounded.
    assert_eq!(value("{1 if (0..0.3 step 0.1)[4] = 0.3; 0 otherwise}"), "1");
    assert_eq!(value("max(0..100 step 0.1)"), "100");
    assert!(value("3..1").contains("to count down, give a step below 0"));
    assert!(value("1..3 step -1").contains("leads away"));
    assert!(value("1..3 step 0").contains("can't be 0"));
    assert!(value("1..1i").contains("real numbers"));
    assert!(value("0..1 step 1e-9").contains("more than a million"));
    assert!(value("[1; 2]..3").contains("from one number to another"));
}

#[test]
fn a_range_with_a_unit_has_a_step() {
    assert_eq!(value("0 m..1 m step 50 cm"), "[0; 0.5; 1] m");
    assert_eq!(value("0..1 m step 50 cm"), "[0; 0.5; 1] m");
    assert_eq!(value("(0..2) m"), "[0; 1; 2] m");
    assert!(value("0..1 m").contains("needs a step"));
    assert!(value("0..1 m step 1").contains("the step is in no unit"));
    assert!(value("1 s..5 m step 1 m").contains("from s to m"));
}

#[test]
fn loops_make_columns_and_matrices() {
    assert_eq!(value("[t^2 for t in 0..3]"), "[0; 1; 4; 9]");
    assert_eq!(value("[2*x for x in [1, 5]]"), "[2; 10]");
    assert_eq!(
        value("[10*i + j for i in 1..2 for j in 1..3]"),
        "[11, 12, 13; 21, 22, 23]"
    );
    assert_eq!(value("[x for x in 1..2] m"), "[1; 2] m");
    // A name outside stays what it is; the innermost counts.
    assert_eq!(last(&["t := 7", "[t for t in 1..2] + [t; t] ="]), "[8; 9]");
    assert_eq!(value("[max([t for t in 1..t]) for t in 1..3]"), "[1; 2; 3]");
    let f = "f(n) := [k*n for k in 1..n]";
    assert_eq!(last(&[f, "f(3) ="]), "[3; 6; 9]");
    assert!(value("[t for t in [1, 2; 3, 4]]").contains("goes through a vector"));
    assert!(value("[1..t for t in 2..3]").contains("an element of a matrix is a number"));
    assert!(value("[1 for a in 1..2000 for b in 1..2000]").contains("more than a million"));
}

#[test]
fn an_index_takes_several_elements() {
    let a = "A := [1, 2, 3; 4, 5, 6; 7, 8, 9]";
    assert_eq!(last(&[a, "A[1..2, 3] ="]), "[3; 6]");
    assert_eq!(last(&[a, "A[2, 1..3] ="]), "[4, 5, 6]");
    assert_eq!(last(&[a, "A[[1; 3], [3; 1]] ="]), "[3, 1; 9, 7]");
    assert_eq!(last(&["v := [5, 6, 7]", "v[2..3] ="]), "[6, 7]");
    assert_eq!(last(&["v := [5; 6; 7]", "v[3..1 step -1] ="]), "[7; 6; 5]");
    assert!(last(&[a, "A[2..4, 1] ="]).contains("no element [4, 1]"));
}

#[test]
fn a_long_result_shows_its_first_and_last_elements() {
    assert_eq!(value("1..10"), "[1; 2; 3; 4; 5; 6; 7; 8; 9; 10]");
    assert_eq!(value("1..100"), "[1; 2; 3; 4; 5; 6; 7; ⋮; 99; 100]");
    assert_eq!(
        value("transpose(1..100)"),
        "[1, 2, 3, 4, 5, 6, 7, …, 99, 100]"
    );
    assert_eq!(value("(1..100) m"), "[1; 2; 3; 4; 5; 6; 7; ⋮; 99; 100] m");
}

#[test]
fn two_dots_alone_take_a_whole_row_or_column() {
    let a = "A := [1, 2, 3; 4, 5, 6]";
    assert_eq!(last(&[a, "A[1, ..] ="]), "[1, 2, 3]");
    assert_eq!(last(&[a, "A[.., 2] ="]), "[2; 5]");
    assert_eq!(last(&[a, "A[.., 2..3] ="]), "[2, 3; 5, 6]");
    assert_eq!(last(&[a, "A[.., ..] ="]), "[1, 2, 3; 4, 5, 6]");
    assert_eq!(last(&["v := [5; 6]", "v[..] ="]), "[5; 6]");
    assert_eq!(last(&[a, "[max(A[i, ..]) for i in 1..2] ="]), "[3; 6]");
    assert!(last(&[a, "A[..] ="]).contains("needs a row and a column"));
    assert!(last(&[a, "A[3, ..] ="]).contains("no element [3, 1]"));
}

/// Elements are looked up without copying the vector each time.
#[test]
fn long_vectors_are_quick_to_go_through() {
    let start = std::time::Instant::now();
    let shown = last(&[
        "v := 1..20000",
        "w := [v[i]^2 for i in 1..20000]",
        "w[20000] =",
    ]);
    assert_eq!(shown, "4e8");
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn ranges_and_loops_are_typeset() {
    let row = |text: &str| typeset::formula(text, ImaginaryUnit::I);
    assert_eq!(row("0..n step 2"), Row::chars("0‥n step 2"));
    assert_eq!(
        row("[2*t for t in 0..3]").nodes,
        [Node::Matrix(vec![vec![Row::chars("2*t for t in 0‥3")]])]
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
        "t := 0..10 step 0.1",
        "x^2..5",
        "a_1..n",
        "0..1/f step 1/(20*f)",
        "[t^2 for t in 0..10]",
        "[1/x for x in -1..1]",
        "[a/b^2 for a in [1; 2] for b in 1..3 step 2]",
        "[x for x in 0..1 step -1]",
        "A[1..2, 1]",
        "A[1, ..]",
        "A[.., 2]*v[..]",
        "[2 m for x in v]",
    ] {
        let graphical = typed(text);
        assert_eq!(parse(&graphical), parse(text), "{text}: {graphical}");
        assert!(parse(text).is_ok(), "{text}");
    }
    // Names that hold a word, or are one elsewhere, stay names.
    assert_eq!(typed("a/before "), "((a)/(before ))");
    assert_eq!(typed("a/step "), "((a)/(step ))");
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
fn widening_goes_through_ranges_and_loops() {
    assert_eq!(
        widened("v := [t^2 for t in 0..2*n| step 2]"),
        [
            "n",
            "2*n",
            "0..2*n step 2",
            "t^2 for t in 0..2*n step 2",
            "[t^2 for t in 0..2*n step 2]",
            "v := [t^2 for t in 0..2*n step 2]",
        ]
    );
    assert_eq!(widened("[x for x in [1; 2|]]")[..2], ["2", "[1; 2]"]);
}

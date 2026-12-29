//! Piecewise definitions: read, printed, evaluated, typeset and typed.

use mathgui_core::ast::Statement;
use mathgui_core::editor::Editor;
use mathgui_core::eval::Scope;
use mathgui_core::parse::{parse, parse_expr};
use mathgui_core::parts::widen_text;
use mathgui_core::print::tidy;
use mathgui_core::rows::Row;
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

fn error(text: &str) -> String {
    parse(text).expect_err(text).message
}

#[test]
fn prints_and_reads_cases() {
    for text in [
        "f(x) := {0 if x = 0; x otherwise}",
        "{1 if 0 <= x < 1 and not x = 0.5}",
        "{1 if (a = 1 or b = 1) and c != 2; 2 if a > b}",
        "2*{1 if x > 0; -1 otherwise}^2 =",
        "({1 if x > 0; 2 otherwise}) m =",
        "{0 N*m if t < 3 s; 5 N*m otherwise} = J",
        "{{1 if y > 0; 2 otherwise} if (x + 1)*2 > 0; 3 otherwise}",
    ] {
        assert_eq!(parse(text).map(|s| s.to_string()).as_deref(), Ok(text));
    }
    // Signs as they are typeset, and spaces that aren't needed.
    assert_eq!(
        parse_expr("{0if x≤1;2otherwise}"),
        parse_expr("{0 if x <= 1; 2 otherwise}")
    );
    assert_eq!(parse_expr("{0 if x≠1}"), parse_expr("{0 if x != 1}"));
    assert_eq!(
        tidy("{0 if x=0;x otherwise}").as_deref(),
        Some("{0 if x = 0; x otherwise}")
    );
}

#[test]
fn says_what_is_missing_in_cases() {
    for (text, message) in [
        ("{}", "a case is missing"),
        ("{x}", "after a case's value comes if"),
        ("{x otherwise}", "a case with if comes before otherwise"),
        (
            "{1 if x > 0; 2 otherwise; 3 if x > 1}",
            "otherwise is the last case",
        ),
        ("{1 if x > 0", "a } is missing"),
        ("{1 if x}", "the condition needs a comparison"),
        ("{1 if a < b > c}", "goes one way"),
        ("{1 if a != b != c}", "goes one way"),
        ("{1 if x ! 0}", "the condition needs a comparison"),
        ("x < 3", "belongs in a piecewise definition"),
        ("if := 3", "a word of conditions, not a name"),
        ("x}", "} has no { before it"),
    ] {
        let found = error(text);
        assert!(found.contains(message), "{text}: {found}");
    }
}

#[test]
fn the_first_case_that_holds_counts() {
    let sign = "f(x) := {-1 if x < 0; 0 if x = 0; 1 otherwise}";
    assert_eq!(last(&[sign, "f(-3) ="]), "-1");
    assert_eq!(last(&[sign, "f(0) ="]), "0");
    assert_eq!(last(&[sign, "f(7) ="]), "1");
    assert_eq!(last(&["{1 if 2 > 1; 2 if 3 > 1} ="]), "1");
    let pulse = "p(t) := {5 V if 1 s <= t < 2 s; 0 V otherwise}";
    assert_eq!(last(&[pulse, "p(1 s) ="]), "5 V");
    assert_eq!(last(&[pulse, "p(2000 ms) ="]), "0 V");
}

#[test]
fn conditions_join_with_not_and_and_or() {
    let holds = |condition: &str| last(&[&format!("{{1 if {condition}; 0 otherwise}} =")]) == "1";
    assert!(holds("1 = 1 or 1 = 2 and 1 = 3"));
    assert!(!holds("(1 = 1 or 1 = 2) and 1 = 3"));
    assert!(holds("not 1 = 2 and 2 = 2"));
    assert!(!holds("not (1 = 2 or 2 = 2)"));
    assert!(holds("3 > 2 >= 2"));
    // Complex numbers are equal or not, but have no order.
    assert!(holds("1i^2 = -1"));
    assert!(last(&["{1 if 1i < 2} ="]).contains("only real numbers"));
}

#[test]
fn only_what_decides_is_evaluated() {
    let sinc = "s(x) := {1 if x = 0; sin(x)/x otherwise}";
    assert_eq!(last(&[sinc, "s(0) ="]), "1");
    assert_eq!(last(&["{1 if 1 = 2 and 1/0 = 1; 2 otherwise} ="]), "2");
    assert_eq!(last(&["{1 if 1 = 1 or 1/0 = 1} ="]), "1");
}

#[test]
fn rounding_makes_no_difference() {
    let holds = |condition: &str| last(&[&format!("{{1 if {condition}; 0 otherwise}} =")]) == "1";
    assert!(holds("0.1 + 0.2 = 0.3"));
    assert!(holds("0.1 + 0.2 <= 0.3"));
    assert!(!holds("0.1 + 0.2 > 0.3"));
    assert!(!holds("0.1 + 0.2 != 0.3"));
    assert!(holds("36 km/h = 10 m/s"));
    assert!(!holds("1 = 1.000001"));
    assert!(!holds("1e-300 = 0"));
    assert!(holds("1e308 > -1e308"));
}

#[test]
fn says_why_cases_have_no_value() {
    assert!(last(&["{1 if 1 > 2} ="]).contains("no case holds"));
    assert!(last(&["{1 if 1 m > 2 s} ="]).contains("can't be compared"));
    assert!(last(&["{1 if y > 2} ="]).contains("y is not defined"));
}

#[test]
fn an_equation_with_cases_is_typeset() {
    // The `=` in the braces compares; the one before them makes the equation.
    let rows = typeset::formula("A = {0 if x = 0; x otherwise}", ImaginaryUnit::I);
    assert_eq!(rows.linear(), "A={0 if x=0; x otherwise}");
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
        "f(x) := {0 if x = 0; x otherwise}",
        "f(x) := {0 if x < 0; x^2 if x <= 1; 1 otherwise}",
        "{1 if x > 0}",
        "{1 if 0 <= x < 1 and y != 2; 2 if not (x = 1 or y = 1); 3 otherwise}",
        "{a_1 if x^2 > 1 and x^2 < 4; b_2 otherwise} =",
        "{5 N*m if t < 3 s; sin(t) otherwise}",
        "g := {{1 if y > 0; 2 otherwise} if x > 0; 3 otherwise}",
        "{1/x if x > 0; 0 otherwise}",
        "{1 if x > 1/y and y > 0}",
    ] {
        let graphical = typed(text);
        assert_eq!(parse(&graphical), parse(text), "{text}: {graphical}");
        assert!(parse(text).is_ok(), "{text}");
    }
    // Names that only hold a word stay names.
    assert_eq!(typed("{floor(x) if notes > 0}"), "{floor(x) if notes>0}");
}

#[test]
fn a_brace_begins_two_cases_to_fill() {
    let mut editor = Editor::default();
    editor.type_text("{");
    assert_eq!(editor.root().linear(), "{■ if ■; ■ otherwise}");
    editor.backspace();
    assert_eq!(editor.root(), &Row::default());
    // `otherwise` gives way to a condition, as one key.
    editor.type_text("{1 if x>0;2");
    editor.right(false);
    editor.end();
    editor.backspace();
    editor.type_text("x<0");
    assert_eq!(editor.root().linear(), "{1 if x>0; 2 if x<0}");
    // A case in between, before the one that holds otherwise.
    let mut editor = Editor::default();
    editor.type_text("{1 if x>0;2 otherwise;3 if x=0");
    assert_eq!(editor.root().linear(), "{1 if x>0; 3 if x=0; 2 otherwise}");
}

#[test]
fn backspace_takes_everything_back() {
    let mut editor = Editor::default();
    editor.type_text("f(x):={0 if x<0 and x>1;x^2 if x=1/2;1 otherwise}");
    for _ in 0..200 {
        editor.backspace();
    }
    assert_eq!(editor.root(), &Row::default());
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
fn widening_goes_through_conditions() {
    assert_eq!(
        widened("f := {0 if x = 0 and 2*y| > 1; x otherwise}"),
        [
            "y",
            "2*y",
            "2*y > 1",
            "x = 0 and 2*y > 1",
            "{0 if x = 0 and 2*y > 1; x otherwise}",
            "f := {0 if x = 0 and 2*y > 1; x otherwise}",
        ]
    );
    assert_eq!(
        widened("{0 if x = 0; x + 1| otherwise}"),
        ["1", "x + 1", "{0 if x = 0; x + 1 otherwise}"]
    );
    // The words are found beside parentheses, too.
    assert_eq!(
        widened("{1 if not (x = 1 or y| = 2) and (a) > 1; 3 otherwise}")[..6],
        [
            "y",
            "y = 2",
            "x = 1 or y = 2",
            "(x = 1 or y = 2)",
            "not (x = 1 or y = 2)",
            "not (x = 1 or y = 2) and (a) > 1",
        ]
    );
}

#[test]
fn a_name_like_a_unit_is_no_unit_after_a_comparison() {
    use mathgui_core::parts::unit_chars;
    let text = "{5 m if x = m; 2 m otherwise}";
    let units: Vec<String> = unit_chars(text)
        .into_iter()
        .map(|r| text[r.start..r.end].to_owned())
        .collect();
    assert_eq!(units, ["m", "m"]);
    assert!(matches!(parse(text), Ok(Statement::Expr(_))));
}

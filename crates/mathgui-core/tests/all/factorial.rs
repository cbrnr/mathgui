//! Factorials and percent.

use mathgui_core::editor::Editor;
use mathgui_core::eval::Scope;
use mathgui_core::look::ResultFormat;
use mathgui_core::parse::{parse, parse_expr};
use mathgui_core::parts::{unit_chars, widen_text};
use mathgui_core::print::tidy;
use mathgui_core::value::format;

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

/// The formula that `keys` make in the structural editor, as text.
fn typed(keys: &str) -> String {
    let mut editor = Editor::default();
    editor.type_text(keys);
    editor.root().linear()
}

#[test]
fn a_factorial_binds_tighter_than_a_power() {
    for (text, value) in [
        ("5! =", "120"),
        ("0! =", "1"),
        ("-3! =", "-6"),
        ("2^3! =", "64"),
        ("(2^3)! =", "40320"),
        ("3!^2 =", "36"),
        ("3!/4! =", "0.25"),
        ("(3!)! =", "720"),
        ("(0.3/0.1)! =", "6"),
        ("sum(1/k! for k in 1..15) =", "1.71828"),
        ("170!/169! =", "170"),
        ("[n! for n in 1..4] =", "[1; 2; 6; 24]"),
        ("10!/(3!*7!) =", "120"),
    ] {
        assert_eq!(last(&[text]), value, "{text}");
        // As typed graphically.
        assert_eq!(parse(&typed(text)), parse(text), "{text}: {}", typed(text));
    }
    for text in ["171! =", "2.5! =", "(-1)! =", "(3 m)! =", "(2i)! ="] {
        let error = last(&[text]);
        assert!(
            error.contains("a whole number from 0 to 170, not"),
            "{error}"
        );
    }
    assert!(last(&["v := [1; 2]", "v! ="]).contains("write [n! for n in v]"));
}

#[test]
fn a_factorial_ends_its_operand() {
    for text in ["3!!", "2^(3)!", "5 m!", "n![1]", "4i!", "!"] {
        assert!(parse_expr(text).is_err(), "{text}");
    }
    let error = parse_expr("3!!").expect_err("no double factorial").message;
    assert!(error.contains("put what is before it in some"), "{error}");
}

#[test]
fn an_equals_sign_after_a_factorial_shows_its_value() {
    assert_eq!(last(&["5!="]), "120");
    assert_eq!(last(&["3!/4!= %"]), "25 %");
    assert_eq!(last(&["x := 3!="]), "6");
}

#[test]
fn in_a_condition_it_compares() {
    let f = "f(n) := {2 if n! = 6; 1 if n!=6; 3 otherwise}";
    assert_eq!(
        tidy(f).as_deref(),
        Some("f(n) := {2 if n! = 6; 1 if n != 6; 3 otherwise}")
    );
    for keys in [f, "f(n) := {2 if n! = 6; 1 if n != 6; 3 otherwise}"] {
        assert_eq!(parse(&typed(keys)), parse(f), "{}", typed(keys));
    }
    assert_eq!(last(&[f, "f(3) ="]), "2");
    assert_eq!(last(&[f, "f(4) ="]), "1");
    assert_eq!(last(&[f, "f(6) ="]), "3");
    // `!=` leaves a fraction and a power, but a factorial stays in them.
    for text in [
        "{1 if x/2 != 3}",
        "{1 if x^2 != 3}",
        "{1 if 2/x! < 3}",
        "{1 if 2^x! < 3}",
    ] {
        assert_eq!(parse(&typed(text)), parse(text), "{}", typed(text));
    }
}

#[test]
fn percent_is_a_unit() {
    for (text, value) in [
        ("20 % =", "0.2"),
        ("0.2 = %", "20 %"),
        ("1/3 = %", "33.3333 %"),
        ("50*(1 + 20 %) =", "60"),
        ("50 + 20 % =", "50.2"),
        ("(10 K)*0.4 %/K = %", "4 %"),
        ("[10; 20] % = %", "[10; 20] %"),
    ] {
        assert_eq!(last(&[text]), value, "{text}");
        assert_eq!(parse(&typed(text)), parse(text), "{text}: {}", typed(text));
    }
    assert_eq!(tidy("20%").as_deref(), Some("20 %"));
    let units = |text: &str| -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let ranges = unit_chars(text).into_iter();
        ranges.map(|r| chars[r].iter().collect()).collect()
    };
    assert_eq!(units("0.4 %/K*x"), ["%/K"]);
    assert_eq!(units("x = %"), ["%"]);
    let error = |text: &str| parse(text).expect_err(text).message;
    assert!(error("x % 3").contains("% follows a number"));
    assert!(error("% := 3").contains("% is a unit"));
}

#[test]
fn widening_takes_a_factorial_with_its_number() {
    // The caret after the `!` of `2*n!`.
    let widened = widen_text("2*n!", 4..4).map(|r| (r.start, r.end));
    assert_eq!(widened, Some((2, 4)));
}

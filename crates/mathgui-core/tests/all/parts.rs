//! The parts widening selects in text mode's text, and text spaced as it is printed.

use mathgui_core::parts::widen_text;
use mathgui_core::print::tidy;

/// What each widening selects in `text`, the caret at `|`, until it selects no more.
fn widened(text: &str) -> Vec<String> {
    let caret = text.find('|').expect("a caret");
    let text = text.replace('|', "");
    let chars: Vec<char> = text.chars().collect();
    let at = text[..caret].chars().count();
    let mut range = at..at;
    let mut selected = Vec::new();
    while let Some(wider) = widen_text(&text, range.clone()) {
        if wider == range {
            break;
        }
        selected.push(chars[wider.clone()].iter().collect());
        range = wider;
    }
    selected
}

#[test]
fn widening_selects_the_same_parts_in_text_mode() {
    assert_eq!(
        widened("z := 3*x + 5*y|"),
        ["y", "5*y", "3*x + 5*y", "z := 3*x + 5*y"]
    );
    assert_eq!(
        widened("z := 3*x| + 5*y"),
        ["x", "3*x", "3*x + 5*y", "z := 3*x + 5*y"]
    );
    // Parentheses: their inside, then with them, then what they are part of.
    assert_eq!(
        widened("2*(a| + b)^2 ="),
        ["a", "a + b", "(a + b)^2", "2*(a + b)^2", "2*(a + b)^2 ="]
    );
    // A call's arguments; a number with its exponent and unit.
    assert_eq!(
        widened("f(x|, y) := 1.5e-3 m*x"),
        ["x", "x, y", "f(x, y)", "f(x, y) := 1.5e-3 m*x"]
    );
    assert_eq!(
        widened("v := 1.5e-3| m/s^2*x"),
        [
            "1.5e-3",
            "1.5e-3 m/s^2",
            "1.5e-3 m/s^2*x",
            "v := 1.5e-3 m/s^2*x"
        ]
    );
    // A definition that shows its value: the `=` after it binds less than `:=`.
    assert_eq!(
        widened("x := 5 m + 3| m ="),
        [
            "3",
            "3 m",
            "5 m + 3 m",
            "x := 5 m + 3 m",
            "x := 5 m + 3 m ="
        ]
    );
    assert_eq!(
        widened("v := 1| m/s = km/h"),
        ["1", "1 m/s", "v := 1 m/s", "v := 1 m/s = km/h"]
    );
    // Before an operand, after an operator, that operand; text that doesn't parse still
    // has parts.
    assert_eq!(widened("a +| b"), ["b", "a + b"]);
    assert_eq!(widened("a*b| +"), ["b", "a*b", "a*b +"]);
}

#[test]
fn widening_selects_a_number_in_polar_form() {
    assert_eq!(
        widened("2*230∠-30°| V + x"),
        [
            "°",
            "30°",
            "-30°",
            "230∠-30°",
            "230∠-30° V",
            "2*230∠-30° V",
            "2*230∠-30° V + x"
        ]
    );
    assert_eq!(widened("230| V∠30°"), ["230", "230 V", "230 V∠30°"]);
    assert_eq!(widened("Z| = ∠ kΩ"), ["Z", "Z = ∠ kΩ"]);
}

#[test]
fn text_is_spaced_as_printed_where_only_spaces_differ() {
    assert_eq!(tidy("z:=3*x+5*y").as_deref(), Some("z := 3*x + 5*y"));
    assert_eq!(tidy("f(a,b)  =").as_deref(), Some("f(a, b) ="));
    assert_eq!(tidy("v:=9.81m/s^2").as_deref(), Some("v := 9.81 m/s^2"));
    // `@` becomes the sign it types.
    assert_eq!(tidy("z:=5@30°V").as_deref(), Some("z := 5∠30° V"));
    // What printing would change otherwise stays as typed.
    assert_eq!(tidy("x:=1.50"), None);
    assert_eq!(tidy("x:=(a)"), None);
    assert_eq!(tidy("x:=3*"), None);
}

#[test]
fn a_name_with_a_subscript_after_a_unit_is_no_unit() {
    assert_eq!(
        widened("v := 9.81 m/s^2*h_m|ax"),
        ["h_max", "9.81 m/s^2*h_max", "v := 9.81 m/s^2*h_max"]
    );
}

#[test]
fn a_double_click_in_text_selects_an_operand() {
    use mathgui_core::parts::operand_at_text;
    let text = "v := 9.81 m/s^2*sin(h_max)";
    let operand = |at: usize, after: bool| {
        let chars: Vec<char> = text.chars().collect();
        operand_at_text(text, at, after).map(|r| chars[r].iter().collect::<String>())
    };
    // In a number, past its point; in a unit.
    assert_eq!(operand(6, true).as_deref(), Some("9.81"));
    assert_eq!(operand(11, false).as_deref(), Some("m/s^2"));
    // On a call's name, the call; in its parentheses, the name there with its subscript.
    assert_eq!(operand(17, true).as_deref(), Some("sin(h_max)"));
    assert_eq!(operand(22, true).as_deref(), Some("h_max"));
}

#[test]
fn the_units_in_text_are_known() {
    use mathgui_core::parts::unit_chars;
    let units = |text: &str| -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        unit_chars(text)
            .into_iter()
            .map(|r| chars[r].iter().collect())
            .collect()
    };
    assert_eq!(units("v_0 := sqrt(2*9.81 m/s^2*h_max)"), ["m/s^2"]);
    assert_eq!(units("v = km/h"), ["km/h"]);
    assert_eq!(units("F := (3 + 4i) kN + m*5 kg*m/s^2"), ["kN", "kg*m/s^2"]);
    assert_eq!(units("x := 1.5e-3 m"), ["m"]);
    assert_eq!(units("230 V∠30°*s"), ["V", "°"]);
    assert_eq!(units("1.5e2∠-30.5° V/m*x"), ["° V/m"]);
    assert_eq!(units("5∠0.5 V"), ["V"]);
    assert_eq!(units("5∠0.5 rad*V"), ["rad"]);
    assert_eq!(units("Z = ∠ kΩ"), ["kΩ"]);
    // After a power of ten, but not one that belongs to something else.
    assert_eq!(units("4*10^-3 m/s + 1.5e2*10^(3) V"), ["m/s", "V"]);
    assert_eq!(units("x2*10^3 m"), Vec::<String>::new());
    assert_eq!(units("1/4*10^3 m"), Vec::<String>::new());
    // A name is no unit.
    assert_eq!(units("m := h*s"), Vec::<String>::new());
}

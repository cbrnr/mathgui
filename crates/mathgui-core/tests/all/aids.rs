//! Help while formulas are read and edited: which definition a name stands for, the partners of
//! brackets, and commands being typed.

use mathgui_core::commands::{is_typing, unfinished};
use mathgui_core::definitions::{definition, uses};
use mathgui_core::look::ResultFormat;
use mathgui_core::parts::brackets_at;
use mathgui_core::worksheet::{Content, Region, Worksheet};

/// The names looked up in `text`, each as it is in the text, in its order.
fn names(text: &str) -> Vec<&str> {
    let mut uses = uses(text);
    uses.sort_by_key(|u| u.place.start);
    uses.iter().map(|u| &text[u.place.clone()]).collect()
}

#[test]
fn only_names_defined_elsewhere_are_looked_up() {
    assert_eq!(names("y := a*h_max + sin(b) - π"), ["a", "h_max", "b"]);
    // Units are no names, and neither is what is defined.
    assert_eq!(names("m := 5 m + m"), ["m"]);
    assert_eq!(names("f(x) := a*x"), ["a"]);
    assert_eq!(names("f(a) + g.(v) ="), ["f", "a", "g", "v"]);
    // Variables of loops, sums, and integrals are their own, but what they go through isn't.
    assert_eq!(names("[k*x for x in x]"), ["k", "x"]);
    assert_eq!(names("sum(k*n for k in 1..n) + k ="), ["n", "n", "k"]);
    assert_eq!(names("integral(t^2 for t in 0..t) ="), ["t"]);
    assert_eq!(names("{a if b < 1; c otherwise}"), ["a", "b", "c"]);
    assert_eq!(names("a + "), [""; 0]);
}

fn sheet(formulas: &[&str]) -> Worksheet {
    let region = |(i, text): (usize, &&str)| Region {
        x: 72.0,
        y: 72.0 + 40.0 * i as f32,
        content: Content::Math((*text).into()),
        rounding: None,
        powers: None,
        highlight: false,
    };
    Worksheet {
        regions: formulas.iter().enumerate().map(region).collect(),
        ..Worksheet::default()
    }
}

#[test]
fn a_name_stands_for_the_last_definition_above() {
    let sheet = sheet(&["a := 1", "a := 2", "b := a", "a := a + 1", "a ="]);
    assert_eq!(definition(&sheet, 2, "a"), Some(1));
    // Its own definition isn't above it.
    assert_eq!(definition(&sheet, 3, "a"), Some(1));
    assert_eq!(definition(&sheet, 4, "a"), Some(3));
    assert_eq!(definition(&sheet, 0, "a"), None);
    assert_eq!(definition(&sheet, 1, "b"), None);
}

#[test]
fn a_definition_tells_its_value_though_it_does_not_show_it() {
    let results = sheet(&["v := 36 km/h", "f(x) := x", "w := q", "v = km/h"]).evaluate();
    let defined = results.outcomes.iter();
    let defined: Vec<_> = defined
        .map(|o| o.defined(ResultFormat::default()))
        .collect();
    assert_eq!(defined, [Some("10 m/s".into()), None, None, None]);
    assert_eq!(results.outcomes[0].shown(ResultFormat::default()), None);
}

#[test]
fn brackets_have_their_partners() {
    let text = "f((a) + [b])";
    // After the last one, and before the first.
    assert_eq!(brackets_at(text, 12), Some((11, Some(1))));
    assert_eq!(brackets_at(text, 1), Some((1, Some(11))));
    assert_eq!(brackets_at(text, 5), Some((4, Some(2))));
    assert_eq!(brackets_at(text, 8), Some((8, Some(10))));
    assert_eq!(brackets_at(text, 6), None);
    // Without one. Just typed, an opening one isn't told.
    assert_eq!(brackets_at("a + 1)", 6), Some((5, None)));
    assert_eq!(brackets_at("(a]", 3), Some((2, None)));
    assert_eq!(brackets_at("2*(", 3), None);
    assert_eq!(brackets_at("2*(", 2), Some((2, None)));
}

#[test]
fn commands_are_told_that_are_none_yet_or_never() {
    assert_eq!(
        unfinished("2*\\alph + \\alhpa*\\pi"),
        [(2..7, true), (10..16, false)]
    );
    assert_eq!(unfinished("\\"), [(0..1, true)]);
    assert!(is_typing("2*\\alph"));
    assert!(!is_typing("2*\\alph "));
    assert!(!is_typing("\\alhpa"));
    assert!(!is_typing("\\alpha"));
}

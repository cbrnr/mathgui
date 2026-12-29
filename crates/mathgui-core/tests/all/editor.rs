//! The structural editor: keystrokes against the trees they make, and what the trees mean.

use mathgui_core::ast::{Expr, Op, Statement};
use mathgui_core::editor::Editor;
use mathgui_core::parse::parse;
use mathgui_core::rows::{Caret, Node, Row, Step};
use mathgui_core::typeset::{self, ImaginaryUnit};
use proptest::prelude::*;

/// `row` written out to compare: `{num/den}`, `^{…}`, `_{…}`, `√{…}`, `(…)`, and the caret
/// as `|` where `caret` is.
fn show(row: &Row, path: &[Step], caret: Option<&Caret>) -> String {
    let here = caret.filter(|c| c.path == path);
    let mut text = String::new();
    for (index, node) in row.nodes.iter().enumerate() {
        if here.is_some_and(|c| c.offset == index) {
            text.push('|');
        }
        let child = |child: usize| {
            let mut path = path.to_vec();
            path.push(Step { node: index, child });
            show(node.child(child).unwrap_or(&Row::default()), &path, caret)
        };
        match node {
            Node::Char(c) => text.push(*c),
            Node::Frac { .. } => text.push_str(&format!("{{{}/{}}}", child(0), child(1))),
            Node::Sup(_) => text.push_str(&format!("^{{{}}}", child(0))),
            Node::Sub(_) => text.push_str(&format!("_{{{}}}", child(0))),
            Node::Sqrt(_) => text.push_str(&format!("√{{{}}}", child(0))),
            Node::Paren(_) => text.push_str(&format!("({})", child(0))),
            Node::Index(_) => text.push_str(&format!("[{}]", child(0))),
            Node::Matrix(rows) => {
                let elements: Vec<String> = (0..node.child_count()).map(child).collect();
                let rows: Vec<String> = elements
                    .chunks(rows[0].len())
                    .map(|row| row.join(", "))
                    .collect();
                text.push_str(&format!("[{}]", rows.join("; ")));
            }
            Node::Big { big, .. } => {
                let rows: Vec<String> = (0..node.child_count()).map(child).collect();
                text.push_str(&format!("{}⟨{}⟩", big.sign(), rows.join("; ")));
            }
            Node::Integral { .. } | Node::Derivative { .. } => {
                let rows: Vec<String> = (0..node.child_count()).map(child).collect();
                let sign = if rows.len() == 4 { '∫' } else { '∂' };
                text.push_str(&format!("{sign}⟨{}⟩", rows.join("; ")));
            }
            Node::Cases(cases) => {
                let cases: Vec<String> = (0..cases.len())
                    .map(|i| format!("{}?{}", child(2 * i), child(2 * i + 1)))
                    .collect();
                text.push_str(&format!("⟨{}⟩", cases.join("; ")));
            }
        }
    }
    if here.is_some_and(|c| c.offset == row.len()) {
        text.push('|');
    }
    text
}

/// The editor's tree with its caret.
fn shown(editor: &Editor) -> String {
    show(editor.root(), &[], Some(editor.caret()))
}

fn typed(keys: &str) -> Editor {
    let mut editor = Editor::default();
    editor.type_text(keys);
    editor
}

/// What the editor's formula means.
fn meaning(editor: &Editor) -> Statement {
    let text = editor.root().linear();
    parse(&text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[test]
fn characters_go_in_at_the_caret() {
    assert_eq!(shown(&typed("x+1")), "x+1|");
    let mut editor = typed("x+1");
    editor.left(false);
    editor.left(false);
    editor.type_char('2');
    assert_eq!(shown(&editor), "x2|+1");
}

#[test]
fn slash_makes_a_fraction_of_the_operand_before_the_caret() {
    assert_eq!(shown(&typed("a+b/c")), "a+{b/c|}");
    assert_eq!(shown(&typed("2x/")), "{2x/|}");
    // After a number, its unit: 5 m/s.
    assert_eq!(shown(&typed("5m/s")), "5{m/s|}");
    assert_eq!(shown(&typed("5km^2/h")), "5{km^{2}/h|}");
    assert_eq!(shown(&typed("sin(x)/2")), "{sin(x)/2|}");
    // A script goes with what it is on.
    assert_eq!(shown(&typed("x^2/3")), "{x^{2}/3|}");
    // Parentheses only grouping the numerator go; the denominator holds what is typed.
    assert_eq!(shown(&typed("(a+b)/c+d")), "{a+b/c+d|}");
    // With nothing before it, an empty fraction, the caret in its numerator.
    assert_eq!(shown(&typed("/")), "{|/}");
    assert_eq!(shown(&typed("1+/")), "1+{|/}");
}

#[test]
fn scripts_are_left_by_an_operator_typed_at_their_end() {
    assert_eq!(shown(&typed("x^2+1")), "x^{2}+1|");
    assert_eq!(shown(&typed("e^-x")), "e^{-x|}");
    assert_eq!(shown(&typed("v_max*t")), "v_{max}*t|");
    assert_eq!(shown(&typed("x_1^2")), "x_{1}^{2|}");
    assert_eq!(shown(&typed("f_1(x")), "f_{1}(x|)");
    assert_eq!(
        meaning(&typed("x^2+1")),
        Statement::Expr(Expr::binary(
            Op::Add,
            Expr::binary(Op::Pow, Expr::name("x"), Expr::Number(2.0)),
            Expr::Number(1.0)
        ))
    );
}

#[test]
fn a_unit_typed_after_a_power_of_ten_is_the_whole_numbers() {
    let mut editor = typed("4*10^-3");
    editor.right(false);
    editor.type_text("m");
    assert_eq!(shown(&editor), "4*10^{-3}m|");
    assert_eq!(Ok(meaning(&editor)), parse("4*10^-3 m"));
    // A division takes the unit alone, as after any number.
    editor.type_text("/s");
    assert_eq!(Ok(meaning(&editor)), parse("4*10^-3 m/s"));
}

#[test]
fn an_at_sign_is_the_angle_sign() {
    assert_eq!(shown(&typed("5@30°")), "5∠30°|");
    assert_eq!(shown(&typed("5\\angle30°")), "5∠30°|");
    assert_eq!(shown(&typed("x^2@30°")), "x^{2}∠30°|");
    // A fraction takes the whole number, but only the unit after one.
    assert_eq!(shown(&typed("a+10@-30°/2@10°")), "a+{10∠-30°/2∠10°|}");
    assert_eq!(shown(&typed("5@30°V/m")), "5∠30°{V/m|}");
    assert_eq!(shown(&typed("Z=@kΩ")), "Z=∠kΩ|");
}

#[test]
fn a_colon_is_the_define_sign() {
    let editor = typed("f(x):x^2");
    assert_eq!(shown(&editor), "f(x)≔x^{2|}");
    assert_eq!(
        meaning(&editor),
        Statement::Define {
            name: "f".into(),
            params: vec!["x".into()],
            body: Expr::binary(Op::Pow, Expr::name("x"), Expr::Number(2.0)),
            shown: None,
        }
    );
    assert_eq!(meaning(&typed("x:3")), parse("x := 3").expect("parses"));
    // `=` after a definition's value shows it.
    assert_eq!(
        meaning(&typed("x:3+4=")),
        parse("x := 3 + 4 =").expect("parses")
    );
}

#[test]
fn the_root_sign_is_a_root_and_parentheses_close_with_their_key() {
    assert_eq!(shown(&typed("√x+1")), "√{x+1|}");
    assert_eq!(shown(&typed("2*(a+b)-c")), "2*(a+b)-c|");
    assert_eq!(shown(&typed("sqrt(2)/3")), "{√{2}/3|}");
    assert_eq!(shown(&typed("asqrt(")), "asqrt(|)");
    // `)` outside parentheses does nothing.
    assert_eq!(shown(&typed("a)")), "a|");
}

#[test]
fn a_backslash_command_becomes_what_it_stands_for_when_it_ends() {
    // Typed as written until a character that is no letter.
    assert_eq!(shown(&typed("\\alph")), "\\alph|");
    assert_eq!(shown(&typed("\\alpha+1")), "α+1|");
    assert_eq!(shown(&typed("2*\\pi*r")), "2*π*r|");
    // A Space ending it does nothing else.
    assert_eq!(shown(&typed("\\Delta x")), "Δx|");
    // In a superscript and a subscript.
    assert_eq!(
        meaning(&typed("e^\\alpha+1")),
        parse("e^α + 1").expect("parses")
    );
    assert_eq!(
        meaning(&typed("v_\\theta:=2")),
        parse("v_θ := 2").expect("parses")
    );
    // Text mode's syntax means the same: typed with its spaces, a command ends at them.
    for text in ["\\alpha_1 := sqrt(2)", "\\omega*t =", "2*\\pi ="] {
        assert_eq!(
            meaning(&typed(text)),
            parse(text).expect("parses"),
            "{text}"
        );
    }
    // A command is only a character: `\sqrt` is not known, so it stays as typed, which
    // doesn't parse.
    let editor = typed("\\sqrt+1");
    assert_eq!(shown(&editor), "\\sqrt+1|");
    assert!(parse(&editor.root().linear()).is_err());
}

#[test]
fn backspace_takes_back_a_structure_just_made() {
    let mut editor = typed("x/");
    editor.backspace();
    assert_eq!(shown(&editor), "x|");
    let mut editor = typed("x^");
    editor.backspace();
    assert_eq!(shown(&editor), "x|");
    // At the start of a root that holds something, the root goes and its row stays.
    let mut editor = typed("√ab");
    editor.home();
    editor.backspace();
    assert_eq!(shown(&editor), "|ab");
    // A fraction with both parts kept: the caret goes to the numerator's end.
    let mut editor = typed("a/b");
    editor.left(false);
    editor.backspace();
    assert_eq!(shown(&editor), "{a|/b}");
}

#[test]
fn backspace_and_delete_remove_characters_and_empty_structures() {
    let mut editor = typed("ab");
    editor.backspace();
    assert_eq!(shown(&editor), "a|");
    let mut editor = typed("x^2+1");
    editor.home();
    editor.delete();
    assert_eq!(shown(&editor), "|^{2}+1");
    // Before an empty structure, it goes; before a full one, the caret goes in.
    let mut editor = typed("a^");
    editor.left(false);
    assert_eq!(shown(&editor), "a|^{}");
    editor.delete();
    assert_eq!(shown(&editor), "a|");
    let mut editor = typed("a^2");
    editor.left(false);
    editor.left(false);
    editor.delete();
    assert_eq!(shown(&editor), "a^{|2}");
}

#[test]
fn widening_selects_up_the_tree() {
    let mut editor = typed("a+b*c");
    editor.widen();
    assert_eq!(editor.selected(), Some(Row::chars("c")));
    editor.widen();
    assert_eq!(editor.selected(), Some(Row::chars("b*c")));
    editor.widen();
    assert_eq!(editor.selected(), Some(Row::chars("a+b*c")));
    // A fraction of the selection.
    editor.fraction();
    assert_eq!(shown(&editor), "{a+b*c/|}");

    let mut editor = typed("1+a/b");
    editor.widen();
    editor.widen();
    // The denominator, then the fraction in the row around it.
    assert_eq!(shown(&editor), "1+{a/b}|");
    assert_eq!(
        editor.selected().map(|r| r.linear()),
        Some("((a)/(b))".into())
    );
    // Raised: a fraction is one operand.
    editor.type_char('^');
    editor.type_char('2');
    assert_eq!(shown(&editor), "1+{a/b}^{2|}");
}

/// What each widening selects in `editor`, as text mode's syntax, until it selects no more.
fn widened(mut editor: Editor) -> Vec<String> {
    let mut selected = Vec::new();
    for _ in 0..12 {
        editor.widen();
        let Some(row) = editor.selected() else { break };
        let text = row.linear();
        if selected.last() == Some(&text) {
            break;
        }
        selected.push(text);
    }
    selected
}

#[test]
fn widening_follows_the_operators_precedence() {
    // The term, the sum, the definition.
    assert_eq!(
        widened(typed("z:3*x+5*y")),
        ["y", "5*y", "3*x+5*y", "z:=3*x+5*y"]
    );
    // From the middle of the formula, the caret after `x`.
    let mut editor = typed("z:3*x+5*y");
    for _ in 0..4 {
        editor.left(false);
    }
    assert_eq!(widened(editor), ["x", "3*x", "3*x+5*y", "z:=3*x+5*y"]);
    // A negation binds more than a product; an evaluation's left side is a part.
    let mut editor = typed("a*-b+c=");
    editor.left(false);
    assert_eq!(widened(editor.clone()), ["c", "a*-b+c", "a*-b+c="]);
    editor.left(false);
    editor.left(false);
    assert_eq!(widened(editor), ["b", "-b", "a*-b", "a*-b+c", "a*-b+c="]);
    // A number with its unit is a part, the unit one of its own.
    assert_eq!(widened(typed("2*5m")), ["m", "5m", "2*5m"]);
    // An argument, the arguments, the call, then the product it is part of.
    let mut editor = typed("2*f(a,b+c");
    assert_eq!(
        widened(editor.clone()),
        ["c", "b+c", "a,b+c", "f(a,b+c)", "2*f(a,b+c)"]
    );
    // After an operator, nothing.
    editor.type_char('+');
    editor.widen();
    assert_eq!(editor.selected(), None);
    // A fraction's denominator, the fraction, then what it is part of.
    assert_eq!(
        widened(typed("1+a/b*c")),
        ["c", "b*c", "((a)/(b*c))", "1+((a)/(b*c))"]
    );
}

#[test]
fn narrowing_goes_back_through_what_widening_selected() {
    let mut editor = typed("1+a/b*c");
    let start = editor.clone();
    let selected = widened(editor.clone());
    // Once more than there are levels: at the top it changes nothing.
    for _ in 0..=selected.len() {
        editor.widen();
    }
    for level in selected.iter().rev().skip(1) {
        editor.narrow();
        assert_eq!(editor.selected().map(|r| r.linear()).as_ref(), Some(level));
    }
    editor.narrow();
    assert_eq!(editor.selected(), None);
    assert_eq!(editor.caret(), start.caret());
    editor.narrow();
    assert_eq!(editor.caret(), start.caret());
    // A selection made otherwise has nothing to go back to.
    editor.widen();
    editor.widen();
    editor.left(true);
    let selected = editor.selected();
    editor.narrow();
    assert_eq!(editor.selected(), selected);
}

#[test]
fn typing_replaces_a_widened_selection_and_structures_take_it_in() {
    let widened = |keys: &str| {
        let mut editor = typed("a+b");
        editor.widen();
        editor.widen();
        editor.type_text(keys);
        shown(&editor)
    };
    assert_eq!(widened("c"), "c|");
    assert_eq!(widened("*"), "*|");
    assert_eq!(widened(" "), "|");
    assert_eq!(widened("/2"), "{a+b/2|}");
    assert_eq!(widened("√"), "√{a+b|}");
    assert_eq!(widened("^2"), "(a+b)^{2|}");
}

#[test]
fn space_sets_an_operand_apart_until_an_operator_follows() {
    assert_eq!(shown(&typed("5 ")), "5 |");
    assert_eq!(shown(&typed("5 m")), "5 m|");
    assert_eq!(shown(&typed("5 * m")), "5*m|");
    // Once, and only after an operand.
    assert_eq!(shown(&typed("5  m")), "5 m|");
    assert_eq!(shown(&typed("  a + ")), "a+|");
    // It leaves a script, but not a fraction.
    assert_eq!(shown(&typed("x^2 + 1")), "x^{2}+1|");
    assert_eq!(shown(&typed("a/b + 1")), "{a/b+1|}");
    // Widening finds the operand before it.
    assert_eq!(widened(typed("a+b "))[..2], ["b", "a+b"]);
    // Before the end of parentheses it goes too.
    assert_eq!(shown(&typed("(a )")), "(a)|");
}

/// The caret after the `n`th place moving right from the start of `editor`'s formula.
fn place(editor: &Editor, n: usize) -> Caret {
    editor.root().carets()[n].clone()
}

#[test]
fn a_drag_selects_in_the_row_around_both_ends() {
    // In one row: from the press to the pointer, either way.
    let mut editor = typed("a+b*c");
    editor.set_caret(place(&editor, 2));
    editor.select_to(place(&editor, 5));
    assert_eq!(editor.selected(), Some(Row::chars("b*c")));
    editor.select_to(place(&editor, 0));
    assert_eq!(editor.selected(), Some(Row::chars("a+")));
    assert_eq!(shown(&editor), "|a+b*c");
    // From a denominator out into its row: the whole fraction, then back into the
    // denominator, a part of it again.
    let mut editor = typed("1+a/bc");
    let den = Caret {
        path: vec![Step { node: 2, child: 1 }],
        offset: 1,
    };
    editor.set_caret(den.clone());
    editor.select_to(Caret::start());
    assert_eq!(
        editor.selected().map(|r| r.linear()),
        Some("1+((a)/(bc))".into())
    );
    editor.select_to(Caret {
        offset: 2,
        ..den.clone()
    });
    assert_eq!(editor.selected(), Some(Row::chars("c")));
    // Back where it began: no selection.
    editor.select_to(den);
    assert_eq!(editor.selected(), None);
}

#[test]
fn text_typed_with_its_spaces_means_what_text_mode_reads() {
    for text in [
        "x := 3",
        "f(x) := x^2 + 1",
        "a/(b + c) =",
        "2 m",
        "v_max := 2*a*t",
        "1/0 =",
        "x^2 + 2*x + 1 =",
        "9.81 m/s^2 =",
        "v := 100 km/h",
        "v = km/h",
        "v_0 := sqrt(2*9.81*h)/(1 + r)",
    ] {
        assert_eq!(
            meaning(&typed(text)),
            parse(text).expect("parses"),
            "{text}"
        );
    }
}

#[test]
fn an_equals_sign_goes_at_the_end() {
    // From wherever the caret is.
    let mut editor = typed("a/b");
    editor.type_char('=');
    assert_eq!(shown(&editor), "{a/b}=|");
    editor.type_char('=');
    assert_eq!(shown(&editor), "{a/b}=|");
}

#[test]
fn typing_replaces_the_selection() {
    let mut editor = typed("a+bc");
    editor.left(true);
    editor.left(true);
    assert_eq!(editor.selected(), Some(Row::chars("bc")));
    editor.type_char('d');
    assert_eq!(shown(&editor), "a+d|");
    // Parentheses around the selection.
    let mut editor = typed("a+b");
    editor.select_all();
    editor.type_char('(');
    assert_eq!(shown(&editor), "(a+b|)");
    // A selection of more than one operand is raised in parentheses.
    let mut editor = typed("a+b");
    editor.select_all();
    editor.type_char('^');
    assert_eq!(shown(&editor), "(a+b)^{|}");
}

#[test]
fn home_and_end_go_to_the_row_then_the_formula() {
    let mut editor = typed("1+a/bc");
    editor.left(false);
    editor.home();
    assert_eq!(shown(&editor), "1+{a/|bc}");
    editor.home();
    assert_eq!(shown(&editor), "|1+{a/bc}");
    editor.end();
    assert_eq!(shown(&editor), "1+{a/bc}|");
}

#[test]
fn an_empty_place_is_written_as_a_placeholder_and_does_not_parse() {
    let editor = typed("x/");
    assert_eq!(editor.root().linear(), "((x)/(■))");
    let error = parse(&editor.root().linear()).expect_err("a placeholder");
    assert_eq!(error.message, "a placeholder is empty");
}

#[test]
fn a_subscript_is_part_of_its_name() {
    assert_eq!(meaning(&typed("v_0=")), parse("v_0 =").expect("parses"));
    // A letter after it, typed after leaving it, is another name, not part of this one.
    let mut editor = typed("x_1");
    editor.right(false);
    editor.type_char('y');
    assert_eq!(editor.root().linear(), "x_1 y");
}

/// A key: typed characters, and the editor's other keys.
#[derive(Clone, Debug)]
enum Key {
    Char(char),
    Left(bool),
    Right(bool),
    Home,
    End,
    Backspace,
    Delete,
    SelectAll,
    Widen,
    Narrow,
}

fn keys() -> impl Strategy<Value = Vec<Key>> {
    let key = prop_oneof![
        4 => prop::sample::select(vec!['∑', '∈', 'n', 's', 't', 'e', 'a', '1', '[', ']', ',', '.', '⊤', '+', '*', '/', '^', '_', '√', '\\', 'p', 'i', '(', ')', ':', '=', ' ', '-', '{', '}', ';', '<', 'f', 'o', 'r'])
            .prop_map(Key::Char),
        1 => any::<bool>().prop_map(Key::Left),
        1 => any::<bool>().prop_map(Key::Right),
        1 => Just(Key::Home),
        1 => Just(Key::End),
        1 => Just(Key::Backspace),
        1 => Just(Key::Delete),
        1 => Just(Key::SelectAll),
        1 => Just(Key::Widen),
        1 => Just(Key::Narrow),
    ];
    prop::collection::vec(key, 0..40)
}

proptest! {
    /// Whatever is typed, the caret stays in the tree.
    #[test]
    fn the_caret_stays_in_the_tree(keys in keys()) {
        let mut editor = Editor::default();
        for key in keys {
            match key {
                Key::Char(c) => editor.type_char(c),
                Key::Left(extend) => editor.left(extend),
                Key::Right(extend) => editor.right(extend),
                Key::Home => editor.home(),
                Key::End => editor.end(),
                Key::Backspace => editor.backspace(),
                Key::Delete => editor.delete(),
                Key::SelectAll => editor.select_all(),
                Key::Widen => editor.widen(),
                Key::Narrow => editor.narrow(),
            }
            let caret = editor.caret();
            let row = editor.root().row_at(&caret.path);
            prop_assert!(row.is_some_and(|r| caret.offset <= r.len()), "{:?}", caret);
            prop_assert!(editor.root().carets().contains(caret));
        }
    }
}

#[test]
fn widening_from_a_units_denominator_goes_up_through_the_quantity() {
    // As a formula of the worksheet is edited again: typeset from its text.
    let root = typeset::formula("v_0 := sqrt(2*9.81 m/s^2*h_max)", ImaginaryUnit::I);
    let mut editor = Editor::new(root.clone());
    // The caret at the end of the unit's denominator, after `s²`.
    let den = root
        .carets()
        .into_iter()
        .filter(|c| c.path.last().is_some_and(|s| s.child == 1))
        .max_by_key(|c| c.offset)
        .expect("a denominator");
    editor.set_caret(den);
    assert_eq!(
        widened(editor),
        [
            "s^(2)",
            "((m)/(s^(2)))",
            "9.81((m)/(s^(2)))",
            "2*9.81((m)/(s^(2)))*h_max",
            "sqrt(2*9.81((m)/(s^(2)))*h_max)",
            "v_0:=sqrt(2*9.81((m)/(s^(2)))*h_max)",
        ]
    );
}

#[test]
fn a_double_click_selects_the_operand_on_the_pointers_side() {
    // `5m`: the caret between them, the number left of it and its unit right.
    let mut editor = typed("2*5m+1");
    let between = Caret {
        path: Vec::new(),
        offset: 3,
    };
    editor.select_operand(between.clone(), false);
    assert_eq!(editor.selected(), Some(Row::chars("5")));
    editor.select_operand(between, true);
    assert_eq!(editor.selected(), Some(Row::chars("m")));
    // Typing replaces it; widening goes on from it.
    let mut replaced = editor.clone();
    replaced.type_char('s');
    assert_eq!(shown(&replaced), "2*5s|+1");
    editor.widen();
    assert_eq!(editor.selected(), Some(Row::chars("5m")));
    // Next to an operator, the operand on the other side.
    let mut editor = typed("2*5m+1");
    editor.select_operand(
        Caret {
            path: Vec::new(),
            offset: 1,
        },
        true,
    );
    assert_eq!(editor.selected(), Some(Row::chars("2")));
    // Between two operators: none, only the caret there.
    let mut editor = typed("a*-b");
    let caret = Caret {
        path: Vec::new(),
        offset: 2,
    };
    editor.select_operand(caret.clone(), true);
    assert_eq!(editor.selected(), None);
    assert_eq!(editor.caret(), &caret);
}

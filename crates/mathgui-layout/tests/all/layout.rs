//! Formulas laid out: where their parts go, and where the caret can be.

use mathgui_core::ast::Big;
use mathgui_core::look::DecimalMark;
use mathgui_core::rows::{Caret, CaseRows, Node, Row, Step};
use mathgui_core::typeset::{self, ImaginaryUnit};
use mathgui_layout::{Item, MathFont, layout, layout_as, layout_with_insets};
use proptest::prelude::*;

const SIZE: f32 = 20.0;

/// `x^2/(1+y)=`: a fraction with a superscript in its numerator.
fn sample() -> Row {
    Row::new(vec![
        Node::Frac {
            num: Row::new(vec![Node::Char('x'), Node::Sup(Row::chars("2"))]),
            den: Row::chars("1+y"),
        },
        Node::Char('='),
    ])
}

fn glyphs(items: &[Item]) -> Vec<(char, f32, f32, f32)> {
    items
        .iter()
        .filter_map(|item| match *item {
            Item::Glyph {
                c,
                x,
                baseline,
                size,
                ..
            } => Some((c, x, baseline, size)),
            _ => None,
        })
        .collect()
}

fn glyph(items: &[Item], c: char) -> (f32, f32, f32) {
    let (_, x, baseline, size) = glyphs(items)
        .into_iter()
        .find(|g| g.0 == c)
        .unwrap_or_else(|| panic!("no glyph {c}"));
    (x, baseline, size)
}

#[test]
fn a_fraction_puts_its_numerator_above_the_bar_and_its_denominator_below() {
    let font = MathFont::stix();
    let formula = layout(&font, &sample(), SIZE);
    let bar = formula
        .items
        .iter()
        .find_map(|item| match item {
            Item::Rule(rect) => Some(*rect),
            _ => None,
        })
        .expect("a fraction bar");
    let (_, x_baseline, x_size) = glyph(&formula.items, '\u{1D465}');
    let (_, one_baseline, _) = glyph(&formula.items, '1');
    assert!(x_baseline < bar.top, "numerator above the bar");
    assert!(one_baseline > bar.bottom, "denominator below it");
    // The bar on the math axis, above the baseline.
    assert!(bar.bottom < 0.0);
    // Numerator and denominator at full size.
    assert_eq!(x_size, SIZE);
    // The equals sign after the fraction, on the baseline.
    let (eq_x, eq_baseline, _) = glyph(&formula.items, '=');
    assert_eq!(eq_baseline, 0.0);
    assert!(eq_x > bar.right);
    assert!(formula.ascent > -x_baseline && formula.descent > one_baseline);
}

#[test]
fn a_superscript_is_smaller_and_raised() {
    let font = MathFont::stix();
    let formula = layout(&font, &sample(), SIZE);
    let (x_x, x_baseline, _) = glyph(&formula.items, '\u{1D465}');
    let (two_x, two_baseline, two_size) = glyph(&formula.items, '2');
    assert!(two_size < SIZE);
    assert!(two_baseline < x_baseline);
    assert!(two_x > x_x);
}

#[test]
fn an_empty_row_is_a_placeholder() {
    let font = MathFont::stix();
    let row = Row::new(vec![Node::Frac {
        num: Row::chars("a"),
        den: Row::default(),
    }]);
    let formula = layout(&font, &row, SIZE);
    let placeholder = formula
        .items
        .iter()
        .find_map(|item| match item {
            Item::Placeholder(rect) => Some(*rect),
            _ => None,
        })
        .expect("a placeholder");
    assert!(placeholder.top > 0.0, "in the denominator");
}

#[test]
fn clicking_a_glyph_puts_the_caret_beside_it() {
    let font = MathFont::stix();
    let formula = layout(&font, &sample(), SIZE);
    let (x, baseline, _) = glyph(&formula.items, '\u{1D466}');
    // Just right of y's start, half way up: the place before it in the denominator.
    let caret = formula.caret_at(x + 1.0, baseline - 4.0);
    let denominator = vec![Step { node: 0, child: 1 }];
    assert_eq!(
        caret,
        Some(Caret {
            path: denominator,
            offset: 2
        })
    );
    // Far right of everything: the end of the formula.
    assert_eq!(
        formula.caret_at(formula.width + 50.0, 0.0),
        Some(Caret::end(&sample()))
    );
}

#[test]
fn tall_contents_get_drawn_parentheses() {
    let font = MathFont::stix();
    let small = layout(&font, &Row::new(vec![Node::Paren(Row::chars("a"))]), SIZE);
    assert_eq!(glyphs(&small.items).len(), 3);
    let tall = Row::new(vec![Node::Paren(sample())]);
    let tall = layout(&font, &tall, SIZE);
    let arcs = tall
        .items
        .iter()
        .filter(|item| matches!(item, Item::Path { .. }))
        .count();
    assert_eq!(arcs, 2);
}

/// `x_1^2`: the superscript goes above the subscript, the subscript below the baseline.
#[test]
fn a_superscript_after_a_subscript_goes_above_it() {
    let font = MathFont::stix();
    let row = Row::new(vec![
        Node::Char('x'),
        Node::Sub(Row::chars("1")),
        Node::Sup(Row::chars("2")),
    ]);
    let formula = layout(&font, &row, SIZE);
    let (one_x, one_baseline, one_size) = glyph(&formula.items, '1');
    let (two_x, two_baseline, _) = glyph(&formula.items, '2');
    assert!(one_size < SIZE);
    assert!(one_baseline > 0.0, "subscript lowered");
    assert!(two_baseline < 0.0, "superscript raised");
    assert_eq!(one_x, two_x);
}

#[test]
fn a_single_letter_is_italic_and_a_longer_name_upright() {
    let font = MathFont::stix();
    let formula = layout(&font, &Row::chars("sin+x+2y"), SIZE);
    let shown: String = glyphs(&formula.items).iter().map(|g| g.0).collect();
    assert_eq!(shown, "sin+\u{1D465}+2\u{1D466}");
}

#[test]
fn a_unit_after_its_number_is_upright_and_a_thin_space_after_it() {
    let font = MathFont::stix();
    // 5 m/s² + m: the unit upright, the variable m in italic.
    let row = Row::new(vec![
        Node::Char('5'),
        Node::Frac {
            num: Row::chars("m"),
            den: Row::new(vec![Node::Char('s'), Node::Sup(Row::chars("2"))]),
        },
        Node::Char('+'),
        Node::Char('m'),
    ]);
    let formula = layout(&font, &row, SIZE);
    let shown: String = glyphs(&formula.items).iter().map(|g| g.0).collect();
    assert_eq!(shown, "5ms2+\u{1D45A}");
    let x = |text: &str, c: char| glyph(&layout(&font, &Row::chars(text), SIZE).items, c).0;
    let thin = 3.0 / 18.0 * SIZE;
    assert!((x("5m", 'm') - x("5k", '\u{1D458}') - thin).abs() < 0.01);
    // A degree sign alone follows its number closely.
    assert!((x("5m", 'm') - x("5°", '°') - thin).abs() < 0.01);
}

#[test]
fn a_units_items_are_known_its_fraction_bar_among_them() {
    let font = MathFont::stix();
    // 5 m/s² + m: the unit's glyphs and bar, not the number or the variable.
    let row = Row::new(vec![
        Node::Char('5'),
        Node::Frac {
            num: Row::chars("m"),
            den: Row::new(vec![Node::Char('s'), Node::Sup(Row::chars("2"))]),
        },
        Node::Char('+'),
        Node::Char('m'),
    ]);
    let formula = layout(&font, &row, SIZE);
    let in_unit: Vec<(String, bool)> = formula
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let what = match item {
                Item::Glyph { c, .. } => c.to_string(),
                Item::Rule(_) => "bar".into(),
                _ => "other".into(),
            };
            (what, formula.in_unit(i))
        })
        .collect();
    let unit: Vec<&str> = in_unit
        .iter()
        .filter(|(_, u)| *u)
        .map(|(w, _)| w.as_str())
        .collect();
    let mut unit = unit;
    unit.sort();
    assert_eq!(unit, ["2", "bar", "m", "s"]);
    assert_eq!(in_unit.iter().filter(|(_, u)| !*u).count(), 3);
}

#[test]
fn an_inset_goes_between_a_node_and_what_follows() {
    let font = MathFont::stix();
    // v = km/h, with 50 set after the `=`.
    let row = Row::new(vec![
        Node::Char('v'),
        Node::Char('='),
        Node::Frac {
            num: Row::chars("km"),
            den: Row::chars("h"),
        },
    ]);
    let plain = layout(&font, &row, SIZE);
    let number = layout(&font, &Row::chars("50"), SIZE);
    let inset = layout_with_insets(
        &font,
        &row,
        SIZE,
        DecimalMark::Point,
        &[(1, number.clone())],
    );
    let shift = number.width + 3.0 / 18.0 * SIZE;
    assert!((inset.width - plain.width - shift).abs() < 0.01);
    // The inset's glyphs after the `=`, before the unit.
    let shown: Vec<char> = glyphs(&inset.items).iter().map(|g| g.0).collect();
    let inset_glyphs: Vec<char> = inset.insets[0]
        .clone()
        .map(|i| match inset.items[i] {
            Item::Glyph { c, .. } => c,
            _ => ' ',
        })
        .collect();
    assert_eq!(inset_glyphs, ['5', '0']);
    let (equals, _, _) = glyph(&inset.items, '=');
    let (five, _, _) = glyph(&inset.items, '5');
    let (k, _, _) = glyph(&inset.items, 'k');
    assert!(equals < five && five < k, "{shown:?}");
    // The caret's places after the `=` moved past it, those before stayed.
    for (before, after) in plain.carets.iter().zip(&inset.carets) {
        assert_eq!(before.caret, after.caret);
        let moved = after.x - before.x;
        let expected = if before.caret.path.is_empty() && before.caret.offset <= 1 {
            0.0
        } else {
            shift
        };
        assert!((moved - expected).abs() < 0.01, "{:?}", before.caret);
    }
}

#[test]
fn a_sign_before_its_operand_has_no_space_around_it() {
    let font = MathFont::stix();
    let gap = |text: &str| {
        let formula = layout(&font, &Row::chars(text), SIZE);
        let (minus, _, _) = glyph(&formula.items, '\u{2212}');
        let (one, _, _) = glyph(&formula.items, '1');
        one - minus
    };
    // The same distance from the minus sign to the 1 at the start as after `(`, more
    // after an operand.
    assert_eq!(gap("-1"), gap("(-1"));
    assert!(gap("a-1") > gap("-1"));
}

fn tree() -> impl Strategy<Value = Row> {
    let leaf = prop::collection::vec(
        prop::sample::select(vec!['a', '1', '+', '=', '-']).prop_map(Node::Char),
        0..3,
    )
    .prop_map(Row::new);
    leaf.prop_recursive(4, 40, 4, |inner| {
        prop::collection::vec(
            prop_oneof![
                prop::sample::select(vec!['a', '1', '+', '=', '-']).prop_map(Node::Char),
                (inner.clone(), inner.clone()).prop_map(|(num, den)| Node::Frac { num, den }),
                inner.clone().prop_map(Node::Sup),
                inner.clone().prop_map(Node::Sub),
                inner.clone().prop_map(Node::Sqrt),
                inner.clone().prop_map(Node::Paren),
                inner.clone().prop_map(Node::Index),
                (
                    inner.clone(),
                    prop::option::of(inner.clone()),
                    inner.clone()
                )
                    .prop_map(|(below, above, of)| Node::Big {
                        big: Big::Sum,
                        below,
                        above,
                        of
                    }),
                prop::collection::vec(inner.clone(), 4).prop_map(|rows| {
                    let [from, to, of, by] = <[Row; 4]>::try_from(rows).unwrap_or_default();
                    Node::Integral { from, to, of, by }
                }),
                (inner.clone(), inner.clone()).prop_map(|(by, of)| Node::Derivative { by, of }),
                (1..3usize, prop::collection::vec(inner.clone(), 4)).prop_map(
                    |(columns, elements)| {
                        Node::Matrix(elements.chunks(columns).map(<[_]>::to_vec).collect())
                    }
                ),
                prop::collection::vec((inner.clone(), inner), 1..3).prop_map(|cases| {
                    Node::Cases(
                        cases
                            .into_iter()
                            .map(|(value, condition)| CaseRows { value, condition })
                            .collect(),
                    )
                }),
            ],
            0..4,
        )
        .prop_map(Row::new)
    })
}

proptest! {
    /// Every place of the caret has a stop, inside the formula's box.
    #[test]
    fn every_caret_place_has_a_stop(row in tree()) {
        let font = MathFont::stix();
        let formula = layout(&font, &row, SIZE);
        let places = row.carets();
        prop_assert_eq!(formula.carets.len(), places.len());
        for caret in &places {
            let Some(stop) = formula.stop(caret) else {
                return Err(TestCaseError::fail(format!("no stop for {caret:?}")));
            };
            prop_assert!(stop.x >= 0.0 && stop.x <= formula.width + 1e-3);
            prop_assert!(-stop.top <= formula.ascent + 1e-3);
            prop_assert!(stop.bottom <= formula.descent + 1e-3);
        }
    }

    /// Glyphs and rules stay inside the formula's box.
    #[test]
    fn items_stay_inside(row in tree()) {
        let font = MathFont::stix();
        let formula = layout(&font, &row, SIZE);
        for item in &formula.items {
            if let Item::Rule(rect) | Item::Placeholder(rect) = item {
                prop_assert!(rect.left >= -1e-3 && rect.right <= formula.width + 1e-3);
                prop_assert!(-rect.top <= formula.ascent + 1e-3);
                prop_assert!(rect.bottom <= formula.descent + 1e-3);
            }
        }
    }
}

fn at(path: &[(usize, usize)], offset: usize) -> Caret {
    Caret {
        path: path
            .iter()
            .map(|&(node, child)| Step { node, child })
            .collect(),
        offset,
    }
}

#[test]
fn up_and_down_move_between_numerator_and_denominator() {
    let font = MathFont::stix();
    let row = sample();
    let formula = layout(&font, &row, SIZE);
    // From the end of the denominator `1+y` up to the end of the numerator `x²`, the
    // nearest place across.
    let up = formula.vertical(&row, &at(&[(0, 1)], 3), true);
    assert_eq!(up, Some(at(&[(0, 0)], 2)));
    // From the start of the numerator, narrower and centered, down to after the `1`.
    let down = formula.vertical(&row, &at(&[(0, 0)], 0), false);
    assert_eq!(down, Some(at(&[(0, 1)], 1)));
    // Out of the superscript, down, after it; up from the numerator, nowhere.
    let out = formula.vertical(&row, &at(&[(0, 0), (1, 0)], 1), false);
    assert_eq!(out, Some(at(&[(0, 0)], 2)));
    assert_eq!(formula.vertical(&row, &at(&[(0, 0)], 1), true), None);
    assert_eq!(formula.vertical(&row, &at(&[], 1), true), None);
}

#[test]
fn each_row_has_a_box_around_what_it_holds() {
    let font = MathFont::stix();
    let formula = layout(&font, &sample(), SIZE);
    let whole = formula.row_box(&[]).expect("the formula's row");
    let num = formula
        .row_box(&[Step { node: 0, child: 0 }])
        .expect("numerator");
    let den = formula
        .row_box(&[Step { node: 0, child: 1 }])
        .expect("denominator");
    assert_eq!(whole.left, 0.0);
    assert_eq!(whole.right, formula.width);
    assert_eq!(
        (whole.top, whole.bottom),
        (-formula.ascent, formula.descent)
    );
    assert!(num.bottom <= den.top, "{num:?} above {den:?}");
    for part in [num, den] {
        assert!(whole.left <= part.left && part.right <= whole.right);
        assert!(whole.top <= part.top && part.bottom <= whole.bottom);
    }
}

#[test]
fn a_number_in_polar_form_is_set_tight_and_its_unit_apart() {
    let font = MathFont::stix();
    assert!(font.glyph('∠').is_some(), "the font has the angle sign");
    // Nothing around the angle's sign, unlike a difference's.
    let width = |text: &str| layout(&font, &Row::chars(text), SIZE).width;
    let advance = |c: char| {
        font.glyph(c)
            .map_or(0.0, |g| g.advance * SIZE / font.units_per_em())
    };
    let sum: f32 = "5∠\u{2212}3".chars().map(advance).sum();
    assert!((width("5∠-3") - sum).abs() < 0.01);
    // The unit of the whole is a thin space after the degree sign.
    let apart = width("5∠3°V") - width("5∠3°") - advance('V');
    assert!((apart - 3.0 / 18.0 * SIZE).abs() < 0.01, "{apart}");
}

#[test]
fn a_result_in_polar_form_goes_around_the_angle_sign() {
    let font = MathFont::stix();
    let insets =
        [(1, "5"), (2, "30°")].map(|(at, text)| (at, layout(&font, &Row::chars(text), SIZE)));
    let formula = layout_with_insets(
        &font,
        &Row::chars("Z=∠Ω"),
        SIZE,
        DecimalMark::Point,
        &insets,
    );
    let mut shown = glyphs(&formula.items);
    shown.sort_by(|a, b| a.1.total_cmp(&b.1));
    let shown: String = shown.iter().skip(1).map(|g| g.0).collect();
    assert_eq!(shown, "=5∠30°Ω");
}

#[test]
fn cases_go_one_below_the_other_with_their_conditions_in_a_column() {
    let font = MathFont::stix();
    let root = typeset::formula("{x + 1 if x < 0; 2 otherwise}", ImaginaryUnit::I);
    let formula = layout(&font, &root, SIZE);
    let at = |child: usize| {
        formula
            .row_box(&[Step { node: 0, child }])
            .expect("the row")
    };
    // Values begin at one place, the second case below the first.
    assert_eq!(at(0).left, at(2).left);
    assert!(at(2).top >= at(0).bottom);
    // The condition after its `if`, `otherwise` where the `if` would be.
    assert!(at(3).left < at(1).left);
    assert!(at(3).left > at(0).right);
    // Down and up go between the cases, value to value and condition to condition.
    let caret = |child: usize| Caret {
        path: vec![Step { node: 0, child }],
        offset: 0,
    };
    let goes = |child: usize, up: bool| {
        let caret = formula.vertical(&root, &caret(child), up)?;
        caret.path.last().map(|step| step.child)
    };
    assert_eq!(goes(0, false), Some(2));
    assert_eq!(goes(1, false), Some(3));
    assert_eq!(goes(2, false), None);
    assert_eq!(goes(3, true), Some(1));
}

#[test]
fn a_matrix_has_its_elements_in_rows_and_columns() {
    let font = MathFont::stix();
    let root = typeset::formula("[1, 200; 30, a/b]", ImaginaryUnit::I);
    let formula = layout(&font, &root, SIZE);
    let at = |child: usize| {
        formula
            .row_box(&[Step { node: 0, child }])
            .expect("the element")
    };
    let middle = |child: usize| (at(child).left + at(child).right) / 2.0;
    // Columns share their middle, rows are below one another.
    assert!((middle(0) - middle(2)).abs() < 1e-3);
    assert!((middle(1) - middle(3)).abs() < 1e-3);
    assert!(at(1).left > at(2).right);
    assert!(at(2).top >= at(0).bottom && at(3).top >= at(1).bottom);
    let caret = |child: usize| Caret {
        path: vec![Step { node: 0, child }],
        offset: 0,
    };
    let goes = |child: usize, up: bool| {
        let caret = formula.vertical(&root, &caret(child), up)?;
        caret.path.last().map(|step| step.child)
    };
    assert_eq!(goes(0, false), Some(2));
    assert_eq!(goes(3, true), Some(1));
    assert_eq!(goes(1, true), None);
}

#[test]
fn a_transpose_is_a_raised_t() {
    let font = MathFont::stix();
    let formula = layout(
        &font,
        &typeset::formula("transpose(A)", ImaginaryUnit::I),
        SIZE,
    );
    let (_, baseline, size) = glyph(&formula.items, 'T');
    assert!(baseline < 0.0 && size < SIZE);
}

#[test]
fn a_sum_has_its_limits_below_and_above_its_sign() {
    let row = |text: &str| typeset::formula(text, ImaginaryUnit::I);
    let sum = row("sum(k for k in 1..n)");
    let laid = layout(&MathFont::stix(), &sum, 16.0);
    let glyph = |wanted: char| {
        laid.items
            .iter()
            .find_map(|item| match item {
                Item::Glyph {
                    c,
                    x,
                    baseline,
                    size,
                    ..
                } if *c == wanted => Some((*x, *baseline, *size)),
                _ => None,
            })
            .expect("the glyph is drawn")
    };
    let (sign, one, n) = (glyph('∑'), glyph('1'), glyph('\u{1D45B}'));
    assert!(sign.2 > 16.0 && one.2 < 16.0 && n.2 < 16.0);
    assert!(n.1 < 0.0 && one.1 > 10.0, "{n:?} {one:?}");
    // Up and Down go from one limit to the other.
    let at = |child| Caret {
        path: vec![Step { node: 0, child }],
        offset: 0,
    };
    let above = laid.vertical(&sum, &at(0), true).expect("the upper limit");
    assert_eq!(above.path, at(1).path);
    let below = laid.vertical(&sum, &above, false).expect("the lower limit");
    assert_eq!(below.path, at(0).path);
    // Of a vector, only what it goes through, below.
    let vector = layout(&MathFont::stix(), &row("sum(x for x in v)"), 16.0);
    assert!(vector.ascent < laid.ascent);
}

/// The characters drawn of `row` with a decimal comma, from the left.
fn with_comma(row: &Row) -> String {
    let formula = layout_as(&MathFont::stix(), row, SIZE, DecimalMark::Comma);
    let mut glyphs = glyphs(&formula.items);
    glyphs.sort_by(|a, b| a.1.total_cmp(&b.1));
    glyphs.iter().map(|g| g.0).collect()
}

#[test]
fn a_decimal_comma_has_semicolons_between_arguments() {
    let shown = |text: &str| with_comma(&typeset::formula(text, ImaginaryUnit::I));
    assert_eq!(shown("1.5 + 20.25"), "1,5+20,25");
    assert_eq!(shown("max(1.5, 2)"), "max(1,5;2)");
    assert_eq!(shown("max(1, 2)"), "max(1;2)");
    assert_eq!(shown("AB[1, 2]"), "AB1;2");
    // What was typed for a decimal place doesn't parse, and is shown as it is.
    assert_eq!(shown("1,5"), "1,5");
    // Neither do the points of a range not finished.
    assert_eq!(shown("1..5 +"), "1..5 +");
}

#[test]
fn a_decimal_comma_moves_no_unit_and_no_caret() {
    let font = MathFont::stix();
    let row = typeset::formula("f(x, y) := 1.5e9 m/s + [1.5, 2; 3, 4] kN", ImaginaryUnit::I);
    let point = layout(&font, &row, SIZE);
    let comma = layout_as(&font, &row, SIZE, DecimalMark::Comma);
    assert_eq!(point.units, comma.units);
    let carets = |f: &mathgui_layout::Formula| -> Vec<Caret> {
        f.carets.iter().map(|stop| stop.caret.clone()).collect()
    };
    assert_eq!(carets(&point), carets(&comma));
    // The columns are further apart.
    let matrix = typeset::formula("[1, 2]", ImaginaryUnit::I);
    let width = |decimal| layout_as(&font, &matrix, SIZE, decimal).width;
    assert!(width(DecimalMark::Comma) > width(DecimalMark::Point));
}

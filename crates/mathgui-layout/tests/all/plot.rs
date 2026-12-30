//! Plots laid out: what stays in the frame, equal scales, arrows, styles and the legend.

use mathgui_core::look::Notation;
use mathgui_core::plot::Line;
use mathgui_core::worksheet::{Content, Worksheet};
use mathgui_layout::{Fonts, Graphic, Ink, Item, layout_plot};
use proptest::prelude::*;

/// A plot of the lines a file has for it, laid out.
fn plot(lines: &str) -> Graphic {
    sized(lines, 320.0, 200.0)
}

fn sized(lines: &str, width: f32, height: f32) -> Graphic {
    let text = format!("# mathgui 1\n@plot 0,0 {width}x{height}\n{lines}\n");
    let worksheet = Worksheet::read(&text).unwrap_or_else(|e| panic!("{e}"));
    let Content::Plot(plot) = &worksheet.regions[0].content else {
        panic!("no plot");
    };
    let traced = &worksheet.evaluate().plots[0].1;
    layout_plot(&Fonts::embedded(), plot, traced, Notation::default())
}

/// The corners and ends of the items in `ink`, item by item.
fn points(graphic: &Graphic, ink: Ink) -> Vec<Vec<[f32; 2]>> {
    let items = graphic.items.iter().zip(&graphic.inks);
    items
        .filter(|(_, i)| **i == ink)
        .map(|(item, _)| match item {
            Item::Path { points, .. } | Item::Shape(points) => points.clone(),
            Item::Glyph { x, baseline, .. } => vec![[*x, *baseline]],
            Item::Rule(r) | Item::Placeholder(r) => vec![[r.left, r.top], [r.right, r.bottom]],
        })
        .collect()
}

/// How many points and arrowheads there are, the axes' aside.
fn shapes(graphic: &Graphic) -> usize {
    let items = graphic.items.iter().zip(&graphic.inks);
    items
        .filter(|(item, ink)| matches!(item, Item::Shape(_)) && **ink != Ink::Axis)
        .count()
}

/// The characters drawn in `ink`, in order.
fn text(graphic: &Graphic, ink: Ink) -> String {
    let items = graphic.items.iter().zip(&graphic.inks);
    items
        .filter(|(_, i)| **i == ink)
        .filter_map(|(item, _)| match item {
            Item::Glyph { c, .. } => Some(*c),
            _ => None,
        })
        .collect()
}

#[test]
fn a_curve_goes_from_one_side_of_the_frame_to_the_other_and_not_beyond() {
    let laid = plot("curve 1/x for x in -5..5");
    let frame = laid.frame;
    let curve: Vec<[f32; 2]> = points(&laid, Ink::Curve(1)).concat();
    let near = |a: f32, b: f32| (a - b).abs() < 0.1;
    assert!(curve.iter().any(|p| near(p[0], frame.left)));
    assert!(curve.iter().any(|p| near(p[0], frame.right)));
    // Up to the pole's ends, which are cut off.
    assert!(curve.iter().any(|p| near(p[1], frame.top)));
    assert!(curve.iter().any(|p| near(p[1], frame.bottom)));
    for [x, y] in curve {
        assert!(x >= frame.left - 0.1 && x <= frame.right + 0.1, "{x}");
        assert!(y >= frame.top - 0.1 && y <= frame.bottom + 0.1, "{y}");
    }
}

#[test]
fn arrows_have_true_angles_and_lengths() {
    // Lengths and right angle of 3, 4 and 5, wherever the frame is.
    let laid = plot("curve 0 -> 3 -> 3 + 4i\ncurve 0 -> 3 + 4i");
    let tip = |arrow: &[[f32; 2]]| arrow[0];
    let first: Vec<Vec<[f32; 2]>> = points(&laid, Ink::Curve(1));
    // A line and a head each, and the legend's before them.
    let tips: Vec<[f32; 2]> = first
        .iter()
        .filter(|p| p.len() == 3)
        .map(|p| tip(p))
        .collect();
    let [.., corner, end] = tips[..] else {
        panic!("{tips:?}");
    };
    assert!((corner[0] - end[0]).abs() < 0.01);
    let up = corner[1] - end[1];
    let sum = points(&laid, Ink::Curve(2));
    let line = sum.iter().rfind(|p| p.len() == 2).expect("a line");
    let across = corner[0] - line[0][0];
    assert!((up / across - 4.0 / 3.0).abs() < 1e-3, "{up} by {across}");
    assert_eq!(text(&laid, Ink::Text).matches('→').count(), 3);
}

#[test]
fn styles_change_how_a_curve_is_drawn() {
    let of = |style: &str| plot(&format!("curve x for x in 0..1\n{style}"));
    let lines = |laid: &Graphic| points(laid, Ink::Curve(1)).len() - shapes(laid);
    assert_eq!((lines(&of("")), shapes(&of(""))), (1, 0));
    let dashed = of(&format!("style {}", Line::Dashed.name()));
    assert!(lines(&dashed) > 10);
    let points_only = of("style points");
    assert!(shapes(&points_only) > 10 && lines(&points_only) == 0);
    assert_eq!(points(&of("style 3"), Ink::Curve(3)).len(), 1);
    assert_eq!(shapes(&plot("curve n for n in 1..4 step 1")), 4);
    // An arrow in the legend too.
    let arrow = |style: &str| {
        let laid = plot(&format!("curve 0 -> 1\nlabel a\n{style}"));
        let lines = points(&laid, Ink::Curve(1));
        lines
            .iter()
            .filter(|p| p.iter().all(|p| p[1] > laid.frame.bottom))
            .count()
    };
    assert!(arrow("style dashed") > arrow(""));
}

#[test]
fn the_legend_names_the_curves_if_there_are_several() {
    let one = plot("curve x^2 for x in 0..1");
    // The y axis is called what it shows.
    assert_eq!(text(&one, Ink::Text), "𝑥𝑥2");
    let two = plot("curve x for x in 0..1\nlabel line\ncurve x^2 for x in 0..1");
    assert_eq!(text(&two, Ink::Text), "line𝑥2𝑥");
    assert!(two.frame.bottom < one.frame.bottom);
    // Where each is, side by side below the frame.
    assert_eq!(one.legend, []);
    let [(0, line), (1, square)] = two.legend[..] else {
        panic!("{:?}", two.legend);
    };
    assert!(line.right < square.left, "{line:?} {square:?}");
    assert!(line.top > two.frame.bottom && line.bottom <= 200.0);
    let failed = plot("curve x for x in 0..1\ncurve y*x for x in 0..1");
    assert_eq!(text(&failed, Ink::Error), "𝑦⋅𝑥");
    let unread = plot("curve (");
    assert_eq!(text(&unread, Ink::Error), "(");
}

#[test]
fn the_axes_end_in_arrows_and_nothing_else_borders_the_plot() {
    let laid = plot("curve x for x in -1..1");
    let frame = laid.frame;
    let axes = points(&laid, Ink::Axis);
    let tips: Vec<[f32; 2]> = axes.iter().filter(|p| p.len() == 3).map(|p| p[0]).collect();
    let [x, y] = tips[..] else {
        panic!("{tips:?}");
    };
    assert!(x[0] > frame.right && x[1] == frame.bottom, "{x:?}");
    assert!(y[1] < frame.top && y[0] == frame.left, "{y:?}");
    // None of its lines is at the top or the right.
    for line in axes.iter().filter(|p| p.len() == 2) {
        let along = |k: usize, at: f32| line.iter().all(|p| (p[k] - at).abs() < 0.1);
        assert!(!along(1, frame.top) || line[1][0] <= frame.left, "{line:?}");
        assert!(
            !along(0, frame.right) || line[0][1] >= frame.bottom,
            "{line:?}"
        );
    }
    // A line at 0 each, and a grid only if it is asked for.
    assert_eq!(points(&laid, Ink::Zero).len(), 2);
    assert_eq!(points(&laid, Ink::Grid).len(), 0);
    let grid = plot("curve x for x in -1..1\ngrid on");
    assert!(points(&grid, Ink::Grid).len() > 4);
}

#[test]
fn the_axes_cross_at_the_origin_if_asked_to() {
    let tips = |laid: &Graphic| -> Vec<[f32; 2]> {
        let axes = points(laid, Ink::Axis);
        axes.iter().filter(|p| p.len() == 3).map(|p| p[0]).collect()
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.1;
    let laid = plot("curve x for x in -1..1\norigin on");
    let frame = laid.frame;
    let middle = [
        (frame.left + frame.right) / 2.0,
        (frame.top + frame.bottom) / 2.0,
    ];
    let [x, y] = tips(&laid)[..] else {
        panic!("no two axes");
    };
    assert!(
        near(x[1], middle[1]) && near(y[0], middle[0]),
        "{x:?} {y:?}"
    );
    // One 0 for both, and no lines at 0 besides the axes.
    let edges = plot("curve x for x in -1..1");
    let zeros = |laid: &Graphic| {
        let text = text(laid, Ink::Number);
        text.matches('0').count() - text.matches("0.").count()
    };
    assert_eq!((zeros(&laid), zeros(&edges)), (1, 2));
    assert_eq!(points(&laid, Ink::Zero).len(), 0);
    // What the numbers at the edge took is the curve's.
    assert!(frame.bottom > edges.frame.bottom && frame.left < edges.frame.left);

    // An axis stays at the edge where there is no 0 to go through.
    for lines in [
        "curve x for x in 1..2",
        "curve x for x in 1..9\nx log\ny log",
    ] {
        let laid = plot(&format!("{lines}\norigin on"));
        assert!(near(laid.cross[0], laid.frame.left), "{lines}");
        assert!(near(laid.cross[1], laid.frame.bottom), "{lines}");
    }
    let sine = plot("curve sin(x) for x in 0..6\norigin on");
    assert!(near(sine.cross[0], sine.frame.left));
    assert!(sine.cross[1] < sine.frame.bottom - 20.0);
}

#[test]
fn a_tall_name_stays_above_the_frame() {
    let laid = plot("curve 1/sqrt(1 + (x/2)^2) for x in 0..9");
    for item in points(&laid, Ink::Text).concat() {
        let outside = item[1] < laid.frame.top || item[1] > laid.frame.bottom;
        assert!(outside, "{item:?} in {:?}", laid.frame);
    }
}

#[test]
fn an_axis_has_its_unit_and_power_of_ten() {
    let laid = plot("curve (200 MV/s)*t for t in 0..20 ms\ny unit V");
    assert_eq!(text(&laid, Ink::Text), "𝑡()ms200MVs⋅𝑡()V");
    let numbers = text(&laid, Ink::Number);
    assert!(
        numbers.contains('5') && !numbers.contains("000"),
        "{numbers}"
    );
    let log = plot("curve w for w in 1..1e5\nx log\ny log");
    assert!(text(&log, Ink::Number).starts_with("100101102"));
}

proptest! {
    /// Everything stays in the plot's size, whatever it is, and has its color.
    #[test]
    fn a_plot_keeps_to_its_size(
        (width, height) in (200.0f32..700.0, 140.0f32..500.0),
        kind in 0usize..5,
        size in -8i32..8,
        extra in prop::sample::select(vec!["", "equal on", "x to 0.5", "y log",
            "origin on", "origin on\nequal on", "origin on\nx from -0.1", "origin on\nx from -3\nx to 0"]),
    ) {
        let curve = [
            "curve X*x for x in 0..1",
            "curve X*tan(3*x) for x in 0..1",
            "curve 0 -> X*(3 + 4i)",
            "curve (x, X*x^2) for x in -1..1\ncurve X*x for x in 0..1 step 0.1",
            "curve X*exp(x) for x in 0..1\nstyle dashed",
        ][kind].replace('X', &format!("1e{size}"));
        let laid = sized(&format!("{curve}\n{extra}"), width, height);
        prop_assert_eq!(laid.items.len(), laid.inks.len());
        for (item, ink) in laid.items.iter().zip(&laid.inks) {
            let (x, y): (Vec<f32>, Vec<f32>) = match item {
                Item::Path { points, .. } | Item::Shape(points) => {
                    points.iter().map(|p| (p[0], p[1])).unzip()
                }
                Item::Glyph { x, baseline, .. } => (vec![*x], vec![*baseline]),
                Item::Rule(r) | Item::Placeholder(r) => {
                    (vec![r.left, r.right], vec![r.top, r.bottom])
                }
            };
            for x in x {
                prop_assert!((-4.0..=width + 4.0).contains(&x), "{:?} at x {}", ink, x);
            }
            for y in y {
                prop_assert!((-4.0..=height + 4.0).contains(&y), "{:?} at y {}", ink, y);
            }
        }
    }
}

#[test]
fn a_plot_of_the_largest_and_smallest_numbers_is_drawn_in_its_frame() {
    for formula in [
        "(1, 1e249)",
        "(-1e249, 1e-249)",
        "([-1e249; 1e249], [1e249; -1e249])",
        "0 -> (1e249, 1e-249)",
        "1e249*t for t in 0..1",
    ] {
        for look in ["", "\nequal on", "\norigin on"] {
            let laid = plot(&format!("curve {formula}{look}"));
            let frame = laid.frame;
            let drawn = points(&laid, Ink::Curve(1)).concat();
            assert!(!drawn.is_empty(), "{formula}{look}");
            // A point or an arrowhead may reach over the frame by its own size.
            for [x, y] in drawn {
                let inside = x >= frame.left - 8.0
                    && x <= frame.right + 8.0
                    && y >= frame.top - 8.0
                    && y <= frame.bottom + 8.0;
                assert!(inside, "{formula}{look}: {x}, {y} in {frame:?}");
            }
        }
    }
}

#[test]
fn numbers_are_left_out_evenly_where_a_step_leaves_no_room() {
    let plain = plot("curve x for x in 0..10\n");
    let close = plot("curve x for x in 0..10\nx step 0.2\ny step 0.2\n");
    let numbers = |graphic: &Graphic| text(graphic, Ink::Number);
    // All ticks are there, but numbers only at some.
    assert!(points(&close, Ink::Axis).len() > 100);
    assert!(numbers(&close).len() < 80, "{}", numbers(&close));
    assert!(numbers(&plain).len() < 40);
    let wide = plot("curve x for x in 0..10\nx step 5\ny step 5\n");
    assert_eq!(numbers(&wide), "05100510");
}

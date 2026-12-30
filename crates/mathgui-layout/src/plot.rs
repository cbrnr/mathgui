//! A plot laid out in the size it has on the page: an x axis at the bottom and a y axis at the
//! left, or crossing at 0 if that is asked for, each with an arrow at its end, ticks with their
//! numbers, and its name and unit by the arrow; a grid if it is asked for; curves, points and
//! arrows; and below them a legend, where there is more than one curve or one that can't be drawn.
//!
//! The curves are in a frame, which isn't drawn. What reaches out of it is cut off here, so what
//! draws the items needn't.
//!
//! Coordinates are in points: x from the plot's left edge, y downward from its top.

use mathgui_core::ast::Graph;
use mathgui_core::look::Notation;
use mathgui_core::markdown::{Block, inlines};
use mathgui_core::plot::{Drawing, Line, Name, Plot, Scale, Tick, Trace, Traced};
use mathgui_core::rows::{Node, Row};
use mathgui_core::typeset;

use crate::font::Fonts;
use crate::layout::{Formula, Item, Rect, layout_as, layout_unit};
use crate::text::layout_text;

/// A plot laid out: what to draw, and what each item is, for its color.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graphic {
    pub items: Vec<Item>,
    /// Of each item.
    pub inks: Vec<Ink>,
    /// The frame the curves are in.
    pub frame: Rect,
    /// Where the axes cross: the y axis's x, and the x axis's y.
    pub cross: [f32; 2],
    /// The legend's entries: which curve each is for, by its index, and where it is.
    pub legend: Vec<(usize, Rect)>,
    /// The x and the y axis as they are drawn: with one scale for both, one of them goes on
    /// further than what is shown needs.
    pub axes: Option<[Scale; 2]>,
}

/// What an item of a plot is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// The legend and the axes' names.
    Text,
    /// The numbers at the ticks.
    Number,
    Grid,
    /// The axes, with their arrows and ticks.
    Axis,
    /// The lines at 0 where no axis is.
    Zero,
    /// A curve's line, points or arrows: which of the plot's colors, from 1.
    Curve(u8),
    /// The formula of a curve that can't be drawn.
    Error,
}

/// The size of the axes' names and the legend, and of the numbers.
const SIZE: f32 = 12.0;
const NUMBERS: f32 = 10.0;

/// The room between two things beside each other.
const GAP: f32 = 5.0;

/// How wide the lines are of curves and arrows, of the axes, and of the grid.
const LINE: f32 = 1.6;
const AXIS: f32 = 1.0;
const THIN: f32 = 0.75;

/// The radius of a point.
const DOT: f32 = 2.6;

/// An arrowhead's length, and half its width.
const HEAD: [f32; 2] = [9.0, 3.4];

/// How far an axis goes on beyond the frame, its arrowhead's length and half its width, and how
/// long a tick is.
const BEYOND: f32 = 10.0;
const AXIS_HEAD: [f32; 2] = [7.0, 2.5];
const TICK: f32 = 3.0;

/// How long a dash is, and the room after it.
const DASH: [f32; 2] = [6.0, 3.5];

/// How far apart points are on a curve that has them though its variable is continuous.
const APART: f32 = 14.0;

/// How long a line in the legend is.
const SAMPLE: f32 = 18.0;

/// Something laid out to be placed: a name, a number, an entry of the legend.
#[derive(Default)]
struct Piece {
    items: Vec<Item>,
    width: f32,
    ascent: f32,
    descent: f32,
}

impl Piece {
    fn row(fonts: &Fonts, row: &Row, size: f32, notation: Notation) -> Piece {
        Piece::from(layout_as(&fonts.math, row, size, notation.decimal))
    }

    fn from(laid: Formula) -> Piece {
        Piece {
            items: laid.items,
            width: laid.width,
            ascent: laid.ascent,
            descent: laid.descent,
        }
    }

    /// `text`, in Markdown's inline parts.
    fn text(fonts: &Fonts, text: &str, notation: Notation) -> Piece {
        let laid = layout_text(fonts, &[Block::Line(inlines(text))], SIZE, notation);
        let up = -laid.baseline;
        Piece {
            items: laid
                .items
                .into_iter()
                .map(|item| item.shifted(0.0, up))
                .collect(),
            width: laid.width,
            ascent: laid.baseline,
            descent: laid.height - laid.baseline,
        }
    }

    /// `other` after it, `gap` apart.
    fn then(mut self, other: Piece, gap: f32) -> Piece {
        let at = if self.width > 0.0 {
            self.width + gap
        } else {
            0.0
        };
        let items = other.items.into_iter().map(|item| item.shifted(at, 0.0));
        self.items.extend(items);
        self.width = at + other.width;
        self.ascent = self.ascent.max(other.ascent);
        self.descent = self.descent.max(other.descent);
        self
    }
}

impl Graphic {
    fn add(&mut self, item: Item, ink: Ink) {
        self.items.push(item);
        self.inks.push(ink);
    }

    /// Puts `piece` with its left end at `x` and its baseline at `y`.
    fn place(&mut self, piece: Piece, x: f32, y: f32, ink: Ink) {
        for item in piece.items {
            self.add(item.shifted(x, y), ink);
        }
    }

    fn line(&mut self, points: &[[f32; 2]], width: f32, ink: Ink) {
        self.add(
            Item::Path {
                points: points.to_vec(),
                width,
            },
            ink,
        );
    }

    fn dot(&mut self, [x, y]: [f32; 2], ink: Ink) {
        let corners = (0..20).map(|i| {
            let (sin, cos) = (i as f32 / 20.0 * std::f32::consts::TAU).sin_cos();
            [x + DOT * cos, y + DOT * sin]
        });
        self.add(Item::Shape(corners.collect()), ink);
    }

    /// A line through `points`, in dashes if `dashed`.
    fn curve(&mut self, points: &[[f32; 2]], dashed: bool, ink: Ink) {
        if dashed {
            for dash in dashes(points) {
                self.line(&dash, LINE, ink);
            }
        } else {
            self.line(points, LINE, ink);
        }
    }

    /// An axis from `from` to its arrow's tip at `to`.
    fn axis(&mut self, from: [f32; 2], to: [f32; 2]) {
        let long = (to[0] - from[0]).hypot(to[1] - from[1]).max(1.0);
        let short = AXIS_HEAD[0] / 2.0 / long;
        let end = [0, 1].map(|k| to[k] - (to[k] - from[k]) * short);
        self.line(&[from, end], AXIS, Ink::Axis);
        self.head(from, to, AXIS_HEAD, Ink::Axis);
    }

    /// The head of an arrow from `from` that ends at `to`, of a size, its length and half its
    /// width, but smaller on a shorter arrow.
    fn head(&mut self, from: [f32; 2], to: [f32; 2], size: [f32; 2], ink: Ink) {
        let long = (to[0] - from[0]).hypot(to[1] - from[1]).max(1e-3);
        let (dx, dy) = ((to[0] - from[0]) / long, (to[1] - from[1]) / long);
        let scale = (long / size[0]).min(1.0);
        let (length, half) = (size[0] * scale, size[1] * scale);
        let (x, y) = (to[0] - dx * length, to[1] - dy * length);
        let corners = vec![
            to,
            [x - dy * half, y + dx * half],
            [x + dy * half, y - dx * half],
        ];
        self.add(Item::Shape(corners), ink);
    }
}

/// Lays out `plot`, which shows `traced`, with `fonts`, in `notation`.
pub fn layout_plot(fonts: &Fonts, plot: &Plot, traced: &Traced, notation: Notation) -> Graphic {
    let mut graphic = Graphic::default();
    let (mut x, mut y) = (traced.x.clone(), traced.y.clone());

    let legend = legend(fonts, plot, traced, notation);
    let end = place_legend(&mut graphic, &legend, plot);
    let x_name = name(fonts, &x, notation);
    let y_name = name(fonts, &y, notation);
    let number = |label: &str| {
        // A power of ten alone needs no 1 before it.
        let row = match label.strip_prefix("1e") {
            Some(power) => typeset::formula(&format!("10^{power}"), notation.imaginary),
            None => typeset::result_value(label, notation.imaginary),
        };
        Piece::row(fonts, &row, NUMBERS, notation)
    };
    let times = |power: i32| {
        let mut row = Row::chars("\u{D7}");
        row.nodes
            .extend(typeset::formula(&format!("10^{power}"), notation.imaginary).nodes);
        Piece::row(fonts, &row, NUMBERS, notation)
    };

    // The room around the frame. The numbers' width, and where an axis at 0 is, depend on the
    // limits, which may be widened below, so it is found again then.
    let digits = number("0");
    let line = |piece: &Piece| piece.ascent + piece.descent;
    let y_line = y_name.ascent.max(digits.ascent) + y_name.descent;
    let top = (y_line + 3.0).max(BEYOND + 2.0);
    let below = GAP + line(&digits) + line(&x_name).max(1.0) + 2.0;
    let numbers_width = |y: &Scale| {
        let (ticks, _) = y.ticks();
        ticks
            .iter()
            .map(|tick| number(&tick.label).width)
            .fold(0.0, f32::max)
    };
    // Room for half of the last number on the x axis, and the axis's arrow.
    let right = (plot.width - BEYOND - 2.0).max(30.0);
    // Where on `scale` the other axis crosses it: at 0, or at its beginning.
    let crossing = |scale: &Scale| {
        let zero = plot.origin && !scale.log && scale.from <= 0.0 && scale.to >= 0.0;
        if zero {
            scale.place_shown(0.0) as f32
        } else {
            0.0
        }
    };
    // The numbers are beside their axis, so one inside the frame needs less room around it, or
    // none.
    let room = |x: &Scale, y: &Scale| {
        let (at, up) = (crossing(x), crossing(y));
        let wide = numbers_width(y) + GAP;
        let mut left = wide;
        if at > 0.0 {
            let (ticks, _) = x.ticks();
            let first = ticks.first().map_or(0.0, |t| number(&t.label).width / 2.0);
            left = first.max((wide - at * right) / (1.0 - at).max(1e-3));
        }
        let mut bottom = end - below;
        if up > 0.0 {
            let least = end - digits.ascent / 2.0 - 1.0;
            bottom = least.min((end - below - up * top) / (1.0 - up).max(1e-3));
        }
        Rect {
            left: left.min(right - 10.0),
            top,
            right,
            bottom: bottom.max(top + 10.0),
        }
    };
    let mut frame = room(&x, &y);
    if traced.equal {
        let asked = [&plot.x, &plot.y].map(|axis| [axis.from.is_some(), axis.to.is_some()]);
        let mut within = frame;
        for _ in 0..4 {
            (x, y, frame) = equal(&traced.x, &traced.y, within, asked);
            let needed = room(&x, &y);
            if needed.left <= within.left + 0.1 && needed.bottom >= within.bottom - 0.1 {
                break;
            }
            within.left = within.left.max(needed.left);
            within.bottom = within.bottom.min(needed.bottom);
        }
    }
    graphic.frame = frame;
    graphic.axes = Some([x.clone(), y.clone()]);
    let across = |place: f64| frame.left + place as f32 * (frame.right - frame.left);
    let down = |place: f64| frame.bottom - place as f32 * (frame.bottom - frame.top);

    let (x_ticks, x_power) = x.ticks();
    let (y_ticks, y_power) = y.ticks();
    if plot.grid {
        for tick in &x_ticks {
            let at = across(x.place_shown(tick.at));
            graphic.line(&[[at, frame.top], [at, frame.bottom]], THIN, Ink::Grid);
        }
        for tick in &y_ticks {
            let at = down(y.place_shown(tick.at));
            graphic.line(&[[frame.left, at], [frame.right, at]], THIN, Ink::Grid);
        }
    }
    // Unless an axis is there.
    let inside = |scale: &Scale| !plot.origin && !scale.log && scale.from < 0.0 && scale.to > 0.0;
    if inside(&x) {
        let at = across(x.place_shown(0.0));
        graphic.line(&[[at, frame.top], [at, frame.bottom]], THIN, Ink::Zero);
    }
    if inside(&y) {
        let at = down(y.place_shown(0.0));
        graphic.line(&[[frame.left, at], [frame.right, at]], THIN, Ink::Zero);
    }

    let to_page = |[px, py]: [f64; 2]| {
        [
            f64::from(frame.left) + x.place(px) * f64::from(frame.right - frame.left),
            f64::from(frame.bottom) - y.place(py) * f64::from(frame.bottom - frame.top),
        ]
    };
    for (index, (curve, trace)) in plot.curves.iter().zip(&traced.traces).enumerate() {
        if let Some(Ok(trace)) = trace {
            let ink = Ink::Curve(plot.color(index));
            draw(&mut graphic, trace, curve.line, ink, frame, to_page);
        }
    }

    let Rect {
        left,
        top,
        right,
        bottom,
    } = frame;
    let axis_x = left + crossing(&x) * (right - left);
    let axis_y = bottom - crossing(&y) * (bottom - top);
    graphic.cross = [axis_x, axis_y];
    // Whether the y axis goes on below the x axis, and the x axis at the left of the y axis.
    let (goes_down, goes_left) = (axis_y < bottom - 0.5, axis_x > left + 0.5);
    graphic.axis([left, axis_y], [right + BEYOND, axis_y]);
    graphic.axis([axis_x, bottom], [axis_x, top - BEYOND]);
    for tick in &x_ticks {
        let at = across(x.place_shown(tick.at));
        graphic.line(&[[at, axis_y], [at, axis_y + TICK]], THIN, Ink::Axis);
    }
    for tick in &y_ticks {
        let at = down(y.place_shown(tick.at));
        graphic.line(&[[axis_x - TICK, at], [axis_x, at]], THIN, Ink::Axis);
    }
    // Ticks as close as asked for may have no room for all their numbers.
    let widths = |tick: &Tick| number(&tick.label).width + 3.0;
    let x_every = numbered(&x, &x_ticks, right - left, widths);
    let y_every = numbered(&y, &y_ticks, bottom - top, |_| line(&digits) + 1.0);
    let numbers = axis_y + GAP + digits.ascent;
    let mut end = f32::NEG_INFINITY;
    for tick in x_ticks.iter().filter(|tick| tick.nth % x_every == 0) {
        let piece = number(&tick.label);
        let place = across(x.place_shown(tick.at));
        let mut at = place - piece.width / 2.0;
        if goes_down && (place - axis_x).abs() < 0.5 {
            // The y axis goes through here.
            if goes_left {
                at = axis_x - GAP - piece.width;
            } else if tick.at == 0.0 {
                // The y axis's own 0 is beside it.
                continue;
            } else {
                at = axis_x + GAP;
            }
        }
        // One that would run into the one before is left out.
        if at < end + 3.0 {
            continue;
        }
        end = at + piece.width;
        graphic.place(piece, at, numbers, Ink::Number);
    }
    for tick in y_ticks.iter().filter(|tick| tick.nth % y_every == 0) {
        let piece = number(&tick.label);
        let place = down(y.place_shown(tick.at));
        let mut at = place + digits.ascent / 2.0;
        if goes_left && (place - axis_y).abs() < 0.5 {
            // The x axis goes through here; its own 0 is below it.
            if tick.at == 0.0 {
                continue;
            }
            at = axis_y - TICK;
        }
        let left = axis_x - GAP - piece.width;
        graphic.place(piece, left, at, Ink::Number);
    }
    let names = numbers + digits.descent + x_name.ascent + 2.0;
    // Each name by its axis's arrow, and the power of ten beside it.
    let at = (right + BEYOND - x_name.width).max(0.0);
    let before = if x_name.width > 0.0 {
        at - 2.0 * GAP
    } else {
        at
    };
    graphic.place(x_name, at, names, Ink::Text);
    if x_power != 0 {
        let piece = times(x_power);
        let at = before - piece.width;
        graphic.place(piece, at, names, Ink::Number);
    }
    let above = top - 3.0 - y_name.descent;
    let times = (y_power != 0).then(|| times(y_power));
    let y_width = y_name.width;
    let mut beside = axis_x + AXIS_HEAD[1] + GAP;
    let gap = if y_width > 0.0 { 2.0 * GAP } else { 0.0 };
    let all = y_width + times.as_ref().map_or(0.0, |times| gap + times.width);
    if beside + all > plot.width {
        // At the arrow's other side, or as far to the right as there is room.
        let other = axis_x - AXIS_HEAD[1] - GAP - all;
        beside = if other >= 0.0 {
            other
        } else {
            (plot.width - all).max(0.0)
        };
    }
    graphic.place(y_name, beside, above, Ink::Text);
    if let Some(times) = times {
        graphic.place(times, beside + y_width + gap, above, Ink::Number);
    }
    graphic
}

/// Every how many of `ticks` have a number, so that they are apart on an axis `long`, each of a
/// size: all, unless how far they are apart is given and too little.
fn numbered(scale: &Scale, ticks: &[Tick], long: f32, size: impl Fn(&Tick) -> f32) -> i64 {
    let [first, .., last] = ticks else {
        return 1;
    };
    if !scale.is_step_given() {
        return 1;
    }
    let between = (scale.place_shown(last.at) - scale.place_shown(first.at)) as f32 * long;
    let apart = between / (ticks.len() - 1) as f32;
    let widest = ticks.iter().map(size).fold(0.0, f32::max);
    [1, 2, 5, 10, 20, 50]
        .into_iter()
        .find(|every| *every as f32 * apart >= widest)
        .unwrap_or(100)
}

/// An axis's name with its unit: `t (ms)`; the unit alone without a name.
fn name(fonts: &Fonts, scale: &Scale, notation: Notation) -> Piece {
    let name = match &scale.name {
        Some(Name::Text(text)) => Piece::text(fonts, text, notation),
        Some(Name::Formula(formula)) => Piece::row(
            fonts,
            &typeset::formula(formula, notation.imaginary),
            SIZE,
            notation,
        ),
        None => Piece::default(),
    };
    let Some(unit) = &scale.unit else {
        return name;
    };
    let unit = Row::new(vec![Node::Paren(typeset::unit(unit))]);
    let unit = Piece::from(layout_unit(&fonts.math, &unit, SIZE));
    name.then(unit, 0.3 * SIZE)
}

/// The room between two entries of the legend.
const ENTRIES: f32 = 16.0;

/// A curve in the legend: how it is drawn, and what it is called.
struct Entry {
    /// The curve's index.
    curve: usize,
    piece: Piece,
    /// None if it can't be drawn.
    looks: Option<Looks>,
}

#[derive(Clone, Copy)]
struct Looks {
    line: Line,
    arrow: bool,
    ink: Ink,
}

impl Entry {
    fn width(&self) -> f32 {
        let sample = self.looks.map_or(0.0, |_| SAMPLE + GAP);
        sample + self.piece.width
    }

    fn place(&self, graphic: &mut Graphic, x: f32, baseline: f32) {
        let mut at = x;
        if let Some(Looks { line, arrow, ink }) = self.looks {
            let y = baseline - 0.25 * SIZE;
            let (from, to) = ([x, y], [x + SAMPLE, y]);
            let dashed = line == Line::Dashed;
            if arrow {
                graphic.curve(&[from, [to[0] - HEAD[0] / 2.0, y]], dashed, ink);
                graphic.head(from, to, HEAD, ink);
            } else {
                if line != Line::Points {
                    graphic.curve(&[from, to], dashed, ink);
                }
                if matches!(line, Line::Points | Line::Both) {
                    graphic.dot([x + SAMPLE / 2.0, y], ink);
                }
            }
            at += SAMPLE + GAP;
        }
        let ink = if self.looks.is_some() {
            Ink::Text
        } else {
            Ink::Error
        };
        for item in &self.piece.items {
            graphic.add(item.clone().shifted(at, baseline), ink);
        }
    }
}

/// The lines of the legend: the curves drawn, if there is more than one, and those that
/// can't be.
fn legend(fonts: &Fonts, plot: &Plot, traced: &Traced, notation: Notation) -> Vec<Vec<Entry>> {
    let several = traced.traces.iter().flatten().count() > 1;
    let mut lines: Vec<Vec<Entry>> = Vec::new();
    let mut width = 0.0;
    for (index, (curve, trace)) in plot.curves.iter().zip(&traced.traces).enumerate() {
        let formula = |graph: &Graph| {
            Piece::row(
                fonts,
                &typeset::graph(graph, notation.imaginary),
                SIZE,
                notation,
            )
        };
        let entry = match trace {
            None => continue,
            Some(Ok(trace)) => {
                let piece = match &curve.label {
                    // A curve named on purpose is named if it is alone, too.
                    Some(label) if label.trim().is_empty() => continue,
                    Some(label) => Piece::text(fonts, label, notation),
                    None if !several => continue,
                    None => formula(&trace.graph),
                };
                Entry {
                    curve: index,
                    piece,
                    looks: Some(Looks {
                        line: curve.line.unwrap_or(trace.drawing.line()),
                        arrow: matches!(trace.drawing, Drawing::Arrows(_)),
                        ink: Ink::Curve(plot.color(index)),
                    }),
                }
            }
            Some(Err(_)) => Entry {
                curve: index,
                piece: match mathgui_core::parse::parse_graph(&curve.formula) {
                    Ok(graph) => formula(&graph),
                    Err(_) => Piece::row(fonts, &Row::chars(curve.formula.trim()), SIZE, notation),
                },
                looks: None,
            },
        };
        let wide = entry.width();
        match lines.last_mut() {
            Some(line) if width + ENTRIES + wide <= plot.width => {
                width += ENTRIES + wide;
                line.push(entry);
            }
            _ => {
                width = wide;
                lines.push(vec![entry]);
            }
        }
    }
    lines
}

/// Puts the `lines` of the legend at the bottom of `plot`: how far down the rest may go.
fn place_legend(graphic: &mut Graphic, lines: &[Vec<Entry>], plot: &Plot) -> f32 {
    let mut bottom = plot.height;
    for line in lines.iter().rev() {
        let (ascent, descent) = line.iter().fold((0.0_f32, 0.0_f32), |(a, d), entry| {
            (a.max(entry.piece.ascent), d.max(entry.piece.descent))
        });
        let baseline = bottom - descent;
        let width: f32 = line.iter().map(Entry::width).sum();
        let width = width + ENTRIES * (line.len() - 1) as f32;
        let mut at = ((plot.width - width) / 2.0).max(0.0);
        for entry in line {
            entry.place(graphic, at, baseline);
            let rect = Rect {
                left: at,
                top: baseline - ascent,
                right: at + entry.width(),
                bottom: baseline + descent,
            };
            graphic.legend.push((entry.curve, rect));
            at += entry.width() + ENTRIES;
        }
        bottom = baseline - ascent - 2.0;
    }
    bottom
}

/// The axes `x` and `y`, and their frame in `room`, with a unit as long on one as on the other:
/// the axis that would have the longer units goes on further, where its limits aren't `asked`
/// for; where both are, the frame gets smaller.
fn equal(x: &Scale, y: &Scale, room: Rect, asked: [[bool; 2]; 2]) -> (Scale, Scale, Rect) {
    let size = [room.right - room.left, room.bottom - room.top].map(f64::from);
    // In SI units, as the axes may show different ones.
    let span = [x, y].map(|scale| (scale.to - scale.from) / scale.per_unit());
    let points = (size[0] / span[0]).min(size[1] / span[1]);
    let mut frame = room;
    let mut scales = [x.clone(), y.clone()];
    for k in 0..2 {
        let scale = &mut scales[k];
        let more = (size[k] / points - span[k]) * scale.per_unit();
        match asked[k] {
            [true, true] => {
                let less = ((size[k] - span[k] * points) / 2.0) as f32;
                if k == 0 {
                    (frame.left, frame.right) = (room.left + less, room.right - less);
                } else {
                    (frame.top, frame.bottom) = (room.top + less, room.bottom - less);
                }
            }
            [true, false] => scale.to += more,
            [false, true] => scale.from -= more,
            [false, false] => {
                scale.from -= more / 2.0;
                scale.to += more / 2.0;
            }
        }
    }
    let [x, y] = scales;
    (x, y, frame)
}

/// Draws `trace` in `ink` in `frame`, `to_page` giving where a point is on the page.
fn draw(
    graphic: &mut Graphic,
    trace: &Trace,
    line: Option<Line>,
    ink: Ink,
    frame: Rect,
    to_page: impl Fn([f64; 2]) -> [f64; 2],
) {
    let style = line.unwrap_or(trace.drawing.line());
    let dashed = style == Line::Dashed;
    let inside = |p: [f64; 2]| {
        // Points on the edge are drawn whole.
        let near = 0.01;
        p[0] >= f64::from(frame.left) - near
            && p[0] <= f64::from(frame.right) + near
            && p[1] >= f64::from(frame.top) - near
            && p[1] <= f64::from(frame.bottom) + near
    };
    let small = |p: [f64; 2]| p.map(|v| v as f32);
    let lines = |points: &[[f64; 2]]| -> Vec<Vec<[f32; 2]>> {
        let points: Vec<[f64; 2]> = points.iter().map(|&p| to_page(p)).collect();
        clipped(&points, frame)
    };
    match &trace.drawing {
        Drawing::Lines(pieces) => {
            for piece in pieces.iter().flat_map(|piece| lines(piece)) {
                if style != Line::Points {
                    graphic.curve(&piece, dashed, ink);
                }
                if matches!(style, Line::Points | Line::Both) {
                    for point in along(&piece, APART) {
                        graphic.dot(point, ink);
                    }
                }
            }
        }
        Drawing::Points(points) => {
            if style != Line::Points {
                for piece in lines(points) {
                    graphic.curve(&piece, dashed, ink);
                }
            }
            if matches!(style, Line::Points | Line::Both) {
                for point in points.iter().map(|&p| to_page(p)).filter(|&p| inside(p)) {
                    graphic.dot(small(point), ink);
                }
            }
        }
        Drawing::Arrows(arrows) => {
            for &[from, to] in arrows {
                let ends = [to_page(from), to_page(to)];
                let [a, b] = ends;
                let long = (b[0] - a[0]).hypot(b[1] - a[1]);
                // None that leads nowhere.
                if long < 0.1 {
                    continue;
                }
                // The line ends in the head, behind its tip.
                let short = (f64::from(HEAD[0]) / 2.0).min(long / 2.0);
                let tip = inside(b);
                let end = if tip {
                    [0, 1].map(|k| b[k] - (b[k] - a[k]) / long * short)
                } else {
                    b
                };
                for piece in clipped(&[a, end], frame) {
                    graphic.curve(&piece, dashed, ink);
                }
                if tip {
                    graphic.head(small(a), small(b), HEAD, ink);
                }
            }
        }
    }
}

/// The parts of the line through `points` that are in `frame`.
fn clipped(points: &[[f64; 2]], frame: Rect) -> Vec<Vec<[f32; 2]>> {
    let bounds = [
        [f64::from(frame.left), f64::from(frame.right)],
        [f64::from(frame.top), f64::from(frame.bottom)],
    ];
    let small = |p: [f64; 2]| p.map(|v| v as f32);
    let mut parts: Vec<Vec<[f32; 2]>> = Vec::new();
    // Whether the last part goes on where the next step begins.
    let mut open = false;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        // Between which parts of the step it is inside.
        let (mut first, mut last) = (0.0_f64, 1.0_f64);
        for k in 0..2 {
            let by = b[k] - a[k];
            let [low, high] = bounds[k];
            if by == 0.0 {
                if a[k] < low || a[k] > high {
                    last = -1.0;
                }
                continue;
            }
            let (p, q) = ((low - a[k]) / by, (high - a[k]) / by);
            first = first.max(p.min(q));
            last = last.min(p.max(q));
        }
        if first > last {
            open = false;
            continue;
        }
        let at = |part: f64| match part {
            0.0 => a,
            1.0 => b,
            _ => [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part],
        };
        match parts.last_mut() {
            Some(part) if open && first == 0.0 => part.push(small(at(last))),
            _ => parts.push(vec![small(at(first)), small(at(last))]),
        }
        open = last == 1.0;
    }
    parts
}

/// The points of the line through `points` every `step` along it, from its beginning.
fn along(points: &[[f32; 2]], step: f32) -> Vec<[f32; 2]> {
    let mut found: Vec<[f32; 2]> = points.first().copied().into_iter().collect();
    let mut left = step;
    for pair in points.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut done = 0.0;
        while long - done >= left && long > 0.0 {
            done += left;
            left = step;
            let part = done / long;
            found.push([a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]);
        }
        left -= long - done;
    }
    found
}

/// The dashes along the line through `points`.
fn dashes(points: &[[f32; 2]]) -> Vec<Vec<[f32; 2]>> {
    let mut dashes = Vec::new();
    let mut dash: Vec<[f32; 2]> = points.first().copied().into_iter().collect();
    let (mut drawn, mut left) = (true, DASH[0]);
    for pair in points.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut done = 0.0;
        while long - done >= left && long > 0.0 {
            done += left;
            let part = done / long;
            let at = [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part];
            if drawn {
                dash.push(at);
                dashes.push(std::mem::take(&mut dash));
            } else {
                dash = vec![at];
            }
            drawn = !drawn;
            left = if drawn { DASH[0] } else { DASH[1] };
        }
        left -= long - done;
        if drawn {
            dash.push(b);
        }
    }
    if drawn && dash.len() > 1 {
        dashes.push(dash);
    }
    dashes
}

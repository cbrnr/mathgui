//! A MathCAD X–Y plot as a plot of MathGUI's.
//!
//! MathCAD shows each trace's numbers in a unit of its own, so that traces of different
//! dimensions share an axis. Here, an axis whose traces have one unit is in it; else each
//! formula is divided by its unit. A curve over a range variable is drawn over the range.

use roxmltree::Node;

use super::GRID;
use super::math::{Problem, Translator, problem};
use super::package::{child, elements};
use crate::ast::{Expr, Graph, Loop, Op, Shape, Unit};
use crate::parse::parse_graph;
use crate::plot::{Axis, Curve, Line, Plot};

/// One of a trace's two formulas, and its unit, as the file has them.
#[derive(Clone, Copy)]
struct Side<'a, 'i> {
    formula: Node<'a, 'i>,
    unit: Option<Node<'a, 'i>>,
}

fn sides<'a, 'i>(axis: Node<'a, 'i>) -> Vec<Side<'a, 'i>> {
    let Some(equations) = child(axis, "plotEquations") else {
        return Vec::new();
    };
    elements(equations)
        .filter_map(|equation| {
            let mut maths = elements(equation).filter(|n| n.tag_name().name() == "math");
            let formula = elements(maths.next()?).next()?;
            let unit = maths
                .next()
                .and_then(|m| elements(m).next())
                .filter(|u| u.tag_name().name() != "placeholder");
            (formula.tag_name().name() != "placeholder").then_some(Side { formula, unit })
        })
        .collect()
}

/// The units of an axis's traces.
struct Units {
    each: Vec<Option<Unit>>,
    /// The one unit of all.
    common: Option<Unit>,
}

impl Units {
    fn new<'a, 'i: 'a>(
        translator: &mut Translator,
        sides: impl Iterator<Item = Side<'a, 'i>>,
    ) -> Units {
        let each: Vec<Option<Unit>> = sides
            .map(|side| match translator.expr(side.unit?) {
                Ok(Expr::Quantity(number, unit)) if *number == Expr::Number(1.0) => Some(unit),
                _ => None,
            })
            .collect();
        let same = each.windows(2).all(|pair| pair[0] == pair[1]);
        let common = each.first().filter(|_| same).cloned().flatten();
        Units { each, common }
    }

    /// Whether each formula is divided by its unit, as the traces have different ones.
    fn mixed(&self) -> bool {
        self.common.is_none() && self.each.iter().any(Option::is_some)
    }
}

/// The axis `node` in `unit`: its limits, and whether it is logarithmic.
fn axis(node: Node<'_, '_>, unit: Option<Unit>) -> Axis {
    let unit = unit.map(|u| u.to_string());
    let Some(domain) = child(node, "xyDomain") else {
        return Axis {
            unit,
            ..Axis::default()
        };
    };
    let limit = |name| {
        let value = child(domain, name)
            .and_then(|v| child(v, "real"))
            .and_then(|r| r.text())
            .and_then(|t| t.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())?;
        // 0 has no sign, and goes with any unit.
        Some(match &unit {
            _ if value == 0.0 => "0".to_owned(),
            Some(unit) => format!("{value} {unit}"),
            None => value.to_string(),
        })
    };
    Axis {
        from: limit("startValue"),
        to: limit("endValue"),
        log: domain
            .attribute("scale-type")
            .is_some_and(|s| s.starts_with("log")),
        unit,
        ..Axis::default()
    }
}

/// The plot of a region of the size given, and why traces of it weren't imported.
pub(super) fn read(
    translator: &mut Translator,
    node: Node<'_, '_>,
    (width, height): (f32, f32),
) -> (Option<Plot>, Vec<String>) {
    let mut problems = Vec::new();
    let axes = node
        .descendants()
        .find(|n| n.tag_name().name() == "axes")
        .and_then(|axes| Some((child(axes, "xAxis")?, child(axes, "yAxis")?)));
    let Some((x_axis, y_axis)) = axes else {
        return (None, vec!["a plot of this kind".to_owned()]);
    };
    let styles: Vec<_> = node
        .descendants()
        .filter(|n| n.tag_name().name() == "traceStyle")
        .collect();
    let (x, y) = (sides(x_axis), sides(y_axis));
    if x.is_empty() || y.is_empty() {
        return (None, Vec::new());
    }
    let traces: Vec<_> = (0..x.len().max(y.len()))
        .map(|i| (x[i.min(x.len() - 1)], y[i.min(y.len() - 1)]))
        .collect();
    let x_units = Units::new(translator, traces.iter().map(|t| t.0));
    let y_units = Units::new(translator, traces.iter().map(|t| t.1));

    let size = |length: f32| ((length / GRID).round() * GRID).max(10.0 * GRID);
    let mut plot = Plot::new(size(width), size(height));
    for (index, trace) in traces.into_iter().enumerate() {
        // Where one axis divides and this trace names no unit, the other's, as for the
        // two parts of one pointer.
        let (x_unit, y_unit) = (&x_units.each[index], &y_units.each[index]);
        let divisors = (
            x_unit
                .as_ref()
                .or(y_unit.as_ref())
                .filter(|_| x_units.mixed()),
            y_unit
                .as_ref()
                .or(x_unit.as_ref())
                .filter(|_| y_units.mixed()),
        );
        match curve(translator, trace, divisors) {
            Ok((formula, continuous)) => {
                let style = styles.get(index);
                let dashed = style
                    .and_then(|s| s.attribute("line-style"))
                    .is_some_and(|s| s != "Solid");
                let points = style
                    .and_then(|s| s.attribute("symbol"))
                    .is_some_and(|s| s != "none");
                let line = match (points, dashed) {
                    (true, _) => Some(Line::Both),
                    (false, true) => Some(Line::Dashed),
                    // MathCAD joins the points of vectors.
                    (false, false) => (!continuous).then_some(Line::Solid),
                };
                plot.curves.push(Curve {
                    formula,
                    line,
                    ..Curve::default()
                });
            }
            Err(why) => problems.push(format!("a curve of a plot: {why}")),
        }
    }
    plot.x = axis(x_axis, x_units.common);
    plot.y = axis(y_axis, y_units.common);
    ((!plot.curves.is_empty()).then_some(plot), problems)
}

/// The formula of the trace of `x` and `y`, each divided by its unit in `divisors`, and
/// whether it is over a continuous range.
fn curve(
    translator: &mut Translator,
    (x, y): (Side<'_, '_>, Side<'_, '_>),
    divisors: (Option<&Unit>, Option<&Unit>),
) -> Result<(String, bool), Problem> {
    let ids = x.formula.descendants().chain(y.formula.descendants());
    let names: Vec<String> = ids
        .filter(|n| n.tag_name().name() == "id" && n.attribute("labels") != Some("UNIT"))
        .map(|id| translator.name(id))
        .collect();
    // The range variable the trace goes over, if it has one.
    let range = names.iter().find_map(|name| {
        let range = translator.ranges.get(name)?;
        Some((name, range.clone()))
    });
    let translate = |translator: &mut Translator| -> Result<_, Problem> {
        Ok((translator.expr(x.formula)?, translator.expr(y.formula)?))
    };
    let (translated, each) = match range {
        Some((name, range)) => {
            let (translated, name) = translator.over(name, &names, translate);
            let values = match range {
                Expr::Range(start, end, _) => Expr::Range(start, end, None),
                other => other,
            };
            (translated, Some(Loop { name, values }))
        }
        None => (translate(translator), None),
    };
    let (x, y) = translated?;
    let divide = |expr: Expr, by: Option<&Unit>| match by {
        Some(unit) => {
            let unit = Expr::quantity(Expr::Number(1.0), unit.clone());
            Expr::binary(Op::Div, expr, unit)
        }
        None => expr,
    };
    let (x, y) = (divide(x, divisors.0), divide(y, divisors.1));
    let shape = match &each {
        Some(each) if x == Expr::name(&each.name) => Shape::Value(y),
        _ => Shape::Pair(x, y),
    };
    let continuous = each.is_some();
    let formula = Graph { shape, each }.to_string();
    match parse_graph(&formula) {
        Ok(_) => Ok((formula, continuous)),
        Err(error) => problem(format!("a formula MathGUI can't read ({error})")),
    }
}

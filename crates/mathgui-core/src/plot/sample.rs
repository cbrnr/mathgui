//! What a plot's formulas give: curves sampled as finely as they need, points and arrows, in
//! SI units, and the axes that hold them.
//!
//! A curve is sampled at [`FIRST`] steps, and more where it bends: each step is halved until
//! its middle is where a straight line has it, to a fraction of a point on the page. At a
//! jump or a pole that never happens, so there the curve is broken. It has a gap where it
//! isn't real or can't be computed.

use super::axis::{Name, Scale};
use super::{Axis, Line, Plot};
use crate::ast::{Expr, Graph, Point, Shape, Unit};
use crate::builtins::unit_text;
use crate::eval::{EvalError, ROUNDING, Scope};
use crate::parse::{ParseError, parse_expr, parse_graph, parse_unit};
use crate::units::{self, Dim};
use crate::value::{Scalar, Value, format};

/// How many steps a curve is sampled at first.
const FIRST: usize = 200;

/// How many values are computed for a curve at most.
const MOST: usize = 2000;

/// How often a step is halved at most.
const HALVINGS: usize = 24;

/// How far, in points on the page, a curve may be from the lines drawn for it.
const CLOSE: f64 = 0.25;

/// How long, in points on the page, a step that can't be halved further is if the curve
/// jumps there.
const JUMP: f64 = 2.0;

/// About how much room a tick takes on the x and the y axis, in points.
const TICK: [f32; 2] = [64.0, 40.0];

/// What a plot shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Traced {
    /// What each curve gives, or why it can't be drawn; `None` for one without a formula.
    pub traces: Vec<Option<Result<Trace, String>>>,
    pub x: Scale,
    pub y: Scale,
    /// What is wrong with what is said about the axes.
    pub axis_errors: Vec<String>,
    /// Whether a unit is to be as long on one axis as on the other.
    pub equal: bool,
}

/// What a curve gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    pub graph: Graph,
    pub drawing: Drawing,
    /// What the axes should show of it: all, but for the far ends of poles.
    pub x: Extent,
    pub y: Extent,
}

/// Points in SI units, x and y.
#[derive(Clone, Debug, PartialEq)]
pub enum Drawing {
    /// The pieces of a curve, each a line through its points.
    Lines(Vec<Vec<[f64; 2]>>),
    Points(Vec<[f64; 2]>),
    /// Each from its first point to its second.
    Arrows(Vec<[[f64; 2]; 2]>),
}

impl Drawing {
    /// How it is drawn if its curve doesn't say.
    pub fn line(&self) -> Line {
        match self {
            Drawing::Points(_) => Line::Points,
            Drawing::Lines(_) | Drawing::Arrows(_) => Line::Solid,
        }
    }
}

/// The smallest and the largest value on an axis, in SI units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    pub from: f64,
    pub to: f64,
}

impl Traced {
    /// All that is wrong with the plot, a line each.
    pub fn errors(&self) -> Vec<String> {
        let curves = self.traces.iter().flatten();
        curves
            .filter_map(|trace| trace.as_ref().err())
            .chain(&self.axis_errors)
            .cloned()
            .collect()
    }
}

impl Extent {
    fn of(values: impl Iterator<Item = f64>) -> Option<Extent> {
        values.fold(None, |extent, value| {
            let extent = extent.unwrap_or(Extent {
                from: value,
                to: value,
            });
            Some(Extent {
                from: extent.from.min(value),
                to: extent.to.max(value),
            })
        })
    }

    fn with(self, other: Extent) -> Extent {
        Extent {
            from: self.from.min(other.from),
            to: self.to.max(other.to),
        }
    }
}

/// The dimension that the values on an axis share; none yet while they are plain zeros.
#[derive(Clone, Copy, Debug, Default)]
struct Shared(Option<Dim>);

impl Shared {
    /// Whether `value` has it too, or gives it.
    fn takes(&mut self, value: Scalar) -> Result<(), EvalError> {
        if value.is_plain_zero() {
            return Ok(());
        }
        match self.0 {
            Some(dim) if dim != value.dim => Err(EvalError::Other(format!(
                "its values are in {} here and in {} there",
                unit_text(dim),
                unit_text(value.dim)
            ))),
            _ => {
                self.0 = Some(value.dim);
                Ok(())
            }
        }
    }
}

/// What tracing goes by besides the formula.
struct Page {
    /// The plot's size in points.
    size: [f64; 2],
    log: [bool; 2],
    /// The limits given.
    given: [[Option<Scalar>; 2]; 2],
}

impl Page {
    /// The limits given for axis `k`, if they fit values of the dimension `shared`.
    fn limits(&self, k: usize, shared: Shared) -> [Option<f64>; 2] {
        self.given[k].map(|limit| {
            let limit = limit?;
            let fits = limit.is_plain_zero() || shared.0.is_none_or(|dim| dim == limit.dim);
            fits.then_some(limit.number.re)
        })
    }

    /// Whether `at` can be on the axes: logarithmic ones have only what is above 0.
    fn holds(&self, at: [f64; 2]) -> bool {
        (0..2).all(|k| !self.log[k] || at[k] > 0.0)
    }
}

/// A formula's drawing with what the axes need to know of it.
struct Found {
    drawing: Drawing,
    extents: [Option<Extent>; 2],
    dims: [Shared; 2],
    complex: bool,
}

impl Plot {
    /// What the plot shows after the definitions in `scope`. `explain` words an error of the
    /// evaluation.
    pub fn trace(&self, scope: &Scope, explain: impl Fn(EvalError) -> String) -> Traced {
        let mut axis_errors = Vec::new();
        let axes = [("x", &self.x), ("y", &self.y)];
        let given = axes.map(|(name, axis)| {
            [("from", &axis.from), ("to", &axis.to)].map(|(end, formula)| {
                let limit = limit(scope, formula.as_deref()?, axis.log, &explain);
                limit
                    .map_err(|e| axis_errors.push(format!("{name} {end}: {e}")))
                    .ok()
            })
        });
        let page = Page {
            size: [f64::from(self.width), f64::from(self.height)],
            log: [self.x.log, self.y.log],
            given,
        };
        let mut dims = [Shared::default(); 2];
        let mut extents: [Option<Extent>; 2] = [None; 2];
        let (mut arrows, mut complex, mut exact) = (false, false, true);
        let mut traces = Vec::new();
        for curve in &self.curves {
            if curve.formula.trim().is_empty() {
                traces.push(None);
                continue;
            }
            let traced = parse_graph(&curve.formula)
                .map_err(|error| located(&curve.formula, &error))
                .and_then(|graph| {
                    let found = found(scope, &graph, &page).map_err(&explain)?;
                    let (Some(x), Some(y)) = (found.extents[0], found.extents[1]) else {
                        return Err("there is nothing to draw".into());
                    };
                    for k in 0..2 {
                        if let (Some(all), Some(own)) = (dims[k].0, found.dims[k].0)
                            && all != own
                        {
                            return Err(format!(
                                "its {} values are in {}, but the plot's in {}",
                                axes[k].0,
                                unit_text(own),
                                unit_text(all)
                            ));
                        }
                    }
                    for (k, own) in [x, y].into_iter().enumerate() {
                        dims[k].0 = dims[k].0.or(found.dims[k].0);
                        extents[k] = Some(extents[k].map_or(own, |all| all.with(own)));
                    }
                    arrows |= matches!(found.drawing, Drawing::Arrows(_));
                    complex |= found.complex;
                    exact &= matches!(
                        (&graph.shape, &found.drawing),
                        (Shape::Value(_), Drawing::Lines(_))
                    );
                    Ok(Trace {
                        graph,
                        drawing: found.drawing,
                        x,
                        y,
                    })
                });
            traces.push(Some(traced));
        }
        let drawn: Vec<&Trace> = traces.iter().flatten().flatten().collect();
        let names = names(&drawn, complex);
        let written = drawn.iter().find_map(|trace| range_unit(&trace.graph));
        let sizes = [self.width, self.height];
        let mut k = 0;
        let [x, y] = [(names.0, written), (names.1, None)].map(|(name, written)| {
            let (letter, axis) = axes[k];
            let dim = dims[k].0.unwrap_or(Dim::NONE);
            let unit = match axis_unit(axis, dims[k].0) {
                Ok(unit) => unit,
                Err(error) => {
                    axis_errors.push(format!("{letter} unit: {error}"));
                    None
                }
            };
            let fits = |unit: &Unit| units::scale(unit).is_some_and(|s| s.dim == dim);
            let count = (sizes[k] / TICK[k]).max(2.0) as usize;
            let unit = unit.or(written.filter(fits));
            let mut scale = Scale::new(dim, unit, axis.log, count);
            for limit in page.given[k].into_iter().flatten() {
                if !limit.is_plain_zero() && dims[k].0.is_some_and(|dim| dim != limit.dim) {
                    axis_errors.push(format!(
                        "{letter}: a limit is in {}, but the values in {}",
                        unit_text(limit.dim),
                        unit_text(dim)
                    ));
                    break;
                }
            }
            let [mut from, mut to] = page
                .limits(k, dims[k])
                .map(|limit| limit.map(|l| scale.shown(l)));
            if let (Some(a), Some(b)) = (from, to)
                && a >= b
            {
                axis_errors.push(format!("{letter}: the axis ends before it begins"));
                (from, to) = (None, None);
            }
            if extents[k].is_some() || from.is_some() || to.is_some() {
                let data = extents[k].map_or((scale.from, scale.to), |e| {
                    (scale.shown(e.from), scale.shown(e.to))
                });
                // A curve goes from one end of its axis to the other.
                scale.fit(data, (from, to), k == 0 && exact);
            }
            scale.name = match &axis.name {
                Some(name) if name.trim().is_empty() => None,
                Some(name) => Some(Name::Text(name.clone())),
                None => name,
            };
            k += 1;
            scale
        });
        Traced {
            traces,
            x,
            y,
            axis_errors,
            equal: self.equal.unwrap_or(arrows) && !self.x.log && !self.y.log,
        }
    }
}

/// `error` in `text` with where it is, as a formula's is said.
fn located(text: &str, error: &ParseError) -> String {
    let column = text[..error.span.start].chars().count() + 1;
    format!("{error} (column {column})")
}

/// The limit of an axis that `formula` gives; `log` ones are above 0.
fn limit(
    scope: &Scope,
    formula: &str,
    log: bool,
    explain: impl Fn(EvalError) -> String,
) -> Result<Scalar, String> {
    let expr = parse_expr(formula).map_err(|error| located(formula, &error))?;
    let value = scope.value(&expr, &[]).map_err(explain)?;
    match value {
        Value::Scalar(scalar) => match real(scalar) {
            Some(number) if log && number <= 0.0 => {
                Err("a logarithmic axis has only numbers above 0".into())
            }
            Some(number) => Ok(Scalar {
                number: number.into(),
                dim: scalar.dim,
            }),
            None => Err(format!(
                "a limit is a real number, not {}",
                format(&scalar.into(), None)
            )),
        },
        value => Err(format!("a limit is a number, not {}", value.describe())),
    }
}

/// The unit chosen for an axis with values of `dim`.
fn axis_unit(axis: &Axis, dim: Option<Dim>) -> Result<Option<Unit>, String> {
    let Some(text) = &axis.unit else {
        return Ok(None);
    };
    let unit = parse_unit(text).map_err(|error| located(text, &error))?;
    let scale = units::scale(&unit).ok_or_else(|| format!("{unit} is no unit"))?;
    match dim {
        Some(dim) if dim != scale.dim => Err(format!(
            "the values are in {}, which can't be shown in {unit}",
            unit_text(dim)
        )),
        // Nothing drawn yet has a unit.
        None => Ok(None),
        _ => Ok(Some(unit)),
    }
}

/// The unit the end of the range is written in that `graph` goes through: ms for `0..20 ms`.
fn range_unit(graph: &Graph) -> Option<Unit> {
    let Shape::Value(_) = graph.shape else {
        return None;
    };
    let Expr::Range(from, to, _) = &graph.each.as_ref()?.values else {
        return None;
    };
    [to, from].into_iter().find_map(|end| {
        let mut end = &**end;
        while let Expr::Neg(inner) = end {
            end = inner;
        }
        match end {
            Expr::Quantity(_, unit) => Some(unit.clone()),
            _ => None,
        }
    })
}

/// What the axes are called if nothing is said: the variable all curves share and the one
/// curve there is; Re and Im with complex numbers.
fn names(drawn: &[&Trace], complex: bool) -> (Option<Name>, Option<Name>) {
    if complex {
        return (Some(Name::Text("Re".into())), Some(Name::Text("Im".into())));
    }
    let formula = |expr: &Expr| Some(Name::Formula(expr.to_string()));
    if let [trace] = drawn
        && let Shape::Pair(x, y) = &trace.graph.shape
    {
        return (formula(x), formula(y));
    }
    let mut variables = drawn.iter().map(|trace| match &trace.graph {
        Graph {
            shape: Shape::Value(_),
            each: Some(each),
        } => Some(each.name.as_str()),
        _ => None,
    });
    let first = variables.next().flatten();
    let x = first.filter(|_| variables.all(|name| name == first));
    let y = match drawn {
        [trace] => match &trace.graph.shape {
            Shape::Value(value) => formula(value),
            _ => None,
        },
        _ => None,
    };
    (x.map(|name| Name::Formula(name.to_owned())), y)
}

/// The real number `value` is but for rounding, if it is one.
fn real(value: Scalar) -> Option<f64> {
    let number = value.number;
    (number.im.abs() <= ROUNDING * number.norm()).then_some(number.re)
}

fn other(message: impl Into<String>) -> EvalError {
    EvalError::Other(message.into())
}

/// The number a curve needs for each value of `name`.
fn number(value: Value, name: &str) -> Result<Scalar, EvalError> {
    match value {
        Value::Scalar(scalar) => Ok(scalar),
        value => Err(other(format!(
            "a curve needs a number for each {name}, not {}",
            value.describe()
        ))),
    }
}

/// What `graph` draws after the definitions in `scope`.
fn found(scope: &Scope, graph: &Graph, page: &Page) -> Result<Found, EvalError> {
    if let Shape::Arrows(points) = &graph.shape {
        return arrows(scope, points, graph, page);
    }
    let Some(each) = &graph.each else {
        return points(scope, &graph.shape, page);
    };
    // What the shape gives for a value of the variable.
    let at = |t: Scalar| -> Result<[Scalar; 2], EvalError> {
        let names = [(each.name.as_str(), t.into())];
        let value = |expr: &Expr| number(scope.value(expr, &names)?, &each.name);
        match &graph.shape {
            Shape::Pair(x, y) => Ok([value(x)?, value(y)?]),
            Shape::Value(y) => Ok([t, value(y)?]),
            Shape::Arrows(_) => Err(other("arrows are no curve")),
        }
    };
    let mut values = Values::new(at, page);
    let drawing = if let Expr::Range(from, to, None) = &each.values {
        let along_x = matches!(graph.shape, Shape::Value(_));
        let (from, to, dim) = ends(scope, from, to, page.log[0] && along_x)?;
        let log = page.log[0] && along_x;
        let t = |part: f64| match part {
            0.0 => from,
            1.0 => to,
            _ if log => from * (to / from).powf(part),
            _ => from + (to - from) * part,
        };
        let mut sample = |part: f64| {
            let number = t(part).into();
            values.at(Scalar { number, dim })
        };
        let (lines, mut extents) = curve(&mut sample, page)?;
        // The axis has all of the range, gaps and all.
        if along_x && !lines.is_empty() {
            extents[0] = Some(Extent { from, to });
        }
        (Drawing::Lines(lines), extents)
    } else {
        let through = scope.value(&each.values, &[])?;
        if matches!(&through, Value::Matrix(m) if !m.is_vector()) {
            return Err(other(format!(
                "{} goes through a vector, not {}",
                each.name,
                through.describe()
            )));
        }
        let mut points = Vec::new();
        for &t in through.elements() {
            points.extend(values.at(t)?);
        }
        let extents = seen(&points, page, values.dims);
        (Drawing::Points(points), extents)
    };
    let (drawing, extents) = drawing;
    if extents.iter().any(Option::is_none) {
        return Err(values.nothing());
    }
    Ok(Found {
        drawing,
        extents,
        dims: values.dims,
        complex: false,
    })
}

/// The ends of a continuous range and their dimension.
fn ends(scope: &Scope, from: &Expr, to: &Expr, log: bool) -> Result<(f64, f64, Dim), EvalError> {
    let end = |end: &Expr| {
        let value = scope.value(end, &[])?;
        let scalar = match value {
            Value::Scalar(scalar) => scalar,
            value => {
                return Err(other(format!(
                    "a range goes from one number to another, not {}",
                    value.describe()
                )));
            }
        };
        match real(scalar) {
            Some(number) => Ok((number, scalar)),
            None => Err(other("a range goes through real numbers")),
        }
    };
    let ((from, first), (to, last)) = (end(from)?, end(to)?);
    let mut dim = Shared::default();
    if dim.takes(first).and(dim.takes(last)).is_err() {
        return Err(other(format!(
            "a range can't go from {} to {}",
            unit_text(first.dim),
            unit_text(last.dim)
        )));
    }
    if from >= to {
        return Err(other("the range is empty: it ends before it begins"));
    }
    if log && from <= 0.0 {
        return Err(other(
            "the x axis is logarithmic, so the range has to begin above 0",
        ));
    }
    Ok((from, to, dim.0.unwrap_or(Dim::NONE)))
}

/// What a formula gives for its variable, and why it gives nothing where it does.
struct Values<'a, F> {
    f: F,
    page: &'a Page,
    dims: [Shared; 2],
    /// The first error of the evaluation.
    error: Option<EvalError>,
    complex: bool,
    /// Whether a point wasn't above 0 on a logarithmic axis.
    low: bool,
}

impl<'a, F: Fn(Scalar) -> Result<[Scalar; 2], EvalError>> Values<'a, F> {
    fn new(f: F, page: &'a Page) -> Self {
        Values {
            f,
            page,
            dims: [Shared::default(); 2],
            error: None,
            complex: false,
            low: false,
        }
    }

    /// The point for `t`, or none where there is a gap: not real, or no value.
    fn at(&mut self, t: Scalar) -> Result<Option<[f64; 2]>, EvalError> {
        let point = match (self.f)(t) {
            Ok(point) => point,
            // A value may be missing here and there, but not a definition.
            Err(error @ (EvalError::Undefined(_) | EvalError::DefinedBelow { .. })) => {
                return Err(error);
            }
            Err(error) => {
                self.error.get_or_insert(error);
                return Ok(None);
            }
        };
        let (Some(x), Some(y)) = (real(point[0]), real(point[1])) else {
            self.complex = true;
            return Ok(None);
        };
        for (shared, value) in self.dims.iter_mut().zip(point) {
            shared.takes(value)?;
        }
        if !self.page.holds([x, y]) {
            self.low = true;
            return Ok(None);
        }
        Ok(Some([x, y]))
    }

    /// Why there is no point at all.
    fn nothing(&self) -> EvalError {
        if self.complex {
            return other(
                "its values are complex: draw abs(z), arg(z) or Re(z), or the points (Re(z), Im(z))",
            );
        }
        if self.low {
            return other("a logarithmic axis has only numbers above 0");
        }
        let error = self.error.clone();
        error.unwrap_or_else(|| other("there is nothing to draw"))
    }
}

/// How much of the axes `points` take: all of the x axis, and of the y axis what is within the
/// limits given for x, if any is.
fn seen(points: &[[f64; 2]], page: &Page, dims: [Shared; 2]) -> [Option<Extent>; 2] {
    let [from, to] = page.limits(0, dims[0]);
    let within =
        |p: &&[f64; 2]| from.is_none_or(|from| p[0] >= from) && to.is_none_or(|to| p[0] <= to);
    let inside = Extent::of(points.iter().filter(within).map(|p| p[1]));
    [
        Extent::of(points.iter().map(|p| p[0])),
        inside.or_else(|| Extent::of(points.iter().map(|p| p[1]))),
    ]
}

/// The points of a shape without a variable: vectors, or a single pair.
fn points(scope: &Scope, shape: &Shape, page: &Page) -> Result<Found, EvalError> {
    let vector = |value: &Value| match value {
        Value::Matrix(matrix) if !matrix.is_vector() => Err(other(format!(
            "points need vectors, not {}",
            value.describe()
        ))),
        _ => Ok(()),
    };
    let pairs: Vec<[Scalar; 2]> = match shape {
        Shape::Pair(x, y) => {
            let (x, y) = (scope.value(x, &[])?, scope.value(y, &[])?);
            vector(&x)?;
            vector(&y)?;
            if x.elements().len() != y.elements().len() {
                return Err(other(format!(
                    "points need as many x as y values, not {} and {}",
                    x.describe(),
                    y.describe()
                )));
            }
            let pairs = x.elements().iter().zip(y.elements());
            pairs.map(|(&x, &y)| [x, y]).collect()
        }
        Shape::Value(value) => {
            let value = scope.value(value, &[])?;
            vector(&value)?;
            if let Value::Scalar(scalar) = value {
                return Err(other(if real(scalar).is_some() {
                    "a curve needs a variable, such as f(x) for x in 0..10"
                } else {
                    "a complex number is drawn as an arrow: 0 -> z"
                }));
            }
            let elements = value.elements().iter().enumerate();
            elements
                .map(|(i, &y)| [Scalar::real((i + 1) as f64), y])
                .collect()
        }
        Shape::Arrows(_) => Vec::new(),
    };
    let mut at = pairs.iter().copied();
    let next = std::cell::RefCell::new(&mut at);
    let mut values = Values::new(
        |_| {
            let next = next.borrow_mut().next();
            next.ok_or_else(|| other("there is nothing to draw"))
        },
        page,
    );
    let mut points = Vec::new();
    for _ in 0..pairs.len() {
        points.extend(values.at(Scalar::real(0.0))?);
    }
    let extents = seen(&points, page, values.dims);
    if points.is_empty() {
        return Err(values.nothing());
    }
    Ok(Found {
        drawing: Drawing::Points(points),
        extents,
        dims: values.dims,
        complex: false,
    })
}

/// The arrows between `ends`, for each value of the graph's variable if it has one.
fn arrows(scope: &Scope, ends: &[Point], graph: &Graph, page: &Page) -> Result<Found, EvalError> {
    let mut dims = [Shared::default(); 2];
    let mut complex = false;
    let mut arrows = Vec::new();
    let mut chain = |names: &[(&str, Value)]| -> Result<(), EvalError> {
        let mut points = Vec::with_capacity(ends.len());
        for end in ends {
            let (parts, number) = arrow_end(scope, end, names)?;
            complex |= number;
            let mut point = [0.0; 2];
            for k in 0..2 {
                dims[k].takes(parts[k])?;
                point[k] = parts[k].number.re;
            }
            if !page.holds(point) {
                return Err(other("a logarithmic axis has only numbers above 0"));
            }
            points.push(point);
        }
        arrows.extend(points.windows(2).map(|pair| [pair[0], pair[1]]));
        Ok(())
    };
    match &graph.each {
        None => chain(&[])?,
        Some(each) => {
            let through = scope.value(&each.values, &[])?;
            if matches!(&through, Value::Matrix(m) if !m.is_vector()) {
                return Err(other(format!(
                    "{} goes through a vector, not {}",
                    each.name,
                    through.describe()
                )));
            }
            for &value in through.elements() {
                chain(&[(each.name.as_str(), value.into())])?;
            }
        }
    }
    let ends: Vec<[f64; 2]> = arrows.iter().flatten().copied().collect();
    // An arrow is shown whole.
    let extents = [0, 1].map(|k| Extent::of(ends.iter().map(|p| p[k])));
    Ok(Found {
        drawing: Drawing::Arrows(arrows),
        extents,
        dims,
        complex,
    })
}

/// The x and y of an arrow's end, and whether it is a number in the complex plane.
fn arrow_end(
    scope: &Scope,
    end: &Point,
    names: &[(&str, Value)],
) -> Result<([Scalar; 2], bool), EvalError> {
    let coordinate = |scalar: Scalar| match real(scalar) {
        Some(number) => Ok(Scalar {
            number: number.into(),
            dim: scalar.dim,
        }),
        None => Err(other(
            "a point's x and y are real numbers; for an arrow to each number of a vector, \
             write 0 -> z for z in v",
        )),
    };
    let value = match end {
        Point::Pair(x, y) => {
            let mut parts = [Scalar::real(0.0); 2];
            for (part, expr) in parts.iter_mut().zip([x, y]) {
                *part = match scope.value(expr, names)? {
                    Value::Scalar(scalar) => coordinate(scalar)?,
                    value => {
                        return Err(other(format!(
                            "a point's x and y are numbers, not {}",
                            value.describe()
                        )));
                    }
                };
            }
            return Ok((parts, false));
        }
        Point::At(expr) => scope.value(expr, names)?,
    };
    match &value {
        Value::Scalar(zero) if zero.is_plain_zero() => Ok(([*zero; 2], false)),
        Value::Scalar(scalar) => {
            let part = |number: f64| Scalar {
                number: number.into(),
                dim: scalar.dim,
            };
            Ok(([part(scalar.number.re), part(scalar.number.im)], true))
        }
        Value::Matrix(matrix) if matrix.is_vector() && matrix.elements().len() == 2 => {
            let [x, y] = [matrix.elements()[0], matrix.elements()[1]];
            Ok(([coordinate(x)?, coordinate(y)?], false))
        }
        value => Err(other(format!(
            "an arrow's end is a number or a vector of 2, not {}; for an arrow to each number of \
             a vector, write 0 -> z for z in v",
            value.describe()
        ))),
    }
}

/// A sampled place of a curve: how far along its range, from 0 to 1, and the point there.
#[derive(Clone, Copy)]
struct Sample {
    part: f64,
    at: Option<[f64; 2]>,
}

type Lines = Vec<Vec<[f64; 2]>>;

/// The pieces of the curve that `sample` gives points of, and how much of the axes they take.
fn curve(
    sample: &mut dyn FnMut(f64) -> Result<Option<[f64; 2]>, EvalError>,
    page: &Page,
) -> Result<(Lines, [Option<Extent>; 2]), EvalError> {
    let mut samples = Vec::with_capacity(MOST);
    for i in 0..=FIRST {
        let part = i as f64 / FIRST as f64;
        samples.push(Sample {
            part,
            at: sample(part)?,
        });
    }
    let points: Vec<[f64; 2]> = samples.iter().filter_map(|s| s.at).collect();
    // The first steps that a gap begins or ends in.
    let edges: Vec<bool> = samples
        .windows(2)
        .map(|s| s[0].at.is_some() != s[1].at.is_some())
        .collect();
    // The dimension isn't known here; a limit that doesn't fit is reported by the axis.
    let unknown = [Shared::default(); 2];
    let mut poles = [false; 2];
    let mut view = seen(&points, page, unknown);
    for k in 0..2 {
        poles[k] = !page.log[k] && has_pole(sample, &samples, k)?;
        if poles[k] {
            view[k] = middle(points.iter().map(|p| p[k]).collect());
        }
    }
    let [Some(x), Some(y)] = view else {
        return Ok((Vec::new(), view));
    };
    let frame = [0, 1].map(|k| {
        let own = [x, y][k];
        let [from, to] = page.limits(k, unknown[k]);
        let scaled = |v: f64| if page.log[k] { v.log10() } else { v };
        let (from, to) = (from.unwrap_or(own.from), to.unwrap_or(own.to));
        (scaled(from), scaled(to))
    });
    // Where a point is on the page, no further off the frame than its size.
    let place = |at: [f64; 2]| {
        [0, 1].map(|k| {
            let (from, to) = frame[k];
            let value = if page.log[k] { at[k].log10() } else { at[k] };
            let part = if to > from {
                (value - from) / (to - from)
            } else {
                0.5
            };
            part.clamp(-1.0, 2.0) * page.size[k]
        })
    };
    let apart = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());

    // Whether each step, by its first sample, is to be halved again.
    let mut open: Vec<bool> = samples
        .windows(2)
        .map(|s| s[0].at.is_some() || s[1].at.is_some())
        .collect();
    let mut computed = samples.len();
    let mut halvings = 0;
    while halvings < HALVINGS && computed < MOST && open.contains(&true) {
        let mut next = Vec::with_capacity(samples.len() * 2);
        let mut next_open = Vec::with_capacity(samples.len() * 2);
        for (i, pair) in samples.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            next.push(a);
            let part = a.part + (b.part - a.part) / 2.0;
            if !open[i] || computed >= MOST || part <= a.part || part >= b.part {
                next_open.push(open[i]);
                continue;
            }
            computed += 1;
            let middle = Sample {
                part,
                at: sample(part)?,
            };
            next.push(middle);
            match (a.at, middle.at, b.at) {
                (Some(from), Some(at), Some(to)) => {
                    let (from, at, to) = (place(from), place(at), place(to));
                    let straight = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
                    let bends = apart(at, straight) > CLOSE;
                    next_open.extend([bends, bends]);
                }
                // Up to where the gap begins.
                (from, at, to) => {
                    next_open.extend([from.is_some() || at.is_some(), at.is_some() || to.is_some()])
                }
            }
        }
        next.extend(samples.last().copied());
        (samples, open) = (next, next_open);
        halvings += 1;
    }
    // Without all halvings done, only a step longer than half the plot is taken for a jump.
    let jump = match halvings {
        HALVINGS => JUMP,
        8.. => page.size[0].min(page.size[1]) / 2.0,
        _ => f64::INFINITY,
    };

    let mut lines: Lines = Vec::new();
    let mut line: Vec<[f64; 2]> = Vec::new();
    for (i, sample) in samples.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| (samples[i].at, open[i]));
        let jumps = match (before, sample.at) {
            (Some((Some(from), true)), Some(to)) => apart(place(from), place(to)) > jump,
            _ => false,
        };
        if sample.at.is_none() || jumps {
            lines.push(std::mem::take(&mut line));
        }
        line.extend(sample.at);
    }
    lines.push(line);
    // A point alone is no line.
    lines.retain(|line| line.len() > 1);
    // Toward a gap a curve may fall without end, as ln(x) does toward 0: of that, the axes show
    // little.
    let at_edge = |s: &Sample| edges[((s.part * FIRST as f64) as usize).min(FIRST - 1)];
    let shown = |edge: bool| -> Vec<[f64; 2]> {
        let wanted = samples.iter().filter(|s| at_edge(s) == edge);
        wanted.filter_map(|s| s.at).collect()
    };
    let (inner, outer) = (shown(false), shown(true));
    let (inner, outer) = (seen(&inner, page, unknown), seen(&outer, page, unknown));
    let extents = [0, 1].map(|k| match (inner[k], outer[k]) {
        _ if poles[k] => view[k],
        (Some(inner), Some(outer)) => {
            let room = (inner.to - inner.from) / 10.0;
            Some(Extent {
                from: inner.from.min(outer.from.max(inner.from - room)),
                to: inner.to.max(outer.to.min(inner.to + room)),
            })
        }
        (inner, outer) => inner.or(outer),
    });
    Ok((lines, extents))
}

/// Whether the curve has a pole on axis `k`: its largest value among `samples` grows on and
/// on as it is sampled more closely there.
fn has_pole(
    sample: &mut dyn FnMut(f64) -> Result<Option<[f64; 2]>, EvalError>,
    samples: &[Sample],
    k: usize,
) -> Result<bool, EvalError> {
    let size = |s: &Sample| s.at.map(|at| at[k].abs());
    let largest = (0..samples.len())
        .filter_map(|i| Some((i, size(&samples[i])?)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let Some((i, _)) = largest else {
        return Ok(false);
    };
    let mut peak = samples[i];
    let mut before = samples[i.saturating_sub(1)].part;
    let mut after = samples[(i + 1).min(samples.len() - 1)].part;
    let mut earlier = 0.0;
    for round in 0..20 {
        if round == 15 {
            earlier = size(&peak).unwrap_or(0.0);
        }
        let mut best = peak;
        let (low, high) = (before, after);
        for part in [(low + peak.part) / 2.0, (peak.part + high) / 2.0] {
            if part == peak.part {
                continue;
            }
            let next = Sample {
                part,
                at: sample(part)?,
            };
            if size(&next) > size(&best) {
                best = next;
            }
        }
        // The largest is between the places beside it that were tried.
        if best.part < peak.part {
            after = peak.part;
        } else if best.part > peak.part {
            before = peak.part;
        } else {
            before = (low + peak.part) / 2.0;
            after = (peak.part + high) / 2.0;
        }
        peak = best;
    }
    Ok(size(&peak).unwrap_or(0.0) > 1.5 * earlier && earlier > 0.0)
}

/// How much of an axis `values` with a pole should take: their middle, and half of that
/// again beyond it.
fn middle(values: Vec<f64>) -> Option<Extent> {
    let mut values = values;
    values.sort_by(f64::total_cmp);
    let (first, last) = (*values.first()?, *values.last()?);
    let at = |part: usize| values[(values.len() - 1) * part / 10];
    let (low, high) = (at(1), at(9));
    let room = (high - low) / 2.0;
    Some(Extent {
        from: (low - room).max(first),
        to: (high + room).min(last),
    })
}

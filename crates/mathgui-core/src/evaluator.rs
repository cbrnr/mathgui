//! Evaluates a worksheet again and again as it changes, computing only what a change affects.
//!
//! What a region gives depends on its text and on the definitions its names stand for, those of
//! a function on the ones above the function. Every definition computed gets a number of its own,
//! and a region whose text and whose definitions' numbers are those of the last evaluation gives
//! what it gave then, its definition with its number, wherever it is on the page. What fails is
//! computed again each time: why it fails can depend on what is defined further down.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::ast::Statement;
use crate::eval::{Definition, EvalError, Reason, Scope};
use crate::parse::{ParseError, Placed, parse_expr, parse_graph, parse_placed};
use crate::plot::{Axis, Plot, Traced};
use crate::value::Value;
use crate::worksheet::{Content, Outcome, Results, Worksheet};

/// How much stack a thread needs that evaluates worksheets, more than it gets by default: a
/// formula is walked with a call for each level of its tree, a long sum one for each term.
pub const STACK: usize = 32 << 20;

/// Evaluates worksheets, and remembers what the last one gave.
#[derive(Debug, Default)]
pub struct Evaluator {
    known: HashMap<Key, Known>,
    /// The number of the last definition computed.
    last: u64,
    computed: usize,
}

/// All that decides what a region gives.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    text: String,
    /// The number of the definition each name in it stands for, in the order of the names.
    uses: Vec<Option<u64>>,
}

/// What a region gave.
#[derive(Clone, Debug)]
enum Known {
    Math {
        value: Option<Value>,
        /// What it defined, and the definition's number.
        made: Option<(Definition, u64)>,
    },
    Plot(Arc<Traced>),
}

/// The definitions made so far, each with its number.
struct Numbered {
    scope: Scope,
    /// By the definitions' places in the scope.
    numbers: Vec<u64>,
}

impl Numbered {
    /// What decides what a region with `text` that uses `names` gives.
    fn key(&self, text: String, names: &[String]) -> Key {
        let number = |name: &String| self.numbers.get(self.scope.place(name)?).copied();
        Key {
            text,
            uses: names.iter().map(number).collect(),
        }
    }
}

impl Evaluator {
    /// Evaluates the math regions and plots of `worksheet` in its order, each after the
    /// definitions before it; empty formulas are left out. `None` if `canceled` was set
    /// meanwhile; what was computed until then is remembered.
    pub fn evaluate(
        &mut self,
        worksheet: &Worksheet,
        canceled: &Arc<AtomicBool>,
    ) -> Option<Results> {
        self.computed = 0;
        let mut used = HashMap::new();
        let results = self.regions(worksheet, canceled, &mut used);
        if results.is_some() {
            self.known = used;
        } else {
            self.known.extend(used);
        }
        results
    }

    /// How many regions the last evaluation computed; the others gave what they gave before.
    pub fn computed(&self) -> usize {
        self.computed
    }

    fn regions(
        &mut self,
        worksheet: &Worksheet,
        canceled: &Arc<AtomicBool>,
        used: &mut HashMap<Key, Known>,
    ) -> Option<Results> {
        let order = worksheet.order();
        // Of the formulas that aren't empty, the statement, with its places and without, or why
        // there is none.
        let parsed: Vec<Option<Result<(Placed, Statement), ParseError>>> = order
            .iter()
            .map(|&region| match &worksheet.regions[region].content {
                Content::Math(text) if !text.trim().is_empty() => {
                    Some(parse_placed(text).map(|placed| {
                        let (statement, _) = placed.clone().split();
                        (placed, statement)
                    }))
                }
                _ => None,
            })
            .collect();
        let defined_after = |at: usize, name: &str| {
            parsed[at + 1..].iter().any(|statement| {
                matches!(statement, Some(Ok((_, Statement::Define { name: n, .. }))) if n == name)
            })
        };
        let explain = |at: usize, error: EvalError| match error.reason {
            Reason::Undefined(name) if defined_after(at, &name) => {
                format!("{name} is defined only further down")
            }
            reason => reason.to_string(),
        };
        let mut so_far = Numbered {
            scope: Scope::until(canceled.clone()),
            numbers: Vec::new(),
        };
        let mut results = Results::default();
        for (at, (&region, statement)) in order.iter().zip(&parsed).enumerate() {
            if canceled.load(Ordering::Relaxed) {
                return None;
            }
            if let Content::Plot(plot) = &worksheet.regions[region].content {
                let traced = self.plot(plot, &so_far, used, |error| explain(at, error));
                results.plots.push((region, traced));
            }
            let (statement, result, place) = match statement {
                None => continue,
                Some(Ok((placed, statement))) => {
                    let result = self.statement(placed, statement, &mut so_far, used);
                    let place = result.as_ref().err().and_then(|error| error.place.clone());
                    let result = result.map_err(|error| explain(at, error));
                    (Some(statement.clone()), result, place)
                }
                Some(Err(error)) => (None, Err(error.to_string()), Some(error.span.clone())),
            };
            let defined = match &statement {
                Some(Statement::Define { name, params, .. })
                    if params.is_empty() && result.is_ok() =>
                {
                    match so_far.scope.definition(name) {
                        Some(Definition::Value(value)) => Some(value.clone()),
                        _ => None,
                    }
                }
                _ => None,
            };
            results.outcomes.push(Outcome {
                region,
                statement,
                result,
                defined,
                place,
            });
        }
        // The last region may have been canceled.
        (!canceled.load(Ordering::Relaxed)).then_some(results)
    }

    /// What the last evaluation, or this one, had for `key`, taken over into `used`.
    fn recall<'a>(&mut self, key: &Key, used: &'a mut HashMap<Key, Known>) -> Option<&'a Known> {
        if let Some((key, known)) = self.known.remove_entry(key) {
            used.insert(key, known);
        }
        used.get(key)
    }

    /// What `statement` gives; `placed` is the same with its places.
    fn statement(
        &mut self,
        placed: &Placed,
        statement: &Statement,
        so_far: &mut Numbered,
        used: &mut HashMap<Key, Known>,
    ) -> Result<Option<Value>, EvalError> {
        let mut names = Vec::new();
        statement.expr().names(&mut |name| names.push(name.into()));
        let key = so_far.key(statement.to_string(), &names);
        let defines = match statement {
            Statement::Define { name, .. } => Some(name),
            _ => None,
        };
        if let Some(Known::Math { value, made }) = self.recall(&key, used) {
            if let (Some(name), Some((definition, number))) = (defines, made) {
                so_far.scope.define(name, definition.clone());
                so_far.numbers.push(*number);
            }
            return Ok(value.clone());
        }
        self.computed += 1;
        let value = so_far
            .scope
            .run_placed(&placed.statement, placed.shown.as_ref());
        let made = defines
            .and_then(|name| so_far.scope.definition(name))
            .cloned();
        let made = made.map(|definition| {
            self.last += 1;
            so_far.numbers.push(self.last);
            (definition, self.last)
        });
        let value = value?;
        let known = Known::Math {
            value: value.clone(),
            made,
        };
        used.insert(key, known);
        Ok(value)
    }

    fn plot(
        &mut self,
        plot: &Plot,
        so_far: &Numbered,
        used: &mut HashMap<Key, Known>,
        explain: impl Fn(EvalError) -> String,
    ) -> Arc<Traced> {
        let mut names: Vec<String> = Vec::new();
        for curve in &plot.curves {
            if let Ok(graph) = parse_graph(&curve.formula) {
                graph.names(&mut |name| names.push(name.into()));
            }
        }
        let of_axis = |axis: &Axis| [axis.from.clone(), axis.to.clone(), axis.step.clone()];
        for formula in [&plot.x, &plot.y].into_iter().flat_map(of_axis).flatten() {
            if let Ok(formula) = parse_expr(&formula) {
                formula.names(&mut |name| names.push(name.into()));
            }
        }
        // `@` begins no formula.
        let text = format!("@{}x{}\n{}", plot.width, plot.height, plot.lines());
        let key = so_far.key(text, &names);
        if let Some(Known::Plot(traced)) = self.recall(&key, used) {
            return traced.clone();
        }
        self.computed += 1;
        let traced = Arc::new(plot.trace(&so_far.scope, explain));
        if traced.errors().is_empty() {
            used.insert(key, Known::Plot(traced.clone()));
        }
        traced
    }
}

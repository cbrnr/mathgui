//! What is wrong with a function's body whatever the function is called with, found as it is
//! defined: a body sees only the definitions above the function, so a name that stands for
//! nothing there never will, nor does a parameter become a function. Every part is looked at,
//! also the cases of a piecewise definition that a call might not get to. What depends on the
//! values, as units do, only a call tells.

use crate::ast::{Condition, Expr, Index};
use crate::value::{Scalar, Value};

use super::{Context, Definition, EvalError, Scope};

impl Scope {
    /// Whether the names in `body`, the body of `function`, stand for what they are used as.
    pub(super) fn check_function(
        &self,
        function: &str,
        params: &[String],
        body: &Expr,
    ) -> Result<(), EvalError> {
        let params: Vec<_> = params.iter().map(|name| local(name)).collect();
        self.check_names(
            body,
            Context {
                before: self.definitions.len(),
                params: &params,
                function: Some(function),
            },
        )
    }

    fn check_names(&self, expr: &Expr, context: Context) -> Result<(), EvalError> {
        let check = |expr: &Expr| self.check_names(expr, context);
        // An expression with variables of its own, which hide others of their names.
        let within = |expr: &Expr, names: &[&str]| {
            let mut params = context.params.to_vec();
            params.extend(names.iter().map(|name| local(name)));
            let inner = Context {
                params: &params,
                ..context
            };
            self.check_names(expr, inner)
        };
        match expr {
            Expr::Placed(place, inner) => check(inner).map_err(|error| error.at(place)),
            Expr::Number(_) | Expr::Imaginary(_) => Ok(()),
            Expr::Name(name) => self.check_variable(name, context),
            Expr::Neg(inner) | Expr::Factorial(inner) | Expr::Quantity(inner, _) => check(inner),
            Expr::Binary(_, left, right) => {
                check(left)?;
                check(right)
            }
            Expr::Call(name, args) | Expr::CallEach(name, args) => {
                self.callable(name, args.len(), context)?;
                args.iter().try_for_each(check)
            }
            Expr::Matrix(rows) => rows.iter().flatten().try_for_each(check),
            Expr::Loops(element, loops) => {
                loops.iter().try_for_each(|each| check(&each.values))?;
                let names: Vec<&str> = loops.iter().map(|each| each.name.as_str()).collect();
                within(element, &names)
            }
            Expr::Big(_, term, each) => {
                check(&each.values)?;
                within(term, &[&each.name])
            }
            Expr::Over(_, of, span) => {
                check(&span.from)?;
                check(&span.to)?;
                within(of, &[&span.name])
            }
            Expr::Derivative(of, by) => {
                self.check_variable(&by.name, context)?;
                within(of, &[&by.name])
            }
            Expr::Range(from, to, step) => {
                check(from)?;
                check(to)?;
                step.as_deref().map_or(Ok(()), check)
            }
            Expr::Index(value, indexes) => {
                check(value)?;
                indexes.iter().try_for_each(|index| match index {
                    Index::At(index) => check(index),
                    Index::All => Ok(()),
                })
            }
            Expr::Piecewise { cases, otherwise } => {
                for case in cases {
                    self.check_condition(&case.condition, context)?;
                    check(&case.value)?;
                }
                otherwise.as_deref().map_or(Ok(()), check)
            }
        }
    }

    fn check_condition(&self, condition: &Condition, context: Context) -> Result<(), EvalError> {
        match condition {
            Condition::Compare(first, rest) => {
                self.check_names(first, context)?;
                rest.iter()
                    .try_for_each(|(_, value)| self.check_names(value, context))
            }
            Condition::Not(inner) => self.check_condition(inner, context),
            Condition::And(left, right) | Condition::Or(left, right) => {
                self.check_condition(left, context)?;
                self.check_condition(right, context)
            }
        }
    }

    /// Whether `name` is a variable or constant. One whose own definition fails is: the error
    /// is there.
    fn check_variable(&self, name: &str, context: Context) -> Result<(), EvalError> {
        let is_local = context.params.iter().any(|(param, _)| *param == name);
        let found = self.lookup(name, context.before);
        if !is_local && matches!(found, Some((_, Definition::Failed))) {
            return Ok(());
        }
        self.variable(name, context).map(drop)
    }
}

/// A parameter or a loop's variable; its value counts for nothing here.
fn local(name: &str) -> (&str, Value) {
    (name, Scalar::real(0.0).into())
}

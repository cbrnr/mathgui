//! The meaning of a formula: expressions and the statements a math region holds. Text mode
//! and graphical mode both read formulas into these; parentheses are not kept, as the tree
//! already says what belongs together.

use std::ops::Range;

/// A binary operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    /// `5∠30°`: a complex number by its magnitude and its angle.
    Polar,
    /// `v .+ 1`: to each element, and `v .- 1`.
    EachAdd,
    EachSub,
    /// `v .* w`: each element of one by that of the other.
    EachMul,
    /// `v ./ w`.
    EachDiv,
    /// `v.^2`.
    EachPow,
}

/// An expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// A number as written: finite and not negative (`-2` is `Neg(2)`).
    Number(f64),
    /// An imaginary number, a number with `i` or `j` right after it: `4i`, `1j`, `2.5e3i`.
    Imaginary(f64),
    /// A variable or constant: `x`, `x_1`, `π`.
    Name(String),
    Neg(Box<Expr>),
    /// `n!`: the product of the whole numbers up to `n`.
    Factorial(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    /// A number with its unit: `5 m`, `9.81 m/s^2`, `4i Ω`; or an expression in parentheses
    /// with one, `(3 + 4i) Ω`. The parentheses aren't kept: any other expression than an
    /// [`Expr::Number`], an [`Expr::Imaginary`] or an [`Expr::Matrix`] had them.
    Quantity(Box<Expr>, Unit),
    /// A function applied to arguments: `sin(x)`, `f(a, b)`.
    Call(String, Vec<Expr>),
    /// A function applied to each element of its arguments: `sin.(v)`.
    CallEach(String, Vec<Expr>),
    /// `[1, 2; 3, 4]`: the elements of each row, as many in each (at least one).
    Matrix(Vec<Vec<Expr>>),
    /// `[t^2 for t in 0..10]`: a column of what the element gives for each value its loop
    /// goes through; with two loops a matrix, the first going down, the second across.
    Loops(Box<Expr>, Vec<Loop>),
    /// `sum(k^2 for k in 1..n)`, `product(…)`: what the expression gives for each value its
    /// loop goes through, added up or multiplied.
    Big(Big, Box<Expr>, Box<Loop>),
    /// `integral(t^2 for t in 0..10 s)`, `root(cos(x) - x for x in 0..1)`: what is found of the
    /// expression over all the numbers from one end to the other.
    Over(Over, Box<Expr>, Box<Span>),
    /// `derivative(s(t), t)`, `derivative(s(t), t, 2)`: how fast the expression changes with
    /// a variable, at the value that one has.
    Derivative(Box<Expr>, Variable),
    /// `0..10 step 0.1`: a column of numbers from the first up to the second, 1 apart or as
    /// far as the third says.
    Range(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    /// An element: `v[1]`, or `A[1, 2]` by its row and column, from 1; or several: `v[2..4]`,
    /// `A[1, ..]`.
    Index(Box<Expr>, Vec<Index>),
    /// `{0 if x < 0; x otherwise}`: the value of the first case whose condition holds (at
    /// least one case), or the one `otherwise`.
    Piecewise {
        cases: Vec<Case>,
        otherwise: Option<Box<Expr>>,
    },
    /// An expression with its place in the text it was read from: the bytes to mark where it
    /// fails, the sign of a sum or difference, the name of a call, all of any other. Only
    /// [`crate::parse::parse_placed`] gives these, for the evaluator to say where an error is.
    Placed(Range<usize>, Box<Expr>),
}

/// What joins the terms of a sum or the factors of a product, drawn as a big sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Big {
    Sum,
    Product,
}

impl Big {
    pub const ALL: [Big; 2] = [Big::Sum, Big::Product];

    /// The function that text mode writes, `sum` or `product`; of a vector, it joins the
    /// elements.
    pub fn name(self) -> &'static str {
        match self {
            Big::Sum => "sum",
            Big::Product => "product",
        }
    }

    /// The sign it is typeset as: ∑ or ∏, not the letters Σ and Π.
    pub fn sign(self) -> char {
        match self {
            Big::Sum => '\u{2211}',
            Big::Product => '\u{220F}',
        }
    }

    /// The operator between the terms or factors.
    pub fn op(self) -> Op {
        match self {
            Big::Sum => Op::Add,
            Big::Product => Op::Mul,
        }
    }

    /// The one that the function `name` writes.
    pub fn named(name: &str) -> Option<Big> {
        Big::ALL.into_iter().find(|big| big.name() == name)
    }
}

/// What is found of an expression over a continuous range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Integral,
    /// Where it is 0, the place nearest to the range's start.
    Root,
}

impl Over {
    pub const ALL: [Over; 2] = [Over::Integral, Over::Root];

    /// The function that text mode writes.
    pub fn name(self) -> &'static str {
        match self {
            Over::Integral => "integral",
            Over::Root => "root",
        }
    }

    /// The one that the function `name` writes.
    pub fn named(name: &str) -> Option<Over> {
        Over::ALL.into_iter().find(|over| over.name() == name)
    }
}

/// The function that text mode writes for [`Expr::Derivative`].
pub const DERIVATIVE: &str = "derivative";

/// The highest order of a derivative: further ones have too few right digits.
pub const MAX_ORDER: u32 = 4;

/// All the numbers a variable goes through: `for t in 0..10 s`.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub name: String,
    pub from: Expr,
    pub to: Expr,
}

/// What a derivative is with respect to, and its order, from 1 to [`MAX_ORDER`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub order: u32,
}

/// Which elements, rows or columns an index takes.
#[derive(Clone, Debug, PartialEq)]
pub enum Index {
    /// The one at a number, or those at the numbers of a vector.
    At(Expr),
    /// All: `..`.
    All,
}

/// What a loop goes through: `for t in 0..10`.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub name: String,
    pub values: Expr,
}

impl Loop {
    /// Hands `take` every name in it, as [`Expr::names`] does.
    pub fn names(&self, take: &mut impl FnMut(&str)) {
        take(&self.name);
        self.values.names(take);
    }
}

/// A case of a piecewise definition: `0 if x < 0`.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub value: Expr,
    pub condition: Condition,
}

/// What a case of a piecewise definition asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    /// `x < 1`, or a chain that goes one way, `0 <= x < 1`: the first value, and each
    /// further one with its comparison to the value before it (at least one).
    Compare(Box<Expr>, Vec<(Comparison, Expr)>),
    Not(Box<Condition>),
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
}

impl Condition {
    /// Hands `take` each value compared, in the order of the text.
    fn each_inner(&mut self, take: &mut impl FnMut(&mut Expr)) {
        match self {
            Condition::Compare(first, rest) => {
                take(first);
                rest.iter_mut().for_each(|(_, value)| take(value));
            }
            Condition::Not(inner) => inner.each_inner(take),
            Condition::And(left, right) | Condition::Or(left, right) => {
                left.each_inner(take);
                right.each_inner(take);
            }
        }
    }

    /// Hands `take` every name in it, as [`Expr::names`] does.
    pub fn names(&self, take: &mut impl FnMut(&str)) {
        match self {
            Condition::Compare(first, rest) => {
                first.names(take);
                rest.iter().for_each(|(_, value)| value.names(take));
            }
            Condition::Not(inner) => inner.names(take),
            Condition::And(left, right) | Condition::Or(left, right) => {
                left.names(take);
                right.names(take);
            }
        }
    }
}

/// How two values compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl Comparison {
    /// The comparison as text mode writes it, and the character it is typeset as.
    pub fn signs(self) -> (&'static str, char) {
        match self {
            Comparison::Equal => ("=", '='),
            Comparison::NotEqual => ("!=", '\u{2260}'),
            Comparison::Less => ("<", '<'),
            Comparison::LessEqual => ("<=", '\u{2264}'),
            Comparison::Greater => (">", '>'),
            Comparison::GreaterEqual => (">=", '\u{2265}'),
        }
    }
}

impl Expr {
    /// Hands `take` every name in it, those of functions and of its own variables too, some
    /// perhaps more than once.
    pub fn names(&self, take: &mut impl FnMut(&str)) {
        let mut all = |exprs: &[Expr]| exprs.iter().for_each(|e| e.names(take));
        match self {
            Expr::Number(_) | Expr::Imaginary(_) => {}
            Expr::Name(name) => take(name),
            Expr::Neg(inner)
            | Expr::Factorial(inner)
            | Expr::Quantity(inner, _)
            | Expr::Placed(_, inner) => {
                inner.names(take);
            }
            Expr::Binary(_, left, right) => {
                left.names(take);
                right.names(take);
            }
            Expr::Call(name, args) | Expr::CallEach(name, args) => {
                all(args);
                take(name);
            }
            Expr::Matrix(rows) => rows.iter().for_each(|row| all(row)),
            Expr::Loops(element, loops) => {
                element.names(take);
                loops.iter().for_each(|each| each.names(take));
            }
            Expr::Big(_, term, each) => {
                term.names(take);
                each.names(take);
            }
            Expr::Over(_, of, span) => {
                of.names(take);
                take(&span.name);
                span.from.names(take);
                span.to.names(take);
            }
            Expr::Derivative(of, by) => {
                of.names(take);
                take(&by.name);
            }
            Expr::Range(from, to, step) => {
                from.names(take);
                to.names(take);
                if let Some(step) = step {
                    step.names(take);
                }
            }
            Expr::Index(value, indexes) => {
                value.names(take);
                for index in indexes {
                    if let Index::At(index) = index {
                        index.names(take);
                    }
                }
            }
            Expr::Piecewise { cases, otherwise } => {
                for case in cases {
                    case.value.names(take);
                    case.condition.names(take);
                }
                if let Some(value) = otherwise {
                    value.names(take);
                }
            }
        }
    }

    /// Hands `take` each expression right inside this one, in the order of the text.
    pub(crate) fn each_inner(&mut self, take: &mut impl FnMut(&mut Expr)) {
        match self {
            Expr::Number(_) | Expr::Imaginary(_) | Expr::Name(_) => {}
            Expr::Neg(inner)
            | Expr::Factorial(inner)
            | Expr::Quantity(inner, _)
            | Expr::Derivative(inner, _)
            | Expr::Placed(_, inner) => take(inner),
            Expr::Binary(_, left, right) => {
                take(left);
                take(right);
            }
            Expr::Call(_, args) | Expr::CallEach(_, args) => args.iter_mut().for_each(take),
            Expr::Matrix(rows) => rows.iter_mut().flatten().for_each(take),
            Expr::Loops(element, loops) => {
                take(element);
                loops.iter_mut().for_each(|each| take(&mut each.values));
            }
            Expr::Big(_, term, each) => {
                take(term);
                take(&mut each.values);
            }
            Expr::Over(_, of, span) => {
                take(of);
                take(&mut span.from);
                take(&mut span.to);
            }
            Expr::Range(from, to, step) => {
                take(from);
                take(to);
                if let Some(step) = step {
                    take(step);
                }
            }
            Expr::Index(value, indexes) => {
                take(value);
                for index in indexes {
                    if let Index::At(index) = index {
                        take(index);
                    }
                }
            }
            Expr::Piecewise { cases, otherwise } => {
                for case in cases {
                    take(&mut case.value);
                    case.condition.each_inner(take);
                }
                if let Some(value) = otherwise {
                    take(value);
                }
            }
        }
    }

    /// Takes the places ([`Expr::Placed`]) out of the expression and puts them into `places`,
    /// each before those inside it: expressions that are equal have as many, in the same order.
    pub(crate) fn take_places(&mut self, places: &mut Vec<Range<usize>>) {
        while let Expr::Placed(place, inner) = self {
            places.push(place.clone());
            let inner = std::mem::replace(&mut **inner, Expr::Number(0.0));
            *self = inner;
        }
        self.each_inner(&mut |inner| inner.take_places(places));
    }

    /// The expression without its places.
    pub(crate) fn without_places(mut self) -> Expr {
        self.take_places(&mut Vec::new());
        self
    }

    pub fn name(name: &str) -> Expr {
        Expr::Name(name.to_owned())
    }

    pub fn binary(op: Op, left: Expr, right: Expr) -> Expr {
        Expr::Binary(op, Box::new(left), Box::new(right))
    }

    pub fn quantity(number: Expr, unit: Unit) -> Expr {
        Expr::Quantity(Box::new(number), unit)
    }
}

/// A unit as written: units by name, a prefix included (`km`, `°C`), each raised to a
/// whole power, those with a power not below 0 first (`kg*m/s^2` is kg¹ m¹ s⁻²). See
/// [`crate::units`] for the names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub factors: Vec<(String, i32)>,
}

impl Unit {
    /// The unit of `factors`, put in order: those with a power not below 0 first, each
    /// group in the order given.
    pub fn new(factors: Vec<(String, i32)>) -> Unit {
        let (mut up, down): (Vec<_>, Vec<_>) = factors.into_iter().partition(|f| f.1 >= 0);
        up.extend(down);
        Unit { factors: up }
    }

    /// One unit, to the first power: `m`.
    pub fn named(name: &str) -> Unit {
        Unit {
            factors: vec![(name.to_owned(), 1)],
        }
    }
}

impl std::ops::Neg for Expr {
    type Output = Expr;

    fn neg(self) -> Expr {
        Expr::Neg(Box::new(self))
    }
}

/// What a formula of a plot draws ([`crate::plot`]): `u(t) for t in 0..20 ms`.
#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub shape: Shape,
    /// What the shape is drawn for, if it has a variable of its own.
    pub each: Option<Loop>,
}

/// What a [`Graph`] draws for each value of its variable.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A value over the variable, or a vector over its indexes.
    Value(Expr),
    /// `(x, y)`: a point, or for two vectors a point for each pair of elements.
    Pair(Expr, Expr),
    /// `0 -> Z_R -> Z`: arrows from each point to the next (at least two points).
    Arrows(Vec<Point>),
}

/// An end of an arrow.
#[derive(Clone, Debug, PartialEq)]
pub enum Point {
    /// A number in the complex plane, or a vector of two real elements.
    At(Expr),
    /// `(x, y)`.
    Pair(Expr, Expr),
}

impl Shape {
    /// The shape without the places in its expressions.
    pub(crate) fn without_places(self) -> Shape {
        match self {
            Shape::Value(value) => Shape::Value(value.without_places()),
            Shape::Pair(x, y) => Shape::Pair(x.without_places(), y.without_places()),
            Shape::Arrows(points) => Shape::Arrows(
                points
                    .into_iter()
                    .map(|point| match point {
                        Point::At(value) => Point::At(value.without_places()),
                        Point::Pair(x, y) => Point::Pair(x.without_places(), y.without_places()),
                    })
                    .collect(),
            ),
        }
    }
}

impl Graph {
    /// Hands `take` every name in it, as [`Expr::names`] does.
    pub fn names(&self, take: &mut impl FnMut(&str)) {
        let mut pair = |x: &Expr, y: &Expr| {
            x.names(take);
            y.names(take);
        };
        match &self.shape {
            Shape::Value(value) => value.names(take),
            Shape::Pair(x, y) => pair(x, y),
            Shape::Arrows(points) => {
                for point in points {
                    match point {
                        Point::At(value) => value.names(take),
                        Point::Pair(x, y) => {
                            x.names(take);
                            y.names(take);
                        }
                    }
                }
            }
        }
        if let Some(each) = &self.each {
            each.names(take);
        }
    }
}

/// How a value is shown: what follows the `=`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Form {
    /// By magnitude and angle (`= ∠`), not by real and imaginary part.
    pub polar: bool,
    /// The unit asked for (`= km/h`, `= ∠ kΩ`).
    pub unit: Option<Unit>,
}

impl Form {
    /// Whether nothing is asked for: a plain `=`.
    pub fn is_plain(&self) -> bool {
        !self.polar && self.unit.is_none()
    }
}

impl From<Option<Unit>> for Form {
    fn from(unit: Option<Unit>) -> Form {
        Form { polar: false, unit }
    }
}

/// What a math region says.
#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    /// `x := 5` defines a variable, `f(x, y) := x*y` a function. A variable's definition
    /// may show its value too: `shown` is `Some` for `x := 5 m + 3 m =`, with the unit for
    /// `v := 1 m/s = km/h`, in polar form for `Z := 3 + 4i = ∠`.
    Define {
        name: String,
        params: Vec<String>,
        body: Expr,
        shown: Option<Form>,
    },
    /// `expr =` shows the value of `expr`; `expr = km/h` shows it in a unit, `expr = ∠` in
    /// polar form.
    Evaluate(Expr, Form),
    /// An expression on its own, shown but not evaluated for a result.
    Expr(Expr),
}

impl Statement {
    /// Takes the places out of its expression, as [`Expr::take_places`] does.
    pub(crate) fn take_places(&mut self, places: &mut Vec<Range<usize>>) {
        match self {
            Statement::Define { body, .. } => body.take_places(places),
            Statement::Evaluate(expr, _) | Statement::Expr(expr) => expr.take_places(places),
        }
    }

    /// The expression it defines something as, or shows.
    pub fn expr(&self) -> &Expr {
        match self {
            Statement::Define { body, .. } => body,
            Statement::Evaluate(expr, _) | Statement::Expr(expr) => expr,
        }
    }

    /// How the statement shows its value, if it does: in `km/h` for `v = km/h`.
    pub fn form(&self) -> Option<&Form> {
        match self {
            Statement::Define {
                shown: Some(form), ..
            }
            | Statement::Evaluate(_, form) => Some(form),
            _ => None,
        }
    }
}

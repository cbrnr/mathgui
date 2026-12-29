//! MathCAD's expression trees as MathGUI's syntax trees.

use std::collections::{HashMap, HashSet};

use roxmltree::{Document, Node};

use super::package::{child, elements};
use crate::ast::{
    Big, Case, Comparison, Condition, Expr, Form, Index, Loop, MAX_ORDER, Op, Over, Span,
    Statement, Unit, Variable,
};
use crate::builtins;
use crate::parse::{is_word, parse};
use crate::units;

/// What a math region gives.
pub(super) enum Formula {
    /// A math region's text: a definition, or an expression with its value.
    Math(String),
    /// A math region's text that asks for no value.
    Expr(String),
    /// An equation that is only shown, for inline math in a text.
    Shown(String),
    /// Nothing to keep: an empty region, or the definition of a unit MathGUI knows.
    Nothing,
}

/// Why a formula wasn't imported.
pub(super) type Problem = String;

pub(super) fn problem<T>(why: impl Into<String>) -> Result<T, Problem> {
    Err(why.into())
}

/// Translates a worksheet's formulas, in the order they are evaluated.
#[derive(Default)]
pub(super) struct Translator {
    /// The names given to the file's names (their text and subscript).
    names: HashMap<(String, String), String>,
    taken: HashSet<String>,
    /// The names defined so far.
    defined: HashSet<String>,
    /// The range variables' ranges ([`Expr::Range`]), by their name here.
    pub ranges: HashMap<String, Expr>,
    /// The names whose functions are applied to each element: range variables, and what
    /// was made from them.
    spread: HashSet<String>,
    /// A range variable, and the name it has in the curve being translated.
    renamed: Option<(String, String)>,
    /// The index of a vector's first element in the file: 0, or what it is set to.
    origin: f64,
    /// Whether `g`, MathCAD's constant, is used but never defined.
    gravity: bool,
    defines_g: bool,
}

/// The text of an `id`, and its subscript.
fn parts_of(id: Node<'_, '_>) -> (String, String) {
    let mut base = String::new();
    let mut subscript = String::new();
    for node in id.descendants().filter(Node::is_text) {
        let inside = node.ancestors().any(|a| a.tag_name().name() == "Subscript");
        let text = node.text().unwrap_or_default().trim();
        if inside {
            subscript.push_str(text);
        } else {
            base.push_str(text);
        }
    }
    (base, subscript)
}

fn label<'a>(id: Node<'a, '_>) -> &'a str {
    id.attribute("labels").unwrap_or_default()
}

fn tag<'a>(node: Node<'a, '_>) -> &'a str {
    node.tag_name().name()
}

/// The operator of an `apply`, and its arguments.
fn applied<'a, 'i>(node: Node<'a, 'i>) -> Result<(Node<'a, 'i>, Vec<Node<'a, 'i>>), Problem> {
    let mut children = elements(node);
    let Some(operator) = children.next() else {
        return problem("an empty formula");
    };
    Ok((operator, children.collect()))
}

/// The two of `nodes`.
fn two<'a, 'i>(nodes: &[Node<'a, 'i>]) -> Result<[Node<'a, 'i>; 2], Problem> {
    match nodes {
        [a, b] => Ok([*a, *b]),
        _ => problem("a formula that isn't complete"),
    }
}

fn one<'a, 'i>(nodes: &[Node<'a, 'i>]) -> Result<Node<'a, 'i>, Problem> {
    match nodes {
        [a] => Ok(*a),
        _ => problem("a formula that isn't complete"),
    }
}

fn first<'a, 'i>(node: Node<'a, 'i>) -> Result<Node<'a, 'i>, Problem> {
    match elements(node).next() {
        Some(first) => Ok(first),
        None => problem("a formula that isn't complete"),
    }
}

fn part<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Result<Node<'a, 'i>, Problem> {
    match child(node, name) {
        Some(part) => first(part),
        None => problem("a formula that isn't complete"),
    }
}

/// The unit `node` writes, if it holds only units.
fn unit_of(node: Node<'_, '_>) -> Option<Vec<(String, i32)>> {
    match tag(node) {
        "id" if label(node) == "UNIT" => {
            let (mut name, subscript) = parts_of(node);
            name.push_str(&subscript);
            units::is_unit(&name).then(|| vec![(name, 1)])
        }
        "parens" => unit_of(elements(node).next()?),
        "apply" => {
            let (operator, args) = applied(node).ok()?;
            match (tag(operator), args.as_slice()) {
                ("mult", [a, b]) | ("scale", [a, b]) => {
                    let mut unit = unit_of(*a)?;
                    unit.extend(unit_of(*b)?);
                    Some(unit)
                }
                ("div", [a, b]) => {
                    // `1/min` is a unit too.
                    let one = tag(*a) == "real" && a.text().map(str::trim) == Some("1");
                    let mut unit = if one { Vec::new() } else { unit_of(*a)? };
                    unit.extend(unit_of(*b)?.into_iter().map(|(n, p)| (n, -p)));
                    Some(unit)
                }
                ("pow", [a, b]) => {
                    let (power, sign) = match tag(*b) {
                        "apply" => {
                            let (operator, args) = applied(*b).ok()?;
                            (tag(operator) == "neg").then_some(())?;
                            (*args.first()?, -1)
                        }
                        _ => (*b, 1),
                    };
                    (tag(power) == "real").then_some(())?;
                    let power: i32 = power.text()?.trim().parse().ok()?;
                    let unit = unit_of(*a)?.into_iter();
                    Some(unit.map(|(n, p)| (n, sign * power * p)).collect())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// `value` with the unit of `factors`, whose powers of one name are joined.
fn quantity(value: Expr, factors: Vec<(String, i32)>) -> Expr {
    match value {
        Expr::Neg(inner) => -quantity(*inner, factors),
        value => {
            let (value, before) = match value {
                Expr::Quantity(inner, unit)
                    if !unit.factors.iter().any(|f| units::has_offset(&f.0)) =>
                {
                    (*inner, unit.factors)
                }
                value => (value, Vec::new()),
            };
            let mut joined: Vec<(String, i32)> = Vec::new();
            for (name, power) in before.into_iter().chain(factors) {
                match joined.iter_mut().find(|f| f.0 == name) {
                    Some(factor) => factor.1 += power,
                    None => joined.push((name, power)),
                }
            }
            joined.retain(|f| f.1 != 0);
            if joined.is_empty() {
                value
            } else {
                Expr::quantity(value, Unit::new(joined))
            }
        }
    }
}

fn comparison(name: &str) -> Option<Comparison> {
    Some(match name {
        "equal" => Comparison::Equal,
        "notEqual" => Comparison::NotEqual,
        "lessThan" => Comparison::Less,
        "lessOrEqual" => Comparison::LessEqual,
        "greaterThan" => Comparison::Greater,
        "greaterOrEqual" => Comparison::GreaterEqual,
        _ => return None,
    })
}

/// `index` where the first element has the index `origin`, counted from 1.
fn from_one(index: Expr, origin: f64) -> Expr {
    let by = 1.0 - origin;
    match index {
        index if by == 0.0 => index,
        Expr::Number(n) => Expr::Number(n + by),
        Expr::Binary(Op::Sub, left, right) if *right == Expr::Number(by) => *left,
        index if by < 0.0 => Expr::binary(Op::Sub, index, Expr::Number(-by)),
        index => Expr::binary(Op::Add, index, Expr::Number(by)),
    }
}

/// Whether the file shows a region's results by magnitude and angle.
fn polar_format(math: Node<'_, '_>) -> bool {
    math.descendants()
        .any(|n| n.attribute("imaginary-value") == Some("polarDegrees"))
}

/// The text of `statement`, if MathGUI reads it back.
fn written(statement: &Statement) -> Result<String, Problem> {
    let text = statement.to_string();
    match parse(&text) {
        Ok(_) => Ok(text),
        Err(error) => problem(format!("a formula MathGUI can't read ({error})")),
    }
}

/// Whether `name` may be given to a variable.
fn allowed(name: &str) -> bool {
    !builtins::reserved(name) && !is_word(name)
}

impl Translator {
    /// For the worksheet `document`, whose vectors' first element has the index `origin`.
    pub fn new(document: &Document<'_>, origin: f64) -> Translator {
        // A definition of g anywhere means that the constant isn't meant.
        let defines_g = document.descendants().any(|n| {
            tag(n) == "define"
                && elements(n)
                    .next()
                    .is_some_and(|l| tag(l) == "id" && parts_of(l) == ("g".into(), String::new()))
        });
        Translator {
            defines_g,
            origin,
            ..Translator::default()
        }
    }

    /// The definition to put first, if `g` is used as the constant.
    pub fn gravity(&self) -> Option<String> {
        (self.gravity && !self.defines_g).then(|| "g := 9.80665 m/s^2".to_owned())
    }

    /// The name here of the name an `id` writes.
    pub fn name(&mut self, id: Node<'_, '_>) -> String {
        let key = parts_of(id);
        if let Some(name) = self.names.get(&key) {
            return name.clone();
        }
        let clean = |text: &str| -> String {
            text.chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect()
        };
        let mut name = clean(&key.0);
        if !key.1.is_empty() {
            name.push('_');
            name.push_str(&clean(&key.1));
        }
        if !name.starts_with(char::is_alphabetic) {
            name.insert(0, 'x');
        }
        while !allowed(&name) || self.taken.contains(&name) {
            name.push('_');
        }
        self.taken.insert(name.clone());
        self.names.insert(key, name.clone());
        name
    }

    /// Whether `expr` is made from a range variable, element by element.
    fn spread(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Name(name) => self.spread.contains(name),
            Expr::Neg(inner) | Expr::Quantity(inner, _) => self.spread(inner),
            Expr::Binary(_, a, b) => self.spread(a) || self.spread(b),
            Expr::CallEach(..) | Expr::Range(..) => true,
            _ => false,
        }
    }

    /// What `translate` gives with each of `names` a single value, not a range: the
    /// parameters of a function, the variable of a loop.
    fn single<T>(&mut self, names: &[String], translate: impl FnOnce(&mut Self) -> T) -> T {
        let hidden: Vec<_> = names.iter().filter_map(|n| self.spread.take(n)).collect();
        let translated = translate(self);
        self.spread.extend(hidden);
        translated
    }

    /// What `translate` gives for a curve over the range variable `range`, and the name of
    /// the curve's variable: what comes before the subscript, unless one of `used`, the
    /// names in the curve's formulas, is that.
    pub fn over<T>(
        &mut self,
        range: &str,
        used: &[String],
        translate: impl FnOnce(&mut Self) -> T,
    ) -> (T, String) {
        let short = range.split('_').next().unwrap_or(range).to_owned();
        let var = match allowed(&short) && !used.contains(&short) {
            true => short,
            false => range.to_owned(),
        };
        self.renamed = Some((range.to_owned(), var.clone()));
        let translated = self.single(std::slice::from_ref(&var), translate);
        self.renamed = None;
        (translated, var)
    }

    /// The region of the `math` element.
    pub fn formula(&mut self, math: Node<'_, '_>) -> Result<Formula, Problem> {
        let top =
            elements(math).find(|n| !matches!(tag(*n), "resultFormat" | "formattingOverride"));
        let Some(top) = top else {
            return Ok(Formula::Nothing);
        };
        let polar = polar_format(math);
        let statement = match tag(top) {
            "placeholder" => return Ok(Formula::Nothing),
            "define" => match self.define(top, polar)? {
                Some(statement) => statement,
                None => return Ok(Formula::Nothing),
            },
            "eval" => {
                let (expr, form) = self.evaluation(top, polar)?;
                Statement::Evaluate(expr, form)
            }
            "apply" if elements(top).next().is_some_and(|o| tag(o) == "equal") => {
                return self.equation(top).map(Formula::Shown);
            }
            _ => return written(&Statement::Expr(self.expr(top)?)).map(Formula::Expr),
        };
        written(&statement).map(Formula::Math)
    }

    /// An equation as inline math: `a = b = c`.
    fn equation(&mut self, node: Node<'_, '_>) -> Result<String, Problem> {
        if tag(node) == "apply" {
            let (operator, args) = applied(node)?;
            if tag(operator) == "equal" {
                let [a, b] = two(&args)?;
                return Ok(format!("{} = {}", self.equation(a)?, self.equation(b)?));
            }
        }
        Ok(Statement::Expr(self.expr(node)?).to_string())
    }

    fn evaluation(&mut self, node: Node<'_, '_>, polar: bool) -> Result<(Expr, Form), Problem> {
        let expr = self.expr(first(node)?)?;
        let unit = child(node, "unitOverride")
            .and_then(|o| elements(o).next())
            .and_then(unit_of)
            .map(Unit::new);
        Ok((expr, Form { polar, unit }))
    }

    fn define(&mut self, node: Node<'_, '_>, polar: bool) -> Result<Option<Statement>, Problem> {
        let children: Vec<_> = elements(node).collect();
        let [left, right] = two(&children)?;
        let (name, params) = match tag(left) {
            "id" if label(left) == "UNIT" => {
                return match unit_of(left) {
                    Some(_) => Ok(None),
                    None => problem("a unit of your own"),
                };
            }
            "id" => (self.name(left), Vec::new()),
            "function" => {
                let id = first(left)?;
                let name = self.name(id);
                let params = child(left, "boundVars")
                    .map(|vars| elements(vars).collect::<Vec<_>>())
                    .unwrap_or_default();
                (name, params.into_iter().map(|p| self.name(p)).collect())
            }
            "apply" => return self.element(left, right).map(Some),
            "placeholder" => return Ok(None),
            _ => return problem("a definition of this kind"),
        };
        let (body, shown) = match tag(right) {
            "placeholder" => return Ok(None),
            // The parameters stand for what they are called with, not for ranges of the
            // same name.
            _ => self.single(&params, |translator| match tag(right) {
                "eval" => translator
                    .evaluation(right, polar)
                    .map(|(body, form)| (body, params.is_empty().then_some(form))),
                "range" => translator.range(right).map(|body| (body, None)),
                _ => translator.expr(right).map(|body| (body, None)),
            })?,
        };
        self.defined(&name, params.is_empty().then_some(&body));
        Ok(Some(Statement::Define {
            name,
            params,
            body,
            shown,
        }))
    }

    /// Keeps that `name` is defined, and whether as a range or made from one by `value`,
    /// which a function or a vector has none of.
    fn defined(&mut self, name: &str, value: Option<&Expr>) {
        self.defined.insert(name.to_owned());
        self.spread.remove(name);
        self.ranges.remove(name);
        let Some(value) = value.filter(|v| self.spread(v)) else {
            return;
        };
        self.spread.insert(name.to_owned());
        if matches!(value, Expr::Range(..)) {
            self.ranges.insert(name.to_owned(), value.clone());
        }
    }

    /// A definition of elements by a range variable, `v[k] := …`, as a vector made with
    /// `for`.
    fn element(&mut self, left: Node<'_, '_>, right: Node<'_, '_>) -> Result<Statement, Problem> {
        const WHY: &str = "a definition of single elements";
        let (operator, args) = applied(left)?;
        if tag(operator) != "indexer" {
            return problem("a definition of this kind");
        }
        let [vector, index] = two(&args)?;
        if tag(vector) != "id" || tag(index) != "id" {
            return problem(WHY);
        }
        let name = self.name(vector);
        let k = self.name(index);
        let values = match self.ranges.get(&k) {
            Some(range @ Expr::Range(start, _, None)) if **start == Expr::Number(self.origin) => {
                range.clone()
            }
            _ => return problem(WHY),
        };
        let right = match tag(right) {
            "eval" => first(right)?,
            _ => right,
        };
        let body = self.single(std::slice::from_ref(&k), |t| t.expr(right))?;
        self.defined(&name, None);
        Ok(Statement::Define {
            name,
            params: Vec::new(),
            body: Expr::Loops(Box::new(body), vec![Loop { name: k, values }]),
            shown: None,
        })
    }

    /// A range, from its first value, the second where it has a step, and its last.
    fn range(&mut self, node: Node<'_, '_>) -> Result<Expr, Problem> {
        let children: Vec<_> = elements(node).collect();
        let [start, end] = two(&children)?;
        let (start, step) = if tag(start) == "sequence" {
            let values: Vec<_> = elements(start).collect();
            let [a, b] = two(&values)?;
            let (start, second) = (self.expr(a)?, self.expr(b)?);
            let step = difference(second, start.clone());
            (start, Some(Box::new(step)))
        } else {
            (self.expr(start)?, None)
        };
        Ok(Expr::Range(
            Box::new(start),
            Box::new(self.expr(end)?),
            step,
        ))
    }

    pub fn expr(&mut self, node: Node<'_, '_>) -> Result<Expr, Problem> {
        let text = || node.text().unwrap_or_default().trim();
        match tag(node) {
            "real" => match text().parse::<f64>() {
                Ok(n) if n.is_finite() && n < 0.0 => Ok(-Expr::Number(-n)),
                // Without the sign of -0.
                Ok(n) if n.is_finite() => Ok(Expr::Number(n.abs())),
                _ => problem("a number MathGUI can't read"),
            },
            "imag" => match text().parse::<f64>() {
                Ok(n) if n.is_finite() && n >= 0.0 => Ok(Expr::Imaginary(n)),
                _ => problem("a number MathGUI can't read"),
            },
            "id" => self.id(node),
            "parens" => self.expr(first(node)?),
            "matrix" => self.matrix(node),
            "apply" => self.apply(node),
            "if" => self.program(node),
            "program" => match elements(node).collect::<Vec<_>>().as_slice() {
                [only] => self.expr(*only),
                _ => problem("a program of several lines"),
            },
            "placeholder" => problem("a formula with an empty placeholder"),
            other => problem(format!(
                "a part of a formula MathGUI doesn't have ({other})"
            )),
        }
    }

    fn id(&mut self, node: Node<'_, '_>) -> Result<Expr, Problem> {
        let (base, subscript) = parts_of(node);
        match label(node) {
            "UNIT" => match unit_of(node) {
                Some(unit) => Ok(quantity(Expr::Number(1.0), unit)),
                None => problem(format!("the unit {base}{subscript}")),
            },
            "CONSTANT" => match base.as_str() {
                "π" | "e" => Ok(Expr::name(&base)),
                "g" => {
                    self.gravity = true;
                    let name = self.name(node);
                    Ok(Expr::Name(name))
                }
                _ => problem(format!("the constant {base}{subscript}")),
            },
            _ => {
                if base == "π" && subscript.is_empty() {
                    return Ok(Expr::name("π"));
                }
                let name = self.name(node);
                Ok(Expr::Name(match &self.renamed {
                    Some((range, var)) if *range == name => var.clone(),
                    _ => name,
                }))
            }
        }
    }

    /// A matrix, whose elements the file has column by column.
    fn matrix(&mut self, node: Node<'_, '_>) -> Result<Expr, Problem> {
        let count = |name| {
            node.attribute(name)
                .and_then(|v: &str| v.parse::<usize>().ok())
        };
        let elements: Vec<_> = elements(node).collect();
        let (Some(rows), Some(columns)) = (count("rows"), count("cols")) else {
            return problem("a matrix without its size");
        };
        if rows == 0 || columns == 0 || rows.checked_mul(columns) != Some(elements.len()) {
            return problem("a matrix that isn't complete");
        }
        let mut matrix = vec![Vec::with_capacity(columns); rows];
        for (at, element) in elements.into_iter().enumerate() {
            matrix[at % rows].push(self.expr(element)?);
        }
        zeros_with_units(&mut matrix);
        Ok(Expr::Matrix(matrix))
    }

    fn apply(&mut self, node: Node<'_, '_>) -> Result<Expr, Problem> {
        let (operator, args) = applied(node)?;
        if tag(operator) == "id" {
            return self.call(operator, &args);
        }
        if let Some(unit) = unit_of(node) {
            return Ok(quantity(Expr::Number(1.0), unit));
        }
        let binary = |translator: &mut Self, op: Op| -> Result<Expr, Problem> {
            let [a, b] = two(&args)?;
            let (a, b) = (translator.expr(a)?, translator.expr(b)?);
            let each = match op {
                Op::Add if translator.spread(&a) != translator.spread(&b) => Op::EachAdd,
                Op::Sub if translator.spread(&a) != translator.spread(&b) => Op::EachSub,
                Op::Mul if translator.spread(&a) && translator.spread(&b) => Op::EachMul,
                Op::Div if translator.spread(&a) && translator.spread(&b) => Op::EachDiv,
                Op::Pow if translator.spread(&a) => Op::EachPow,
                op => op,
            };
            Ok(Expr::binary(each, a, b))
        };
        match tag(operator) {
            "plus" => binary(self, Op::Add),
            "minus" => binary(self, Op::Sub),
            "mult" | "scale" => {
                let [a, b] = two(&args)?;
                if let Some(unit) = unit_of(b) {
                    return Ok(quantity(self.expr(a)?, unit));
                }
                match (tag(a), tag(b)) {
                    // `j·7` is one number.
                    ("imag", "real") if a.text().map(str::trim) == Some("1") => {
                        match self.expr(b)? {
                            Expr::Number(n) => Ok(Expr::Imaginary(n)),
                            b => Ok(Expr::binary(Op::Mul, Expr::Imaginary(1.0), b)),
                        }
                    }
                    _ => binary(self, Op::Mul),
                }
            }
            "div" => {
                let [a, b] = two(&args)?;
                match unit_of(b) {
                    Some(unit) => {
                        let unit = unit.into_iter().map(|(n, p)| (n, -p)).collect();
                        Ok(quantity(self.expr(a)?, unit))
                    }
                    None => binary(self, Op::Div),
                }
            }
            "pow" => binary(self, Op::Pow),
            "neg" => Ok(-self.expr(one(&args)?)?),
            "factorial" => Ok(Expr::Factorial(Box::new(self.expr(one(&args)?)?))),
            "polar" => {
                let [a, b] = two(&args)?;
                Ok(Expr::binary(Op::Polar, self.expr(a)?, self.expr(b)?))
            }
            "degree_op" => Ok(quantity(self.expr(one(&args)?)?, vec![("°".to_owned(), 1)])),
            "nthRoot" => {
                let [degree, radicand] = two(&args)?;
                let radicand = self.expr(radicand)?;
                if tag(degree) == "placeholder" {
                    return Ok(Expr::Call("sqrt".to_owned(), vec![radicand]));
                }
                let exponent = Expr::binary(Op::Div, Expr::Number(1.0), self.expr(degree)?);
                Ok(Expr::binary(Op::Pow, radicand, exponent))
            }
            "absval" => Ok(Expr::Call("abs".to_owned(), vec![self.expr(one(&args)?)?])),
            "indexer" => {
                let [of, index] = two(&args)?;
                let of = self.expr(of)?;
                let indexes = if tag(index) == "sequence" {
                    elements(index).collect()
                } else {
                    vec![index]
                };
                let indexes = indexes
                    .into_iter()
                    .map(|i| Ok(Index::At(from_one(self.expr(i)?, self.origin))))
                    .collect::<Result<_, Problem>>()?;
                Ok(Expr::Index(Box::new(of), indexes))
            }
            "summation" => self.big(Big::Sum, &args),
            "product" => self.big(Big::Product, &args),
            "integral" => self.integral(&args),
            "derivative" => self.derivative(&args),
            other => problem(format!("an operator MathGUI doesn't have ({other})")),
        }
    }

    /// A sum or product from its lower to its upper limit.
    fn big(&mut self, big: Big, args: &[Node<'_, '_>]) -> Result<Expr, Problem> {
        const WHY: &str = "a sum or product without limits";
        let [lambda, lower, upper] = args else {
            return problem(WHY);
        };
        let (name, body) = self.lambda(*lambda)?;
        let lower = first(*lower).and_then(|n| self.expr(n))?;
        let upper = first(*upper).and_then(|n| self.expr(n))?;
        let values = Expr::Range(Box::new(lower), Box::new(upper), None);
        Ok(Expr::Big(
            big,
            Box::new(body),
            Box::new(Loop { name, values }),
        ))
    }

    /// The variable of a `lambda`, and what it gives.
    fn lambda(&mut self, lambda: Node<'_, '_>) -> Result<(String, Expr), Problem> {
        let children: Vec<_> = elements(lambda).collect();
        let [variables, body] = two(&children)?;
        let name = self.name(first(variables)?);
        let body = self.single(std::slice::from_ref(&name), |t| t.expr(body))?;
        Ok((name, body))
    }

    /// An integral from its lower to its upper limit.
    fn integral(&mut self, args: &[Node<'_, '_>]) -> Result<Expr, Problem> {
        let [lambda, lower, upper] = args else {
            return problem("an integral without limits");
        };
        let (name, of) = self.lambda(*lambda)?;
        let from = first(*lower).and_then(|n| self.expr(n))?;
        let to = first(*upper).and_then(|n| self.expr(n))?;
        let span = Span { name, from, to };
        Ok(Expr::Over(Over::Integral, Box::new(of), Box::new(span)))
    }

    /// A derivative, at the value its variable has.
    fn derivative(&mut self, args: &[Node<'_, '_>]) -> Result<Expr, Problem> {
        let (lambda, degree) = match args {
            [lambda] => (*lambda, None),
            [lambda, degree] => (*lambda, Some(*degree)),
            _ => return problem("a derivative MathGUI can't read"),
        };
        let (name, of) = self.lambda(lambda)?;
        // The degree is a number, perhaps in an element of its own, or an empty placeholder.
        let degree = degree.map(|d| match tag(d) {
            "degree" => first(d).unwrap_or(d),
            _ => d,
        });
        let order = match degree.filter(|d| !matches!(tag(*d), "placeholder" | "degree")) {
            None => 1,
            Some(degree) => match self.expr(degree)? {
                Expr::Number(n) if n.fract() == 0.0 && (1.0..=MAX_ORDER.into()).contains(&n) => {
                    n as u32
                }
                _ => {
                    return problem(format!(
                        "a derivative of an order that isn't from 1 to {MAX_ORDER}"
                    ));
                }
            },
        };
        Ok(Expr::Derivative(Box::new(of), Variable { name, order }))
    }

    /// `root(f(x), x, a, b)`, the root of an expression between two numbers.
    fn root(&mut self, args: &[Node<'_, '_>]) -> Result<Expr, Problem> {
        let [of, variable, from, to] = args else {
            return problem("a root without the numbers it lies between");
        };
        if tag(*variable) != "id" {
            return problem("a root of something else than a variable");
        }
        let name = self.name(*variable);
        let (from, to) = (self.expr(*from)?, self.expr(*to)?);
        let of = self.single(std::slice::from_ref(&name), |t| t.expr(*of))?;
        let span = Span { name, from, to };
        Ok(Expr::Over(Over::Root, Box::new(of), Box::new(span)))
    }

    fn call(&mut self, function: Node<'_, '_>, args: &[Node<'_, '_>]) -> Result<Expr, Problem> {
        let argument = one(args)?;
        let args: Vec<_> = if tag(argument) == "sequence" {
            elements(argument).collect()
        } else {
            vec![argument]
        };
        let (base, subscript) = parts_of(function);
        if label(function) == "KEYWORD" {
            return match (base.as_str(), args.as_slice()) {
                ("if", [condition, then, other]) => Ok(Expr::Piecewise {
                    cases: vec![Case {
                        condition: self.condition(*condition)?,
                        value: self.expr(*then)?,
                    }],
                    otherwise: Some(Box::new(self.expr(*other)?)),
                }),
                _ => problem(format!("the keyword {base}")),
            };
        }
        let known = self
            .names
            .get(&(base.clone(), subscript.clone()))
            .is_some_and(|name| self.defined.contains(name));
        if base == Over::Root.name() && subscript.is_empty() && !known {
            return self.root(&args);
        }
        let values = args
            .iter()
            .map(|a| self.expr(*a))
            .collect::<Result<Vec<_>, _>>()?;
        let each = values.iter().any(|v| self.spread(v));
        if !known && subscript.is_empty() {
            // Functions that have another name here, or that mean something else.
            match (base.as_str(), values.as_slice()) {
                ("linterp", [places, table, x]) if !each => {
                    let args = vec![x.clone(), places.clone(), table.clone()];
                    return Ok(Expr::Call("interp".into(), args));
                }
                ("length", [_]) => return Ok(Expr::Call("count".into(), values)),
                ("Stdev", [_]) => return Ok(Expr::Call("stdev".into(), values)),
                // The deviation of a whole population, and a curve through points.
                ("stdev" | "interp", _) => return problem(format!("the function {base}")),
                _ => {}
            }
        }
        let (name, mut values, numbers) = match builtins::function(&base) {
            Some(builtin) if !known && subscript.is_empty() => {
                let numbers = matches!(builtin, builtins::Function::Numbers(..));
                (base.clone(), values, numbers)
            }
            _ if label(function) == "FUNCTION" && !known => {
                return problem(format!("the function {base}{subscript}"));
            }
            _ => (self.name(function), values, true),
        };
        // MathCAD's atan2 takes x first.
        if name == "atan2" && !known {
            values.reverse();
        }
        Ok(if each && numbers {
            Expr::CallEach(name, values)
        } else {
            Expr::Call(name, values)
        })
    }

    fn condition(&mut self, node: Node<'_, '_>) -> Result<Condition, Problem> {
        const WHY: &str = "a condition MathGUI can't read";
        if tag(node) == "parens" {
            return self.condition(first(node)?);
        }
        if tag(node) != "apply" {
            return problem(WHY);
        }
        let (operator, args) = applied(node)?;
        if let Some(compared) = comparison(tag(operator)) {
            let [a, b] = two(&args)?;
            // A chain: `a ≤ t ≤ b` is compared from the left.
            let chained = tag(a) == "apply" && first(a).is_ok_and(|o| comparison(tag(o)).is_some());
            let (left, mut rest) = if chained {
                match self.condition(a)? {
                    Condition::Compare(left, rest) => (left, rest),
                    _ => return problem(WHY),
                }
            } else {
                (Box::new(self.expr(a)?), Vec::new())
            };
            rest.push((compared, self.expr(b)?));
            return Ok(Condition::Compare(left, rest));
        }
        match tag(operator) {
            "and" | "or" => {
                let [a, b] = two(&args)?;
                let (a, b) = (Box::new(self.condition(a)?), Box::new(self.condition(b)?));
                Ok(match tag(operator) {
                    "and" => Condition::And(a, b),
                    _ => Condition::Or(a, b),
                })
            }
            "not" => Ok(Condition::Not(Box::new(self.condition(one(&args)?)?))),
            _ => problem(WHY),
        }
    }

    /// The case of an `if` or `else if`.
    fn case(&mut self, node: Node<'_, '_>) -> Result<Case, Problem> {
        Ok(Case {
            condition: self.condition(part(node, "test")?)?,
            value: self.expr(part(node, "then")?)?,
        })
    }

    /// A program of `if` and `else if` as a piecewise definition.
    fn program(&mut self, node: Node<'_, '_>) -> Result<Expr, Problem> {
        let mut cases = vec![self.case(node)?];
        let mut otherwise = None;
        for branch in elements(node) {
            match tag(branch) {
                "elseif" => cases.push(self.case(branch)?),
                "else" => otherwise = Some(Box::new(self.expr(first(branch)?)?)),
                "test" | "then" => {}
                _ => return problem("a program MathGUI can't read"),
            }
        }
        Ok(Expr::Piecewise { cases, otherwise })
    }
}

/// Writes a plain 0 beside names and calls as 0 times one of them, `[0*Δt_1; Δt_1]`: it
/// gets their unit, which a single element or a quotient of them needs.
fn zeros_with_units(matrix: &mut [Vec<Expr>]) {
    let other = matrix
        .iter()
        .flatten()
        .find(|e| matches!(e, Expr::Name(_) | Expr::Call(..)))
        .cloned();
    let Some(other) = other else {
        return;
    };
    for element in matrix.iter_mut().flatten() {
        if *element == Expr::Number(0.0) {
            *element = Expr::binary(Op::Mul, Expr::Number(0.0), other.clone());
        }
    }
}

/// How far `second` is from `first`: a range's step, as one number where both are numbers
/// of one unit.
fn difference(second: Expr, first: Expr) -> Expr {
    let number = |expr: &Expr| match expr {
        Expr::Number(n) => Some((*n, None)),
        Expr::Quantity(inner, unit) => match inner.as_ref() {
            Expr::Number(n) => Some((*n, Some(unit.clone()))),
            _ => None,
        },
        _ => None,
    };
    match (number(&second), number(&first)) {
        (Some((b, unit)), Some((a, before))) if b >= a && (before == unit || a == 0.0) => {
            // Without the digits that only rounding leaves.
            let step = format!("{:.12e}", b - a).parse().unwrap_or(b - a);
            match unit {
                Some(unit) => Expr::quantity(Expr::Number(step), unit),
                None => Expr::Number(step),
            }
        }
        _ => Expr::binary(Op::Sub, second, first),
    }
}

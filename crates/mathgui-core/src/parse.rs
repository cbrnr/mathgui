//! Text mode's syntax read into [`Statement`]s and [`Expr`]s.
//!
//! - `x := expr` and `f(x, y) := expr` define, `expr =` evaluates.
//! - `+ - * / ^`, in the usual order: `^` binds tightest and to the right (`2^3^2` is
//!   `2^(3^2)`), unary minus below it (`-x^2` is `-(x^2)`).
//! - A number with `i` or `j` right after it is imaginary: `4i`, `1j`, `2.5e3i`, `4iΩ` (not
//!   `4in`, which is 4 inches). `i` and `j` on their own are names.
//! - A name after a number is a unit, and only a unit ([`crate::units`]): `5 m`, `20 °C`;
//!   so is a name after parentheses: `(3 + 4i) Ω`.
//!   The unit goes on through `*` and `/` followed by a unit's name or by parentheses
//!   holding only units, and through whole powers: `9.81 m/s^2`, `1 kg/(m*s)`. So
//!   `(5 m)/s` divides by a variable `s`. A number is never multiplied without `*`: `2x`
//!   is an error. A number times a power of ten is one number to its unit: `4*10^-3 m` is
//!   `4e-3 m`. In a function's body, a parameter named like a unit after a number is
//!   an error too, as it reads either way.
//! - `r∠φ` is the complex number of magnitude `r` and angle `φ`, in radians unless it has a
//!   unit (`5∠30°`); `@` and `\angle` are read as `∠`. It binds tighter than `*`, `/` and
//!   unary minus, less than `^`. The angle takes only the unit of an angle; one after that
//!   is the whole number's: `230∠30° V` is `(230∠30°) V`.
//! - `expr = ∠` shows the value in polar form, `expr = ∠ kΩ` in a unit too.
//! - `expr = unit` shows the value in a unit: `v = km/h`.
//! - A variable's definition can show its value: `x := 5 m + 3 m =`, `v := 1 m/s = km/h`.
//! - Names start with a letter and go on with letters, digits and `_`: `x_1`, `α`, `v_max`.
//!   A backslash command is a Greek letter in a name (`\alpha_1` is `α_1`); see
//!   [`crate::commands`].
//! - Predefined names (constants and functions, [`builtins::reserved`]) can't be defined,
//!   nor be parameters.
//! - `{0 if x < 0; x otherwise}` is a piecewise definition: the cases, tried in order, and
//!   what holds otherwise, which may be left out. A condition compares with `=`, `!=`, `<`,
//!   `<=`, `>` and `>=` (`≠`, `≤` and `≥` are read too), in a chain if it goes one way
//!   (`0 <= x < 1`), and joins comparisons with `not`, `and` and `or`, binding in this
//!   order. These words, `if` and `otherwise` are no names.
//! - `[1, 2; 3, 4]` is a matrix: `,` goes across, `;` down, so `[1, 2]` is a row and
//!   `[1; 2]` a column. A unit may follow it: `[1; 2] m`. `v[1]` and `A[1, 2]` are elements,
//!   counted from 1, of a name, a call, a matrix or what is in parentheses.
//! - A dot means for each element: `v .+ 1`, `v .- 1`, `v .* w`, `v ./ w`, `v.^2`,
//!   `sin.(v)`. A point before
//!   such an operator is no number's: `2.*v` is `2 .* v`.
//! - `0..10 step 0.1` is a column of the numbers from 0 to 10, 0.1 apart; `0..10` has whole
//!   steps. It binds least of all operators: `1..n + 1` ends at `n + 1`.
//! - `[t^2 for t in 0..10]` is a column with an element for each value; a second `for` goes
//!   across. `for` is no name; `in` and `step` are but where these are read.
//! - `sum(k^2 for k in 1..n)` adds up what its first part gives for each value of one loop,
//!   `product(…)` multiplies it; without `for` they are functions of a vector. `∈` is read
//!   as `in`.
//! - `integral(t^2 for t in 0..10 s)` and `root(cos(x) - x for x in 0..1)` go through all the
//!   numbers of a range, which has no step. `derivative(s(t), t)` is with respect to `t`, a
//!   number after it the derivative's order.
//! - `n!` is a factorial, of what an index could follow or a number. It binds tighter than
//!   `^`: `2^3!` is `2^(3!)`. `!=` is a comparison in a condition, but `5!=` shows a value.
//! - `%` is a unit, 1/100: `20 %`, `0.4 %/K`.
//! - `A⊤` is read as `transpose(A)`, `⊕` as `.+`, `⊖` as `.-`, `⊙` as `.*`, and
//!   `⊘` as `./`.
//! - A plot's formulas ([`parse_graph`]) have points `(x, y)` and arrows `a -> b` (`→` is
//!   read too) besides, and a `for` without brackets: `u(t) for t in 0..20 ms`.
//! - `·` and `×` are read as `*`, `÷` as `/`, `−` as `-`, `≔` as `:=`.

use std::fmt;
use std::ops::Range;

use crate::ast::{
    Big, Case, Comparison, Condition, DERIVATIVE, Expr, Form, Graph, Index, Loop, MAX_ORDER, Op,
    Over, Point, Shape, Span, Statement, Unit, Variable,
};
use crate::builtins;
use crate::commands::{
    ANGLE, ARROW, EACH_MINUS, EACH_OVER, EACH_PLUS, EACH_TIMES, ELEMENT_OF, RANGE, TRANSPOSE,
    command,
};
use crate::units;

/// Why text doesn't parse, and where: `span` is a range of bytes in the text.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct ParseError {
    pub message: String,
    pub span: Range<usize>,
}

impl ParseError {
    /// What is wrong in `text`, and in which column.
    pub(crate) fn located(&self, text: &str) -> String {
        format!("{self} (column {})", column(text, &self.span))
    }
}

/// The column in `text`, from 1, that `place` starts in.
pub(crate) fn column(text: &str, place: &Range<usize>) -> usize {
    text[..place.start].chars().count() + 1
}

/// Reads a statement: a definition, an evaluation, or an expression.
pub fn parse(text: &str) -> Result<Statement, ParseError> {
    let mut statement = parse_placed(text)?.statement;
    statement.take_places(&mut Vec::new());
    Ok(statement)
}

/// A statement with the places in its text that errors can mark.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Placed {
    /// Each expression of what it defines or shows is an [`Expr::Placed`].
    pub statement: Statement,
    /// The unit or `∠` it is shown in, as a range of bytes.
    pub shown: Option<Range<usize>>,
}

impl Placed {
    /// The statement by itself, and its places in the order of [`Expr::take_places`], what it
    /// is shown in last.
    pub fn split(mut self) -> (Statement, Vec<Range<usize>>) {
        let mut places = Vec::new();
        self.statement.take_places(&mut places);
        places.extend(self.shown);
        (self.statement, places)
    }
}

/// Reads a statement as [`parse`] does, with its places.
pub(crate) fn parse_placed(text: &str) -> Result<Placed, ParseError> {
    let mut parser = Parser::new(text)?;
    if parser.peek() == &Token::End {
        return Err(parser.error("the formula is empty"));
    }
    let start = parser.span().start;
    let expr = parser.expr(0)?;
    let lhs_span = start..parser.last_end;
    let mut form_span = None;
    let mut shown = |parser: &mut Parser| {
        let after = parser.span().end;
        let form = parser.shown()?;
        let start = parser.text[after..].len() - parser.text[after..].trim_start().len() + after;
        form_span = (start < parser.last_end).then_some(start..parser.last_end);
        Ok(form)
    };
    let statement = match parser.peek() {
        Token::Define => {
            let expr = expr.without_places();
            if matches!(expr, Expr::Index(..)) {
                return Err(ParseError {
                    message: "a vector is defined as a whole, such as v := [1; 2; 3]".into(),
                    span: lhs_span,
                });
            }
            let (name, params) = definable(expr).ok_or_else(|| ParseError {
                message: "only a name, or a function such as f(x, y), can be defined".into(),
                span: lhs_span.clone(),
            })?;
            if let Some(taken) = std::iter::once(&name)
                .chain(&params)
                .find(|n| builtins::reserved(n))
            {
                let what = if *taken == name {
                    "can't be defined"
                } else {
                    "can't be a parameter"
                };
                return Err(ParseError {
                    message: format!("{taken} is predefined and {what}"),
                    span: lhs_span,
                });
            }
            if let Some(twice) = params
                .iter()
                .enumerate()
                .find_map(|(i, p)| params[..i].contains(p).then_some(p))
            {
                return Err(ParseError {
                    message: format!("{twice} is a parameter twice"),
                    span: lhs_span,
                });
            }
            parser.next();
            if parser.peek() == &Token::End {
                return Err(parser.error("the definition needs a value after :="));
            }
            parser.params = params.clone();
            let body = parser.expr(0)?;
            let shown = match parser.peek() {
                Token::Equals if !params.is_empty() => {
                    return Err(parser.error(format!(
                        "a function has no value to show; evaluate a call such as {name}(1) ="
                    )));
                }
                Token::Equals => Some(shown(&mut parser)?),
                _ => None,
            };
            Statement::Define {
                name,
                params,
                body,
                shown,
            }
        }
        Token::Equals => Statement::Evaluate(expr, shown(&mut parser)?),
        _ => Statement::Expr(expr),
    };
    parser.end()?;
    Ok(Placed {
        statement,
        shown: form_span,
    })
}

/// Reads an expression.
pub fn parse_expr(text: &str) -> Result<Expr, ParseError> {
    let mut parser = Parser::new(text)?;
    let expr = parser.expr(0)?;
    parser.end()?;
    Ok(expr.without_places())
}

/// Reads a plot's formula: `f(x) for x in 0..10`, `(U, I)`, `0 -> Z_R -> Z`.
pub fn parse_graph(text: &str) -> Result<Graph, ParseError> {
    let mut parser = Parser::new(text)?;
    if parser.peek() == &Token::End {
        return Err(parser.error("the formula is empty"));
    }
    // The variable is known before what uses it is read.
    parser.params = parser.loop_names();
    let first = parser.point()?;
    let shape = if parser.peek() == &Token::Arrow {
        let mut points = vec![first];
        while parser.peek() == &Token::Arrow {
            parser.next();
            points.push(parser.point()?);
        }
        Shape::Arrows(points)
    } else {
        match first {
            Point::At(value) => Shape::Value(value),
            Point::Pair(x, y) => Shape::Pair(x, y),
        }
    };
    let each = match parser.peek() {
        Token::For => Some(parser.one_loop()?),
        _ => None,
    };
    match parser.peek() {
        Token::End => Ok(Graph {
            shape: shape.without_places(),
            each: each.map(|each| Loop {
                values: each.values.without_places(),
                ..each
            }),
        }),
        Token::For => Err(parser.error("a plot's formula has one for")),
        Token::Comma => Err(parser.error("a point is written in parentheses: (x, y)")),
        Token::Equals | Token::Define => Err(parser.error(
            "a plot's formula is an expression, such as f(x) for x in 0..10; define above the plot",
        )),
        Token::Arrow => Err(parser.error("for comes last, after the arrows")),
        _ => Err(match parser.end() {
            Err(error) => error,
            Ok(()) => parser.error("the formula goes on"),
        }),
    }
}

/// Reads a unit: `km/h`, `kg*m/s^2`, `°C`.
pub fn parse_unit(text: &str) -> Result<Unit, ParseError> {
    let mut parser = Parser::new(text)?;
    let unit = parser.unit()?;
    parser.end()?;
    Ok(unit)
}

/// The name and parameters `lhs` defines, if it is a name or a call with names.
fn definable(lhs: Expr) -> Option<(String, Vec<String>)> {
    match lhs {
        Expr::Name(name) => Some((name, Vec::new())),
        Expr::Call(name, args) => {
            let params = args
                .into_iter()
                .map(|arg| match arg {
                    Expr::Name(param) => Some(param),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some((name, params))
        }
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Imaginary(f64),
    Name(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    EachPlus,
    EachMinus,
    EachStar,
    EachSlash,
    EachCaret,
    /// `.(`, which applies the function before it to each element.
    EachOpen,
    Angle,
    Transpose,
    /// `!` after its number.
    Factorial,
    OpenBracket,
    CloseBracket,
    Open,
    Close,
    Comma,
    Define,
    Equals,
    /// A comparison but for `=`, which is [`Token::Equals`].
    Compare(Comparison),
    OpenBrace,
    CloseBrace,
    Semicolon,
    /// `..`, between the ends of a range.
    Range,
    /// `->`, between the ends of an arrow.
    Arrow,
    For,
    If,
    Otherwise,
    And,
    Or,
    Not,
    End,
}

impl Token {
    /// The word of a piecewise definition or a loop that `name` is, if any.
    fn word(name: &str) -> Option<Token> {
        Some(match name {
            "for" => Token::For,
            "if" => Token::If,
            "otherwise" => Token::Otherwise,
            "and" => Token::And,
            "or" => Token::Or,
            "not" => Token::Not,
            _ => return None,
        })
    }

    /// The comparison the token is, if it is one.
    fn comparison(&self) -> Option<Comparison> {
        match self {
            Token::Equals => Some(Comparison::Equal),
            Token::Compare(comparison) => Some(*comparison),
            _ => None,
        }
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Token::Number(_) | Token::Imaginary(_) => "a number",
            Token::Name(name) => return f.write_str(name),
            Token::Plus => "+",
            Token::Minus => "-",
            Token::Star => "*",
            Token::Slash => "/",
            Token::Caret => "^",
            Token::EachPlus => ".+",
            Token::EachMinus => ".-",
            Token::EachStar => ".*",
            Token::EachSlash => "./",
            Token::EachCaret => ".^",
            Token::EachOpen => ".(",
            Token::Angle => "∠",
            Token::Transpose => "⊤",
            Token::Factorial => "!",
            Token::OpenBracket => "[",
            Token::CloseBracket => "]",
            Token::Open => "(",
            Token::Close => ")",
            Token::Comma => ",",
            Token::Define => ":=",
            Token::Equals => "=",
            Token::Compare(comparison) => comparison.signs().0,
            Token::OpenBrace => "{",
            Token::CloseBrace => "}",
            Token::Semicolon => ";",
            Token::Range => "..",
            Token::Arrow => "->",
            Token::For => "for",
            Token::If => "if",
            Token::Otherwise => "otherwise",
            Token::And => "and",
            Token::Or => "or",
            Token::Not => "not",
            Token::End => "the end",
        };
        f.write_str(text)
    }
}

/// The tokens of `text` with their byte ranges, ending with [`Token::End`].
fn tokens(text: &str) -> Result<Vec<(Token, Range<usize>)>, ParseError> {
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        let single = match c {
            '+' => Some(Token::Plus),
            '-' if chars.next_if(|&(_, c)| c == '>').is_some() => Some(Token::Arrow),
            '-' | '\u{2212}' => Some(Token::Minus),
            '*' | '\u{00B7}' | '\u{22C5}' | '\u{00D7}' => Some(Token::Star),
            '/' | '\u{00F7}' => Some(Token::Slash),
            '^' => Some(Token::Caret),
            ANGLE | '@' => Some(Token::Angle),
            RANGE => Some(Token::Range),
            ARROW => Some(Token::Arrow),
            ELEMENT_OF => Some(Token::Name("in".into())),
            EACH_PLUS => Some(Token::EachPlus),
            EACH_MINUS => Some(Token::EachMinus),
            EACH_TIMES => Some(Token::EachStar),
            EACH_OVER => Some(Token::EachSlash),
            TRANSPOSE => Some(Token::Transpose),
            '[' => Some(Token::OpenBracket),
            ']' => Some(Token::CloseBracket),
            '(' => Some(Token::Open),
            ')' => Some(Token::Close),
            ',' => Some(Token::Comma),
            '=' => Some(Token::Equals),
            '\u{2254}' => Some(Token::Define),
            '\u{2260}' => Some(Token::Compare(Comparison::NotEqual)),
            '\u{2264}' => Some(Token::Compare(Comparison::LessEqual)),
            '\u{2265}' => Some(Token::Compare(Comparison::GreaterEqual)),
            '{' => Some(Token::OpenBrace),
            '}' => Some(Token::CloseBrace),
            ';' => Some(Token::Semicolon),
            _ => None,
        };
        let token = if let Some(token) = single {
            token
        } else if let ('.', Some(operator)) = (c, dotted_operator(&text[start..])) {
            chars.next();
            operator
        } else if c.is_whitespace() {
            continue;
        } else if c == crate::rows::PLACEHOLDER {
            return Err(ParseError {
                message: "a placeholder is empty".into(),
                span: start..start + c.len_utf8(),
            });
        } else if c == ':' {
            if chars.next_if(|&(_, c)| c == '=').is_none() {
                return Err(ParseError {
                    message: "write := to define".into(),
                    span: start..start + 1,
                });
            }
            Token::Define
        } else if matches!(c, '<' | '>' | '!') {
            let equal = chars.next_if(|&(_, c)| c == '=').is_some();
            match (c, equal) {
                ('<', false) => Token::Compare(Comparison::Less),
                ('<', true) => Token::Compare(Comparison::LessEqual),
                ('>', false) => Token::Compare(Comparison::Greater),
                ('>', true) => Token::Compare(Comparison::GreaterEqual),
                (_, true) => Token::Compare(Comparison::NotEqual),
                (_, false) => Token::Factorial,
            }
        } else if c.is_ascii_digit() || c == '.' {
            let end = number_end(text, start);
            while chars.next_if(|&(i, _)| i < end).is_some() {}
            let value: f64 = text[start..end].parse().map_err(|_| ParseError {
                message: format!("{} is not a number", &text[start..end]),
                span: start..end,
            })?;
            if !value.is_finite() {
                return Err(ParseError {
                    message: "the number is too large".into(),
                    span: start..end,
                });
            }
            // `4i` and `4iΩ`, but not `4in`, which is 4 inches.
            let after = &text[end..];
            let word_end = after
                .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '\\'))
                .unwrap_or(after.len());
            let word = &after[..word_end];
            let imaginary = match word.strip_prefix(['i', 'j']) {
                Some("") => true,
                // `4i\Omega`: a command after `i` is a unit's Greek letter.
                Some(rest) => {
                    rest.starts_with('\\') || !units::is_unit(word) && units::is_unit(rest)
                }
                None => false,
            };
            if imaginary {
                chars.next();
                Token::Imaginary(value)
            } else {
                Token::Number(value)
            }
        } else if c == '%' {
            // A unit, 1/100.
            Token::Name(c.into())
        } else if c == '\u{B0}' {
            // A degree, or a temperature: `°C`, `°F`.
            let mut name = String::from(c);
            if let Some((_, scale)) = chars.next_if(|&(i, d)| {
                matches!(d, 'C' | 'F')
                    && !text[i + 1..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
            }) {
                name.push(scale);
            }
            Token::Name(name)
        } else if c == '\\' && command_at(text, start).0 == "angle" {
            let end = command_at(text, start).1;
            while chars.next_if(|&(i, _)| i < end).is_some() {}
            Token::Angle
        } else if c.is_alphabetic() || c == '\\' {
            // A name, its Greek letters perhaps written as commands.
            let mut name = String::new();
            let mut at = Some((start, c));
            while let Some((i, c)) = at {
                if c == '\\' {
                    let (written, end) = command_at(text, i);
                    match command(written) {
                        Some(letter) => name.push(letter),
                        None => {
                            return Err(ParseError {
                                message: format!(
                                    "\\{written} is no command (a Greek letter such as \\alpha)"
                                ),
                                span: i..end,
                            });
                        }
                    }
                    while chars.next_if(|&(j, _)| j < end).is_some() {}
                } else {
                    name.push(c);
                    if i != start {
                        chars.next();
                    }
                }
                at = chars.peek().copied().filter(|&(i, c)| {
                    c.is_alphanumeric() || c == '_' || c == '\\' && command_at(text, i).0 != "angle"
                });
            }
            Token::word(&name).unwrap_or(Token::Name(name))
        } else {
            return Err(ParseError {
                message: format!("{c} has no meaning here"),
                span: start..start + c.len_utf8(),
            });
        };
        let end = chars.peek().map_or(text.len(), |&(i, _)| i);
        tokens.push((token, start..end));
    }
    tokens.push((Token::End, text.len()..text.len()));
    split_factorials(text, &mut tokens);
    Ok(tokens)
}

/// Reads `!=` as a factorial and the `=` that shows a value, `5!=`, where it can't compare:
/// outside of piecewise definitions, before the end, a unit, or `∠`.
fn split_factorials(text: &str, tokens: &mut Vec<(Token, Range<usize>)>) {
    let mut braces = 0;
    for at in 0..tokens.len() {
        match tokens[at].0 {
            Token::OpenBrace => braces += 1,
            Token::CloseBrace => braces -= 1,
            Token::Compare(Comparison::NotEqual) if braces == 0 => {
                let span = tokens[at].1.clone();
                let shows = match tokens.get(at + 1) {
                    Some((Token::End | Token::Angle, _)) => true,
                    Some((Token::Name(name), _)) => units::is_unit(name),
                    _ => false,
                };
                if shows && text[span.clone()].starts_with('!') {
                    let middle = span.start + 1;
                    tokens[at] = (Token::Factorial, span.start..middle);
                    tokens.insert(at + 1, (Token::Equals, middle..span.end));
                    // Only the last `=` shows a value.
                    return;
                }
            }
            _ => {}
        }
    }
}

/// The letters of the command whose backslash is at `start`, and where they end.
fn command_at(text: &str, start: usize) -> (&str, usize) {
    let from = start + 1;
    let end = text[from..]
        .char_indices()
        .find(|&(_, c)| !c.is_ascii_alphabetic())
        .map_or(text.len(), |(i, _)| from + i);
    (&text[from..end], end)
}

/// The operator beginning with a point that `text` starts with: `.+`, `.-`, `.*`, `./`, `.^`, `.(`,
/// `..`.
fn dotted_operator(text: &str) -> Option<Token> {
    let mut chars = text.chars();
    if chars.next() != Some('.') {
        return None;
    }
    Some(match chars.next()? {
        '+' => Token::EachPlus,
        // `0.->Z` is an arrow.
        '-' if chars.next() != Some('>') => Token::EachMinus,
        '\u{2212}' => Token::EachMinus,
        '*' | '\u{00B7}' | '\u{22C5}' | '\u{00D7}' => Token::EachStar,
        '/' | '\u{00F7}' => Token::EachSlash,
        '^' => Token::EachCaret,
        '(' => Token::EachOpen,
        '.' => Token::Range,
        _ => return None,
    })
}

/// Where the number starting at `start` ends: digits, a point and digits, and an exponent
/// (`e`, a sign and digits) if digits follow the `e`, so `2e` is 2 times `e`.
pub(crate) fn number_end(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let digits = |mut i: usize| {
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    let mut end = digits(start);
    if bytes.get(end) == Some(&b'.') && dotted_operator(&text[end..]).is_none() {
        end = digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        if bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
            end = digits(exponent);
        }
    }
    end
}

/// How tightly an operator binds on its left and right; unary minus binds its operand with
/// [`NEG`]. `^` binds tighter on the left, so it groups to the right.
fn binding(token: &Token) -> Option<(Op, u8, u8)> {
    match token {
        Token::Plus => Some((Op::Add, 1, 2)),
        Token::Minus => Some((Op::Sub, 1, 2)),
        Token::Star => Some((Op::Mul, 3, 4)),
        Token::Slash => Some((Op::Div, 3, 4)),
        Token::EachPlus => Some((Op::EachAdd, 1, 2)),
        Token::EachMinus => Some((Op::EachSub, 1, 2)),
        Token::EachStar => Some((Op::EachMul, 3, 4)),
        Token::EachSlash => Some((Op::EachDiv, 3, 4)),
        Token::EachCaret => Some((Op::EachPow, 8, 7)),
        Token::Angle => Some((Op::Polar, 6, 7)),
        Token::Caret => Some((Op::Pow, 8, 7)),
        _ => None,
    }
}

const NEG: u8 = 5;

/// How tightly operators bind that go on with an angle: a power.
const ANGLE_MIN: u8 = 7;

/// Whether `name` is a word of a piecewise definition or a loop, and so no name.
pub(crate) fn is_word(name: &str) -> bool {
    Token::word(name).is_some()
}

/// How deeply expressions may nest, so a pathological formula can't exhaust the stack.
const MAX_DEPTH: usize = 200;

/// How many operators may each take in all that is before them, as in a long sum, whose tree is
/// as high as the sum has terms: it is walked with a call a level.
const MAX_HEIGHT: usize = 1000;

/// A place to go back to (see [`Parser::mark`]).
#[derive(Clone, Copy)]
struct Mark {
    at: usize,
    last_end: usize,
    depth: usize,
}

struct Parser {
    text: String,
    tokens: Vec<(Token, Range<usize>)>,
    at: usize,
    /// Where the last token taken ended.
    last_end: usize,
    depth: usize,
    /// How many operators took in all before them in the expression being read, at its highest.
    height: usize,
    /// The parameters of the function whose body is read.
    params: Vec<String>,
}

impl Parser {
    fn new(text: &str) -> Result<Parser, ParseError> {
        Ok(Parser {
            text: text.to_owned(),
            tokens: tokens(text)?,
            at: 0,
            last_end: 0,
            depth: 0,
            height: 0,
            params: Vec::new(),
        })
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.at].0
    }

    fn span(&self) -> Range<usize> {
        self.tokens[self.at].1.clone()
    }

    fn next(&mut self) -> Token {
        let (token, span) = self.tokens[self.at].clone();
        if token != Token::End {
            self.at += 1;
            self.last_end = span.end;
        }
        token
    }

    fn error(&self, message: impl Into<String>) -> ParseError {
        ParseError {
            message: message.into(),
            span: self.span(),
        }
    }

    /// `expr`, which starts at `start` and ends with the last token taken, with its place.
    fn placed(&self, expr: Expr, start: usize) -> Expr {
        Expr::Placed(start..self.last_end, Box::new(expr))
    }

    /// Reads the `=` that shows a value, and how to show it after it: `∠`, a unit, or both.
    fn shown(&mut self) -> Result<Form, ParseError> {
        let span = self.span();
        self.next();
        match self.peek() {
            Token::End => Ok(Form::default()),
            Token::Angle => {
                self.next();
                let start = self.span().start;
                let unit = match self.peek() {
                    Token::End => None,
                    _ => Some(self.unit()?),
                };
                if unit.as_ref().is_some_and(units::is_angle) {
                    return Err(ParseError {
                        message: "after = ∠ comes the magnitude's unit; the angle is shown in °"
                            .into(),
                        span: start..self.last_end,
                    });
                }
                Ok(Form { polar: true, unit })
            }
            Token::Name(name) if units::is_unit(name) => Ok(Some(self.unit()?).into()),
            Token::Open => Ok(Some(self.unit()?).into()),
            _ => Err(ParseError {
                message: "= comes only at the end, or before the unit to show the value in; \
                          define with :="
                    .into(),
                span,
            }),
        }
    }

    /// Fails unless every token was taken.
    fn end(&self) -> Result<(), ParseError> {
        match self.peek() {
            Token::End => Ok(()),
            Token::Equals => Err(self.error("= comes only at the end; define with :=")),
            Token::Define => Err(self.error(":= comes only once, after the name defined")),
            Token::Close => Err(self.error(") has no ( before it")),
            Token::CloseBrace => Err(self.error("} has no { before it")),
            Token::CloseBracket => Err(self.error("] has no [ before it")),
            Token::Range => {
                Err(self.error("a range has two ends; put one before .. in parentheses"))
            }
            Token::For => {
                Err(self
                    .error("for belongs in brackets, after a single element: [t^2 for t in 0..10]"))
            }
            Token::Arrow => Err(self.error("an arrow is a plot's, not a formula's")),
            Token::Semicolon => {
                Err(self.error("; belongs in a matrix, such as [1; 2], or a piecewise definition"))
            }
            Token::Factorial => Err(self.error(
                "! follows a number, a name, or parentheses; put what is before it in some",
            )),
            Token::OpenBracket | Token::Transpose | Token::EachOpen => Err(self.error(format!(
                "{} follows a name, a matrix, or parentheses; put what is before it in some",
                self.peek()
            ))),
            token @ (Token::Compare(_)
            | Token::If
            | Token::Otherwise
            | Token::And
            | Token::Or
            | Token::Not) => Err(self.error(format!(
                "{token} belongs in a piecewise definition: {{0 if x < 0; x otherwise}}"
            ))),
            Token::OpenBrace => Err(self.error("an operator is missing before {")),
            Token::Name(name) if name == "%" => {
                Err(self.error("% follows a number or parentheses, as a unit does: (x) %"))
            }
            Token::Number(_) | Token::Imaginary(_) | Token::Name(_) | Token::Open => {
                Err(self.error(format!("an operator is missing before {}", self.peek())))
            }
            token => Err(self
                .decimal_comma()
                .unwrap_or_else(|| self.error(format!("{token} has no meaning here")))),
        }
    }

    /// The error for a comma that comes next, typed in a number instead of a point: `1,5`.
    fn decimal_comma(&self) -> Option<ParseError> {
        let before = self.at.checked_sub(1)?;
        let [whole, comma, places] = self.tokens.get(before..=self.at + 1)? else {
            return None;
        };
        let (
            (Token::Number(_), whole),
            (Token::Comma, comma),
            (Token::Number(_) | Token::Imaginary(_), places),
        ) = (whole, comma, places)
        else {
            return None;
        };
        let number = whole.end == comma.start && comma.end == places.start;
        number.then(|| {
            let (whole, places) = (&self.text[whole.clone()], &self.text[places.clone()]);
            self.error(format!(
                "decimal places follow a point, not a comma: {whole}.{places}"
            ))
        })
    }

    /// A point of a plot: a pair, or what an expression gives.
    fn point(&mut self) -> Result<Point, ParseError> {
        if !self.pair_follows() {
            return Ok(Point::At(match self.last_token() {
                Some(after) => self.expr_after(&after, 0)?,
                None => self.expr(0)?,
            }));
        }
        self.next();
        let x = self.expr(0)?;
        let comma = self.next();
        let y = self.expr_after(&comma, 0)?;
        if self.peek() == &Token::Comma {
            return Err(self.error("a point has an x and a y, no more"));
        }
        self.close()?;
        match self.peek() {
            Token::Arrow | Token::For | Token::End => Ok(Point::Pair(x, y)),
            Token::Name(name) if units::is_unit(name) => Err(self.error(format!(
                "each part of a point has its own unit: (3 {name}, 4 {name})"
            ))),
            _ => Err(self.error("nothing can be done with a point but draw it")),
        }
    }

    /// The token before the next one.
    fn last_token(&self) -> Option<Token> {
        Some(self.tokens[self.at.checked_sub(1)?].0.clone())
    }

    /// Whether what comes next is a pair: parentheses with a comma that is in no others.
    fn pair_follows(&self) -> bool {
        if self.peek() != &Token::Open {
            return false;
        }
        let mut depth = 0;
        for (token, _) in &self.tokens[self.at..] {
            match token {
                Token::Open | Token::EachOpen | Token::OpenBracket | Token::OpenBrace => depth += 1,
                Token::Close | Token::CloseBracket | Token::CloseBrace => depth -= 1,
                Token::Comma if depth == 1 => return true,
                _ => {}
            }
            if depth == 0 {
                return false;
            }
        }
        false
    }

    /// Counts one more level of nesting, refused past [`MAX_DEPTH`]; the caller counts it
    /// back with [`Parser::leave`].
    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error("the formula is nested too deeply"));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    /// Counts one more operator that takes in all of the expression before it, refused past
    /// [`MAX_HEIGHT`].
    fn grow(&mut self) -> Result<(), ParseError> {
        self.height += 1;
        if self.height > MAX_HEIGHT {
            return Err(self.error("the formula is too long; split it into several"));
        }
        Ok(())
    }

    /// Where the parser is, to go back to with [`Parser::back_to`] where what follows can be
    /// read in more than one way.
    fn mark(&self) -> Mark {
        Mark {
            at: self.at,
            last_end: self.last_end,
            depth: self.depth,
        }
    }

    fn back_to(&mut self, mark: Mark) {
        (self.at, self.last_end, self.depth) = (mark.at, mark.last_end, mark.depth);
    }

    /// An expression whose operators bind at least `min` tightly on their left.
    fn expr(&mut self, min: u8) -> Result<Expr, ParseError> {
        self.whole(min, |parser| parser.prefix(min))
    }

    /// The expression after the token `after`, as [`Parser::expr`], or why there is none.
    fn expr_after(&mut self, after: &Token, min: u8) -> Result<Expr, ParseError> {
        self.whole(min, |parser| parser.prefix_after(after, min))
    }

    /// The expression that starts with what `start` reads.
    fn whole(
        &mut self,
        min: u8,
        start: impl FnOnce(&mut Self) -> Result<Expr, ParseError>,
    ) -> Result<Expr, ParseError> {
        // What comes beside it in the same expression doesn't add to its height.
        let beside = std::mem::take(&mut self.height);
        let at = self.span().start;
        let start = start(self)?;
        let expr = self.with(start, at, min)?;
        self.height = self.height.max(beside);
        Ok(expr)
    }

    /// Continues the expression that starts with `start` (read by [`Parser::prefix`], from
    /// `at` in the text) with operators binding at least `min` tightly on their left.
    fn with(&mut self, start: Expr, at: usize, min: u8) -> Result<Expr, ParseError> {
        self.enter()?;
        let mut left = start;
        while let Some((op, left_power, right_power)) = binding(self.peek()) {
            if left_power < min {
                break;
            }
            let sign = self.span();
            let after = self.next();
            if op == Op::Polar {
                left = self.polar(left, at)?;
                self.grow()?;
                continue;
            }
            let right_at = self.span().start;
            // `A^(2)[1]`: the exponent is all in the parentheses.
            let right = if matches!(op, Op::Pow | Op::EachPow) && self.peek() == &Token::Open {
                let inner = self.group()?;
                let start = self.quantity(inner, right_at)?;
                self.with(start, right_at, right_power)?
            } else {
                self.expr_after(&after, right_power)?
            };
            self.grow()?;
            left = Expr::binary(op, left, right);
            left = match op {
                Op::Add | Op::Sub | Op::EachAdd | Op::EachSub => Expr::Placed(sign, Box::new(left)),
                _ => self.placed(left, at),
            };
        }
        if min == 0 && self.peek() == &Token::Range {
            left = self.range(left)?;
            left = self.placed(left, at);
        }
        self.leave();
        Ok(left)
    }

    /// The range that starts at `from`, its `..` next.
    fn range(&mut self, from: Expr) -> Result<Expr, ParseError> {
        let after = self.next();
        let to = self.expr_after(&after, 1)?;
        let step = match self.peek() {
            Token::Name(name) if name == "step" => {
                let after = self.next();
                Some(Box::new(self.expr_after(&after, 1)?))
            }
            _ => None,
        };
        Ok(Expr::Range(Box::new(from), Box::new(to), step))
    }

    /// The number of `magnitude`, which starts at `at`, and the angle after its `∠`, with the
    /// unit of the whole if one follows: `230∠30° V`.
    fn polar(&mut self, magnitude: Expr, at: usize) -> Result<Expr, ParseError> {
        let (angle, takes_unit) = self.angle(&Token::Angle)?;
        let number = self.placed(Expr::binary(Op::Polar, magnitude, angle), at);
        if !takes_unit {
            return Ok(number);
        }
        let start = self.span().start;
        match self.quantity_unit(at)? {
            Some(unit) if units::is_angle(&unit) => Err(ParseError {
                message: format!("{unit} can't be the unit of the magnitude"),
                span: start..self.last_end,
            }),
            Some(unit) => Ok(self.placed(Expr::quantity(number, unit), at)),
            None => Ok(number),
        }
    }

    /// The angle after `after` (`∠`, or a sign after it), with its unit if it is one of an
    /// angle, and whether a unit after it is the whole number's: after a number or
    /// parentheses, or their unit.
    fn angle(&mut self, after: &Token) -> Result<(Expr, bool), ParseError> {
        self.enter()?;
        let start = self.span().start;
        let token = self.peek().clone();
        let mut takes_unit = true;
        let value = match token {
            Token::Minus | Token::Plus => {
                self.next();
                let (operand, takes_unit) = self.angle(&token)?;
                self.leave();
                let signed = if token == Token::Minus {
                    self.placed(-operand, start)
                } else {
                    operand
                };
                return Ok((signed, takes_unit));
            }
            Token::Number(value) => {
                self.next();
                let number = self.placed(Expr::Number(value), start);
                takes_unit = !self.postfix_follows();
                self.factorial(number, start)
            }
            Token::Imaginary(value) => {
                self.next();
                self.placed(Expr::Imaginary(value), start)
            }
            Token::Open => {
                let inner = self.group()?;
                takes_unit = !self.postfix_follows();
                self.postfix(inner, start)?
            }
            _ => {
                takes_unit = false;
                self.prefix_after(after, ANGLE_MIN)?
            }
        };
        let unit = if takes_unit {
            self.angle_unit(start)?
        } else {
            None
        };
        let value = match unit {
            Some(_) if self.peek() == &Token::Caret => {
                return Err(
                    self.error("to raise a number in polar form, put it in parentheses: (2∠30°)^2")
                );
            }
            Some(unit) => self.placed(Expr::quantity(value, unit), start),
            None => {
                takes_unit &= self.peek() != &Token::Caret;
                self.with(value, start, ANGLE_MIN)?
            }
        };
        self.leave();
        Ok((value, takes_unit))
    }

    /// The unit of the angle that starts at `start`, if one follows: a single name.
    fn angle_unit(&mut self, start: usize) -> Result<Option<Unit>, ParseError> {
        let Token::Name(name) = self.peek().clone() else {
            return Ok(None);
        };
        // No angle is a temperature: `5∠30°C` is 5∠30° C, in coulombs.
        if let Some(rest) = name.strip_prefix('\u{B0}')
            && !rest.is_empty()
        {
            let span = self.span();
            let middle = span.start + '\u{B0}'.len_utf8();
            self.tokens[self.at] = (Token::Name("\u{B0}".into()), span.start..middle);
            self.tokens
                .insert(self.at + 1, (Token::Name(rest.into()), middle..span.end));
            self.next();
            return Ok(Some(Unit::named("\u{B0}")));
        }
        let unit = Unit::named(&name);
        if !units::is_angle(&unit) {
            return Ok(None);
        }
        if self.params.contains(&name) {
            let number = self.text[start..self.last_end].trim();
            return Err(self.error(format!(
                "{name} is a parameter here, but after a number it is a unit; to multiply by \
                 the parameter, write ({number}*{name})"
            )));
        }
        self.next();
        Ok(Some(unit))
    }

    /// The expression in the parentheses that open here.
    fn group(&mut self) -> Result<Expr, ParseError> {
        self.next();
        if self.peek() == &Token::Close {
            return Err(self.error("the parentheses are empty"));
        }
        let inner = self.expr(0)?;
        self.close()?;
        Ok(inner)
    }

    /// The value after the token `after`, or why there is none; see [`Parser::prefix`].
    fn prefix_after(&mut self, after: &Token, min: u8) -> Result<Expr, ParseError> {
        match self.peek() {
            Token::End => Err(self.error(format!("a value is missing after {after}"))),
            Token::Number(_)
            | Token::Imaginary(_)
            | Token::Name(_)
            | Token::Open
            | Token::OpenBracket
            | Token::OpenBrace
            | Token::Minus
            | Token::Plus => self.prefix(min),
            token => Err(self.error(format!("a value is missing between {after} and {token}"))),
        }
    }

    /// A value with its unary minus: a number (with its implicit factor), a name or call,
    /// or an expression in parentheses.
    /// The operand of a minus goes on only with operators binding at least `min` tightly:
    /// `2^-5∠30°` is `(2^-5)∠30°`.
    fn prefix(&mut self, min: u8) -> Result<Expr, ParseError> {
        self.enter()?;
        let token = self.peek().clone();
        let value = match token {
            Token::Number(value) => {
                let start = self.span().start;
                let scaled = self.scaled_quantity(value, start)?;
                match scaled {
                    Some(quantity) => quantity,
                    None => {
                        self.next();
                        let number = self.placed(Expr::Number(value), start);
                        if self.peek() == &Token::Factorial {
                            self.factorial(number, start)
                        } else {
                            self.quantity(number, start)?
                        }
                    }
                }
            }
            Token::Imaginary(value) => {
                let start = self.span().start;
                self.next();
                let number = self.placed(Expr::Imaginary(value), start);
                self.quantity(number, start)?
            }
            Token::Name(name) if name.starts_with(['\u{B0}', '%']) => {
                return Err(self.error(format!("{name} is a unit: write it after a number")));
            }
            Token::Name(name) => {
                let own = self.span();
                self.next();
                let value = match self.peek() {
                    Token::Open => {
                        self.next();
                        if let Some(big) = Big::named(&name) {
                            self.big(big)?
                        } else if let Some(over) = Over::named(&name) {
                            self.with_names(self.loop_names(), |p| p.over(over))?
                        } else if name == DERIVATIVE {
                            let by = self.derivative_name();
                            self.with_names(by.into_iter().collect(), Self::derivative)?
                        } else {
                            Expr::Call(name, self.args()?)
                        }
                    }
                    Token::EachOpen if Over::named(&name).is_some() || name == DERIVATIVE => {
                        return Err(self.error(format!(
                            "{name} is no function of elements; for a vector of them, write \
                             [{name}(…) for k in 1..3]"
                        )));
                    }
                    Token::EachOpen => {
                        self.next();
                        Expr::CallEach(name, self.args()?)
                    }
                    _ => Expr::Name(name),
                };
                let value = match value {
                    Expr::Call(..) | Expr::CallEach(..) | Expr::Name(_) => {
                        Expr::Placed(own.clone(), Box::new(value))
                    }
                    value => self.placed(value, own.start),
                };
                self.postfix(value, own.start)?
            }
            // `(3 + 4i) Ω`, `[1; 2] m`: a unit after parentheses, as after a number.
            Token::Open | Token::OpenBracket => {
                let start = self.span().start;
                let inner = if token == Token::Open {
                    self.group()?
                } else {
                    let matrix = self.matrix()?;
                    self.placed(matrix, start)
                };
                if self.postfix_follows() {
                    self.postfix(inner, start)?
                } else {
                    self.quantity(inner, start)?
                }
            }
            Token::OpenBrace => {
                let start = self.span().start;
                let cases = self.piecewise()?;
                self.placed(cases, start)
            }
            Token::Minus | Token::Plus => {
                let start = self.span().start;
                self.next();
                let operand = self.expr_after(&token, min.max(NEG + 1))?;
                if token == Token::Minus {
                    self.placed(-operand, start)
                } else {
                    operand
                }
            }
            Token::For => {
                return Err(self.error("for is a word of loops, not a name"));
            }
            Token::If | Token::Otherwise | Token::And | Token::Or | Token::Not => {
                return Err(self.error(format!(
                    "a value is missing before {token} (a word of conditions, not a name)"
                )));
            }
            token => return Err(self.error(format!("a value is missing before {token}"))),
        };
        self.leave();
        Ok(value)
    }

    /// Whether an index, the sign of the transpose, or a factorial's comes next.
    fn postfix_follows(&self) -> bool {
        matches!(
            self.peek(),
            Token::OpenBracket | Token::Transpose | Token::Factorial
        )
    }

    /// `value`, which starts at `start`, or its factorial if a `!` comes next. Nothing goes on
    /// with that but operators: `3!!` could mean something else than `(3!)!`.
    fn factorial(&mut self, value: Expr, start: usize) -> Expr {
        if self.peek() != &Token::Factorial {
            return value;
        }
        self.next();
        self.placed(Expr::Factorial(Box::new(value)), start)
    }

    /// `value`, which starts at `start`, with the indexes and transposes after it, `A[1, 2]`,
    /// `A⊤`, and then its factorial.
    fn postfix(&mut self, value: Expr, start: usize) -> Result<Expr, ParseError> {
        let mut value = value;
        while matches!(self.peek(), Token::OpenBracket | Token::Transpose) {
            self.grow()?;
            if self.next() == Token::Transpose {
                value = self.placed(Expr::Call("transpose".into(), vec![value]), start);
                continue;
            }
            if self.peek() == &Token::CloseBracket {
                return Err(self.error("an index is missing, such as v[1]"));
            }
            let mut indexes = vec![self.index()?];
            while self.peek() == &Token::Comma {
                if indexes.len() == 2 {
                    return Err(self.error("an element has a row and a column, no more"));
                }
                self.next();
                indexes.push(self.index()?);
            }
            self.close_bracket()?;
            value = self.placed(Expr::Index(Box::new(value), indexes), start);
        }
        Ok(self.factorial(value, start))
    }

    /// One index, up to its `,` or `]`: an expression, or `..` for all.
    fn index(&mut self) -> Result<Index, ParseError> {
        if self.peek() != &Token::Range {
            return Ok(Index::At(self.expr(0)?));
        }
        self.next();
        match self.peek() {
            Token::Comma | Token::CloseBracket | Token::End => Ok(Index::All),
            _ => Err(self.error("a range begins with a number, such as 1..3; .. alone takes all")),
        }
    }

    /// The matrix whose `[` comes next, and its `]`.
    fn matrix(&mut self) -> Result<Expr, ParseError> {
        let after = self.next();
        if self.peek() == &Token::CloseBracket {
            return Err(
                self.error("the matrix is empty; write [1, 2] for a row, [1; 2] for a column")
            );
        }
        // The names loops go through are known before the element that uses them is read.
        self.with_names(self.loop_names(), |parser| parser.matrix_elements(after))
    }

    /// The sum or product whose `sum(` or `product(` was taken, and its `)`: with a loop, or
    /// the function of a vector.
    fn big(&mut self, big: Big) -> Result<Expr, ParseError> {
        self.with_names(self.loop_names(), |parser| parser.big_terms(big))
    }

    /// What `read` reads, with `names` known as variables of it, as they are only given after
    /// what uses them.
    fn with_names(
        &mut self,
        names: Vec<String>,
        read: impl FnOnce(&mut Self) -> Result<Expr, ParseError>,
    ) -> Result<Expr, ParseError> {
        let params = self.params.len();
        self.params.extend(names);
        let read = read(self);
        self.params.truncate(params);
        read
    }

    /// The integral or root whose `integral(` or `root(` was taken, and its `)`.
    fn over(&mut self, over: Over) -> Result<Expr, ParseError> {
        let name = over.name();
        let example = match over {
            Over::Integral => "integral(x^2 for x in 0..1)",
            Over::Root => "root(cos(x) - x for x in 0..1)",
        };
        if self.peek() == &Token::Close {
            return Err(self.error(format!("{name} needs an expression: {example}")));
        }
        let of = self.expr(0)?;
        if self.peek() != &Token::For {
            return Err(self.error(format!("{name} needs a variable and its range: {example}")));
        }
        let start = self.span().start;
        let each = self.one_loop()?;
        let values = match each.values {
            Expr::Placed(_, inner) => *inner,
            values => values,
        };
        let Expr::Range(from, to, None) = values else {
            return Err(ParseError {
                message: format!("{name} goes through a whole range, without a step: {example}"),
                span: start..self.last_end,
            });
        };
        if self.peek() == &Token::For {
            return Err(self.error(format!("{name} has one for; put another {name} in it")));
        }
        self.close()?;
        let span = Span {
            name: each.name,
            from: *from,
            to: *to,
        };
        Ok(Expr::Over(over, Box::new(of), Box::new(span)))
    }

    /// The name that the derivative whose `(` was taken is with respect to.
    fn derivative_name(&self) -> Option<String> {
        let mut depth = 0;
        for pair in self.tokens[self.at..].windows(2) {
            match (&pair[0].0, &pair[1].0) {
                (Token::OpenBracket | Token::Open | Token::EachOpen | Token::OpenBrace, _) => {
                    depth += 1;
                }
                (Token::CloseBracket | Token::Close | Token::CloseBrace, _) if depth == 0 => {
                    return None;
                }
                (Token::CloseBracket | Token::Close | Token::CloseBrace, _) => depth -= 1,
                (Token::Comma, Token::Name(name)) if depth == 0 => return Some(name.clone()),
                _ => {}
            }
        }
        None
    }

    /// The derivative whose `derivative(` was taken, and its `)`.
    fn derivative(&mut self) -> Result<Expr, ParseError> {
        const EXAMPLE: &str = "derivative(s(t), t)";
        if self.peek() == &Token::Close {
            return Err(self.error(format!("{DERIVATIVE} needs an expression: {EXAMPLE}")));
        }
        let of = self.expr(0)?;
        if self.peek() != &Token::Comma {
            return Err(self.error(format!("{DERIVATIVE} needs its variable: {EXAMPLE}")));
        }
        self.next();
        let Token::Name(name) = self.peek().clone() else {
            return Err(self.error(format!("the variable is a name: {EXAMPLE}")));
        };
        if builtins::reserved(&name) {
            return Err(self.error(format!("{name} is predefined and no variable")));
        }
        self.next();
        let mut order = 1;
        if self.peek() == &Token::Comma {
            self.next();
            order = match self.peek() {
                Token::Number(n) if n.fract() == 0.0 && (1.0..=MAX_ORDER.into()).contains(n) => {
                    *n as u32
                }
                _ => {
                    return Err(self.error(format!(
                        "the order of a derivative is a whole number from 1 to {MAX_ORDER}"
                    )));
                }
            };
            self.next();
        }
        self.close()?;
        Ok(Expr::Derivative(Box::new(of), Variable { name, order }))
    }

    fn big_terms(&mut self, big: Big) -> Result<Expr, ParseError> {
        let name = big.name();
        if self.peek() == &Token::Close {
            return Err(self.error(format!(
                "{name} needs a vector, or {name}(k^2 for k in 1..n)"
            )));
        }
        let first = self.expr(0)?;
        if self.peek() != &Token::For {
            return Ok(Expr::Call(name.into(), self.args_after(first)?));
        }
        let each = self.one_loop()?;
        if self.peek() == &Token::For {
            return Err(self.error(format!(
                "{name} has one for; put another {name} in it: \
                 {name}({name}(i*j for j in 1..3) for i in 1..3)"
            )));
        }
        self.close()?;
        Ok(Expr::Big(big, Box::new(first), Box::new(each)))
    }

    /// The names after the `for`s of the brackets or parentheses just opened.
    fn loop_names(&self) -> Vec<String> {
        let mut depth = 0;
        let mut names = Vec::new();
        for pair in self.tokens[self.at..].windows(2) {
            match (&pair[0].0, &pair[1].0) {
                (Token::OpenBracket | Token::Open | Token::EachOpen, _) => depth += 1,
                (Token::CloseBracket | Token::Close, _) if depth == 0 => break,
                (Token::CloseBracket | Token::Close, _) => depth -= 1,
                (Token::For, Token::Name(name)) if depth == 0 => names.push(name.clone()),
                _ => {}
            }
        }
        names
    }

    /// The loops of the brackets whose element was read, and the `]` after them.
    fn loops(&mut self) -> Result<Vec<Loop>, ParseError> {
        let mut loops: Vec<Loop> = Vec::new();
        while self.peek() == &Token::For {
            if loops.len() == 2 {
                return Err(self.error("a matrix has rows and columns, so no more than two for"));
            }
            if let Some((Token::Name(name), span)) = self.tokens.get(self.at + 1)
                && loops.iter().any(|l| l.name == *name)
            {
                return Err(ParseError {
                    message: format!("{name} is used by two for"),
                    span: span.clone(),
                });
            }
            loops.push(self.one_loop()?);
        }
        self.close_bracket()?;
        Ok(loops)
    }

    /// The loop whose `for` comes next: `for t in 0..10`.
    fn one_loop(&mut self) -> Result<Loop, ParseError> {
        self.next();
        let Token::Name(name) = self.peek().clone() else {
            return Err(self.error("after for comes a name: for t in 0..10"));
        };
        if builtins::reserved(&name) {
            return Err(self.error(format!("{name} is predefined and can't be used after for")));
        }
        self.next();
        if self.peek() != &Token::Name("in".into()) {
            return Err(self.error(format!("after for {name} comes in: for {name} in 0..10")));
        }
        let after = self.next();
        let values = self.expr_after(&after, 0)?;
        Ok(Loop { name, values })
    }

    /// The elements after the `[` just taken, `after`, and their `]`.
    fn matrix_elements(&mut self, mut after: Token) -> Result<Expr, ParseError> {
        let mut rows: Vec<Vec<Expr>> = vec![Vec::new()];
        loop {
            let at = self.span().start;
            let element = self.expr_after(&after, 0)?;
            if self.peek() == &Token::For && rows == [[]] {
                return Ok(Expr::Loops(Box::new(element), self.loops()?));
            }
            let number = rows.len();
            if let Some(row) = rows.last_mut() {
                row.push(element);
            }
            let (first, last) = (rows[0].len(), rows[number - 1].len());
            let ends = self.peek() != &Token::Comma;
            if last > first || ends && last < first {
                return Err(ParseError {
                    message: format!(
                        "row {number} has {} than the first: each has {first}",
                        if last > first {
                            "more elements"
                        } else {
                            "fewer elements"
                        },
                    ),
                    span: at..self.last_end,
                });
            }
            match self.peek() {
                Token::Comma => {}
                Token::Semicolon => rows.push(Vec::new()),
                _ => {
                    self.close_bracket()?;
                    return Ok(Expr::Matrix(rows));
                }
            }
            after = self.next();
        }
    }

    /// Takes the `]` that ends a matrix or an index.
    fn close_bracket(&mut self) -> Result<(), ParseError> {
        match self.peek() {
            Token::CloseBracket => {
                self.next();
                Ok(())
            }
            Token::End => Err(self.error("a ] is missing")),
            Token::For => Err(self.error("for follows a single element: [t^2 for t in 0..10]")),
            token => Err(self.error(format!("a , or ] is missing before {token}"))),
        }
    }

    /// The piecewise definition whose `{` comes next, and its `}`.
    fn piecewise(&mut self) -> Result<Expr, ParseError> {
        self.next();
        if self.peek() == &Token::CloseBrace {
            return Err(self.error("a case is missing, such as {0 if x < 0; x otherwise}"));
        }
        let mut cases = Vec::new();
        let mut after = Token::OpenBrace;
        loop {
            let value = self.expr_after(&after, 0)?;
            match self.peek() {
                Token::If => {
                    self.next();
                    cases.push(Case {
                        value,
                        condition: self.condition()?,
                    });
                }
                Token::Otherwise => {
                    if cases.is_empty() {
                        return Err(self.error("a case with if comes before otherwise"));
                    }
                    self.next();
                    if self.peek() == &Token::Semicolon {
                        return Err(self.error("otherwise is the last case"));
                    }
                    self.close_brace()?;
                    return Ok(Expr::Piecewise {
                        cases,
                        otherwise: Some(Box::new(value)),
                    });
                }
                _ => {
                    return Err(
                        self.error("after a case's value comes if with a condition, or otherwise")
                    );
                }
            }
            if self.peek() != &Token::Semicolon {
                self.close_brace()?;
                return Ok(Expr::Piecewise {
                    cases,
                    otherwise: None,
                });
            }
            after = self.next();
        }
    }

    /// Takes the `}` that ends a piecewise definition.
    fn close_brace(&mut self) -> Result<(), ParseError> {
        match self.peek() {
            Token::CloseBrace => {
                self.next();
                Ok(())
            }
            Token::End => Err(self.error("a } is missing")),
            token => Err(self.error(format!("a ; or }} is missing before {token}"))),
        }
    }

    /// A condition: comparisons joined by `or`, which binds less than `and`.
    fn condition(&mut self) -> Result<Condition, ParseError> {
        let mut left = self.all_of()?;
        while self.peek() == &Token::Or {
            self.grow()?;
            self.next();
            left = Condition::Or(Box::new(left), Box::new(self.all_of()?));
        }
        Ok(left)
    }

    /// Comparisons joined by `and`.
    fn all_of(&mut self) -> Result<Condition, ParseError> {
        let mut left = self.single_condition()?;
        while self.peek() == &Token::And {
            self.grow()?;
            self.next();
            left = Condition::And(Box::new(left), Box::new(self.single_condition()?));
        }
        Ok(left)
    }

    /// A comparison, a condition in parentheses, or either after `not`.
    fn single_condition(&mut self) -> Result<Condition, ParseError> {
        self.enter()?;
        let condition = if self.peek() == &Token::Not {
            self.next();
            Condition::Not(Box::new(self.single_condition()?))
        } else if self.condition_in_parentheses() {
            self.next();
            let inner = self.condition()?;
            self.close()?;
            inner
        } else {
            self.comparison()?
        };
        self.leave();
        Ok(condition)
    }

    /// Whether the next token opens parentheses around a condition, not a value: they hold
    /// a comparison or a word joining some, outside of any piecewise definition in them.
    fn condition_in_parentheses(&self) -> bool {
        if self.peek() != &Token::Open {
            return false;
        }
        let (mut parens, mut braces) = (0, 0);
        for (token, _) in &self.tokens[self.at..] {
            match token {
                Token::Open | Token::EachOpen => parens += 1,
                Token::Close => parens -= 1,
                Token::OpenBrace => braces += 1,
                Token::CloseBrace => braces -= 1,
                Token::And | Token::Or | Token::Not if braces == 0 => return true,
                token if braces == 0 && token.comparison().is_some() => return true,
                _ => {}
            }
            if parens == 0 || braces < 0 {
                break;
            }
        }
        false
    }

    /// Values compared: `x < 1`, `0 <= x < 1`.
    fn comparison(&mut self) -> Result<Condition, ParseError> {
        let first = self.expr(0)?;
        let mut rest: Vec<(Comparison, Expr)> = Vec::new();
        while let Some(comparison) = self.peek().comparison() {
            use Comparison::*;
            let goes_on = rest.iter().all(|(before, _)| match before {
                Equal => comparison != NotEqual,
                NotEqual => false,
                Less | LessEqual => matches!(comparison, Equal | Less | LessEqual),
                Greater | GreaterEqual => matches!(comparison, Equal | Greater | GreaterEqual),
            });
            if !goes_on {
                return Err(self.error(
                    "a chain of comparisons goes one way, such as 0 <= x < 1; join others with and",
                ));
            }
            let after = self.next();
            rest.push((comparison, self.expr_after(&after, 0)?));
        }
        if rest.is_empty() {
            return Err(self.error("the condition needs a comparison, such as x > 0"));
        }
        Ok(Condition::Compare(Box::new(first), rest))
    }

    /// The arguments of a call, after its `(`, and its `)`.
    fn args(&mut self) -> Result<Vec<Expr>, ParseError> {
        if self.peek() == &Token::Close {
            return Err(self.error("an argument is missing"));
        }
        let first = self.expr(0)?;
        self.args_after(first)
    }

    /// The arguments of a call after its `first`, that one among them, and its `)`.
    fn args_after(&mut self, first: Expr) -> Result<Vec<Expr>, ParseError> {
        let mut args = vec![first];
        while self.peek() == &Token::Comma {
            self.next();
            args.push(self.expr(0)?);
        }
        if self.peek() == &Token::For {
            return Err(self.error(
                "for makes a vector in brackets, [t^2 for t in 0..10], or follows the only \
                 argument of sum or product",
            ));
        }
        if !matches!(self.peek(), Token::Close | Token::End) {
            return Err(self.error("a , or ) is missing"));
        }
        self.close()?;
        Ok(args)
    }

    /// `number`, which starts at `start`, with its unit if one follows.
    fn quantity(&mut self, number: Expr, start: usize) -> Result<Expr, ParseError> {
        Ok(match self.quantity_unit(start)? {
            Some(unit) => self.placed(Expr::quantity(number, unit), start),
            None => number,
        })
    }

    /// The quantity that starts with the number `value`, next at `start`, if that is
    /// multiplied by a power of ten and a unit follows: `4*10^-3 m`, as `4e-3 m`. After a
    /// `/`, `^` or `∠` it is none, which would take only the number before the `*`.
    fn scaled_quantity(&mut self, value: f64, start: usize) -> Result<Option<Expr>, ParseError> {
        let before = self.tokens[..self.at]
            .iter()
            .rev()
            .map(|(token, _)| token)
            .find(|token| !matches!(token, Token::Minus | Token::Plus));
        if let Some(
            Token::Slash | Token::EachSlash | Token::Caret | Token::EachCaret | Token::Angle,
        ) = before
        {
            return Ok(None);
        }
        let mut ahead = self.tokens[self.at + 1..].iter().map(|(token, _)| token);
        let mut taken = 1;
        let mut next = || {
            taken += 1;
            ahead.next()
        };
        if next() != Some(&Token::Star)
            || next() != Some(&Token::Number(10.0))
            || next() != Some(&Token::Caret)
        {
            return Ok(None);
        }
        let mut token = next();
        let open = token == Some(&Token::Open);
        if open {
            token = next();
        }
        let minus = token == Some(&Token::Minus);
        if minus {
            token = next();
        }
        let power = match token {
            Some(&Token::Number(power)) if power.fract() == 0.0 => Expr::Number(power),
            _ => return Ok(None),
        };
        if open && next() != Some(&Token::Close) {
            return Ok(None);
        }
        let mark = self.mark();
        let place = |token: usize| self.tokens[mark.at + token].1.clone();
        let placed = |place: Range<usize>, expr| Expr::Placed(place, Box::new(expr));
        // `4`, `*`, `10`, `^`, `(`, `-`, `3`, `)`.
        let (four, tens) = (place(0), place(2));
        let digits = place(4 + usize::from(open) + usize::from(minus));
        let end = place(taken - 1).end;
        let mut power = placed(digits.clone(), power);
        if minus {
            power = placed(place(4 + usize::from(open)).start..digits.end, -power);
        }
        let ten = placed(tens.clone(), Expr::Number(10.0));
        let ten = placed(tens.start..end, Expr::binary(Op::Pow, ten, power));
        let value = placed(four, Expr::Number(value));
        let number = placed(start..end, Expr::binary(Op::Mul, value, ten));
        for _ in 0..taken {
            self.next();
        }
        let unit = self.quantity_unit(start)?;
        if unit.is_none() {
            self.back_to(mark);
        }
        Ok(unit.map(|unit| self.placed(Expr::quantity(number, unit), start)))
    }

    /// The unit after the number that starts at `start`, if one follows: a name (which must
    /// be a unit), or parentheses holding only units.
    fn quantity_unit(&mut self, start: usize) -> Result<Option<Unit>, ParseError> {
        match self.peek().clone() {
            // `0..10 step 0.1`.
            Token::Name(name) if name == "step" => Ok(None),
            Token::Name(name) if !units::is_unit(&name) => {
                let number = self.text[start..self.last_end].trim();
                let factor = if self.tokens.get(self.at + 1).map(|t| &t.0) == Some(&Token::Open) {
                    format!("{name}(…)")
                } else {
                    name.clone()
                };
                Err(self.error(format!(
                    "{name} is no unit; to multiply, write {number}*{factor}"
                )))
            }
            Token::Name(_) => self.quantity_factors(start).map(Some),
            Token::Open => {
                let mark = self.mark();
                match self.quantity_factors(start) {
                    Ok(unit) => Ok(Some(unit)),
                    Err(_) => {
                        self.back_to(mark);
                        Ok(None)
                    }
                }
            }
            _ => Ok(None),
        }
    }

    /// The unit of a quantity whose number starts at `start`: its first factor, then those
    /// after `*` and `/` while they are units.
    fn quantity_factors(&mut self, start: usize) -> Result<Unit, ParseError> {
        let unit_start = self.span().start;
        let mut factors = self.unit_factor(Some(start))?;
        loop {
            let sign = match self.peek() {
                Token::Star => 1,
                Token::Slash => -1,
                _ => break,
            };
            let mark = self.mark();
            let operator = self.span().start;
            self.next();
            let next = match self.peek().clone() {
                Token::Name(name) => {
                    let called = matches!(
                        self.tokens.get(self.at + 1).map(|t| &t.0),
                        Some(Token::Open | Token::EachOpen | Token::OpenBracket | Token::Transpose)
                    );
                    if !units::is_unit(&name) || called {
                        None
                    } else if self.params.contains(&name) {
                        let quantity = self.text[start..operator].trim();
                        return Err(self.error(format!(
                            "{name} is a parameter here, but after a number it is a unit; to \
                             use the parameter, write ({quantity}){op}{name}",
                            op = if sign > 0 { '*' } else { '/' },
                        )));
                    } else {
                        Some(self.unit_factor(Some(start))?)
                    }
                }
                // `(s)[1]` is an element, not a unit.
                Token::Open => self
                    .unit_factor(Some(start))
                    .ok()
                    .filter(|_| !self.postfix_follows()),
                _ => None,
            };
            let Some(next) = next else {
                self.back_to(mark);
                break;
            };
            factors.extend(next.into_iter().map(|(name, p)| (name, sign * p)));
        }
        self.finish_unit(factors, unit_start)
    }

    /// A unit: units' names, `*`, `/`, whole powers and parentheses, and nothing else.
    fn unit(&mut self) -> Result<Unit, ParseError> {
        let start = self.span().start;
        let factors = self.unit_product()?;
        self.finish_unit(factors, start)
    }

    /// The unit of `factors`, which began at `start`, unless a temperature in it doesn't
    /// stand alone.
    fn finish_unit(&self, factors: Vec<(String, i32)>, start: usize) -> Result<Unit, ParseError> {
        let alone = factors.len() == 1 && factors[0].1 == 1;
        if !alone && let Some((name, _)) = factors.iter().find(|(n, _)| units::has_offset(n)) {
            return Err(ParseError {
                message: format!(
                    "{name} stands alone: it can't be combined with other units or raised to a \
                     power (use K)"
                ),
                span: start..self.last_end,
            });
        }
        Ok(Unit::new(factors))
    }

    /// Units multiplied and divided.
    fn unit_product(&mut self) -> Result<Vec<(String, i32)>, ParseError> {
        let mut factors = self.unit_factor(None)?;
        loop {
            let sign = match self.peek() {
                Token::Star => 1,
                Token::Slash => -1,
                _ => break,
            };
            self.next();
            let next = self.unit_factor(None)?;
            factors.extend(next.into_iter().map(|(name, p)| (name, sign * p)));
        }
        Ok(factors)
    }

    /// A unit's name or units in parentheses, with a whole power. `number`, where the
    /// number starts if it follows one, refuses a parameter named like the unit.
    fn unit_factor(&mut self, number: Option<usize>) -> Result<Vec<(String, i32)>, ParseError> {
        self.enter()?;
        let mut factors = match self.peek().clone() {
            Token::Name(name) if units::is_unit(&name) => {
                if let Some(start) = number
                    && self.params.contains(&name)
                {
                    let number = self.text[start..self.span().start].trim();
                    return Err(self.error(format!(
                        "{name} is a parameter here, but after a number it is a unit; to \
                         multiply by the parameter, write {number}*{name}"
                    )));
                }
                self.next();
                vec![(name, 1)]
            }
            Token::Name(name) => return Err(self.error(format!("{name} is no unit"))),
            Token::Open => {
                self.next();
                let inner = self.unit_product()?;
                self.close()?;
                inner
            }
            Token::End => return Err(self.error("a unit is missing")),
            token => return Err(self.error(format!("a unit is missing before {token}"))),
        };
        if self.peek() == &Token::Caret {
            self.next();
            let power = self.unit_power()?;
            for (_, p) in &mut factors {
                *p = i64::from(*p)
                    .checked_mul(i64::from(power))
                    .and_then(|p| i32::try_from(p).ok())
                    .filter(|p| p.abs() <= 1000)
                    .ok_or_else(|| self.error("the unit's power is too large"))?;
            }
        }
        self.leave();
        Ok(factors)
    }

    /// A unit's power: a whole number, with its sign, perhaps in parentheses.
    fn unit_power(&mut self) -> Result<i32, ParseError> {
        let open = self.peek() == &Token::Open;
        if open {
            self.next();
        }
        let sign = match self.peek() {
            Token::Minus => {
                self.next();
                -1.0
            }
            Token::Plus => {
                self.next();
                1.0
            }
            _ => 1.0,
        };
        let power = match self.peek() {
            Token::Number(value) if value.fract() == 0.0 && *value <= 1000.0 => sign * value,
            _ => return Err(self.error("a unit's power is a whole number, such as m^2")),
        };
        self.next();
        if open {
            self.close()?;
        }
        Ok(power as i32)
    }

    /// Takes the `)` that ends a group.
    fn close(&mut self) -> Result<(), ParseError> {
        match self.peek() {
            Token::Close => {
                self.next();
                Ok(())
            }
            Token::End => Err(self.error("a ) is missing")),
            token => Err(self
                .decimal_comma()
                .unwrap_or_else(|| self.error(format!("a ) is missing before {token}")))),
        }
    }
}

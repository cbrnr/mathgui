//! The parts of a formula that Shift+↑ selects, one level wider at each press: an operand
//! (a name or number with its scripts, a call, a structure, a unit), then the product,
//! sum, list, definition and equation it belongs to, then the structure around its row,
//! and so on up to the whole formula. `3*x + 5*y`, the caret after `y`, gives `y`, `5*y`,
//! `3*x + 5*y`.
//!
//! The parts are found in the editing tree by the operators' precedence, as the parser
//! reads them, but from a row that may be incomplete: an operand missing next to an
//! operator leaves a part out, never all of them. Text mode's text is read as such a tree
//! too ([`widen_text`]), so both modes select the same parts.
//!
//! A double-click selects the operand under the pointer ([`operand_at`]), the part the
//! first press selects, from where the next ones go on widening.

use std::collections::HashMap;
use std::ops::Range;

use crate::commands::{
    ANGLE, ARROW, EACH_MINUS, EACH_OVER, EACH_PLUS, EACH_TIMES, ELEMENT_OF, RANGE, TRANSPOSE,
};
use crate::editor::Selection;
use crate::rows::{Caret, CaseRows, LOOP_WORDS, Node, OTHERWISE, Row, Step};
use crate::typeset::DEFINE;
use crate::units::{Role, unit_roles_in};

/// What a part of a row is, from what binds least to what binds most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// `t^2 for t in 0..10`.
    Loops,
    /// `0 → Z_R → Z`, a plot's.
    Arrows,
    /// `x < 0 or x > 1`.
    Or,
    /// `x > 0 and x < 1`.
    And,
    /// `not x = 0`.
    Not,
    /// `x + 1 =`, `v = km/h`, `x ≔ 5 =`; a comparison, `0 ≤ x < 1`.
    Equation,
    /// `f(x) ≔ x²`.
    Definition,
    /// `a, b`, the arguments of a call.
    List,
    /// `0..10 step 2`.
    Range,
    /// `a + b - c`.
    Sum,
    /// `a*b/c`.
    Product,
    /// `-a`.
    Negation,
    /// `5∠30°`.
    Polar,
    /// Operands side by side without an operator: a number and its unit (`5 m`,
    /// `230∠30° V`).
    Juxtaposed,
    /// An operand: a name or number with its scripts, a call with its name, a structure
    /// with its scripts, a unit.
    Operand,
}

/// A part of a row: its nodes from `start` to `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

/// A token of a row: an operand's nodes, or an operator.
#[derive(Clone, Copy, Debug)]
enum Token {
    Operand(usize, usize),
    /// The unit of a number in polar form, after its angle.
    PolarUnit(usize, usize),
    Op(usize, char),
    /// A word that joins conditions, or one of loops and ranges.
    Word(usize, usize, Kind),
}

impl Token {
    fn range(self) -> (usize, usize) {
        match self {
            Token::Operand(start, end)
            | Token::PolarUnit(start, end)
            | Token::Word(start, end, _) => (start, end),
            Token::Op(at, _) => (at, at + 1),
        }
    }

    fn is_operand(self) -> bool {
        !matches!(self, Token::Op(..) | Token::Word(..))
    }
}

/// Whether `c` is part of a name or number.
pub(crate) fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '.' || c == '_'
}

/// Whether `node` belongs to the operand before it: a script, an index, the sign of the
/// transpose or a factorial.
pub(crate) fn follows_operand(node: &Node) -> bool {
    matches!(
        node,
        Node::Sup(_) | Node::Sub(_) | Node::Index(_) | Node::Char(TRANSPOSE | '!')
    )
}

/// The level of the operator `c` between two operands; `None` for a character that is no
/// operator.
fn level(c: char) -> Option<Kind> {
    match c {
        DEFINE => Some(Kind::Definition),
        '=' | '<' | '>' | '\u{2260}' | '\u{2264}' | '\u{2265}' => Some(Kind::Equation),
        ',' => Some(Kind::List),
        RANGE => Some(Kind::Range),
        ARROW => Some(Kind::Arrows),
        ELEMENT_OF => Some(Kind::Loops),
        '+' | '-' | '\u{2212}' | EACH_PLUS | EACH_MINUS => Some(Kind::Sum),
        '*' | '/' | '\u{B7}' | '\u{D7}' | '\u{F7}' | '\u{22C5}' | EACH_TIMES | EACH_OVER => {
            Some(Kind::Product)
        }
        ANGLE => Some(Kind::Polar),
        _ => None,
    }
}

/// The tokens of `row`: operands, units after their numbers among them, and operators.
/// Spaces are skipped; any other character is an operand of its own. In a case's condition
/// (`condition`), `and`, `or` and `not` are operators too.
fn tokens(row: &Row, condition: bool) -> Vec<Token> {
    let nodes = &row.nodes;
    let roles = unit_roles_in(row, condition);
    let units: Vec<bool> = roles.iter().map(Option::is_some).collect();
    let scripts = |mut i: usize| {
        while i < nodes.len() && !units[i] && follows_operand(&nodes[i]) {
            i += 1;
        }
        i
    };
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        let start = i;
        if units[i] {
            while i < nodes.len() && roles[i] == roles[start] {
                i += 1;
            }
            tokens.push(match roles[start] {
                Some(Role::Polar) => Token::PolarUnit(start, i),
                _ => Token::Operand(start, i),
            });
            continue;
        }
        match nodes[i] {
            Node::Char(' ') => {
                i += 1;
                continue;
            }
            Node::Char(c) if word(c) => {
                while i < nodes.len() && !units[i] && matches!(nodes[i], Node::Char(c) if word(c)) {
                    i += 1;
                }
                let joins = condition
                    .then(|| condition_word(&nodes[start..i]))
                    .flatten()
                    .or_else(|| loop_word(&nodes[start..i], &tokens));
                if let Some(kind) = joins {
                    tokens.push(Token::Word(start, i, kind));
                    continue;
                }
                // A call: its name with its parentheses.
                if i < nodes.len() && !units[i] && matches!(nodes[i], Node::Paren(_)) {
                    i += 1;
                }
                i = scripts(i);
            }
            Node::Char(c) if level(c).is_some() => {
                tokens.push(Token::Op(i, c));
                i += 1;
                continue;
            }
            Node::Char(_) => i = scripts(i + 1),
            Node::Paren(_)
            | Node::Frac { .. }
            | Node::Sqrt(_)
            | Node::Matrix(_)
            | Node::Big { .. }
            | Node::Integral { .. }
            | Node::Derivative { .. }
            | Node::Cases(_) => {
                i = scripts(i + 1);
            }
            // Scripts with nothing before them to belong to are an operand of their own.
            Node::Sup(_) | Node::Sub(_) | Node::Index(_) => i = scripts(i).max(i + 1),
        }
        tokens.push(Token::Operand(start, i));
    }
    tokens
}

/// The word of a loop or a range that `nodes` spell after the tokens `before`, as the kind of
/// part it makes. `in` and `step` are names but after `for t` and `..`.
fn loop_word(nodes: &[Node], before: &[Token]) -> Option<Kind> {
    let spells = |word: &str| nodes == Row::chars(word).nodes;
    let after_for = matches!(
        before,
        [.., Token::Word(_, _, Kind::Loops), Token::Operand(..)]
    );
    let in_range = before.iter().any(|t| matches!(t, Token::Op(_, RANGE)));
    if spells("for") || spells("in") && after_for {
        Some(Kind::Loops)
    } else {
        (spells("step") && in_range).then_some(Kind::Range)
    }
}

/// The word that joins conditions `nodes` spell, as the kind of part it makes.
fn condition_word(nodes: &[Node]) -> Option<Kind> {
    let spells = |word: &str| nodes.iter().cloned().eq(word.chars().map(Node::Char));
    [("or", Kind::Or), ("and", Kind::And), ("not", Kind::Not)]
        .into_iter()
        .find_map(|(word, kind)| spells(word).then_some(kind))
}

/// The parts of `row`, a case's condition where `condition` says so, in no particular order;
/// parts of more than one kind may cover the same nodes. The whole row is not among them
/// unless it is a part of its own.
pub fn parts(row: &Row, condition: bool) -> Vec<Part> {
    let mut parts = Vec::new();
    split(&tokens(row, condition), Kind::Loops, &mut parts);
    parts
}

/// The kind that comes after `kind`, binding more.
fn next(kind: Kind) -> Kind {
    match kind {
        Kind::Loops => Kind::Arrows,
        Kind::Arrows => Kind::Or,
        Kind::Or => Kind::And,
        Kind::And => Kind::Not,
        Kind::Not => Kind::Equation,
        Kind::Equation => Kind::Definition,
        Kind::Definition => Kind::List,
        Kind::List => Kind::Range,
        Kind::Range => Kind::Sum,
        Kind::Sum => Kind::Product,
        Kind::Product => Kind::Negation,
        Kind::Negation => Kind::Polar,
        Kind::Polar => Kind::Juxtaposed,
        Kind::Juxtaposed | Kind::Operand => Kind::Operand,
    }
}

/// Adds the parts of `tokens`, read at `kind` and the kinds that bind more, to `parts`.
fn split(tokens: &[Token], kind: Kind, parts: &mut Vec<Part>) {
    let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else {
        return;
    };
    let whole = |kind| Part {
        start: first.range().0,
        end: last.range().1,
        kind,
    };
    match kind {
        Kind::Not => {
            if let Token::Word(_, _, Kind::Not) = first {
                parts.push(whole(kind));
                return split(&tokens[1..], kind, parts);
            }
            split(tokens, next(kind), parts);
        }
        Kind::Negation => {
            if let Token::Op(_, '-' | '\u{2212}' | '+') = first {
                parts.push(whole(kind));
                return split(&tokens[1..], kind, parts);
            }
            split(tokens, next(kind), parts);
        }
        Kind::Polar => {
            let angle = |t: &Token| matches!(t, Token::Op(_, ANGLE));
            if !tokens.iter().any(angle) {
                return split(tokens, next(kind), parts);
            }
            // The unit after the angle is the whole number's.
            if let Token::PolarUnit(..) = last {
                parts.push(whole(Kind::Juxtaposed));
                let (number, unit) = tokens.split_at(tokens.len() - 1);
                split(unit, next(kind), parts);
                return split(number, kind, parts);
            }
            parts.push(whole(kind));
            for piece in tokens.split(angle) {
                split(piece, Kind::Negation, parts);
            }
        }
        Kind::Juxtaposed | Kind::Operand => {
            if tokens.len() > 1 {
                parts.push(whole(Kind::Juxtaposed));
            }
            for token in tokens {
                if token.is_operand() {
                    let (start, end) = token.range();
                    parts.push(Part {
                        start,
                        end,
                        kind: Kind::Operand,
                    });
                }
            }
        }
        _ => {
            // The operators of this level between two operands: a sign after an operator,
            // or at the start, belongs to a negation instead.
            let binary = |i: usize| match tokens[i] {
                Token::Op(_, c) => {
                    level(c) == Some(kind)
                        && (kind != Kind::Sum || i > 0 && tokens[i - 1].is_operand())
                }
                Token::Word(_, _, word) => word == kind,
                _ => false,
            };
            let mut pieces = 0;
            let mut from = 0;
            for i in 0..=tokens.len() {
                if i == tokens.len() || binary(i) {
                    split(&tokens[from..i], next(kind), parts);
                    pieces += 1;
                    from = i + 1;
                }
            }
            if pieces > 1 {
                parts.push(whole(kind));
            }
        }
    }
}

/// The part the selection from `start` to `end` in the row at `path` widens to: see the
/// module's description. With no selection (`start == end`, the caret), the operand at
/// the caret: before it, or after it where none is before it; after an operator, none.
pub fn widen(root: &Row, path: &[Step], start: usize, end: usize) -> Option<Selection> {
    let row = root.row_at(path)?;
    let parts = parts(row, root.in_condition(path));
    let select = |start: usize, end: usize| Selection {
        path: path.to_vec(),
        start,
        end,
    };
    if start == end {
        let operands = || parts.iter().filter(|p| p.kind == Kind::Operand);
        let at = operands()
            .find(|p| p.start < end && end <= p.end)
            .or_else(|| operands().find(|p| p.start == end))
            .or_else(|| {
                // Before a space typed after it.
                let before = end.checked_sub(1)?;
                (row.nodes[before] == Node::Char(' '))
                    .then(|| operands().find(|p| p.end == before))?
            });
        if let Some(part) = at {
            return Some(select(part.start, part.end));
        }
        if end > 0 {
            return None;
        }
    }
    let wider = parts
        .iter()
        .filter(|p| p.start <= start && end <= p.end && (p.start, p.end) != (start, end))
        .min_by_key(|p| p.end - p.start);
    if let Some(part) = wider {
        return Some(select(part.start, part.end));
    }
    if (start, end) != (0, row.len()) && !row.is_empty() {
        return Some(select(0, row.len()));
    }
    // The structure the row is in, as the operand it is part of in its own row.
    let (step, parent) = path.split_last()?;
    let around = parts_around(root, parent, step.node)?;
    Some(Selection {
        path: parent.to_vec(),
        start: around.0,
        end: around.1,
    })
}

/// The operand at `caret` in `root`, which a double-click there selects: the one after the
/// caret if `after` (the pointer was right of it), the one before it otherwise; the one on
/// the other side where there is none on that one. `None` between two operators, and in
/// an empty row.
pub fn operand_at(root: &Row, caret: &Caret, after: bool) -> Option<Selection> {
    let row = root.row_at(&caret.path)?;
    let at = caret.offset;
    let parts = parts(row, root.in_condition(&caret.path));
    let operands = || parts.iter().filter(|p| p.kind == Kind::Operand);
    let before_it = || operands().find(|p| p.start < at && at <= p.end);
    let after_it = || operands().find(|p| p.start <= at && at < p.end);
    let part = if after {
        after_it().or_else(before_it)
    } else {
        before_it().or_else(after_it)
    }?;
    Some(Selection {
        path: caret.path.clone(),
        start: part.start,
        end: part.end,
    })
}

/// The least part of the row at `path` that holds its node `node`.
fn parts_around(root: &Row, path: &[Step], node: usize) -> Option<(usize, usize)> {
    let row = root.row_at(path)?;
    parts(row, root.in_condition(path))
        .iter()
        .filter(|p| p.start <= node && node < p.end)
        .min_by_key(|p| p.end - p.start)
        .map(|p| (p.start, p.end))
        .or(Some((node, node + 1)))
}

/// The selections that widening went through, for narrowing to go back: in the editor's
/// tree, or in text mode's characters.
#[derive(Clone, Debug, PartialEq)]
pub struct Levels<T>(Vec<T>);

impl<T> Default for Levels<T> {
    fn default() -> Levels<T> {
        Levels(Vec::new())
    }
}

impl<T: Clone + PartialEq> Levels<T> {
    /// The selection `from` was widened to `to`. If `from` was made otherwise, going back
    /// ends there.
    pub fn widen(&mut self, from: T, to: T) {
        if from == to {
            return;
        }
        if self.0.last() != Some(&from) {
            self.0 = vec![from];
        }
        self.0.push(to);
    }

    /// What the selection `now` was widened from; `None` if it was made otherwise.
    pub fn narrow(&mut self, now: &T) -> Option<T> {
        if self.0.last() != Some(now) || self.0.len() < 2 {
            return None;
        }
        self.0.pop();
        self.0.last().cloned()
    }
}

/// The nodes between carets `a` and `b`, in the row both are in or around: a caret in a
/// structure's row stands for the whole structure in a row further out. The selection a
/// drag from `a` to `b` makes.
pub fn between(a: &Caret, b: &Caret) -> Selection {
    let common = a
        .path
        .iter()
        .zip(&b.path)
        .take_while(|(x, y)| x.node == y.node && x.child == y.child)
        .count();
    let range = |caret: &Caret| match caret.path.get(common) {
        Some(step) => (step.node, step.node + 1),
        None => (caret.offset, caret.offset),
    };
    let (from, to) = (range(a), range(b));
    Selection {
        path: a.path[..common].to_vec(),
        start: from.0.min(to.0),
        end: from.1.max(to.1),
    }
}

/// Text mode's text read as an editing tree, and the characters each node came from.
struct Read {
    row: Row,
    chars: Chars,
}

/// Where the rows of a tree read from text are in the text, by their paths.
#[derive(Default)]
struct Chars {
    /// The range of characters of each node of a row.
    nodes: HashMap<Vec<Step>, Vec<Range<usize>>>,
    /// The range of characters of the rows of cases and matrices, which say which of them
    /// holds the caret.
    several: HashMap<Vec<Step>, Range<usize>>,
}

/// Where a row read from text ends, besides the text's end.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// Only there.
    Text,
    /// At a `)`.
    Paren,
    /// A case's value: at `if`, `otherwise`, `;` or `}`.
    Value,
    /// A case's condition: at `;` or `}`.
    Condition,
    /// An index: at `]`.
    Index,
    /// An element of a matrix: at `,`, `;` or `]`.
    Element,
}

impl Read {
    /// `text` as a tree: parentheses as [`Node::Paren`], a power as [`Node::Sup`] (`^2`,
    /// `^-1`, `^(a+b)`), braces as [`Node::Cases`], brackets as [`Node::Matrix`] and
    /// [`Node::Index`], `:=` as `≔`, `@` as `∠`, `<=` as `≤`,
    /// spaces left out but between words.
    fn new(text: &str) -> Read {
        let text: Vec<char> = text.chars().collect();
        let mut chars = Chars::default();
        let mut at = 0;
        let row = read_row(&text, &mut at, &[], End::Text, &mut chars);
        Read { row, chars }
    }

    /// The caret at character `at` of the text.
    fn caret(&self, at: usize) -> Caret {
        let mut path = Vec::new();
        loop {
            let ranges = self.chars.nodes.get(&path).map_or(&[][..], Vec::as_slice);
            let row = self.row.row_at(&path);
            let inside = ranges.iter().enumerate().find(|(i, r)| {
                r.start < at
                    && at < r.end
                    && row
                        .and_then(|row| row.nodes.get(*i))
                        .is_some_and(|n| n.child_count() > 0)
            });
            match inside {
                Some((node, _)) => {
                    // Of several rows, the last that begins before the caret.
                    path.push(Step { node, child: 0 });
                    let last = path.len() - 1;
                    for child in 1.. {
                        let mut next = path.clone();
                        next[last].child = child;
                        match self.chars.several.get(&next) {
                            Some(range) if range.start <= at => path = next,
                            _ => break,
                        }
                    }
                }
                None => {
                    let offset = ranges.iter().filter(|r| r.start < at).count();
                    return Caret { path, offset };
                }
            }
        }
    }

    /// The characters of `selection`.
    fn range(&self, selection: &Selection) -> Option<Range<usize>> {
        let ranges = self.chars.nodes.get(&selection.path)?;
        let first = ranges.get(selection.start)?;
        let last = ranges.get(selection.end.checked_sub(1)?)?;
        Some(first.start..last.end)
    }
}

/// The word that starts at `text[at]`.
fn word_at(text: &[char], at: usize) -> String {
    text[at..].iter().take_while(|&&c| word(c)).collect()
}

/// The cases after the `{` before `text[*at]`, and their `}` if there is one.
fn read_cases(text: &[char], at: &mut usize, path: &[Step], chars: &mut Chars) -> Node {
    let mut cases = Vec::new();
    let mut path = path.to_vec();
    let last = path.len() - 1;
    loop {
        let mut row = |child: usize, end: End, at: &mut usize| {
            path[last].child = child;
            let start = *at;
            let row = read_row(text, at, &path, end, chars);
            chars.several.insert(path.clone(), start..*at);
            row
        };
        let value = row(2 * cases.len(), End::Value, at);
        if word_at(text, *at) == "if" {
            *at += 2;
        }
        let condition = row(2 * cases.len() + 1, End::Condition, at);
        cases.push(CaseRows { value, condition });
        let more = text.get(*at) == Some(&';');
        if *at < text.len() {
            *at += 1;
        }
        if !more {
            return Node::Cases(cases);
        }
    }
}

/// The elements after the `[` before `text[*at]`, and their `]` if there is one.
fn read_matrix(text: &[char], at: &mut usize, path: &[Step], chars: &mut Chars) -> Node {
    let mut rows = vec![Vec::new()];
    let mut path = path.to_vec();
    let last = path.len() - 1;
    loop {
        let start = *at;
        let element = read_row(text, at, &path, End::Element, chars);
        chars.several.insert(path.clone(), start..*at);
        path[last].child += 1;
        if let Some(row) = rows.last_mut() {
            row.push(element);
        }
        let sign = text.get(*at);
        if sign == Some(&';') {
            rows.push(Vec::new());
        }
        if *at < text.len() {
            *at += 1;
        }
        if !matches!(sign, Some(',' | ';')) {
            return Node::Matrix(rows);
        }
    }
}

/// The row that starts at `text[*at]`, up to its `end` (not taken) or the text's.
fn read_row(text: &[char], at: &mut usize, path: &[Step], end: End, chars: &mut Chars) -> Row {
    let mut nodes = Vec::new();
    let mut ranges = Vec::new();
    let child = |nodes: &Vec<Node>| {
        let mut path = path.to_vec();
        path.push(Step {
            node: nodes.len(),
            child: 0,
        });
        path
    };
    while let Some(&c) = text.get(*at) {
        let start = *at;
        if c.is_whitespace() {
            *at += 1;
            let after_word = matches!(nodes.last(), Some(Node::Char(c)) if word(*c));
            if after_word && text.get(*at).is_some_and(|&c| word(c)) {
                nodes.push(Node::Char(' '));
                ranges.push(start..*at);
            }
            continue;
        }
        let ends = match end {
            End::Text => false,
            End::Paren => c == ')',
            End::Value | End::Condition => matches!(c, ';' | '}'),
            End::Index => c == ']',
            End::Element => matches!(c, ',' | ';' | ']'),
        };
        let word_before = start > 0 && word(text[start - 1]);
        if ends
            || end == End::Value
                && !word_before
                && matches!(word_at(text, start).as_str(), "if" | OTHERWISE)
        {
            // The space before the word is not the value's.
            if nodes.last() == Some(&Node::Char(' ')) {
                nodes.pop();
                ranges.pop();
            }
            break;
        }
        let after_word = matches!(nodes.last(), Some(Node::Char(c)) if word(*c));
        let node = match c {
            '{' => {
                *at += 1;
                read_cases(text, at, &child(&nodes), chars)
            }
            // `in [1; 2]` goes through a matrix.
            '[' if nodes.last().is_some_and(takes_index) && !after_loop_word(&text[..start]) => {
                *at += 1;
                let inner = read_row(text, at, &child(&nodes), End::Index, chars);
                if text.get(*at) == Some(&']') {
                    *at += 1;
                }
                Node::Index(inner)
            }
            '[' => {
                *at += 1;
                read_matrix(text, at, &child(&nodes), chars)
            }
            '.' if let Some(sign) = dotted_sign(text.get(*at + 1)) => {
                *at += 2;
                Node::Char(sign)
            }
            // Outside of cases, `5!=` shows a factorial.
            '<' | '>' | '!'
                if text.get(*at + 1) == Some(&'=') && (c != '!' || in_cases(&text[..start])) =>
            {
                *at += 2;
                Node::Char(match c {
                    '<' => '\u{2264}',
                    '>' => '\u{2265}',
                    _ => '\u{2260}',
                })
            }
            '-' if text.get(*at + 1) == Some(&'>') => {
                *at += 2;
                Node::Char(ARROW)
            }
            '(' => {
                *at += 1;
                let inner = read_row(text, at, &child(&nodes), End::Paren, chars);
                if text.get(*at) == Some(&')') {
                    *at += 1;
                }
                Node::Paren(inner)
            }
            '^' => {
                *at += 1;
                while text.get(*at).is_some_and(|c| c.is_whitespace()) {
                    *at += 1;
                }
                let path = child(&nodes);
                match text.get(*at) {
                    Some('(') => {
                        *at += 1;
                        let inner = read_row(text, at, &path, End::Paren, chars);
                        if text.get(*at) == Some(&')') {
                            *at += 1;
                        }
                        Node::Sup(inner)
                    }
                    Some(&c) if word(c) || c == '-' || c == '\u{2212}' => {
                        let mut inner = Vec::new();
                        let mut inner_ranges = Vec::new();
                        let mut first = true;
                        while let Some(&c) = text.get(*at) {
                            let sign = first && (c == '-' || c == '\u{2212}');
                            if !(word(c) || sign) {
                                break;
                            }
                            inner.push(Node::Char(c));
                            inner_ranges.push(*at..*at + 1);
                            *at += 1;
                            first = false;
                        }
                        chars.nodes.insert(path, inner_ranges);
                        Node::Sup(Row::new(inner))
                    }
                    _ => Node::Char('^'),
                }
            }
            ':' if text.get(*at + 1) == Some(&'=') => {
                *at += 2;
                Node::Char(DEFINE)
            }
            '@' => {
                *at += 1;
                Node::Char(ANGLE)
            }
            c if (c.is_ascii_digit() || c == '.') && !after_word => {
                // A number, its exponent's sign standing as a digit: `1.5e-9` is one operand.
                let end = number_end(text, start);
                for (i, &c) in text[start..end].iter().enumerate() {
                    let c = if matches!(c, '+' | '-') { '0' } else { c };
                    nodes.push(Node::Char(c));
                    ranges.push(start + i..start + i + 1);
                }
                *at = end;
                continue;
            }
            c => {
                *at += 1;
                Node::Char(c)
            }
        };
        nodes.push(node);
        ranges.push(start..*at);
    }
    chars.nodes.insert(path.to_vec(), ranges);
    Row::new(nodes)
}

/// Whether `text` ends in a piecewise definition.
fn in_cases(text: &[char]) -> bool {
    let count = |brace| text.iter().filter(|&&c| c == brace).count();
    count('{') > count('}')
}

/// Whether `text` ends with a word of loops and a space.
fn after_loop_word(text: &[char]) -> bool {
    let text: String = text.iter().collect();
    let before = text.trim_end();
    before.len() < text.len()
        && LOOP_WORDS.iter().any(|word| {
            before
                .strip_suffix(word)
                .is_some_and(|rest| rest.ends_with(char::is_whitespace))
        })
}

/// The one character for the operator that `c` makes after a `.`: `⊕` for `.+`, `⊖` for `.-`, `⊙` for `.*`, `⊘` for `./`,
/// `‥` for `..`.
pub(crate) fn dotted_sign(c: Option<&char>) -> Option<char> {
    match c? {
        '+' => Some(EACH_PLUS),
        '-' | '\u{2212}' => Some(EACH_MINUS),
        '*' | '\u{B7}' | '\u{D7}' | '\u{22C5}' => Some(EACH_TIMES),
        '/' | '\u{F7}' => Some(EACH_OVER),
        '.' => Some(RANGE),
        _ => None,
    }
}

/// Whether brackets after `node` are an index, not a matrix.
pub(crate) fn takes_index(node: &Node) -> bool {
    match node {
        Node::Char(c) => word(*c) || *c == TRANSPOSE,
        Node::Sup(_)
        | Node::Cases(_)
        | Node::Big { .. }
        | Node::Integral { .. }
        | Node::Derivative { .. } => false,
        _ => true,
    }
}

/// Where the number that starts at `text[start]` ends, as the parser reads it.
fn number_end(text: &[char], start: usize) -> usize {
    let digits = |mut i: usize| {
        while text.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let mut end = digits(start);
    if text.get(end) == Some(&'.')
        && !matches!(text.get(end + 1), Some('^' | '('))
        && dotted_sign(text.get(end + 1)).is_none()
    {
        end = digits(end + 1);
    }
    if matches!(text.get(end), Some('e' | 'E')) {
        let mut exponent = end + 1;
        if matches!(text.get(exponent), Some('+' | '-')) {
            exponent += 1;
        }
        if text.get(exponent).is_some_and(char::is_ascii_digit) {
            end = digits(exponent);
        }
    }
    end
}

/// The characters of the operand at character `at` of text mode's `text`, as
/// [`operand_at`] finds it.
pub fn operand_at_text(text: &str, at: usize, after: bool) -> Option<Range<usize>> {
    let read = Read::new(text);
    let operand = operand_at(&read.row, &read.caret(at), after)?;
    read.range(&operand)
}

/// The characters of text mode's `text` that the selection of characters `selected`
/// widens to (see the module's description), the caret where `selected` is empty.
pub fn widen_text(text: &str, selected: Range<usize>) -> Option<Range<usize>> {
    let read = Read::new(text);
    let (a, b) = (read.caret(selected.start), read.caret(selected.end));
    let from = between(&a, &b);
    let wider = widen(&read.row, &from.path, from.start, from.end)?;
    read.range(&wider)
}

/// The bracket beside the caret after `caret` characters of text mode's `text`, the one before it
/// first, and its partner, as characters' indexes. No partner for one that has none; an opening
/// one the caret is right after isn't told then, as what it encloses is still to be typed.
pub fn brackets_at(text: &str, caret: usize) -> Option<(usize, Option<usize>)> {
    let mut open: Vec<(usize, char)> = Vec::new();
    let mut partners: Vec<(usize, Option<usize>)> = Vec::new();
    for (i, c) in text.chars().enumerate() {
        let opening = match c {
            '(' | '[' | '{' => {
                open.push((i, c));
                continue;
            }
            ')' => '(',
            ']' => '[',
            '}' => '{',
            _ => continue,
        };
        // One of another kind that isn't closed before it leaves both without a partner.
        let partner = open.pop_if(|(_, c)| *c == opening).map(|(at, _)| at);
        partners.push((i, partner));
        partners.extend(partner.map(|at| (at, Some(i))));
    }
    partners.extend(open.iter().map(|&(at, _)| (at, None)));
    let at = |i: usize| partners.iter().find(|(at, _)| *at == i).copied();
    let typed = |i: usize| open.iter().any(|&(at, _)| at == i);
    let before = caret.checked_sub(1).filter(|&i| !typed(i)).and_then(at);
    before.or_else(|| at(caret))
}

/// The characters of text mode's `text` that are units, as the parser reads them (see
/// [`crate::units::unit_nodes`]): `m/s^2` of `9.81 m/s^2`, `km/h` of `v = km/h`; spaces inside a unit
/// included, in order.
pub fn unit_chars(text: &str) -> Vec<Range<usize>> {
    let read = Read::new(text);
    let mut found = Vec::new();
    units_in(&read, &read.row, &mut Vec::new(), &mut found);
    found.sort_by_key(|r| r.start);
    // A unit's nodes side by side are one range, with the spaces between them.
    let mut joined: Vec<Range<usize>> = Vec::new();
    for range in found {
        match joined.last_mut() {
            Some(last)
                if text
                    .chars()
                    .skip(last.end)
                    .take(range.start.saturating_sub(last.end))
                    .all(char::is_whitespace) =>
            {
                last.end = last.end.max(range.end);
            }
            _ => joined.push(range),
        }
    }
    joined
}

/// Adds the characters of the units in `row`, at `path` in `read`'s tree, to `found`.
fn units_in(read: &Read, row: &Row, path: &mut Vec<Step>, found: &mut Vec<Range<usize>>) {
    let Some(ranges) = read.chars.nodes.get(path.as_slice()) else {
        return;
    };
    let units = unit_roles_in(row, read.row.in_condition(path));
    for (index, node) in row.nodes.iter().enumerate() {
        if units[index].is_some() {
            found.extend(ranges.get(index).cloned());
            continue;
        }
        for child in 0..node.child_count() {
            if let Some(inner) = node.child(child) {
                path.push(Step { node: index, child });
                units_in(read, inner, path, found);
                path.pop();
            }
        }
    }
}

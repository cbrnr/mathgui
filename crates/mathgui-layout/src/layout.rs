//! A formula's editing tree laid out as TeX lays out math, with the font's MATH constants:
//! glyphs on baselines, fraction bars, placeholders and paths, a stop for every place the
//! caret can be, and each row's box, to draw a selection in. Fractions keep their numerator and denominator at full size; scripts
//! are smaller, and a superscript after a subscript goes above it. A name of one letter is
//! set in math italic, a longer one (`sin`, `max`) upright; a unit after a number is
//! upright, a thin space after its number (`5 m`, see [`unit_roles_in`]); a sign with nothing
//! before it to operate on (`-x`, `x ≔ -1`) has no space around it. The cases of a piecewise
//! definition go one below the other after a brace, their values and conditions in columns; the
//! elements of a matrix in rows and columns between brackets. A sum has its limits below and
//! above its sign, an integral beside it, with an upright `d` before its variable; a derivative is
//! a fraction of such `d`s before what it is of.
//!
//! Coordinates are in points: x from the formula's left edge, y downward from its baseline.

use mathgui_core::commands::{
    ANGLE, ARROW, EACH_MINUS, EACH_OVER, EACH_PLUS, EACH_TIMES, ELEMENT_OF, INTEGRAL, RANGE,
    TRANSPOSE, unfinished,
};
use mathgui_core::look::DecimalMark;
use mathgui_core::marks::Mark;
use mathgui_core::rows::{CONDITION_WORDS, Caret, LOOP_WORDS, Node, Row, Step};
use mathgui_core::units::unit_roles_in;

use crate::font::{Constants, Face, GlyphBox, MathFont};

/// An axis-aligned rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    fn shifted(self, dx: f32, dy: f32) -> Rect {
        Rect {
            left: self.left + dx,
            top: self.top + dy,
            right: self.right + dx,
            bottom: self.bottom + dy,
        }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }
}

/// Something to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// The glyph of `c` in `face`, `size` points large, its baseline's left end at `x`,
    /// `baseline`.
    Glyph {
        c: char,
        x: f32,
        baseline: f32,
        size: f32,
        face: Face,
    },
    /// A filled rectangle: a fraction bar.
    Rule(Rect),
    /// An empty row to fill.
    Placeholder(Rect),
    /// A line through `points`, `width` wide: a radical sign, tall parentheses.
    Path { points: Vec<[f32; 2]>, width: f32 },
    /// A filled shape without dents, by its corners: an arrowhead, a point of a plot.
    Shape(Vec<[f32; 2]>),
}

impl Item {
    pub(crate) fn shifted(self, dx: f32, dy: f32) -> Item {
        match self {
            Item::Glyph {
                c,
                x,
                baseline,
                size,
                face,
            } => Item::Glyph {
                c,
                x: x + dx,
                baseline: baseline + dy,
                size,
                face,
            },
            Item::Rule(rect) => Item::Rule(rect.shifted(dx, dy)),
            Item::Placeholder(rect) => Item::Placeholder(rect.shifted(dx, dy)),
            Item::Path { points, width } => Item::Path {
                points: points.iter().map(|[x, y]| [x + dx, y + dy]).collect(),
                width,
            },
            Item::Shape(points) => {
                Item::Shape(points.iter().map(|[x, y]| [x + dx, y + dy]).collect())
            }
        }
    }
}

/// Where the caret is drawn for one of its places: a vertical line at `x` from `top` to
/// `bottom`.
#[derive(Clone, Debug, PartialEq)]
pub struct CaretStop {
    pub caret: Caret,
    pub x: f32,
    pub top: f32,
    pub bottom: f32,
}

/// Where a row of the tree was laid out: its path from the formula's row, and its extent.
#[derive(Clone, Debug, PartialEq)]
pub struct RowBox {
    pub path: Vec<Step>,
    pub rect: Rect,
}

/// Where a node of a row was laid out: the row's path, the node's index in it, and how far down
/// it reaches.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeEnd {
    pub path: Vec<Step>,
    pub node: usize,
    pub bottom: f32,
}

/// A laid out formula: its extent around the baseline, what to draw, the caret's places,
/// and where each row went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Formula {
    pub width: f32,
    /// Above the baseline.
    pub ascent: f32,
    /// Below the baseline.
    pub descent: f32,
    pub items: Vec<Item>,
    pub carets: Vec<CaretStop>,
    pub rows: Vec<RowBox>,
    /// How far down each node of those rows reaches.
    pub nodes: Vec<NodeEnd>,
    /// The items of what [`layout_with_insets`] set into the formula, which is no part of
    /// its tree; empty without one.
    pub insets: Vec<std::ops::Range<usize>>,
    /// The items of its units (see [`unit_roles_in`]), a fraction's bar among them (`m/s²`),
    /// to be drawn apart from names.
    pub units: Vec<std::ops::Range<usize>>,
    /// The items of backslashes with letters that are no command (yet), and whether more letters
    /// could make them one.
    pub commands: Vec<(std::ops::Range<usize>, bool)>,
}

impl Formula {
    /// Whether item `index` is part of an inset.
    pub fn in_inset(&self, index: usize) -> bool {
        self.insets.iter().any(|r| r.contains(&index))
    }

    /// Whether item `index` is part of a unit.
    pub fn in_unit(&self, index: usize) -> bool {
        self.units.iter().any(|r| r.contains(&index))
    }

    /// Whether item `index` is part of a command not finished: whether more letters could make it
    /// one.
    pub fn in_command(&self, index: usize) -> Option<bool> {
        let mut commands = self.commands.iter();
        commands
            .find(|(r, _)| r.contains(&index))
            .map(|&(_, begins)| begins)
    }

    /// Where the caret is drawn at `caret`, if that is a place in the formula.
    pub fn stop(&self, caret: &Caret) -> Option<&CaretStop> {
        self.carets.iter().find(|s| s.caret == *caret)
    }

    /// The extent of the row at `path`.
    pub fn row_box(&self, path: &[Step]) -> Option<Rect> {
        self.rows.iter().find(|r| r.path == path).map(|r| r.rect)
    }

    /// Where a line below what `mark` names goes: from where to where across, and how far down
    /// that reaches.
    pub fn below(&self, mark: &Mark) -> Option<(f32, f32, f32)> {
        if mark.nodes.is_empty() {
            let row = self.row_box(&mark.path)?;
            return Some((row.left, row.right, row.bottom));
        }
        let x = |offset| {
            let caret = Caret {
                path: mark.path.clone(),
                offset,
            };
            Some(self.stop(&caret)?.x)
        };
        let marked = self
            .nodes
            .iter()
            .filter(|n| n.path == mark.path && mark.nodes.contains(&n.node));
        let bottom = marked.map(|n| n.bottom).reduce(f32::max)?;
        Some((x(mark.nodes.start)?, x(mark.nodes.end)?, bottom))
    }

    /// Where the caret goes from `caret` with the up arrow (`up`) or the down arrow, in the
    /// formula laid out from `root`: from a denominator to its numerator and back, at the
    /// place nearest across; between the limits of a sum; from a case's value or condition to that of the case above or
    /// below, and an element of a matrix likewise; out of a superscript down and out of a subscript up, after it.
    /// `None` where it stays.
    pub fn vertical(&self, root: &Row, caret: &Caret, up: bool) -> Option<Caret> {
        let x = self.stop(caret)?.x;
        for depth in (0..caret.path.len()).rev() {
            let step = caret.path[depth];
            let parent = &caret.path[..depth];
            let node = root.row_at(parent)?.nodes.get(step.node)?;
            let other = match (node, up, step.child) {
                (Node::Frac { .. }, true, 1) => 0,
                (Node::Frac { .. }, false, 0) => 1,
                (Node::Big { above: Some(_), .. } | Node::Integral { .. }, true, 0) => 1,
                (Node::Big { above: Some(_), .. } | Node::Integral { .. }, false, 1) => 0,
                (Node::Cases(_), true, child) if child >= 2 => child - 2,
                (Node::Cases(cases), false, child) if child + 2 < 2 * cases.len() => child + 2,
                (Node::Matrix(rows), true, child) if child >= rows[0].len() => {
                    child - rows[0].len()
                }
                (Node::Matrix(rows), false, child)
                    if child + rows[0].len() < node.child_count() =>
                {
                    child + rows[0].len()
                }
                (Node::Sup(_), false, _) | (Node::Sub(_), true, _) => {
                    return Some(Caret {
                        path: parent.to_vec(),
                        offset: step.node + 1,
                    });
                }
                _ => continue,
            };
            let mut path = parent.to_vec();
            path.push(Step {
                node: step.node,
                child: other,
            });
            return self
                .carets
                .iter()
                .filter(|s| s.caret.path == path)
                .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
                .map(|s| s.caret.clone());
        }
        None
    }

    /// The caret's place nearest to a click at `x`, `y`: the nearest of the places whose
    /// height spans `y`, the smallest of those as near (a numerator's over the row around
    /// the fraction); with none spanning it, the nearest by both distances.
    pub fn caret_at(&self, x: f32, y: f32) -> Option<Caret> {
        let off = |stop: &CaretStop| {
            if y < stop.top {
                stop.top - y
            } else if y > stop.bottom {
                y - stop.bottom
            } else {
                0.0
            }
        };
        self.carets
            .iter()
            .min_by(|a, b| {
                let key = |s: &CaretStop| ((s.x - x).abs() + 2.0 * off(s), s.bottom - s.top);
                let (ka, kb) = (key(a), key(b));
                ka.0.total_cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
            })
            .map(|stop| stop.caret.clone())
    }

    /// Moves everything by `dx`, `dy`, and takes it into `self`.
    pub(crate) fn place(&mut self, other: Formula, dx: f32, dy: f32) {
        let offset = self.items.len();
        self.units.extend(
            other
                .units
                .into_iter()
                .map(|r| r.start + offset..r.end + offset),
        );
        let commands = other.commands.into_iter();
        self.commands
            .extend(commands.map(|(r, begins)| (r.start + offset..r.end + offset, begins)));
        self.items
            .extend(other.items.into_iter().map(|item| item.shifted(dx, dy)));
        self.carets
            .extend(other.carets.into_iter().map(|stop| CaretStop {
                x: stop.x + dx,
                top: stop.top + dy,
                bottom: stop.bottom + dy,
                ..stop
            }));
        self.rows.extend(other.rows.into_iter().map(|row| RowBox {
            rect: row.rect.shifted(dx, dy),
            ..row
        }));
        self.nodes
            .extend(other.nodes.into_iter().map(|node| NodeEnd {
                bottom: node.bottom + dy,
                ..node
            }));
    }
}

/// Lays out `row` with `font`, `size` points large, as it is typed: numbers with a point.
pub fn layout(font: &MathFont, row: &Row, size: f32) -> Formula {
    layout_with_insets(font, row, size, DecimalMark::Point, &[])
}

/// Lays out `row` as [`layout`] does, its numbers with `decimal`. With a comma, semicolons are
/// between arguments and between indices, and the columns of a matrix are further apart. A comma
/// that is in no parentheses was typed by mistake, and stays one.
pub fn layout_as(font: &MathFont, row: &Row, size: f32, decimal: DecimalMark) -> Formula {
    layout_with_insets(font, row, size, decimal, &[])
}

/// Lays out `row`, all of it a unit, as [`layout`] does one after its number.
pub fn layout_unit(font: &MathFont, row: &Row, size: f32) -> Formula {
    let layout = Layout {
        font,
        decimal: DecimalMark::Point,
        insets: &[],
    };
    let mut laid = layout.row(row, &mut Vec::new(), size, Setting::Unit, false);
    laid.units = std::iter::once(0..laid.items.len()).collect();
    laid
}

/// Lays out `row` as [`layout_as`] does, with `insets`, laid out at the same size, each set
/// after a node of `row` and a thin space before what follows, but for `∠`: a result's number
/// between `=` and the unit it is shown in (`v = 50 km/h`), or its magnitude and its angle
/// around the `∠` (`Z = 5∠30°`). The caret's places after the node go after the inset; the
/// insets' items are [`Formula::insets`].
pub fn layout_with_insets(
    font: &MathFont,
    row: &Row,
    size: f32,
    decimal: DecimalMark,
    insets: &[(usize, Formula)],
) -> Formula {
    let layout = Layout {
        font,
        decimal,
        insets,
    };
    layout.row(row, &mut Vec::new(), size, Setting::Math, false)
}

/// What a row is laid out as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Setting {
    Math,
    /// All of it a unit.
    Unit,
    /// A case's condition, where `=` compares.
    Condition,
}

/// How a character is spaced: operators get room on both sides, relations more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Ordinary,
    Binary,
    Relation,
    Punctuation,
}

/// The character shown for `c`, and its class: letters in math italic where `italic`, `-`
/// as a minus sign, `*` and the cross of a power of ten as a centered dot.
fn shown(c: char, italic: bool) -> (char, Class) {
    let offset = |base: u32, from: char| char::from_u32(base + (c as u32 - from as u32));
    let (shown, class) = match c {
        // Planck's constant has its own code point; the math italic block leaves it out.
        'h' if italic => (Some('\u{210E}'), Class::Ordinary),
        'a'..='z' if italic => (offset(0x1D44E, 'a'), Class::Ordinary),
        'A'..='Z' if italic => (offset(0x1D434, 'A'), Class::Ordinary),
        '-' | '\u{2212}' => (Some('\u{2212}'), Class::Binary),
        '*' | '\u{B7}' | '\u{D7}' | '\u{22C5}' => (Some('\u{22C5}'), Class::Binary),
        '+' | '/' | '\u{F7}' | EACH_PLUS | EACH_MINUS | EACH_TIMES | EACH_OVER | RANGE => {
            (Some(c), Class::Binary)
        }
        '=' | '<' | '>' | '\u{2264}' | '\u{2265}' | '\u{2260}' | '\u{2254}' | ELEMENT_OF
        | ARROW => (Some(c), Class::Relation),
        ',' | ';' => (Some(c), Class::Punctuation),
        _ => (Some(c), Class::Ordinary),
    };
    (shown.unwrap_or(c), class)
}

/// How each node of `row` is shown, if it is a character: in italic if it is a name of one
/// letter, but not in a unit (`units`), and a sign as an operand's (no space around it)
/// where nothing comes before it to operate on.
fn styles(row: &Row, units: &[bool]) -> Vec<Option<(char, Class)>> {
    let char_at = |i: usize| match row.nodes.get(i) {
        Some(Node::Char(c)) => Some(*c),
        _ => None,
    };
    let mut styles: Vec<Option<(char, Class)>> = Vec::with_capacity(row.len());
    let mut i = 0;
    while i < row.len() {
        let Some(c) = char_at(i) else {
            styles.push(None);
            i += 1;
            continue;
        };
        if c.is_alphabetic() {
            // A name: letters, then letters, digits and `_`.
            let mut end = i + 1;
            while char_at(end).is_some_and(|d| d.is_alphanumeric() || d == '_') {
                end += 1;
            }
            let single = end == i + 1;
            styles.extend((i..end).map(|j| char_at(j).map(|d| shown(d, single && !units[j]))));
            i = end;
            continue;
        }
        let (shown, mut class) = shown(c, false);
        if class == Class::Binary {
            let operand_before = match i.checked_sub(1).map(|j| (&row.nodes[j], styles[j])) {
                None => false,
                Some((Node::Char('('), _)) => false,
                Some((Node::Char(' '), _)) => !after_word(row, i - 1),
                Some((_, Some((_, before)))) => before == Class::Ordinary,
                Some((_, None)) => true,
            };
            // `5∠-30°`: the angle's sign.
            let angle = i > 0 && row.nodes[i - 1] == Node::Char(ANGLE);
            if !operand_before && c == RANGE {
                // `A[.., 2]`: a little space keeps the dots from the comma.
                class = Class::Punctuation;
            } else if !operand_before || angle {
                class = Class::Ordinary;
            }
        }
        styles.push(Some((shown, class)));
        i += 1;
    }
    styles
}

/// Changes the `styles` of `row` for numbers with a decimal comma: `1,5`. Where commas
/// separate, they become semicolons.
fn use_decimal_comma(row: &Row, styles: &mut [Option<(char, Class)>], separates: bool) {
    let is = |i: Option<usize>, test: fn(char) -> bool| {
        let node = i.and_then(|i| row.nodes.get(i));
        matches!(node, Some(Node::Char(c)) if test(*c))
    };
    for (i, style) in styles.iter_mut().enumerate() {
        match row.nodes[i] {
            // Not the points of `1..5`, as it is until it parses.
            Node::Char('.')
                if is(Some(i + 1), |c| c.is_ascii_digit())
                    && !is(i.checked_sub(1), |c| c == '.') =>
            {
                *style = Some((',', Class::Ordinary));
            }
            Node::Char(',') if separates => *style = Some((';', Class::Punctuation)),
            _ => {}
        }
    }
}

/// Whether the nodes of `row` before `end` end with a word that joins conditions, or one of
/// loops, after which a sign is an operand's: `x < 0 and -1 < y`, `for x in -1..1`.
fn after_word(row: &Row, end: usize) -> bool {
    CONDITION_WORDS.iter().chain(&LOOP_WORDS).any(|word| {
        end.checked_sub(word.len()).is_some_and(|start| {
            row.nodes[start..end] == Row::chars(word).nodes
                && (start == 0 || row.nodes[start - 1] == Node::Char(' '))
        })
    })
}

/// How much larger than the text a sum's sign is.
const BIG_SIGN: f32 = 1.4;

/// How much larger than the text an integral's sign is.
const INTEGRAL_SIGN: f32 = 1.7;

struct Layout<'f, 'a> {
    font: &'f MathFont<'a>,
    decimal: DecimalMark,
    /// What to set into the formula's row after which of its nodes.
    insets: &'f [(usize, Formula)],
}

impl Layout<'_, '_> {
    /// Points per font unit at `size`.
    fn scale(&self, size: f32) -> f32 {
        size / self.font.units_per_em()
    }

    /// A MATH constant, picked from the font's by `pick`, in points at `size`.
    fn constant(&self, pick: fn(&Constants) -> f32, size: f32) -> f32 {
        pick(self.font.constants()) * self.scale(size)
    }

    /// `c`'s glyph measures in points; a guess where the font lacks it (egui draws it from
    /// another font then).
    fn glyph(&self, c: char, size: f32) -> GlyphBox {
        let s = self.scale(size);
        self.font.glyph(c).map_or(
            GlyphBox {
                advance: 0.5 * size,
                ascent: 0.7 * size,
                descent: 0.0,
            },
            |g| GlyphBox {
                advance: g.advance * s,
                ascent: g.ascent * s,
                descent: g.descent * s,
            },
        )
    }

    /// The height of a line of text at `size`, as a parenthesis spans it: the least a row
    /// and the caret take.
    fn strut(&self, size: f32) -> (f32, f32) {
        let paren = self.glyph('(', size);
        (paren.ascent, paren.descent)
    }

    /// `row` laid out as `setting`; its commas separate its parts if `separates`.
    fn row(
        &self,
        row: &Row,
        path: &mut Vec<Step>,
        size: f32,
        setting: Setting,
        separates: bool,
    ) -> Formula {
        let unit = setting == Setting::Unit;
        let in_condition = setting == Setting::Condition;
        let (strut_ascent, strut_descent) = self.strut(size);
        let stop = |offset: usize, x: f32, path: &[Step]| CaretStop {
            caret: Caret {
                path: path.to_vec(),
                offset,
            },
            x,
            top: -strut_ascent,
            bottom: strut_descent,
        };
        if row.is_empty() {
            let pad = 0.06 * size;
            let rect = Rect {
                left: pad,
                top: -0.5 * size,
                right: pad + 0.4 * size,
                bottom: 0.0,
            };
            let width = rect.right + pad;
            return Formula {
                insets: Vec::new(),
                units: Vec::new(),
                commands: Vec::new(),
                width,
                ascent: strut_ascent,
                descent: strut_descent,
                nodes: Vec::new(),
                items: vec![Item::Placeholder(rect)],
                carets: vec![stop(0, pad, path)],
                rows: vec![RowBox {
                    path: path.clone(),
                    rect: Rect {
                        left: 0.0,
                        top: -strut_ascent,
                        right: width,
                        bottom: strut_descent,
                    },
                }],
            };
        }
        let mut laid = Formula {
            ascent: strut_ascent,
            descent: strut_descent,
            ..Formula::default()
        };
        let mut x = 0.0;
        // What a superscript is raised from: the ink of the node before it, the one before
        // a subscript for a superscript above it.
        let mut before = strut_ascent;
        // Where the subscript before the node began.
        let mut sub_at: Option<f32> = None;
        let roles = if unit {
            Vec::new()
        } else {
            unit_roles_in(row, in_condition)
        };
        let role = |index: usize| roles.get(index).copied().flatten();
        let units: Vec<bool> = (0..row.len())
            .map(|index| unit || role(index).is_some())
            .collect();
        let mut styles = styles(row, &units);
        if self.decimal == DecimalMark::Comma {
            use_decimal_comma(row, &mut styles, separates);
        }
        // Each node a character; what is none ends a command.
        let text: String = row
            .nodes
            .iter()
            .map(|node| match node {
                Node::Char(c) => *c,
                _ => ' ',
            })
            .collect();
        let commands = unfinished(&text);
        for (index, node) in row.nodes.iter().enumerate() {
            laid.carets.push(stop(index, x, path));
            // A thin space between a number and its unit, but for a degree sign alone.
            let starts_unit = units[index] && (index == 0 || role(index - 1) != role(index));
            let degree = matches!(node, Node::Char('\u{B0}')) && role(index + 1) != role(index);
            // The unit a value is shown in, after `=` or `= ∠`.
            let shown_in = index > 0 && matches!(row.nodes[index - 1], Node::Char('=' | ANGLE));
            if starts_unit && !unit && !degree && !shown_in {
                x += 3.0 / 18.0 * size;
            }
            let child = |child: usize, size: f32, path: &mut Vec<Step>| {
                let setting = if units[index] {
                    Setting::Unit
                } else if node.is_condition(child) || in_condition && matches!(node, Node::Paren(_))
                {
                    Setting::Condition
                } else {
                    Setting::Math
                };
                let separates = matches!(node, Node::Paren(_) | Node::Index(_));
                path.push(Step { node: index, child });
                let laid = node
                    .child(child)
                    .map(|row| self.row(row, path, size, setting, separates))
                    .unwrap_or_default();
                path.pop();
                laid
            };
            let script = size * self.font.constants().script_scale;
            let (part, at) = match node {
                // The space before a unit is the thin one it has anyway.
                Node::Char(' ') if !unit && units.get(index + 1) == Some(&true) => {
                    (Formula::default(), x)
                }
                Node::Char(TRANSPOSE) => {
                    let sign = self.char('T', Class::Ordinary, script);
                    (self.sup(sign, before, size), x)
                }
                Node::Char(c) => {
                    let (shown, class) = styles[index].unwrap_or((*c, Class::Ordinary));
                    (self.char(shown, class, size), x)
                }
                Node::Sup(_) => {
                    let sup = self.sup(child(0, script, path), before, size);
                    // Above the subscript before it.
                    match sub_at {
                        Some(sub_x) => (sup, sub_x),
                        None => (sup, x),
                    }
                }
                Node::Sub(_) => (self.sub(child(0, script, path), size), x),
                Node::Frac { .. } => {
                    let num = child(0, size, path);
                    let den = child(1, size, path);
                    (self.frac(num, den, size), x)
                }
                Node::Sqrt(_) => (self.sqrt(child(0, size, path), size), x),
                Node::Paren(_) => (self.paren(child(0, size, path), size), x),
                Node::Index(_) => (self.brackets(child(0, size, path), size), x),
                Node::Matrix(rows) => {
                    let mut next = 0;
                    let rows = rows
                        .iter()
                        .map(|row| {
                            row.iter()
                                .map(|_| {
                                    next += 1;
                                    child(next - 1, size, path)
                                })
                                .collect()
                        })
                        .collect();
                    (self.matrix(rows, size), x)
                }
                Node::Big { big, above, .. } => {
                    let below = child(0, script, path);
                    let to = above.as_ref().map(|_| child(1, script, path));
                    let of = child(node.child_count() - 1, size, path);
                    (self.big(big.sign(), below, to, of, size), x)
                }
                Node::Integral { .. } => {
                    let limits = [child(0, script, path), child(1, script, path)];
                    let (of, by) = (child(2, size, path), child(3, size, path));
                    (self.integral(limits, of, by, size), x)
                }
                Node::Derivative { by, .. } => {
                    // The order above the bar is a copy, which the caret doesn't visit.
                    let order = match by.nodes.last() {
                        Some(Node::Sup(order)) if !order.is_empty() => {
                            let order =
                                self.row(order, &mut Vec::new(), script, Setting::Math, false);
                            Some(Formula {
                                carets: Vec::new(),
                                rows: Vec::new(),
                                nodes: Vec::new(),
                                ..order
                            })
                        }
                        _ => None,
                    };
                    let (by, of) = (child(0, size, path), child(1, size, path));
                    (self.derivative(order, by, of, size), x)
                }
                Node::Cases(cases) => {
                    let rows = cases
                        .iter()
                        .enumerate()
                        .map(|(i, case)| {
                            let value = child(2 * i, size, path);
                            let condition = child(2 * i + 1, size, path);
                            (value, condition, !case.is_otherwise())
                        })
                        .collect();
                    (self.cases(rows, size), x)
                }
            };
            if !matches!(node, Node::Sub(_)) {
                before = part.ascent;
            }
            laid.ascent = laid.ascent.max(part.ascent);
            laid.descent = laid.descent.max(part.descent);
            let width = part.width;
            laid.nodes.push(NodeEnd {
                path: path.clone(),
                node: index,
                bottom: part.descent,
            });
            let start = laid.items.len();
            laid.place(part, at, 0.0);
            if let Some((_, begins)) = commands.iter().find(|(place, _)| place.contains(&index)) {
                laid.commands.push((start..laid.items.len(), *begins));
            }
            // A unit's row is all unit: the node it is in says so already.
            if units[index] && !unit {
                laid.units.push(start..laid.items.len());
            }
            sub_at = match node {
                Node::Sub(_) => Some(x),
                _ => None,
            };
            x = x.max(at + width);
            let insets = self.insets.iter().filter(|(after, _)| *after == index);
            for (_, inset) in insets.filter(|_| path.is_empty()) {
                let start = laid.items.len();
                laid.ascent = laid.ascent.max(inset.ascent);
                laid.descent = laid.descent.max(inset.descent);
                laid.items
                    .extend(inset.items.iter().cloned().map(|item| item.shifted(x, 0.0)));
                laid.insets.push(start..laid.items.len());
                laid.units
                    .extend(inset.units.iter().map(|r| r.start + start..r.end + start));
                x += inset.width;
                if row.nodes.get(index + 1) != Some(&Node::Char(ANGLE)) {
                    x += 3.0 / 18.0 * size;
                }
            }
        }
        laid.carets.push(stop(row.len(), x, path));
        laid.width = x;
        laid.rows.push(RowBox {
            path: path.clone(),
            rect: Rect {
                left: 0.0,
                top: -laid.ascent,
                right: x,
                bottom: laid.descent,
            },
        });
        laid
    }

    fn char(&self, shown: char, class: Class, size: f32) -> Formula {
        let glyph = self.glyph(shown, size);
        // Thick and medium mathematical spaces (5/18 and 4/18 em), and a thin one after
        // punctuation.
        let (before, after) = match class {
            Class::Ordinary => (0.0, 0.0),
            Class::Binary => (4.0 / 18.0 * size, 4.0 / 18.0 * size),
            Class::Relation => (5.0 / 18.0 * size, 5.0 / 18.0 * size),
            Class::Punctuation => (0.0, 3.0 / 18.0 * size),
        };
        Formula {
            insets: Vec::new(),
            units: Vec::new(),
            commands: Vec::new(),
            width: before + glyph.advance + after,
            ascent: glyph.ascent,
            descent: glyph.descent,
            items: vec![Item::Glyph {
                c: shown,
                x: before,
                baseline: 0.0,
                size,
                face: Face::Math,
            }],
            carets: Vec::new(),
            rows: Vec::new(),
            nodes: Vec::new(),
        }
    }

    /// `sup` raised after a node whose ink reaches `before` above the baseline.
    fn sup(&self, sup: Formula, before: f32, size: f32) -> Formula {
        let shift = self
            .constant(|c| c.superscript_shift_up, size)
            .max(before - self.constant(|c| c.superscript_baseline_drop_max, size))
            .max(sup.descent + self.constant(|c| c.superscript_bottom_min, size));
        let mut laid = Formula {
            width: sup.width + self.constant(|c| c.space_after_script, size),
            ascent: shift + sup.ascent,
            descent: (sup.descent - shift).max(0.0),
            ..Formula::default()
        };
        laid.place(sup, 0.0, -shift);
        laid
    }

    /// `sub` lowered after the node before it.
    fn sub(&self, sub: Formula, size: f32) -> Formula {
        let shift = self
            .constant(|c| c.subscript_shift_down, size)
            .max(sub.ascent - self.constant(|c| c.subscript_top_max, size));
        let mut laid = Formula {
            width: sub.width + self.constant(|c| c.space_after_script, size),
            ascent: (sub.ascent - shift).max(0.0),
            descent: shift + sub.descent,
            ..Formula::default()
        };
        laid.place(sub, 0.0, shift);
        laid
    }

    /// The big sign `sign` with its limits centered `below` and `above` it, and what it joins,
    /// `of`, after it.
    fn big(
        &self,
        sign: char,
        below: Formula,
        above: Option<Formula>,
        of: Formula,
        size: f32,
    ) -> Formula {
        let sign = self.char(sign, Class::Ordinary, BIG_SIGN * size);
        let gap = 0.12 * size;
        let above_width = above.as_ref().map_or(0.0, |a| a.width);
        let wide = sign.width.max(below.width).max(above_width);
        // The sign's middle on the math axis.
        let down = (sign.ascent - sign.descent) / 2.0 - self.constant(|c| c.axis_height, size);
        let (top, bottom) = (sign.ascent - down, sign.descent + down);
        let start = wide + 3.0 / 18.0 * size;
        let mut laid = Formula {
            // A little room, to tell the caret after it from the one at its end.
            width: start + of.width + 3.0 / 18.0 * size,
            ascent: top.max(of.ascent),
            descent: (bottom + gap + below.ascent + below.descent).max(of.descent),
            ..Formula::default()
        };
        let middle = |width: f32| (wide - width) / 2.0;
        let sign_x = middle(sign.width);
        laid.place(sign, sign_x, down);
        let (below_x, below_y) = (middle(below.width), bottom + gap + below.ascent);
        laid.place(below, below_x, below_y);
        if let Some(above) = above {
            laid.ascent = laid.ascent.max(top + gap + above.descent + above.ascent);
            let (above_x, above_y) = (middle(above.width), -(top + gap + above.descent));
            laid.place(above, above_x, above_y);
        }
        laid.place(of, start, 0.0);
        laid
    }

    /// The sign of an integral with its `limits`, the lower and the upper one, at its right, then
    /// what is integrated, `of`, and `by` after a `d`.
    fn integral(&self, [from, to]: [Formula; 2], of: Formula, by: Formula, size: f32) -> Formula {
        let sign = self.char(INTEGRAL, Class::Ordinary, INTEGRAL_SIGN * size);
        let thin = 3.0 / 18.0 * size;
        // The sign's middle on the math axis.
        let down = (sign.ascent - sign.descent) / 2.0 - self.constant(|c| c.axis_height, size);
        let (top, bottom) = (sign.ascent - down, sign.descent + down);
        let mut laid = Formula::default();
        // The limits' middles at the sign's ends, the lower one further left as the sign leans,
        // but never into each other.
        let middle = |limit: &Formula| (limit.ascent - limit.descent) / 2.0;
        let apart = 0.08 * size;
        let axis = self.constant(|c| c.axis_height, size);
        let to_y = (middle(&to) - top + 0.1 * size).min(-axis - apart / 2.0 - to.descent);
        let from_y = (middle(&from) + bottom - 0.1 * size).max(from.ascent + apart / 2.0 - axis);
        let (from_x, to_x) = (0.62 * sign.width, sign.width + 0.04 * size);
        let start = (from_x + from.width).max(to_x + to.width) + thin;
        let mut place = |part: Formula, x: f32, y: f32| {
            laid.ascent = laid.ascent.max(part.ascent - y);
            laid.descent = laid.descent.max(part.descent + y);
            laid.width = x + part.width;
            laid.place(part, x, y);
            laid.width
        };
        place(sign, 0.0, down);
        place(from, from_x, from_y);
        place(to, to_x, to_y);
        let end = place(of, start, 0.0);
        let end = place(self.char('d', Class::Ordinary, size), end + thin, 0.0);
        let end = place(by, end, 0.0);
        // A little room, to tell the caret after it from the one at its end.
        laid.width = end + thin;
        laid
    }

    /// A `d` over another one with the variable `by`, before what the derivative is `of`; its
    /// `order` a superscript of the upper `d`.
    fn derivative(&self, order: Option<Formula>, by: Formula, of: Formula, size: f32) -> Formula {
        let thin = 3.0 / 18.0 * size;
        let with = |after: Option<Formula>| {
            let mut d = self.char('d', Class::Ordinary, size);
            if let Some(after) = after {
                let x = d.width;
                d.width += after.width;
                d.ascent = d.ascent.max(after.ascent);
                d.descent = d.descent.max(after.descent);
                d.place(after, x, 0.0);
            }
            d
        };
        let ascent = self.glyph('d', size).ascent;
        let num = with(order.map(|order| self.sup(order, ascent, size)));
        let mut laid = self.frac(num, with(Some(by)), size);
        laid.ascent = laid.ascent.max(of.ascent);
        laid.descent = laid.descent.max(of.descent);
        let start = laid.width + thin;
        // A little room, to tell the caret after it from the one at its end.
        laid.width = start + of.width + thin;
        laid.place(of, start, 0.0);
        laid
    }

    /// `num` over `den`, centered, the bar on the math axis.
    fn frac(&self, num: Formula, den: Formula, size: f32) -> Formula {
        let axis = self.constant(|c| c.axis_height, size);
        let rule = self.constant(|c| c.fraction_rule_thickness, size);
        let up = self.constant(|c| c.fraction_numerator_shift_up, size).max(
            axis + rule / 2.0 + self.constant(|c| c.fraction_numerator_gap_min, size) + num.descent,
        );
        let down = self
            .constant(|c| c.fraction_denominator_shift_down, size)
            .max(
                den.ascent + self.constant(|c| c.fraction_denominator_gap_min, size) + rule / 2.0
                    - axis,
            );
        let pad = 0.12 * size;
        let width = num.width.max(den.width) + 2.0 * pad;
        let mut laid = Formula {
            insets: Vec::new(),
            units: Vec::new(),
            commands: Vec::new(),
            width,
            ascent: up + num.ascent,
            descent: down + den.descent,
            items: vec![Item::Rule(Rect {
                left: pad / 2.0,
                top: -axis - rule / 2.0,
                right: width - pad / 2.0,
                bottom: -axis + rule / 2.0,
            })],
            carets: Vec::new(),
            rows: Vec::new(),
            nodes: Vec::new(),
        };
        let (num_x, den_x) = ((width - num.width) / 2.0, (width - den.width) / 2.0);
        laid.place(num, num_x, -up);
        laid.place(den, den_x, down);
        laid
    }

    /// `body` under a radical sign.
    fn sqrt(&self, body: Formula, size: f32) -> Formula {
        let rule = self.constant(|c| c.radical_rule_thickness, size);
        let gap = self.constant(|c| c.radical_vertical_gap, size);
        let extra = self.constant(|c| c.radical_extra_ascender, size);
        let surd = 0.55 * size;
        let top = -(body.ascent + gap + rule / 2.0);
        let bottom = body.descent;
        let height = bottom - top;
        let end = surd + 0.05 * size + body.width + 0.08 * size;
        let mut laid = Formula {
            insets: Vec::new(),
            units: Vec::new(),
            commands: Vec::new(),
            width: end + 0.07 * size,
            ascent: -top + rule / 2.0 + extra,
            descent: bottom + rule / 2.0,
            items: vec![Item::Path {
                points: vec![
                    [0.0, bottom - 0.38 * height],
                    [0.18 * surd, bottom - 0.46 * height],
                    [0.5 * surd, bottom],
                    [surd, top],
                    [end, top],
                ],
                width: rule,
            }],
            carets: Vec::new(),
            rows: Vec::new(),
            nodes: Vec::new(),
        };
        laid.place(body, surd + 0.05 * size, 0.0);
        laid
    }

    /// Lines of these ascents and descents one below the other, centered on the math axis:
    /// their baselines, and the top and the bottom of them all.
    fn stack(&self, lines: impl Iterator<Item = (f32, f32)>, size: f32) -> (Vec<f32>, f32, f32) {
        let gap = 0.3 * size;
        let mut baselines: Vec<f32> = Vec::new();
        let (mut top, mut bottom) = (0.0, 0.0);
        for (ascent, descent) in lines {
            let baseline = if baselines.is_empty() {
                top = -ascent;
                0.0
            } else {
                bottom + gap + ascent
            };
            baselines.push(baseline);
            bottom = baseline + descent;
        }
        let shift = -self.constant(|c| c.axis_height, size) - (top + bottom) / 2.0;
        baselines.iter_mut().for_each(|b| *b += shift);
        (baselines, top + shift, bottom + shift)
    }

    /// The elements of `rows` in columns, each centered in its own, between brackets.
    fn matrix(&self, rows: Vec<Vec<Formula>>, size: f32) -> Formula {
        let lines = rows.iter().map(|row| {
            row.iter().fold((0.0, 0.0), |(up, down): (f32, f32), e| {
                (up.max(e.ascent), down.max(e.descent))
            })
        });
        let (baselines, top, bottom) = self.stack(lines, size);
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let widths: Vec<f32> = (0..columns)
            .map(|column| {
                rows.iter()
                    .filter_map(|row| row.get(column))
                    .fold(0.0, |w: f32, e| w.max(e.width))
            })
            .collect();
        let gap = match self.decimal {
            DecimalMark::Point => 0.8 * size,
            DecimalMark::Comma => size,
        };
        let mut body = Formula {
            width: widths.iter().sum::<f32>() + gap * (columns.max(1) - 1) as f32,
            ascent: -top,
            descent: bottom,
            ..Formula::default()
        };
        for (row, y) in rows.into_iter().zip(baselines) {
            let mut x = 0.0;
            for (element, width) in row.into_iter().zip(&widths) {
                let at = x + (width - element.width) / 2.0;
                body.place(element, at, y);
                x += width + gap;
            }
        }
        self.brackets(body, size)
    }

    /// `body` in square brackets as tall as it is, drawn as lines.
    fn brackets(&self, body: Formula, size: f32) -> Formula {
        let margin = 0.04 * size;
        let (top, bottom) = (-(body.ascent + margin), body.descent + margin);
        let (edge, foot) = (0.1 * size, 0.18 * size);
        let left = edge + 0.2 * size;
        let end = left + body.width + 0.2 * size;
        let bracket = |stem: f32, foot: f32| Item::Path {
            points: vec![[foot, top], [stem, top], [stem, bottom], [foot, bottom]],
            width: 0.05 * size,
        };
        let mut laid = Formula {
            width: end + edge,
            ascent: -top,
            descent: bottom,
            items: vec![bracket(edge, edge + foot), bracket(end, end - foot)],
            ..Formula::default()
        };
        laid.place(body, left, 0.0);
        laid
    }

    /// `cases` one below the other after a brace, centered on the math axis: each its value
    /// and its condition, after an `if` where the third says so.
    fn cases(&self, cases: Vec<(Formula, Formula, bool)>, size: f32) -> Formula {
        let brace = 0.5 * size;
        let lines = cases.iter().map(|(value, condition, _)| {
            (
                value.ascent.max(condition.ascent),
                value.descent.max(condition.descent),
            )
        });
        let (baselines, top, bottom) = self.stack(lines, size);
        let widest = cases.iter().fold(0.0, |w: f32, c| w.max(c.0.width));
        let left = brace + 0.12 * size;
        let column = left + widest + size;
        let mut laid = Formula {
            ascent: -top,
            descent: bottom,
            items: vec![Item::Path {
                points: brace_points(brace, top, bottom, size),
                width: 0.06 * size,
            }],
            ..Formula::default()
        };
        for ((value, condition, has_if), y) in cases.into_iter().zip(baselines) {
            laid.place(value, left, y);
            let mut x = column;
            if has_if {
                for c in "if".chars() {
                    let glyph = self.char(c, Class::Ordinary, size);
                    let advance = glyph.width;
                    laid.place(glyph, x, y);
                    x += advance;
                }
                x += 5.0 / 18.0 * size;
            }
            let end = x + condition.width;
            laid.place(condition, x, y);
            laid.width = laid.width.max(end);
        }
        laid
    }

    /// `body` in parentheses: the font's where they are tall enough, drawn as arcs where
    /// they aren't.
    fn paren(&self, body: Formula, size: f32) -> Formula {
        let open = self.glyph('(', size);
        let close = self.glyph(')', size);
        let fits = body.ascent <= open.ascent && body.descent <= open.descent;
        if fits {
            let mut laid = Formula {
                insets: Vec::new(),
                units: Vec::new(),
                commands: Vec::new(),
                width: open.advance + body.width + close.advance,
                ascent: open.ascent,
                descent: open.descent,
                items: vec![
                    Item::Glyph {
                        c: '(',
                        x: 0.0,
                        baseline: 0.0,
                        size,
                        face: Face::Math,
                    },
                    Item::Glyph {
                        c: ')',
                        x: open.advance + body.width,
                        baseline: 0.0,
                        size,
                        face: Face::Math,
                    },
                ],
                carets: Vec::new(),
                rows: Vec::new(),
                nodes: Vec::new(),
            };
            laid.place(body, open.advance, 0.0);
            return laid;
        }
        let margin = 0.08 * size;
        let (top, bottom) = (-(body.ascent + margin), body.descent + margin);
        let width = 0.32 * size;
        let stroke = 0.06 * size;
        let arc = |flip: bool| -> Vec<[f32; 2]> {
            (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    // A quadratic Bézier from the top through the bulge to the bottom.
                    let (outer, inner) = (0.75 * width, 0.15 * width);
                    let bulge = (1.0 - t) * (1.0 - t) * outer
                        + 2.0 * t * (1.0 - t) * (2.0 * inner - outer)
                        + t * t * outer;
                    let x = if flip { width - bulge } else { bulge };
                    [x, top + t * (bottom - top)]
                })
                .collect()
        };
        let mut laid = Formula {
            insets: Vec::new(),
            units: Vec::new(),
            commands: Vec::new(),
            width: 2.0 * width + body.width,
            ascent: -top,
            descent: bottom,
            items: vec![
                Item::Path {
                    points: arc(false),
                    width: stroke,
                },
                Item::Path {
                    points: arc(true)
                        .into_iter()
                        .map(|[x, y]| [x + width + body.width, y])
                        .collect(),
                    width: stroke,
                },
            ],
            carets: Vec::new(),
            rows: Vec::new(),
            nodes: Vec::new(),
        };
        laid.place(body, width, 0.0);
        laid
    }
}

/// A left brace `width` wide from `top` to `bottom`, at `size`: its ends and its tip curved.
fn brace_points(width: f32, top: f32, bottom: f32, size: f32) -> Vec<[f32; 2]> {
    let middle = (top + bottom) / 2.0;
    let stem = 0.55 * width;
    let bend = (0.4 * size).min((bottom - top) / 4.0);
    // A quadratic Bézier from `a` to `b`, pulled toward `via`.
    let curve = |a: [f32; 2], via: [f32; 2], b: [f32; 2]| {
        (0..=8).map(move |i| {
            let t = i as f32 / 8.0;
            let at = |k: usize| {
                (1.0 - t) * (1.0 - t) * a[k] + 2.0 * t * (1.0 - t) * via[k] + t * t * b[k]
            };
            [at(0), at(1)]
        })
    };
    let (end, tip) = (0.95 * width, 0.15 * width);
    curve([end, top], [stem, top], [stem, top + bend])
        .chain(curve([stem, middle - bend], [stem, middle], [tip, middle]))
        .chain(curve([tip, middle], [stem, middle], [stem, middle + bend]))
        .chain(curve([stem, bottom - bend], [stem, bottom], [end, bottom]))
        .collect()
}

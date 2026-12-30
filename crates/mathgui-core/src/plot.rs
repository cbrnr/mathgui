//! A plot: curves, points and arrows on one pair of axes. What it draws are formulas, which
//! see the definitions above it ([`crate::ast::Graph`], read by [`crate::parse::parse_graph`]):
//!
//! - `u(t) for t in 0..20 ms`, a curve: without a step a range is continuous here. With a
//!   step, or through a vector, there is a point for each value.
//! - `(x, y)`, a point, of two vectors a point for each pair of elements; with a `for` a
//!   curve through the points.
//! - `v`, a vector over its indexes.
//! - `0 -> Z_R -> Z`, arrows between points: numbers in the complex plane, pairs, or vectors
//!   of two real elements.
//!
//! [`Plot::trace`] samples them into lines, points and arrows in SI units, and finds the axes'
//! limits. In a worksheet's file each thing a plot holds is a line that begins with what it
//! is; what is automatic is left out:
//!
//! ```text
//! @plot 72,400 320x200
//! curve 0 -> Z_R -> Z
//! label parts
//! style dashed 3
//! x to 40 Ω
//! x step 10 Ω
//! x unit Ω
//! y name Reactance
//! y log
//! equal off
//! grid on
//! origin on
//! ```

mod axis;
mod sample;

use std::fmt::Write as _;

pub use axis::{Name, Scale, Tick};
pub use sample::{Drawing, Extent, Trace, Traced};

/// How many colors curves choose from. The last one is gray, for what isn't to stand out.
pub const COLORS: u8 = 9;

/// How many of them curves have in order by themselves: all but gray.
const IN_ORDER: u8 = COLORS - 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Plot {
    /// Its size on the page, in points.
    pub width: f32,
    pub height: f32,
    pub curves: Vec<Curve>,
    pub x: Axis,
    pub y: Axis,
    /// Whether both axes have one scale, so that angles are true; if it isn't said, they do
    /// in a plot with arrows.
    pub equal: Option<bool>,
    /// Whether lines go through it at the ticks; not if it isn't said.
    pub grid: bool,
    /// Whether each axis goes through the other's 0, where that is shown, and not along the
    /// plot's edge.
    pub origin: bool,
}

/// A formula of a plot, and how it is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    /// As text mode writes it, even if it doesn't parse.
    pub formula: String,
    /// What the legend says in place of the formula, in Markdown's inline parts.
    pub label: Option<String>,
    /// How it is drawn; if it isn't said, a line where the variable is continuous, and else
    /// points.
    pub line: Option<Line>,
    /// One of the [`COLORS`], from 1; if it isn't said, by its place among the curves.
    pub color: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Solid,
    Dashed,
    Points,
    /// A line with its points.
    Both,
}

impl Line {
    pub const ALL: [Line; 4] = [Line::Solid, Line::Dashed, Line::Points, Line::Both];

    /// The name the file has.
    pub fn name(self) -> &'static str {
        match self {
            Line::Solid => "line",
            Line::Dashed => "dashed",
            Line::Points => "points",
            Line::Both => "both",
        }
    }
}

/// What is said about an axis; all else is automatic.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Axis {
    /// The formulas of its limits, as text mode writes them.
    pub from: Option<String>,
    pub to: Option<String>,
    /// The formula of how far its ticks are apart; on a logarithmic one, by what factor.
    pub step: Option<String>,
    /// The unit its numbers are in, as text mode writes it.
    pub unit: Option<String>,
    /// In Markdown's inline parts.
    pub name: Option<String>,
    /// Whether it is logarithmic.
    pub log: bool,
}

/// A text of a plot that can be edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// The formula of the curve at an index; the index after the last one is that of a curve
    /// yet to come.
    Curve(usize),
    /// What the legend says for the curve at an index, in place of its formula.
    Label(usize),
    /// What is said about the x axis, and about the y axis.
    X(Said),
    Y(Said),
}

/// What can be said about an axis in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Said {
    From,
    To,
    Step,
    Unit,
    Name,
}

impl Said {
    pub const ALL: [Said; 5] = [Said::From, Said::To, Said::Step, Said::Unit, Said::Name];
}

impl Plot {
    /// The text in `field`, empty where nothing is said.
    pub fn text(&self, field: Field) -> &str {
        let said = match field {
            Field::Curve(index) => return self.curves.get(index).map_or("", |c| &c.formula),
            Field::Label(index) => match self.curves.get(index) {
                Some(curve) => &curve.label,
                None => &None,
            },
            Field::X(said) => self.x.said(said),
            Field::Y(said) => self.y.said(said),
        };
        said.as_deref().unwrap_or("")
    }

    /// Puts `text` into `field`; an empty one leaves an axis or a legend automatic. Text for the
    /// curve after the last one makes it.
    pub fn set_text(&mut self, field: Field, text: &str) {
        let said = match field {
            Field::Curve(index) => {
                if let Some(curve) = self.curves.get_mut(index) {
                    text.clone_into(&mut curve.formula);
                } else if !text.is_empty() {
                    self.curves.push(Curve {
                        formula: text.to_owned(),
                        ..Curve::default()
                    });
                }
                return;
            }
            Field::Label(index) => match self.curves.get_mut(index) {
                Some(curve) => &mut curve.label,
                None => return,
            },
            Field::X(said) => self.x.said_mut(said),
            Field::Y(said) => self.y.said_mut(said),
        };
        *said = Some(text.to_owned()).filter(|text| !text.trim().is_empty());
    }

    /// The color of the curve `index`, one of the [`COLORS`] from 1: the one it chose, or the
    /// next in order.
    pub fn color(&self, index: usize) -> u8 {
        let chosen = self.curves.get(index).and_then(|curve| curve.color);
        chosen.unwrap_or((index % usize::from(IN_ORDER)) as u8 + 1)
    }

    /// All its fields in order: the curves, each with its legend text, the one yet to come, and
    /// the axes.
    pub fn fields(&self) -> Vec<Field> {
        let curves = (0..self.curves.len()).flat_map(|i| [Field::Curve(i), Field::Label(i)]);
        curves
            .chain([Field::Curve(self.curves.len())])
            .chain(Said::ALL.map(Field::X))
            .chain(Said::ALL.map(Field::Y))
            .collect()
    }

    /// Whether nothing is said in it: it shows nothing, and has no looks of its own.
    pub fn is_blank(&self) -> bool {
        let curves = self.curves.iter();
        curves.map(|c| c.formula.trim()).all(str::is_empty)
            && Plot {
                curves: Vec::new(),
                ..self.clone()
            } == Plot::new(self.width, self.height)
    }

    /// Whether `other` is traced from the same things: all but its size and its looks.
    pub fn traces_as(&self, other: &Plot) -> bool {
        let formulas = other.curves.iter().map(|curve| &curve.formula);
        self.curves.iter().map(|c| &c.formula).eq(formulas)
            && self.x == other.x
            && self.y == other.y
            && self.equal == other.equal
    }

    /// An empty plot of a size in points.
    pub fn new(width: f32, height: f32) -> Plot {
        Plot {
            width,
            height,
            curves: Vec::new(),
            x: Axis::default(),
            y: Axis::default(),
            equal: None,
            grid: false,
            origin: false,
        }
    }

    /// Reads one of the lines a worksheet's file has for a plot.
    pub(crate) fn read_line(&mut self, line: &str) -> Result<(), String> {
        let (word, rest) = first_word(line);
        match word {
            "" => {}
            "curve" => self.curves.push(Curve {
                formula: rest.to_owned(),
                ..Curve::default()
            }),
            "label" | "style" => {
                let curve = self
                    .curves
                    .last_mut()
                    .ok_or_else(|| format!("a {word} without a curve before it"))?;
                if word == "label" {
                    curve.label = Some(rest.to_owned());
                } else {
                    curve.read_style(rest)?;
                }
            }
            "x" => self.x.read(rest)?,
            "y" => self.y.read(rest)?,
            "equal" => self.equal = Some(switch(rest)?),
            "grid" => self.grid = switch(rest)?,
            "origin" => self.origin = switch(rest)?,
            _ => return Err(format!("{word} is nothing a plot has")),
        }
        Ok(())
    }

    /// The lines a worksheet's file has for it.
    pub(crate) fn lines(&self) -> String {
        let mut text = String::new();
        // Writing to a String can't fail. Each thing keeps to its line.
        let mut line = |words: &str, rest: &str| {
            let rest = rest.replace(['\n', '\r'], " ");
            let _ = writeln!(text, "{}", format!("{words} {}", rest.trim()).trim_end());
        };
        for curve in &self.curves {
            line("curve", &curve.formula);
            if let Some(label) = &curve.label {
                line("label", label);
            }
            let color = curve.color.map(|c| c.to_string());
            let style: Vec<&str> = curve
                .line
                .map(Line::name)
                .into_iter()
                .chain(color.as_deref())
                .collect();
            if !style.is_empty() {
                line("style", &style.join(" "));
            }
        }
        for (name, axis) in [("x", &self.x), ("y", &self.y)] {
            let said = [
                ("from", &axis.from),
                ("to", &axis.to),
                ("step", &axis.step),
                ("unit", &axis.unit),
                ("name", &axis.name),
            ];
            for (what, value) in said {
                if let Some(value) = value {
                    line(&format!("{name} {what}"), value);
                }
            }
            if axis.log {
                line(name, "log");
            }
        }
        if let Some(equal) = self.equal {
            line("equal", if equal { "on" } else { "off" });
        }
        if self.grid {
            line("grid", "on");
        }
        if self.origin {
            line("origin", "on");
        }
        text
    }
}

impl Curve {
    /// Reads a style: a line's name, a color's number, or both.
    fn read_style(&mut self, text: &str) -> Result<(), String> {
        for word in text.split_whitespace() {
            if let Some(line) = Line::ALL.into_iter().find(|l| l.name() == word) {
                self.line = Some(line);
            } else if let Some(color) = word.parse().ok().filter(|c| (1..=COLORS).contains(c)) {
                self.color = Some(color);
            } else {
                return Err(format!(
                    "{word} is no style (line, dashed, points, both, or a color from 1 to {COLORS})"
                ));
            }
        }
        Ok(())
    }
}

impl Axis {
    fn said(&self, what: Said) -> &Option<String> {
        match what {
            Said::From => &self.from,
            Said::To => &self.to,
            Said::Step => &self.step,
            Said::Unit => &self.unit,
            Said::Name => &self.name,
        }
    }

    fn said_mut(&mut self, what: Said) -> &mut Option<String> {
        match what {
            Said::From => &mut self.from,
            Said::To => &mut self.to,
            Said::Step => &mut self.step,
            Said::Unit => &mut self.unit,
            Said::Name => &mut self.name,
        }
    }

    /// Reads what a line says about the axis after its name: `to 40 Ω`.
    fn read(&mut self, text: &str) -> Result<(), String> {
        let (word, rest) = first_word(text);
        let said = Some(rest.to_owned()).filter(|rest| !rest.is_empty());
        match word {
            "from" => self.from = said,
            "to" => self.to = said,
            "step" => self.step = said,
            "unit" => self.unit = said,
            "name" => self.name = Some(rest.to_owned()),
            "log" if rest.is_empty() => self.log = true,
            _ => {
                return Err(format!(
                    "{text} says nothing about an axis (from, to, step, unit, name, or log)"
                ));
            }
        }
        Ok(())
    }
}

/// The first word of `text`, and what follows it.
fn first_word(text: &str) -> (&str, &str) {
    let text = text.trim();
    let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    (word, rest.trim())
}

fn switch(text: &str) -> Result<bool, String> {
    match text {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("{text} is neither on nor off")),
    }
}

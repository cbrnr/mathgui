//! A worksheet: math, text, picture and plot regions at places on the page, its file format, and
//! its evaluation, top to bottom, then left to right.
//!
//! The file is UTF-8 text: a first line `# mathgui 1`, then `@page letter` where the pages
//! aren't A4, `@margins narrow` where the margins aren't normal, `@results 2 decimals prefixes`,
//! `@imaginary j` and `@units plain` where they look otherwise than by default (see
//! [`crate::look`]), `@break 2` for each page
//! (from 1) that begins after a page break and
//! `@footer center {page} / {pages}` for each text of the header and the footer (at the left,
//! in the center or at the right; see [`crate::headers`]), then each region as a line
//! `@math x,y`, `@text x,y`, `@picture x,y WxH format` or `@plot x,y WxH` (its place and a
//! picture's or plot's size in points; after a formula's place how its own result is rounded
//! and when it has a power of ten, if not as the others, and whether it is highlighted,
//! `@math 72,72 2 decimals scientific highlight`, with its color if that isn't yellow,
//! `highlight red`) followed by its content. A math region holds one line in text mode's
//! syntax; a text region any number; a picture its file's bytes in Base64, 76 characters a line; a
//! plot what it draws and how, a line for each thing (see [`crate::plot`]). A
//! content line that begins with `@` is written with another `@` before it.
//!
//! ```text
//! # mathgui 1
//! @math 72,72
//! f(x) := x^2 + 1
//! @text 300,72
//! Notes here
//! @picture 72,120 240x160 png
//! iVBORw0KGgoAAAANSUhEUgAA…
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::ast::Statement;
use crate::evaluator::Evaluator;
use crate::headers::{Edge, Side, Slot};
use crate::look::{DecimalMark, Look, Powers, ResultFormat, Rounding, WorksheetFormat};
use crate::pages::{LAST_PAGE, Margins, PageSize};
use crate::parse::column;
use crate::plot::{Extent, Plot, Scale, Traced};
use crate::typeset::ImaginaryUnit;
use crate::value::{Value, format_real};

const HEADER: &str = "# mathgui 1";

/// The word after a formula's place that says it is highlighted.
const HIGHLIGHT: &str = "highlight";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worksheet {
    pub page_size: PageSize,
    pub margins: Margins,
    pub look: Look,
    /// The pages (from 0, which is never among them) that begin after a page break.
    pub breaks: BTreeSet<usize>,
    /// The texts of the header and the footer, each a line and none of them empty (see
    /// [`Worksheet::set_header`]).
    pub headers: BTreeMap<Slot, String>,
    pub regions: Vec<Region>,
}

/// A region: its place on the page, in points, and what it holds. A formula's or text's
/// place is where its (first) baseline begins; a picture's or plot's is its left top corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub x: f32,
    pub y: f32,
    pub content: Content,
    /// What a formula's result is rounded to, if not to what the worksheet's are (see
    /// [`Worksheet::result_format`]).
    pub rounding: Option<Rounding>,
    /// When a formula's result has a power of ten, if not as the worksheet's do.
    pub powers: Option<Powers>,
    /// The color of the background that makes a formula stand out, as a final result may.
    pub highlight: Option<Highlight>,
}

impl Region {
    /// `content` at `x`, `y`, a formula shown as the worksheet's are.
    pub fn new(x: f32, y: f32, content: Content) -> Region {
        Region {
            x,
            y,
            content,
            rounding: None,
            powers: None,
            highlight: None,
        }
    }
}

/// The color a formula is highlighted in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Highlight {
    #[default]
    Yellow,
    Red,
    Blue,
    Green,
}

impl Highlight {
    /// All, in their order above.
    pub const ALL: [Highlight; 4] = [
        Highlight::Yellow,
        Highlight::Red,
        Highlight::Blue,
        Highlight::Green,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Highlight::Yellow => "Yellow",
            Highlight::Red => "Red",
            Highlight::Blue => "Blue",
            Highlight::Green => "Green",
        }
    }

    /// How files name it.
    pub fn name(self) -> &'static str {
        match self {
            Highlight::Yellow => "yellow",
            Highlight::Red => "red",
            Highlight::Blue => "blue",
            Highlight::Green => "green",
        }
    }

    pub fn from_name(name: &str) -> Option<Highlight> {
        Highlight::ALL.into_iter().find(|h| h.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// A formula as text mode writes it, even if it doesn't parse: nothing typed is lost.
    Math(String),
    Text(String),
    Picture(Picture),
    Plot(Box<Plot>),
}

impl Content {
    /// The size on the page, in points, of what is a box placed by its left top corner: a
    /// picture or a plot. A formula's and a text's is that of what they are laid out as.
    pub fn size(&self) -> Option<(f32, f32)> {
        match self {
            Content::Math(_) | Content::Text(_) => None,
            Content::Picture(picture) => Some((picture.width, picture.height)),
            Content::Plot(plot) => Some((plot.width, plot.height)),
        }
    }
}

/// A picture: its file's bytes, unchanged, and its size on the page in points.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: f32,
    pub height: f32,
    pub format: Format,
    /// Shared, so that the worksheet's copies (undo, evaluation) don't copy the bytes.
    pub data: Arc<[u8]>,
}

/// The formats a picture can be in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Png,
    Jpeg,
    Svg,
}

impl Format {
    /// The name the file format uses, and the file extension.
    pub fn name(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpeg => "jpeg",
            Format::Svg => "svg",
        }
    }

    fn from_name(name: &str) -> Option<Format> {
        [Format::Png, Format::Jpeg, Format::Svg]
            .into_iter()
            .find(|f| f.name() == name)
    }

    /// The format of a picture file's bytes, from how it begins; `None` if it is none of
    /// them.
    pub fn sniff(data: &[u8]) -> Option<Format> {
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(Format::Png);
        }
        if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Some(Format::Jpeg);
        }
        // XML: an `<svg` element after a declaration, comments or a doctype.
        let start = String::from_utf8_lossy(&data[..data.len().min(4096)]);
        let start = start.trim_start_matches('\u{feff}').trim_start();
        (start.starts_with('<') && start.contains("<svg")).then_some(Format::Svg)
    }
}

/// Why a file isn't a worksheet, and on which line (from 1).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: {message}")]
pub struct FileError {
    pub line: usize,
    pub message: String,
}

/// What the regions of a worksheet gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Results {
    /// Of the math regions that aren't empty, in the order they are evaluated.
    pub outcomes: Vec<Outcome>,
    /// Of the plots, by the region's index in [`Worksheet::regions`], in the same order.
    pub plots: Vec<(usize, Arc<Traced>)>,
}

/// What a math region gave: its statement, or none where it doesn't parse; its value if it
/// evaluates, or why it failed.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The region's index in [`Worksheet::regions`].
    pub region: usize,
    pub statement: Option<Statement>,
    pub result: Result<Option<Value>, String>,
    /// The value of the variable it defines, whether the region shows it or not.
    pub defined: Option<Value>,
    /// Where it failed: the bytes of the region's text at fault, none of them where something
    /// is missing. `None` where nothing in particular is.
    pub place: Option<Range<usize>>,
}

impl Worksheet {
    /// Reads a worksheet file's text.
    pub fn read(text: &str) -> Result<Worksheet, FileError> {
        let mut lines = text.lines().enumerate().map(|(i, line)| (i + 1, line));
        match lines.next().map(|(_, line)| line.trim_end()) {
            Some(HEADER) => {}
            Some(line) if line.starts_with("# mathgui ") => {
                return Err(FileError {
                    line: 1,
                    message: "a newer version of MathGUI made this worksheet".into(),
                });
            }
            _ => {
                return Err(FileError {
                    line: 1,
                    message: format!("not a MathGUI worksheet (it begins with {HEADER})"),
                });
            }
        }
        let mut worksheet = Worksheet::default();
        let mut open: Option<Reading> = None;
        for (number, line) in lines {
            if line.starts_with('@') && !line.starts_with("@@") {
                if let Some(region) = open.take() {
                    worksheet.regions.push(region.finish()?);
                }
                let error = |message| FileError {
                    line: number,
                    message,
                };
                if worksheet.read_pages(line).map_err(error)? {
                    continue;
                }
                let (kind, x, y) = header(line).map_err(error)?;
                open = Some(Reading {
                    line: number,
                    x,
                    y,
                    kind,
                    lines: Vec::new(),
                });
            } else if let Some(region) = &mut open {
                region.lines.push(line.strip_prefix('@').unwrap_or(line));
            } else if !line.trim().is_empty() {
                return Err(FileError {
                    line: number,
                    message: "text outside a region".into(),
                });
            }
        }
        if let Some(region) = open {
            worksheet.regions.push(region.finish()?);
        }
        Ok(worksheet)
    }

    /// Puts `text` in the header's or footer's `slot`, on one line; an empty one leaves
    /// nothing there.
    pub fn set_header(&mut self, slot: Slot, text: &str) {
        let text = text.replace(['\n', '\r'], " ");
        if text.trim().is_empty() {
            self.headers.remove(&slot);
        } else {
            self.headers.insert(slot, text);
        }
    }

    /// What the Worksheet Format window sets.
    pub fn format(&self) -> WorksheetFormat {
        WorksheetFormat {
            page_size: self.page_size,
            margins: self.margins,
            look: self.look,
        }
    }

    /// How the result of `region`, one of its regions, is written: as the worksheet's are, but
    /// for a rounding and powers of ten of its own.
    pub fn result_format(&self, region: &Region) -> ResultFormat {
        let results = self.look.results;
        ResultFormat {
            rounding: region.rounding.unwrap_or(results.rounding),
            powers: region.powers.unwrap_or(results.powers),
            ..results
        }
    }

    /// Gives it another format. Regions stay where they are on their pages.
    pub fn set_format(&mut self, format: WorksheetFormat) {
        if self.page_size != format.page_size {
            self.set_page_size(format.page_size);
        }
        self.margins = format.margins;
        self.look = format.look;
    }

    /// Reads `line` if it is about the pages or the look: the pages' size or margins, how
    /// results or units are shown, a page break, or a text of the header or footer. Whether it is.
    fn read_pages(&mut self, line: &str) -> Result<bool, String> {
        let mut words = line.split_whitespace();
        let kind = words.next();
        let edge = Edge::ALL
            .into_iter()
            .find(|e| kind.and_then(|k| k.strip_prefix('@')) == Some(e.name()));
        if let Some(edge) = edge {
            return self.read_header(edge, line).map(|()| true);
        }
        if kind == Some("@results") {
            self.look.results = ResultFormat::parse(&line["@results".len()..])?;
            return Ok(true);
        }
        let value = words.next().unwrap_or_default();
        match kind {
            Some("@page") => {
                self.page_size = PageSize::from_name(value)
                    .ok_or_else(|| format!("{value} is not a page size (a4 or letter)"))?;
            }
            Some("@margins") => {
                self.margins = Margins::from_name(value)
                    .ok_or_else(|| format!("{value} are no margins (narrow, normal, or wide)"))?;
            }
            Some("@imaginary") => {
                self.look.imaginary = ImaginaryUnit::ALL
                    .into_iter()
                    .find(|u| value == u.letter().to_string())
                    .ok_or_else(|| format!("{value} is not the imaginary unit (i or j)"))?;
            }
            Some("@decimal") => {
                self.look.decimal = DecimalMark::from_name(value)
                    .ok_or_else(|| format!("{value} is not a decimal mark (point or comma)"))?;
            }
            Some("@units") => {
                self.look.muted_units = match value {
                    "muted" => true,
                    "plain" => false,
                    _ => return Err(format!("{value} is not how units look (muted or plain)")),
                };
            }
            Some("@break") => {
                let page = value.parse().ok().filter(|p| (2..=LAST_PAGE).contains(p));
                let page = page.ok_or_else(|| format!("{value} is not a page after the first"))?;
                self.breaks.insert(page - 1);
            }
            _ => return Ok(false),
        }
        match words.next() {
            Some(word) => Err(format!("{word} has no meaning here")),
            None => Ok(true),
        }
    }

    /// Reads a header's or footer's `line`: `@header left` and the text there.
    fn read_header(&mut self, edge: Edge, line: &str) -> Result<(), String> {
        let rest = line[1 + edge.name().len()..].trim_start();
        let (side, text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let side = Side::ALL
            .into_iter()
            .find(|s| s.name() == side)
            .ok_or_else(|| format!("{side} is not a side (left, center, or right)"))?;
        self.set_header(Slot { edge, side }, text.trim());
        Ok(())
    }

    /// The worksheet as its file's text.
    pub fn write(&self) -> String {
        let mut text = format!("{HEADER}\n");
        // Writing to a String can't fail.
        if self.page_size != PageSize::default() {
            let _ = writeln!(text, "@page {}", self.page_size.name());
        }
        if self.margins != Margins::default() {
            let _ = writeln!(text, "@margins {}", self.margins.name());
        }
        if self.look.results != ResultFormat::default() {
            let _ = writeln!(text, "@results {}", self.look.results);
        }
        if self.look.imaginary != ImaginaryUnit::default() {
            let _ = writeln!(text, "@imaginary {}", self.look.imaginary.letter());
        }
        if self.look.decimal != DecimalMark::default() {
            let _ = writeln!(text, "@decimal {}", self.look.decimal.name());
        }
        if !self.look.muted_units {
            text.push_str("@units plain\n");
        }
        for page in &self.breaks {
            let _ = writeln!(text, "@break {}", page + 1);
        }
        for (slot, header) in &self.headers {
            let (edge, side) = (slot.edge.name(), slot.side.name());
            let _ = writeln!(text, "@{edge} {side} {}", header.trim());
        }
        for region in &self.regions {
            let (x, y) = (region.x, region.y);
            let content = match &region.content {
                Content::Math(content) => {
                    let rounding = region.rounding.map(|r| format!(" {r}")).unwrap_or_default();
                    let powers = region
                        .powers
                        .map(|p| format!(" {}", p.name()))
                        .unwrap_or_default();
                    let _ = write!(text, "@math {x},{y}{rounding}{powers}");
                    if let Some(color) = region.highlight {
                        let _ = write!(text, " {HIGHLIGHT}");
                        if color != Highlight::default() {
                            let _ = write!(text, " {}", color.name());
                        }
                    }
                    text.push('\n');
                    content
                }
                Content::Text(content) => {
                    let _ = writeln!(text, "@text {x},{y}");
                    content
                }
                Content::Picture(picture) => {
                    let (w, h, format) = (picture.width, picture.height, picture.format.name());
                    let _ = writeln!(text, "@picture {x},{y} {w}x{h} {format}");
                    let data = BASE64.encode(&picture.data);
                    // Base64 is ASCII, so the lines are split at characters.
                    for line in data.as_bytes().chunks(BASE64_LINE) {
                        text.push_str(&String::from_utf8_lossy(line));
                        text.push('\n');
                    }
                    continue;
                }
                Content::Plot(plot) => {
                    let (w, h) = (plot.width, plot.height);
                    let _ = writeln!(text, "@plot {x},{y} {w}x{h}");
                    // Each line begins with a word, never with `@`.
                    text.push_str(&plot.lines());
                    continue;
                }
            };
            for line in content.lines() {
                if line.starts_with('@') {
                    text.push('@');
                }
                text.push_str(line);
                text.push('\n');
            }
        }
        text
    }

    /// The regions' indices in the order they are evaluated: top to bottom, then left to
    /// right.
    pub fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.regions.len()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&self.regions[a], &self.regions[b]);
            a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
        });
        order
    }

    /// Evaluates the math regions and plots in [`Worksheet::order`], each after the
    /// definitions before it; empty formulas are left out. An [`Evaluator`] does so again and
    /// again as the worksheet changes.
    pub fn evaluate(&self) -> Results {
        let results = Evaluator::default().evaluate(self, &Arc::default());
        // Nobody cancels it.
        results.unwrap_or_default()
    }

    /// What `mathgui eval` prints: a line per math region in the order they are
    /// evaluated, the statement as text mode prints it and its value, in its display unit
    /// if it has one (`f(2) = 5`, `v = 3.6 km/h`), or the text as written and why it fails
    /// (`x := 1/0  error: division by zero`). A plot has a line, `plot`, one for each of its
    /// curves with how much of the axes it takes, and one with the axes' limits.
    pub fn report(&self) -> String {
        let mut report = String::new();
        let results = self.evaluate();
        let mut outcomes = results.outcomes.iter().peekable();
        let mut plots = results.plots.iter().peekable();
        for region in self.order() {
            if let Some((_, traced)) = plots.next_if(|(index, _)| *index == region)
                && let Content::Plot(plot) = &self.regions[region].content
            {
                report_plot(&mut report, plot, traced);
            }
            let Some(outcome) = outcomes.next_if(|outcome| outcome.region == region) else {
                continue;
            };
            let format = self.result_format(&self.regions[region]);
            let written = match &outcome.statement {
                Some(statement) => statement.to_string(),
                None => match &self.regions[outcome.region].content {
                    Content::Math(text) | Content::Text(text) => text.trim().to_owned(),
                    Content::Picture(_) | Content::Plot(_) => String::new(),
                },
            };
            let _ = match (&outcome.statement, &outcome.result) {
                // The value in place of how it is shown: `v = 3.6 km/h`, `z = 5∠30°`.
                (Some(statement), Ok(Some(value)))
                    if let Some(form) = statement.form().filter(|f| !f.is_plain()) =>
                {
                    let written = written
                        .strip_suffix(&format!(" = {form}"))
                        .unwrap_or(&written);
                    writeln!(report, "{written} = {}", format.value_as(value, form))
                }
                (_, Ok(Some(value))) => writeln!(report, "{written} {}", format.value(value, None)),
                (_, Ok(None)) => writeln!(report, "{written}"),
                (Some(_), Err(message)) => writeln!(report, "{written}  error: {message}"),
                (None, Err(message)) => {
                    let column = match (&self.regions[region].content, &outcome.place) {
                        (Content::Math(text), Some(place)) => column(text, place),
                        _ => 1,
                    };
                    writeln!(report, "{written}  error: {message} (column {column})")
                }
            };
        }
        report
    }
}

/// Adds the lines of `plot`, which gave `traced`, to `report`.
fn report_plot(report: &mut String, plot: &Plot, traced: &Traced) {
    // Writing to a String can't fail.
    let _ = writeln!(report, "plot");
    let span = |scale: &Scale, from: f64, to: f64| {
        let unit = scale
            .unit
            .as_ref()
            .map_or(String::new(), |unit| format!(" {unit}"));
        format!("{} to {}{unit}", format_real(from), format_real(to))
    };
    let shown = |scale: &Scale, e: Extent| span(scale, scale.shown(e.from), scale.shown(e.to));
    for (curve, trace) in plot.curves.iter().zip(&traced.traces) {
        let _ = match trace {
            None => continue,
            Some(Ok(trace)) => writeln!(
                report,
                "  {}  x: {}, y: {}",
                trace.graph,
                shown(&traced.x, trace.x),
                shown(&traced.y, trace.y)
            ),
            Some(Err(message)) => {
                writeln!(report, "  {}  error: {message}", curve.formula.trim())
            }
        };
    }
    let (x, y) = (&traced.x, &traced.y);
    let _ = writeln!(
        report,
        "  axes  x: {}, y: {}",
        span(x, x.from, x.to),
        span(y, y.from, y.to)
    );
    for message in &traced.axis_errors {
        let _ = writeln!(report, "  axes  error: {message}");
    }
}

impl Outcome {
    /// The value as the region shows it after its formula, written as `format` says, in the unit
    /// and form the statement asks for (`3.6 km/h`, `5∠30°`); none for a definition, an expression
    /// or an error.
    pub fn shown(&self, format: ResultFormat) -> Option<String> {
        let value = self.result.as_ref().ok()?.as_ref()?;
        Some(self.write(value, format))
    }

    /// The value of the variable it defines, written as [`Outcome::shown`] does.
    pub fn defined(&self, format: ResultFormat) -> Option<String> {
        Some(self.write(self.defined.as_ref()?, format))
    }

    fn write(&self, value: &Value, format: ResultFormat) -> String {
        let form = self.statement.as_ref().and_then(Statement::form);
        form.map_or_else(
            || format.value(value, None),
            |form| format.value_as(value, form),
        )
    }
}

/// How many Base64 characters a line of a picture's data holds.
const BASE64_LINE: usize = 76;

/// What a region header says a region is: a picture with its size and format, a plot with its
/// size.
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// With how its result is rounded, when it has a power of ten, and the color it is
    /// highlighted in.
    Math(Option<Rounding>, Option<Powers>, Option<Highlight>),
    Text,
    Picture {
        width: f32,
        height: f32,
        format: Format,
    },
    Plot {
        width: f32,
        height: f32,
    },
}

/// A region header's kind and place: `@math 72,72`, `@picture 72,72 240x160 png`.
fn header(line: &str) -> Result<(Kind, f32, f32), String> {
    let mut words = line.split_whitespace();
    let kind = words.next().ok_or("a region without a kind")?;
    let place = words.next().ok_or("a region without its place, x,y")?;
    let coordinate = |text: &str| text.trim().parse::<f32>().ok().filter(|v| v.is_finite());
    let (x, y) = place
        .split_once(',')
        .and_then(|(x, y)| Some((coordinate(x)?, coordinate(y)?)))
        .ok_or_else(|| format!("{place} is not a place, x,y"))?;
    let mut size = |what: &str| {
        let size = words
            .next()
            .ok_or_else(|| format!("a {what} without its size, WxH"))?;
        let length = |text: &str| coordinate(text).filter(|&v| v > 0.0);
        size.split_once('x')
            .and_then(|(w, h)| Some((length(w)?, length(h)?)))
            .ok_or_else(|| format!("{size} is not a size, WxH"))
    };
    let kind = match kind {
        "@math" => {
            let mut word = words.next();
            let mut rounding = None;
            if let Some(count) =
                word.filter(|&word| word != HIGHLIGHT && Powers::from_name(word).is_none())
            {
                rounding = Some(Rounding::parse(count, words.next().unwrap_or_default())?);
                word = words.next();
            }
            let powers = word.and_then(Powers::from_name);
            if powers.is_some() {
                word = words.next();
            }
            let highlight = match word {
                None => None,
                Some(HIGHLIGHT) => match words.next() {
                    None => Some(Highlight::default()),
                    Some(word) => Some(
                        Highlight::from_name(word)
                            .ok_or_else(|| format!("{word} has no meaning here"))?,
                    ),
                },
                Some(word) => return Err(format!("{word} has no meaning here")),
            };
            Kind::Math(rounding, powers, highlight)
        }
        "@text" => Kind::Text,
        "@picture" => {
            let (width, height) = size("picture")?;
            let name = words.next().ok_or("a picture without its format")?;
            let format = Format::from_name(name)
                .ok_or_else(|| format!("{name} is not a picture format (png, jpeg, or svg)"))?;
            Kind::Picture {
                width,
                height,
                format,
            }
        }
        "@plot" => {
            let (width, height) = size("plot")?;
            Kind::Plot { width, height }
        }
        other => return Err(format!("{other} is not a kind of region")),
    };
    if let Some(word) = words.next() {
        return Err(format!("{word} has no meaning here"));
    }
    Ok((kind, x, y))
}

/// A region being read: its header's line, place and kind, and its content lines so far.
struct Reading<'a> {
    line: usize,
    x: f32,
    y: f32,
    kind: Kind,
    lines: Vec<&'a str>,
}

impl Reading<'_> {
    /// The region read: a math region's one line, a text region's lines without the
    /// empty ones at its end, a picture's data, or what a plot draws.
    fn finish(self) -> Result<Region, FileError> {
        let error = |message: &str| FileError {
            line: self.line,
            message: message.into(),
        };
        let content = match self.kind {
            Kind::Math(..) => {
                let mut filled = self.lines.iter().filter(|l| !l.trim().is_empty());
                let formula = filled.next().map_or("", |l| l.trim());
                if filled.next().is_some() {
                    return Err(error("a math region holds one line"));
                }
                Content::Math(formula.to_owned())
            }
            Kind::Text => {
                let end = self
                    .lines
                    .iter()
                    .rposition(|l| !l.trim().is_empty())
                    .map_or(0, |i| i + 1);
                Content::Text(self.lines[..end].join("\n"))
            }
            Kind::Picture {
                width,
                height,
                format,
            } => {
                let data: String = self.lines.iter().map(|l| l.trim()).collect();
                if data.is_empty() {
                    return Err(error("a picture without its data"));
                }
                let data = BASE64
                    .decode(data)
                    .map_err(|_| error("the picture's data is not Base64"))?;
                Content::Picture(Picture {
                    width,
                    height,
                    format,
                    data: data.into(),
                })
            }
            Kind::Plot { width, height } => {
                let mut plot = Plot::new(width, height);
                for line in self.lines {
                    plot.read_line(line).map_err(|e| error(&e))?;
                }
                Content::Plot(Box::new(plot))
            }
        };
        let (rounding, powers, highlight) = match self.kind {
            Kind::Math(rounding, powers, highlight) => (rounding, powers, highlight),
            _ => (None, None, None),
        };
        Ok(Region {
            rounding,
            powers,
            highlight,
            x: self.x,
            y: self.y,
            content,
        })
    }
}

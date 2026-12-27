//! A worksheet: math, text and picture regions at places on the page, its file format, and
//! its evaluation, top to bottom, then left to right.
//!
//! The file is UTF-8 text: a first line `# mathgui 1`, then `@page letter` where the pages
//! aren't A4, `@break 2` for each page (from 1) that begins after a page break and
//! `@footer center {page} / {pages}` for each text of the header and the footer (at the left,
//! in the center or at the right; see [`crate::headers`]), then each region as a line
//! `@math x,y`, `@text x,y` or `@picture x,y WxH format` (its place and a picture's size in
//! points) followed by its content. A math region holds one line in text mode's syntax; a
//! text region any number; a picture its file's bytes in Base64, 76 characters a line. A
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
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::ast::Statement;
use crate::eval::{EvalError, Scope};
use crate::headers::{Edge, Side, Slot};
use crate::pages::{LAST_PAGE, PageSize};
use crate::parse::parse;
use crate::value::{Value, format, format_as};

const HEADER: &str = "# mathgui 1";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worksheet {
    pub page_size: PageSize,
    /// The pages (from 0, which is never among them) that begin after a page break.
    pub breaks: BTreeSet<usize>,
    /// The texts of the header and the footer, each a line and none of them empty (see
    /// [`Worksheet::set_header`]).
    pub headers: BTreeMap<Slot, String>,
    pub regions: Vec<Region>,
}

/// A region: its place on the page, in points, and what it holds. A formula's or text's
/// place is where its (first) baseline begins; a picture's is its left top corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub x: f32,
    pub y: f32,
    pub content: Content,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// A formula as text mode writes it, even if it doesn't parse: nothing typed is lost.
    Math(String),
    Text(String),
    Picture(Picture),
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

/// What a math region gave: its statement, or none where it doesn't parse; its value if it
/// evaluates, or why it failed.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The region's index in [`Worksheet::regions`].
    pub region: usize,
    pub statement: Option<Statement>,
    pub result: Result<Option<Value>, String>,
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

    /// Reads `line` if it is about the pages: their size, a page break, or a text of the
    /// header or footer. Whether it is.
    fn read_pages(&mut self, line: &str) -> Result<bool, String> {
        let mut words = line.split_whitespace();
        let kind = words.next();
        let edge = Edge::ALL
            .into_iter()
            .find(|e| kind.and_then(|k| k.strip_prefix('@')) == Some(e.name()));
        if let Some(edge) = edge {
            return self.read_header(edge, line).map(|()| true);
        }
        let value = words.next().unwrap_or_default();
        match kind {
            Some("@page") => {
                self.page_size = PageSize::from_name(value)
                    .ok_or_else(|| format!("{value} is not a page size (a4 or letter)"))?;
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
            .ok_or_else(|| format!("{side} is not a side (left, center or right)"))?;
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
                    let _ = writeln!(text, "@math {x},{y}");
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

    /// Evaluates the math regions in [`Worksheet::order`], each after the definitions
    /// before it; empty ones are left out.
    pub fn evaluate(&self) -> Vec<Outcome> {
        let parsed: Vec<(usize, &str, Result<Statement, String>)> = self
            .order()
            .into_iter()
            .filter_map(|region| match &self.regions[region].content {
                Content::Math(text) if !text.trim().is_empty() => {
                    let statement = parse(text).map_err(|error| {
                        let column = text[..error.span.start].chars().count() + 1;
                        format!("{error} (column {column})")
                    });
                    Some((region, text.as_str(), statement))
                }
                _ => None,
            })
            .collect();
        let defined_after = |at: usize, name: &str| {
            parsed[at + 1..].iter().any(|(.., statement)| {
                matches!(statement, Ok(Statement::Define { name: n, .. }) if n == name)
            })
        };
        let mut scope = Scope::new();
        parsed
            .iter()
            .enumerate()
            .map(|(at, (region, _, statement))| match statement {
                Ok(statement) => Outcome {
                    region: *region,
                    statement: Some(statement.clone()),
                    result: scope.run(statement).map_err(|error| match error {
                        EvalError::Undefined(name) if defined_after(at, &name) => {
                            format!("{name} is defined only further down")
                        }
                        error => error.to_string(),
                    }),
                },
                Err(message) => Outcome {
                    region: *region,
                    statement: None,
                    result: Err(message.clone()),
                },
            })
            .collect()
    }

    /// What `mathgui eval` prints: a line per math region in the order they are
    /// evaluated, the statement as text mode prints it and its value, in its display unit
    /// if it has one (`f(2) = 5`, `v = 3.6 km/h`), or the text as written and why it fails
    /// (`x := 1/0  error: division by zero`).
    pub fn report(&self) -> String {
        let mut report = String::new();
        for outcome in self.evaluate() {
            let written = match &outcome.statement {
                Some(statement) => statement.to_string(),
                None => match &self.regions[outcome.region].content {
                    Content::Math(text) | Content::Text(text) => text.trim().to_owned(),
                    Content::Picture(_) => String::new(),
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
                    writeln!(report, "{written} = {}", format_as(value, form))
                }
                (_, Ok(Some(value))) => writeln!(report, "{written} {}", format(value, None)),
                (_, Ok(None)) => writeln!(report, "{written}"),
                (_, Err(message)) => writeln!(report, "{written}  error: {message}"),
            };
        }
        report
    }
}

impl Outcome {
    /// The value as the region shows it after its formula, in the unit and form the
    /// statement asks for (`3.6 km/h`, `5∠30°`); none for a definition, an expression or an error.
    pub fn shown(&self) -> Option<String> {
        let Ok(Some(value)) = &self.result else {
            return None;
        };
        let form = self.statement.as_ref().and_then(Statement::form);
        Some(form.map_or_else(|| format(value, None), |form| format_as(value, form)))
    }
}

/// How many Base64 characters a line of a picture's data holds.
const BASE64_LINE: usize = 76;

/// What a region header says a region is: a picture with its size and format.
#[derive(Clone, Copy, Debug)]
enum Kind {
    Math,
    Text,
    Picture {
        width: f32,
        height: f32,
        format: Format,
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
    let kind = match kind {
        "@math" => Kind::Math,
        "@text" => Kind::Text,
        "@picture" => {
            let size = words.next().ok_or("a picture without its size, WxH")?;
            let length = |text: &str| coordinate(text).filter(|&v| v > 0.0);
            let (width, height) = size
                .split_once('x')
                .and_then(|(w, h)| Some((length(w)?, length(h)?)))
                .ok_or_else(|| format!("{size} is not a size, WxH"))?;
            let name = words.next().ok_or("a picture without its format")?;
            let format = Format::from_name(name)
                .ok_or_else(|| format!("{name} is not a picture format (png, jpeg or svg)"))?;
            Kind::Picture {
                width,
                height,
                format,
            }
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
    /// empty ones at its end, or a picture's data.
    fn finish(self) -> Result<Region, FileError> {
        let error = |message: &str| FileError {
            line: self.line,
            message: message.into(),
        };
        let content = match self.kind {
            Kind::Math => {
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
        };
        Ok(Region {
            x: self.x,
            y: self.y,
            content,
        })
    }
}

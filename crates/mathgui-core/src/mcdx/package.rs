//! The parts of a `.mcdx` file, and its regions read into a worksheet.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read};
use std::sync::Arc;

use roxmltree::{Document, Node};
use zip::ZipArchive;

use super::math::{Formula, Translator};
use super::place::is_beside;
use super::{Import, McdxError, plot, text};
use crate::headers::{Edge, Side, Slot};
use crate::pages::{Margins, PageSize};
use crate::worksheet::{Content, Format, Picture, Region, Worksheet};

/// The most a part of a file may hold, unpacked.
const LARGEST: u64 = 64 << 20;

/// A zip in memory.
pub(super) struct Zip<'a>(ZipArchive<Cursor<&'a [u8]>>);

impl<'a> Zip<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, McdxError> {
        Ok(Zip(ZipArchive::new(Cursor::new(data))?))
    }

    /// The bytes of the part `name`.
    pub fn bytes(&mut self, name: &str) -> Result<Vec<u8>, McdxError> {
        let file = self.0.by_name(name.trim_start_matches('/'))?;
        let mut data = Vec::new();
        file.take(LARGEST + 1).read_to_end(&mut data)?;
        if data.len() as u64 > LARGEST {
            return Err(McdxError::TooLarge(name.to_owned()));
        }
        Ok(data)
    }

    /// The text of the part `name`, without a byte order mark.
    pub fn text(&mut self, name: &str) -> Result<String, McdxError> {
        let data = self.bytes(name)?;
        let text = String::from_utf8_lossy(&data);
        Ok(text.trim_start_matches('\u{feff}').to_owned())
    }

    /// The parts that `part`'s relationships name, by their ids; none without them.
    pub fn relations(&mut self, part: &str) -> HashMap<String, String> {
        let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
        let Ok(text) = self.text(&format!("{folder}/_rels/{name}.rels")) else {
            return HashMap::new();
        };
        let Ok(document) = Document::parse(&text) else {
            return HashMap::new();
        };
        document
            .root_element()
            .children()
            .filter_map(|r| {
                let id = r.attribute("Id")?;
                let target = r.attribute("Target")?;
                let target = match target.strip_prefix('/') {
                    Some(absolute) => absolute.to_owned(),
                    None => format!("{folder}/{}", target.trim_start_matches("./")),
                };
                Some((id.to_owned(), target))
            })
            .collect()
    }

    /// The paper the file is set for, in lowercase.
    fn paper(&mut self) -> Option<String> {
        let text = self.text("mathcad/settings/presentation.xml").ok()?;
        let document = Document::parse(&text).ok()?;
        let page = child(document.root_element(), "pageModel")?;
        Some(page.attribute("paper-code")?.to_lowercase())
    }

    /// The index of a vector's first element, 0 unless the file is set to another.
    fn origin(&mut self) -> f64 {
        let read = |zip: &mut Self| {
            let text = zip.text("mathcad/settings/calculation.xml").ok()?;
            let document = Document::parse(&text).ok()?;
            let variables = child(document.root_element(), "builtInVariables")?;
            let origin: i32 = variables.attribute("array-origin")?.parse().ok()?;
            Some(f64::from(origin))
        };
        read(self).unwrap_or(0.0)
    }

    /// The bytes of the part that `node` names by its id in `relations`.
    fn related(
        &mut self,
        relations: &HashMap<String, String>,
        node: Node<'_, '_>,
    ) -> Option<Vec<u8>> {
        let part = relations.get(node.attribute("item-idref")?)?;
        self.bytes(part).ok()
    }
}

/// The child elements of `node`.
pub(super) fn elements<'a, 'i>(node: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(Node::is_element)
}

/// The first child element of `node` named `name`.
pub(super) fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    elements(node).find(|n| n.tag_name().name() == name)
}

/// A number attribute of `node`, 0 without it.
pub(super) fn number(node: Node<'_, '_>, name: &str) -> f32 {
    let value = node.attribute(name).and_then(|v| v.parse::<f32>().ok());
    value.filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// Two number attributes of `node`: a size or a place.
fn numbers(node: Node<'_, '_>, first: &str, second: &str) -> (f32, f32) {
    (number(node, first), number(node, second))
}

const WORKSHEET: &str = "mathcad/worksheet.xml";

/// What is being read.
struct Reader<'a> {
    zip: Zip<'a>,
    /// Makes a PNG of a picture in another format.
    convert: &'a dyn Fn(&[u8]) -> Option<Vec<u8>>,
    relations: HashMap<String, String>,
    translator: Translator,
    regions: Vec<Region>,
    skipped: BTreeMap<String, usize>,
}

pub(super) fn read(
    data: &[u8],
    convert: &dyn Fn(&[u8]) -> Option<Vec<u8>>,
) -> Result<Import, McdxError> {
    let mut zip = Zip::open(data)?;
    let xml = zip.text(WORKSHEET)?;
    let document = Document::parse(&xml)?;
    let relations = zip.relations(WORKSHEET);
    let origin = zip.origin();
    let mut reader = Reader {
        zip,
        convert,
        relations,
        translator: Translator::new(&document, origin),
        regions: Vec::new(),
        skipped: BTreeMap::new(),
    };
    let mut regions: Vec<Node<'_, '_>> = child(document.root_element(), "regions")
        .map(|r| elements(r).collect())
        .unwrap_or_default();
    // In the order they are evaluated, so that a name is known where it is used.
    regions.sort_by(|a, b| by_place(numbers(*a, "left", "top"), numbers(*b, "left", "top")));
    for region in regions {
        reader.region(region);
    }
    let mut worksheet = Worksheet {
        margins: Margins::Narrow,
        ..Worksheet::default()
    };
    if reader.zip.paper().is_some_and(|p| p == "letter") {
        worksheet.page_size = PageSize::Letter;
    }
    reader.headers(&mut worksheet);
    if let Some(definition) = reader.translator.gravity() {
        reader.add((0.0, -1.0), Content::Math(definition));
    }
    // What was inside a text is below it, which may be below the regions after the text.
    reader
        .regions
        .sort_by(|a, b| by_place((a.x, a.y), (b.x, b.y)));
    let (_, end) = worksheet.between_margins();
    let beside = reader.regions.iter();
    let beside = beside.filter(|r| is_beside(r, end)).count();
    if beside > 0 {
        let why = "a region beside the page: moved onto it";
        reader.skipped.insert(why.to_owned(), beside);
    }
    worksheet.regions = reader.regions;
    Ok(Import {
        worksheet,
        skipped: reader.skipped,
    })
}

/// The order of two places, left and top: from top to bottom, then from left to right.
fn by_place(a: (f32, f32), b: (f32, f32)) -> Ordering {
    a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0))
}

impl Reader<'_> {
    fn skip(&mut self, why: impl Into<String>) {
        *self.skipped.entry(why.into()).or_default() += 1;
    }

    fn add(&mut self, (x, y): (f32, f32), content: Content) {
        self.regions.push(Region {
            rounding: None,
            powers: None,
            highlight: false,
            x,
            y,
            content,
        });
    }

    fn region(&mut self, region: Node<'_, '_>) {
        let at = numbers(region, "left", "top");
        let size = numbers(region, "actualWidth", "actualHeight");
        let Some(content) = elements(region).next() else {
            return;
        };
        match content.tag_name().name() {
            "math" => self.math(at, content),
            "text" => self.text(at, content, size.1),
            "picture" => self.picture(at, content),
            "plot" => {
                let (plot, problems) = plot::read(&mut self.translator, content, size);
                let mut problems = problems.into_iter();
                match plot {
                    Some(plot) => self.add(at, Content::Plot(Box::new(plot))),
                    // One note is enough for a plot.
                    None => problems
                        .next()
                        .into_iter()
                        .for_each(|why| self.note(at, why)),
                }
                problems.for_each(|why| self.skip(why));
            }
            other => self.note(at, format!("a region of an unsupported kind ({other})")),
        }
    }

    /// Leaves a note where something wasn't imported, and counts it.
    fn note(&mut self, at: (f32, f32), why: impl Into<String>) {
        let why = why.into();
        self.add(at, Content::Text(format!("**Not imported:** {why}")));
        self.skip(why);
    }

    fn math(&mut self, at: (f32, f32), math: Node<'_, '_>) {
        match self.translator.formula(math) {
            Ok(Formula::Math(text) | Formula::Expr(text)) => self.add(at, Content::Math(text)),
            Ok(Formula::Shown(text)) => self.add(at, Content::Text(format!("${text}$"))),
            Ok(Formula::Nothing) => {}
            Err(why) => self.note(at, why),
        }
    }

    fn picture(&mut self, at: (f32, f32), picture: Node<'_, '_>) {
        let picture = elements(picture).next().and_then(|image| {
            let data = self.zip.related(&self.relations, image)?;
            self.pictured(data, numbers(image, "display-width", "display-height"))
        });
        match picture {
            Some(picture) => self.add(at, Content::Picture(picture)),
            None => self.note(at, "a picture in a format MathGUI can't show"),
        }
    }

    /// The picture of a file's bytes at a size, converted to PNG where MathGUI can't show
    /// its format.
    fn pictured(&self, data: Vec<u8>, (width, height): (f32, f32)) -> Option<Picture> {
        if !(width > 0.0 && height > 0.0) {
            return None;
        }
        let (format, data) = match Format::sniff(&data) {
            Some(format) => (format, data),
            None => (Format::Png, (self.convert)(&data)?),
        };
        Some(Picture {
            width,
            height,
            format,
            data: Arc::from(data),
        })
    }

    /// A text region: its Markdown, then the formulas inside it in a row below it, and the
    /// pictures inside it below those.
    fn text(&mut self, (left, top): (f32, f32), node: Node<'_, '_>, height: f32) {
        // The formulas inside, each with its place in the text.
        let mut inside: Vec<(usize, Node<'_, '_>)> = child(node, "regions")
            .map(|r| {
                elements(r)
                    .filter_map(|region| {
                        let at = region.attribute("text-caret-position")?.parse().ok()?;
                        Some((at, child(region, "math")?))
                    })
                    .collect()
            })
            .unwrap_or_default();
        inside.sort_by_key(|(at, _)| *at);
        let mut formulas = Vec::new();
        let mut shown = Vec::new();
        let mut notes = Vec::new();
        for (at, math) in inside {
            match self.translator.formula(math) {
                Ok(Formula::Math(formula)) => {
                    shown.push((at, formula.clone()));
                    formulas.push(formula);
                }
                // Asks for no value, so the text shows all of it.
                Ok(Formula::Expr(formula) | Formula::Shown(formula)) => shown.push((at, formula)),
                Ok(Formula::Nothing) => {}
                Err(why) => notes.push(why),
            }
        }
        // Without a part of its own the text is empty.
        let read = match node.attribute("item-idref") {
            Some(_) => self
                .zip
                .related(&self.relations, node)
                .and_then(|package| text::read(&package, &shown)),
            None => Some(text::Text::default()),
        };
        let read = read.unwrap_or_else(|| {
            self.note((left, top), "a text MathGUI can't read");
            text::Text::default()
        });
        if !read.markdown.is_empty() {
            self.add((left, top), Content::Text(read.markdown));
        }
        let below = top + height.max(8.0);
        let mut x = left;
        for formula in formulas {
            // As wide as its text, roughly; placing moves them apart as needed.
            let width = 8.0 * formula.chars().count() as f32;
            self.add((x, below), Content::Math(formula));
            x += width;
        }
        for why in notes {
            self.note((left, below + 0.25), why);
        }
        let mut x = left;
        for (data, width, height) in read.pictures {
            if let Some(picture) = self.pictured(data, (width, height)) {
                self.add((x, below + 0.5), Content::Picture(picture));
                self.skip("a picture inside a text: placed below the text");
                x += width + 8.0;
            }
        }
    }

    /// The header's and footer's texts, each put where it is closest to: left, center or
    /// right, with page numbers and the file's name as MathGUI's fields.
    fn headers(&mut self, worksheet: &mut Worksheet) {
        for edge in Edge::ALL {
            let part = format!("mathcad/{}.xml", edge.name());
            let Ok(xml) = self.zip.text(&part) else {
                continue;
            };
            let Ok(document) = Document::parse(&xml) else {
                continue;
            };
            let relations = self.zip.relations(&part);
            let mut texts: BTreeMap<Side, Vec<String>> = BTreeMap::new();
            for region in document.descendants() {
                if region.tag_name().name() != "region" {
                    continue;
                }
                let Some(content) = elements(region).next() else {
                    continue;
                };
                let text = match content.tag_name().name() {
                    "fieldText" => field(content),
                    "text" => self
                        .zip
                        .related(&relations, content)
                        .and_then(|package| text::read(&package, &[]))
                        .map(|read| read.markdown.replace('\n', " ")),
                    _ => None,
                };
                let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
                    continue;
                };
                let side = match number(region, "left") {
                    left if left < 250.0 => Side::Left,
                    left if left < 500.0 => Side::Center,
                    _ => Side::Right,
                };
                texts.entry(side).or_default().push(text.trim().to_owned());
            }
            for (side, texts) in texts {
                worksheet.set_header(Slot { edge, side }, &texts.join(" "));
            }
        }
    }
}

/// What a header's or footer's field says: a page number as `{page}` among the words the
/// file has around it, a file's name as `{title}`.
fn field(node: Node<'_, '_>) -> Option<String> {
    if child(node, "fileName").is_some() {
        return Some("{title}".to_owned());
    }
    child(node, "pageNumber")?;
    let shown: String = node
        .descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect();
    let mut words: Vec<&str> = shown.split_whitespace().collect();
    let numbers: Vec<usize> = (0..words.len())
        .filter(|&i| words[i].chars().all(|c| c.is_ascii_digit()))
        .collect();
    match numbers[..] {
        [] => return Some("{page}".to_owned()),
        [page] => words[page] = "{page}",
        [page, .., pages] => {
            words[page] = "{page}";
            words[pages] = "{pages}";
        }
    }
    Some(words.join(" "))
}

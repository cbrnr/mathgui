//! A text of a `.mcdx` file, a package of WPF's XAML, as MathGUI's Markdown.

use roxmltree::{Document, Node};

use super::package::{Zip, child, elements, number};

/// A text read.
#[derive(Default)]
pub(super) struct Text {
    /// Its Markdown, lines no longer than [`LINE`] characters where words allow.
    pub markdown: String,
    /// The pictures inside it: each one's bytes, width and height.
    pub pictures: Vec<(Vec<u8>, f32, f32)>,
}

/// How many characters a line holds before it is broken: about the width of the page.
const LINE: usize = 90;

/// The size from which a paragraph in larger letters is a heading.
const HEADING: f32 = 18.0;

/// A word, or what else is never broken: a formula.
#[derive(Clone, Debug, PartialEq)]
struct Word {
    text: String,
    bold: bool,
    math: bool,
    /// Whether a space comes before it.
    spaced: bool,
}

/// The text being read.
#[derive(Default)]
struct Reading<'f> {
    /// The formulas inside, by their place counted as WPF counts: each element's start and
    /// end, and each character.
    formulas: &'f [(usize, String)],
    at: usize,
    lines: Vec<String>,
    words: Vec<Word>,
    space: bool,
    /// Whether the last character added belongs to the last word.
    open: bool,
    heading: bool,
    pictures: Vec<(String, f32, f32)>,
}

/// Reads the package `data`, with `formulas` inside it at their places; `None` if it is
/// damaged.
pub(super) fn read(data: &[u8], formulas: &[(usize, String)]) -> Option<Text> {
    let mut zip = Zip::open(data).ok()?;
    let xml = zip.text("Xaml/Document.xaml").ok()?;
    let document = Document::parse(&xml).ok()?;
    let mut reading = Reading {
        formulas,
        ..Reading::default()
    };
    for node in elements(document.root_element()) {
        reading.element(node, false, "");
    }
    // Those the text didn't reach go at its end.
    reading.at = usize::MAX;
    reading.formulas_due();
    reading.end_line("");
    while reading.lines.last().is_some_and(String::is_empty) {
        reading.lines.pop();
    }
    let pictures = reading
        .pictures
        .iter()
        .filter_map(|(source, width, height)| {
            let part = format!("Xaml/{}", source.trim_start_matches("./"));
            Some((zip.bytes(&part).ok()?, *width, *height))
        })
        .collect();
    Some(Text {
        markdown: reading.lines.join("\n"),
        pictures,
    })
}

impl Reading<'_> {
    fn element(&mut self, node: Node<'_, '_>, bold: bool, marker: &str) {
        self.formulas_due();
        self.at = self.at.saturating_add(1);
        let bold = match node.attribute("FontWeight") {
            Some(weight) => weight == "Bold",
            None => bold,
        };
        match node.tag_name().name() {
            "Paragraph" => {
                self.heading = largest(node) >= HEADING;
                for part in node.children() {
                    self.part(part, bold);
                }
                self.end_line(marker);
            }
            "List" => {
                let numbered = node
                    .attribute("MarkerStyle")
                    .is_some_and(|m| m.contains("Decimal") || m.contains("Latin"));
                for (index, item) in elements(node).enumerate() {
                    let marker = if numbered {
                        format!("{}. ", index + 1)
                    } else {
                        "- ".to_owned()
                    };
                    self.element(item, bold, &marker);
                }
            }
            "InlineUIContainer" => {
                if let Some(image) = node.descendants().find(|n| n.tag_name().name() == "Image") {
                    let source = image.descendants().find_map(|n| n.attribute("UriSource"));
                    let (width, height) = (number(image, "Width"), number(image, "Height"));
                    if let Some(source) = source.filter(|_| width > 0.0 && height > 0.0) {
                        self.pictures.push((source.to_owned(), width, height));
                        // Where it was in the sentence.
                        self.add("\u{25A1}", bold);
                    }
                }
            }
            "LineBreak" => self.end_line(""),
            _ => {
                let symbol = node.attribute("FontFamily") == Some("Symbol");
                for part in node.children() {
                    match part.text().filter(|_| part.is_text()) {
                        Some(text) if symbol => {
                            let text: String = text.chars().map(greek).collect();
                            self.add(&text, bold);
                        }
                        _ => self.part(part, bold),
                    }
                }
            }
        }
        self.formulas_due();
        self.at = self.at.saturating_add(1);
    }

    /// An element's child: an element, or text of its own.
    fn part(&mut self, part: Node<'_, '_>, bold: bool) {
        if part.is_element() {
            self.element(part, bold, "");
        } else if let Some(text) = part.text() {
            self.add(text, bold);
        }
    }

    fn add(&mut self, text: &str, bold: bool) {
        for c in text.chars() {
            self.formulas_due();
            self.at = self.at.saturating_add(1);
            if c.is_whitespace() {
                self.space = true;
                self.open = false;
                continue;
            }
            match self.words.last_mut() {
                Some(word) if self.open && word.bold == bold => word.text.push(c),
                _ => {
                    self.words.push(Word {
                        text: c.to_string(),
                        bold,
                        math: false,
                        spaced: self.space,
                    });
                    self.space = false;
                    self.open = true;
                }
            }
        }
    }

    /// Adds the formulas whose place is reached.
    fn formulas_due(&mut self) {
        while let Some((at, formula)) = self.formulas.first() {
            if *at > self.at {
                break;
            }
            self.words.push(Word {
                text: formula.clone(),
                bold: false,
                math: true,
                spaced: self.space || self.open,
            });
            // A space follows, unless punctuation does.
            self.space = true;
            self.open = false;
            self.formulas = &self.formulas[1..];
        }
    }

    /// Ends a paragraph: its words in lines, after `marker` in a list.
    fn end_line(&mut self, marker: &str) {
        let words = std::mem::take(&mut self.words);
        self.space = false;
        self.open = false;
        let heading = std::mem::take(&mut self.heading);
        if words.is_empty() {
            if !self.lines.is_empty() {
                self.lines.push(String::new());
            }
            return;
        }
        let mut lines: Vec<Vec<Word>> = vec![Vec::new()];
        let mut length = 0;
        for (index, mut word) in words.into_iter().enumerate() {
            let punctuation = !word.math && word.text.starts_with(['.', ',', ';', ':', ')']);
            word.spaced &= index > 0 && !punctuation;
            let count = word.text.chars().count() + usize::from(word.spaced);
            if !heading && word.spaced && length + count > LINE {
                lines.push(Vec::new());
                length = 0;
            }
            length += count;
            if let Some(line) = lines.last_mut() {
                line.push(word);
            }
        }
        for (index, words) in lines.iter().enumerate() {
            let prefix = match (heading, index) {
                (true, _) => "## ".to_owned(),
                (false, 0) => marker.to_owned(),
                (false, _) => " ".repeat(marker.len()),
            };
            self.lines.push(prefix + &markdown(words, !heading));
        }
    }
}

/// `words` as a line of Markdown, runs of bold words between `**` if `strong`.
fn markdown(words: &[Word], strong: bool) -> String {
    let mut line = String::new();
    let mut bold = false;
    for (index, word) in words.iter().enumerate() {
        let now = strong && word.bold && !word.math;
        if bold && !now {
            line.push_str("**");
        }
        if word.spaced && index > 0 {
            line.push(' ');
        }
        if now && !bold {
            line.push_str("**");
        }
        bold = now;
        if word.math {
            line.push('$');
            line.push_str(&word.text);
            line.push('$');
        } else {
            for (at, c) in word.text.chars().enumerate() {
                let begins = index == 0 && at == 0 && matches!(c, '#' | '-' | '+');
                if begins || matches!(c, '\\' | '*' | '_' | '`' | '$' | '[') {
                    line.push('\\');
                }
                line.push(c);
            }
        }
    }
    if bold {
        line.push_str("**");
    }
    line
}

/// The largest letters in `paragraph`, in points; 0 where it doesn't say.
fn largest(paragraph: Node<'_, '_>) -> f32 {
    paragraph
        .descendants()
        .filter(|n| n.is_element() && child(*n, "Run").is_none())
        .map(|n| number(n, "FontSize"))
        .fold(0.0, f32::max)
}

/// The Greek letter the Symbol font shows for `c`.
fn greek(c: char) -> char {
    let latin = "abcdefghijklmnopqrstuvwxyzDFGLPQSWXY";
    let greek = "αβχδεφγηιϕκλμνοπθρστυϖωξψζΔΦΓΛΠΘΣΩΞΨ";
    latin
        .chars()
        .zip(greek.chars())
        .find_map(|(l, g)| (l == c).then_some(g))
        .unwrap_or(c)
}

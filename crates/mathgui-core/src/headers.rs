//! The header and the footer every page of a worksheet has: a line of text at the left, in
//! the center and at the right of each, in the Markdown subset's inline parts
//! ([`crate::markdown::inlines`]), with fields that fill themselves in ([`Field`]). They take
//! no part in the evaluation.

use crate::markdown::{Inline, inlines};

/// The top or the bottom of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Edge {
    Header,
    Footer,
}

impl Edge {
    pub const ALL: [Edge; 2] = [Edge::Header, Edge::Footer];

    /// The name the file format uses.
    pub fn name(self) -> &'static str {
        match self {
            Edge::Header => "header",
            Edge::Footer => "footer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    Left,
    Center,
    Right,
}

impl Side {
    pub const ALL: [Side; 3] = [Side::Left, Side::Center, Side::Right];

    /// The name the file format uses.
    pub fn name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Center => "center",
            Side::Right => "right",
        }
    }
}

/// A place for text in the header or the footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Slot {
    pub edge: Edge,
    pub side: Side,
}

/// What a header or footer fills in itself, written by its name in braces: `{page}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    /// The page's number, from 1.
    Page,
    /// How many pages there are.
    Pages,
    /// The worksheet's title.
    Title,
    /// Today's date.
    Date,
}

impl Field {
    pub const ALL: [Field; 4] = [Field::Page, Field::Pages, Field::Title, Field::Date];

    /// The field as it is written.
    pub fn text(self) -> &'static str {
        match self {
            Field::Page => "{page}",
            Field::Pages => "{pages}",
            Field::Title => "{title}",
            Field::Date => "{date}",
        }
    }

    /// Where the field usually goes.
    pub fn home(self) -> Slot {
        let (edge, side) = match self {
            Field::Page | Field::Pages => (Edge::Footer, Side::Center),
            Field::Title => (Edge::Header, Side::Left),
            Field::Date => (Edge::Header, Side::Right),
        };
        Slot { edge, side }
    }
}

/// What the fields are on a page.
#[derive(Clone, Copy, Debug)]
pub struct Values<'a> {
    /// The page's number, from 1.
    pub page: usize,
    pub pages: usize,
    pub title: &'a str,
    pub date: &'a str,
}

impl Values<'_> {
    fn of(&self, field: Field) -> String {
        match field {
            Field::Page => self.page.to_string(),
            Field::Pages => self.pages.to_string(),
            Field::Title => self.title.to_owned(),
            Field::Date => self.date.to_owned(),
        }
    }

    /// `text` with its fields filled in; what is filled in isn't read again.
    fn fill(&self, text: &str) -> String {
        let mut filled = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('{') {
            filled.push_str(&rest[..at]);
            rest = &rest[at..];
            if let Some(field) = Field::ALL.into_iter().find(|f| rest.starts_with(f.text())) {
                filled.push_str(&self.of(field));
                rest = &rest[field.text().len()..];
            } else {
                filled.push('{');
                rest = &rest[1..];
            }
        }
        filled + rest
    }
}

/// A header's or footer's `text` as a page with `values` shows it. Fields are filled in once
/// the Markdown is read, so a title with a `*` stays as it is; code and math have none.
pub fn filled(text: &str, values: &Values<'_>) -> Vec<Inline> {
    let mut line = inlines(text);
    for inline in &mut line {
        match inline {
            Inline::Text { text, .. } | Inline::Link { text, .. } => *text = values.fill(text),
            Inline::Code(_) | Inline::Math(_) => {}
        }
    }
    line
}

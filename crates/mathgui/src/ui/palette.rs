//! The palette beside the worksheet: buttons that put structures and symbols into what has the
//! keyboard. In a formula edited graphically they are typed as keys; in one edited as text they
//! insert text mode's syntax (`sqrt()`, the caret between its parentheses); at the insertion point
//! they start a formula. Symbols are the predefined constants, Greek letters and the units' symbols
//! that keyboards lack (`°C`, `Ω`). A text region takes only the symbols: structures mean something
//! only in formulas. Buttons that can't act are disabled. Their labels are formulas laid out as the
//! worksheet's are, each centered across its button by its ink; a group's labels share one
//! baseline, the group's ink centered up and down. A click on a group's title folds it away, which
//! the settings keep.

use std::collections::BTreeSet;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Rect, RichText, Sense, Ui, Vec2, pos2, vec2,
};
use mathgui_core::commands::{
    ANGLE, EACH_MINUS, EACH_OVER, EACH_PLUS, EACH_TIMES, INTEGRAL, RANGE, TRANSPOSE, letter_name,
};
use mathgui_core::reference::CONSTANTS;
use mathgui_core::rows::{Node, Row};
use mathgui_core::typeset::DEFINE;
use mathgui_layout::{Formula, Item, MathFont, layout};

use crate::ui::hint;
use crate::ui::sheet::paint_items;

/// What has the keyboard, for the palette to put its symbols into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A formula edited in graphical mode.
    Graphical,
    /// A formula edited as text.
    FormulaText,
    /// A text region.
    Text,
    /// The insertion point, where a formula starts.
    Point,
    /// Nothing.
    None,
}

/// What a button puts in: the keys typed into a formula edited graphically, and the text
/// inserted into one edited as text or a text region, the caret `back` characters before
/// its end. A structure goes only into formulas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Insert<'a> {
    pub keys: &'a str,
    pub text: &'a str,
    pub back: usize,
    pub structure: bool,
}

/// A button: its label and the label's size in points, what it puts in, and what its tooltip
/// shows, for every button alike: its name, and what to type for it.
struct Entry {
    label: Row,
    size: f32,
    insert: Insert<'static>,
    name: String,
    /// The value of a constant, after its name.
    value: &'static str,
    typed: String,
}

impl Entry {
    /// Whether it can put something into `target`.
    fn acts_on(&self, target: Target) -> bool {
        match target {
            Target::Graphical | Target::FormulaText | Target::Point => true,
            Target::Text => !self.insert.structure,
            Target::None => false,
        }
    }
}

/// A structure's or an operator's button; `typed` types it in both modes.
fn entry(
    nodes: Vec<Node>,
    keys: &'static str,
    text: &'static str,
    back: usize,
    name: &str,
    typed: &str,
) -> Entry {
    Entry {
        // A fraction smaller, to leave room around it.
        size: if matches!(nodes[..], [Node::Frac { .. }]) {
            12.0
        } else {
            15.0
        },
        label: Row::new(nodes),
        insert: Insert {
            keys,
            text,
            back,
            structure: true,
        },
        name: name.to_owned(),
        value: "",
        typed: typed.to_owned(),
    }
}

fn structures() -> Vec<Entry> {
    let x = || Row::chars("x");
    let fraction = Node::Frac {
        num: Row::chars("a"),
        den: Row::chars("b"),
    };
    vec![
        entry(vec![fraction], "/", "/", 0, "Fraction", "/"),
        entry(
            vec![Node::Char('x'), Node::Sup(Row::chars("n"))],
            "^",
            "^",
            0,
            "Power",
            "^",
        ),
        entry(
            vec![Node::Char('x'), Node::Sub(Row::chars("1"))],
            "_",
            "_",
            0,
            "Subscript",
            "_",
        ),
        entry(
            vec![Node::Sqrt(x())],
            "√",
            "sqrt()",
            1,
            "Square Root",
            "sqrt(",
        ),
        entry(vec![Node::Paren(x())], "(", "()", 1, "Parentheses", "("),
        entry(
            Row::chars("{").nodes,
            "{",
            "{ if ; otherwise}",
            16,
            "Piecewise Definition",
            "{0 if x < 0; x otherwise}",
        ),
        entry(
            vec![Node::Matrix(vec![vec![x()]])],
            "[",
            "[]",
            1,
            "Vector, Matrix, or Index",
            "[1, 2; 3, 4]",
        ),
        entry(
            vec![Node::Char('A'), Node::Char(TRANSPOSE)],
            "⊤",
            "transpose()",
            1,
            "Transpose",
            "transpose(A)",
        ),
        entry(
            Row::chars("∑").nodes,
            "∑",
            "sum( for k in 1..)",
            14,
            "Sum",
            "sum(k^2 for k in 1..n)",
        ),
        entry(
            Row::chars("∏").nodes,
            "∏",
            "product( for k in 1..)",
            14,
            "Product",
            "product(k for k in 1..n)",
        ),
        entry(
            vec![Node::Char(INTEGRAL)],
            "∫",
            "integral( for x in 0..1)",
            15,
            "Integral",
            "integral(x^2 for x in 0..1)",
        ),
        entry(
            vec![Node::Frac {
                num: Row::chars("d"),
                den: Row::chars("dx"),
            }],
            "∂",
            "derivative(, x)",
            4,
            "Derivative",
            "derivative(f(x), x)",
        ),
        entry(
            Row::chars("for").nodes,
            " for ",
            " for ",
            0,
            "Element for Each Value",
            "[t^2 for t in 0..10]",
        ),
        entry(
            vec![Node::Char(RANGE)],
            "..",
            "..",
            0,
            "Range",
            "0..1 step 0.1",
        ),
    ]
}

fn operators() -> Vec<Entry> {
    let each = |sign: char, keys, text, name, typed| {
        entry(vec![Node::Char(sign)], keys, text, 0, name, typed)
    };
    vec![
        entry(vec![Node::Char(DEFINE)], ":", " := ", 0, "Define", ":="),
        entry(vec![Node::Char('=')], "=", " =", 0, "Evaluate", "="),
        entry(vec![Node::Char('*')], "*", "*", 0, "Multiply", "*"),
        entry(
            vec![Node::Char(ANGLE)],
            "∠",
            "∠",
            0,
            "Angle of a Complex Number",
            "@",
        ),
        entry(vec![Node::Char('!')], "!", "!", 0, "Factorial", "!"),
        entry(Row::chars("≠").nodes, "≠", " != ", 0, "Not Equal", "!="),
        entry(Row::chars("≤").nodes, "≤", " <= ", 0, "At Most", "<="),
        entry(Row::chars("≥").nodes, "≥", " >= ", 0, "At Least", ">="),
        each(EACH_PLUS, "⊕", " .+ ", "Add to Each Element", ".+"),
        each(EACH_MINUS, "⊖", " .- ", "Subtract from Each Element", ".-"),
        each(EACH_TIMES, "⊙", " .* ", "Multiply Each Element", ".*"),
        each(EACH_OVER, "⊘", " ./ ", "Divide Each Element", "./"),
    ]
}

const GREEK: &[&str] = &[
    "α", "β", "γ", "δ", "ε", "ζ", "η", "θ", "κ", "λ", "μ", "ν", "ξ", "ρ", "σ", "τ", "φ", "χ", "ψ",
    "ω", "Γ", "Δ", "Θ", "Λ", "Ξ", "Π", "Σ", "Φ", "Ψ", "Ω",
];

fn greek() -> Vec<Entry> {
    GREEK
        .iter()
        .map(|&letter| {
            let command = letter
                .chars()
                .next()
                .and_then(letter_name)
                .unwrap_or(letter);
            // `Gamma` is a capital's, `gamma` a small letter's.
            let small = command.to_lowercase();
            let name = format!("{}{}", small[..1].to_uppercase(), &small[1..]);
            let capital = if small == command { "" } else { "Capital " };
            Entry {
                label: Row::chars(letter),
                size: 17.0,
                insert: Insert {
                    keys: letter,
                    text: letter,
                    back: 0,
                    structure: false,
                },
                name: format!("{capital}{name}"),
                value: "",
                typed: format!("\\{command}"),
            }
        })
        .collect()
}

/// The predefined constants, `π` apart from the Greek letters: its name is taken.
fn constants() -> Vec<Entry> {
    CONSTANTS
        .iter()
        .map(|constant| {
            // Only `π` has a command.
            let letter = constant.name.chars().next();
            let command = letter.and_then(letter_name).map(|name| format!("\\{name}"));
            Entry {
                label: Row::chars(constant.name),
                size: 17.0,
                insert: Insert {
                    keys: constant.name,
                    text: constant.name,
                    back: 0,
                    structure: false,
                },
                name: constant.about.to_owned(),
                value: constant.value,
                typed: command.unwrap_or_else(|| constant.name.to_owned()),
            }
        })
        .collect()
}

/// What the button of the structure that text mode writes as a call of `name` puts in: of
/// `sqrt`, `integral`; `None` where there is none.
pub fn structure(name: &str) -> Option<Insert<'static>> {
    let call = |text: &str| text.strip_prefix(name).is_some_and(|r| r.starts_with('('));
    let mut inserts = structures().into_iter().map(|entry| entry.insert);
    inserts.find(|insert| call(insert.text))
}

/// Units' symbols that keyboards lack, with their names and what to type for them.
const UNITS: &[(&str, &str, &str)] = &[
    ("\u{B0}", "Degree", "deg"),
    ("\u{B0}C", "Degree Celsius", "degC"),
    ("\u{B0}F", "Degree Fahrenheit", "degF"),
    ("\u{3A9}", "Ohm", "ohm"),
];

fn units() -> Vec<Entry> {
    UNITS
        .iter()
        .map(|&(symbol, name, typed)| Entry {
            label: Row::chars(symbol),
            size: 17.0,
            insert: Insert {
                keys: symbol,
                text: symbol,
                back: 0,
                structure: false,
            },
            name: name.to_owned(),
            value: "",
            typed: typed.to_owned(),
        })
        .collect()
}

/// A group of buttons, folded away or not by a click on its title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Structures,
    Operators,
    Constants,
    Greek,
    Units,
}

impl Group {
    /// All, from the top down.
    pub const ALL: [Group; 5] = [
        Group::Structures,
        Group::Operators,
        Group::Constants,
        Group::Greek,
        Group::Units,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Structures => "Structures",
            Group::Operators => "Operators",
            Group::Constants => "Constants",
            Group::Greek => "Greek",
            Group::Units => "Units",
        }
    }

    /// The group that settings call `name`: its title in small letters.
    pub fn from_name(name: &str) -> Option<Group> {
        Group::ALL.into_iter().find(|group| group.name() == name)
    }

    pub fn name(self) -> String {
        self.title().to_lowercase()
    }

    fn entries(self) -> Vec<Entry> {
        match self {
            Group::Structures => structures(),
            Group::Operators => operators(),
            Group::Constants => constants(),
            Group::Greek => greek(),
            Group::Units => units(),
        }
    }
}

/// What was clicked in the palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clicked {
    /// A button, which puts this in.
    Insert(Insert<'static>),
    /// A group's title, which folds it away or shows it again.
    Title(Group),
}

/// The palette's width, and the room at its left and right.
const WIDTH: f32 = COLUMNS as f32 * BUTTON.x + 2.0 * SIDE;
const SIDE: f32 = 8.0;

/// How many buttons are in a row, each as large as [`BUTTON`].
const COLUMNS: usize = 4;
const BUTTON: Vec2 = vec2(38.0, 32.0);

/// The height of a group's title.
const TITLE: f32 = 28.0;

/// The panel's id.
const PANEL: &str = "palette";

/// How many seconds the palette takes to slide in or out.
const SLIDE: f32 = 0.15;

/// The palette as a panel at the window's right if it is `shown`, sliding in and out as that
/// changes, what is beside it following; its labels set in `font`, its buttons
/// enabled where they can put something into `target`, the groups in `folded` without
/// theirs: what was clicked.
pub fn panel(
    ui: &mut Ui,
    font: &MathFont,
    target: Target,
    folded: &BTreeSet<Group>,
    shown: bool,
) -> Option<Clicked> {
    // egui slides the panel in the style's animation time, from where it was last; moved on
    // here first, in our time, the panel is where egui looks, as no time passes in between.
    let id = ui.scope_id().with(PANEL).with("animation");
    ui.ctx().animate_bool_with_time(id, shown, SLIDE);
    let mut expanded = shown;
    // The scroll bar is in the room at the right.
    let margin = egui::Margin {
        right: 0,
        ..egui::Margin::symmetric(SIDE as i8, 0)
    };
    egui::Panel::right(PANEL)
        .exact_size(WIDTH)
        .resizable(false)
        .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(margin))
        .show_collapsible(ui, &mut expanded, |ui| {
            let mut clicked = None;
            // A low window has no room for all.
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.add_space(6.0);
                    for group in Group::ALL {
                        let open = !folded.contains(&group);
                        if title(ui, group, open).clicked() {
                            clicked = Some(Clicked::Title(group));
                        }
                        if open {
                            let insert = buttons(ui, font, &group.entries(), target);
                            clicked = insert.map(Clicked::Insert).or(clicked);
                            ui.add_space(8.0);
                        }
                    }
                });
            clicked
        })?
        .inner
}

/// The title of `group`, with a chevron at its right end that points down while the group is
/// `open`.
fn title(ui: &mut Ui, group: Group, open: bool) -> egui::Response {
    let size = vec2(COLUMNS as f32 * BUTTON.x, TITLE);
    // Not focusable, as the buttons.
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    response.widget_info(|| {
        let does = if open { "Collapse" } else { "Expand" };
        let label = format!("{does} {}", group.title());
        egui::WidgetInfo::labeled(egui::Role::Button, true, label)
    });
    let visuals = ui.visuals();
    let (text, sign) = if response.hovered() {
        (visuals.strong_text_color(), visuals.strong_text_color())
    } else {
        (visuals.text_color(), visuals.weak_text_color())
    };
    ui.painter().text(
        rect.left_center() + vec2(LABEL, 0.0),
        Align2::LEFT_CENTER,
        group.title(),
        egui::TextStyle::Body.resolve(ui.style()),
        text,
    );
    let c = pos2(rect.right() - BUTTON.x / 2.0, rect.center().y);
    let points = if open {
        [vec2(-4.0, -2.0), vec2(0.0, 2.0), vec2(4.0, -2.0)]
    } else {
        [vec2(-2.0, -4.0), vec2(2.0, 0.0), vec2(-2.0, 4.0)]
    };
    ui.painter().add(egui::Shape::line(
        points.map(|p| c + p).to_vec(),
        egui::Stroke::new(1.3, sign),
    ));
    response
}

/// Where a title begins, from the buttons' left edge: about where their labels do.
const LABEL: f32 = 8.0;

/// Buttons in rows of [`COLUMNS`]: what one clicked puts in.
fn buttons(
    ui: &mut Ui,
    font: &MathFont,
    entries: &[Entry],
    target: Target,
) -> Option<Insert<'static>> {
    let labels: Vec<(Formula, Rect)> = entries
        .iter()
        .map(|entry| {
            let formula = layout(font, &entry.label, entry.size);
            let ink = ink(font, &formula);
            (formula, ink)
        })
        .collect();
    // Where the baseline lies below the middle of a button.
    let middle = labels
        .iter()
        .fold(Rect::NOTHING, |all, (_, ink)| all.union(*ink))
        .center()
        .y;
    let all: Vec<_> = entries.iter().zip(&labels).collect();
    let mut clicked = None;
    for row in all.chunks(COLUMNS) {
        ui.horizontal(|ui| {
            for (entry, label) in row {
                if button(ui, entry, label, -middle, target).clicked() {
                    clicked = Some(entry.insert);
                }
            }
        });
    }
    clicked
}

/// A button with `entry`'s `label` (laid out, and its ink), centered across by its ink,
/// its baseline `baseline` below the button's middle; disabled where it can't put anything
/// into `target`, its tooltip saying why.
fn button(
    ui: &mut Ui,
    entry: &Entry,
    (formula, ink): &(Formula, Rect),
    baseline: f32,
    target: Target,
) -> egui::Response {
    let enabled = entry.acts_on(target);
    // Not focusable: the keyboard stays with what the button puts its symbol into.
    let sense = if enabled {
        Sense::CLICK
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(BUTTON, sense);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, enabled, entry.name.as_str())
    });
    let why = match target {
        _ if enabled => None,
        Target::Text => Some("Structures can only be inserted into formulas."),
        _ => Some("To use the palette, first click in a formula or on the page."),
    };
    response = response.on_hover_ui(|ui| tooltip(ui, entry, why));
    // As the toolbar's: a background only under the pointer.
    let visuals = ui.visuals();
    let (fill, ink_color) = if !enabled {
        (Color32::TRANSPARENT, visuals.weak_text_color())
    } else if response.is_pointer_button_down_on() {
        (
            visuals.widgets.active.weak_bg_fill,
            visuals.strong_text_color(),
        )
    } else if response.hovered() {
        (
            visuals.widgets.hovered.weak_bg_fill,
            visuals.strong_text_color(),
        )
    } else {
        (Color32::TRANSPARENT, visuals.text_color())
    };
    ui.painter()
        .rect_filled(rect.shrink(1.0), CornerRadius::same(6), fill);
    let origin = pos2(rect.center().x - ink.center().x, rect.center().y + baseline);
    paint_items(ui.painter(), &formula.items, origin, 1.0, |_| ink_color);
    response
}

/// The tooltip of `entry`, on one line: its name, a constant's value, and what to type for it,
/// dimmed and in text mode's font; below it, `why` it can't be put in.
fn tooltip(ui: &mut Ui, entry: &Entry, why: Option<&str>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let label = |ui: &mut Ui, text| ui.add(egui::Label::new(text).extend());
        label(ui, RichText::new(&entry.name));
        if !entry.value.is_empty() {
            label(ui, RichText::new(entry.value));
        }
        label(ui, RichText::new(&entry.typed).monospace().weak());
    });
    if let Some(why) = why {
        ui.add(hint(why));
    }
}

/// Where `formula` puts ink, from its baseline's left end: its glyphs' boxes, its rules
/// and its lines.
fn ink(font: &MathFont, formula: &Formula) -> Rect {
    let scale = |size: f32| size / font.units_per_em();
    let mut ink = Rect::NOTHING;
    for item in &formula.items {
        match item {
            Item::Glyph {
                c,
                x,
                baseline,
                size,
                ..
            } => {
                if let Some(glyph) = font.glyph(*c) {
                    let s = scale(*size);
                    ink |= Rect::from_min_max(
                        pos2(*x, baseline - glyph.ascent * s),
                        pos2(x + glyph.advance * s, baseline + glyph.descent * s),
                    );
                }
            }
            Item::Rule(r) | Item::Placeholder(r) => {
                ink |= Rect::from_min_max(pos2(r.left, r.top), pos2(r.right, r.bottom));
            }
            Item::Shape(points) => {
                for &[x, y] in points {
                    ink |= Rect::from_min_max(pos2(x, y), pos2(x, y));
                }
            }
            Item::Path { points, width } => {
                for &[x, y] in points {
                    ink |= Rect::from_center_size(pos2(x, y), vec2(*width, *width));
                }
            }
        }
    }
    if ink.is_positive() {
        ink
    } else {
        Rect::from_min_max(
            pos2(0.0, -formula.ascent),
            pos2(formula.width, formula.descent),
        )
    }
}

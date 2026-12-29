//! The palette beside the worksheet: buttons that put structures and symbols into what has
//! the keyboard. In a formula edited graphically they are typed as keys; in one edited as
//! text they insert text mode's syntax (`sqrt()`, the caret between its parentheses); at the
//! insertion point they start a formula. Symbols are Greek letters and the units' symbols
//! that keyboards lack (`°C`, `Ω`). A text region takes only the symbols: structures
//! mean something only in formulas. Buttons that can't act are disabled. Their labels are
//! formulas laid out as the worksheet's are, each centered across its button by its ink;
//! a group's labels share one baseline, the group's ink centered up and down.

use eframe::egui::{self, Rect, RichText, Sense, StrokeKind, Ui, pos2, vec2};
use mathgui_core::commands::{ANGLE, EACH_TIMES, INTEGRAL, RANGE, TRANSPOSE};
use mathgui_core::rows::{Node, Row};
use mathgui_core::typeset::DEFINE;
use mathgui_layout::{Formula, Item, MathFont, layout};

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
pub struct Insert {
    pub keys: &'static str,
    pub text: &'static str,
    pub back: usize,
    pub structure: bool,
}

/// A button: its label and the label's size in points, what it puts in, and its name,
/// which its tooltip shows.
struct Entry {
    label: Row,
    size: f32,
    insert: Insert,
    name: Option<&'static str>,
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

fn structures() -> Vec<Entry> {
    let x = || Row::chars("x");
    let entry = |nodes: Vec<Node>, keys, text, back, name| Entry {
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
        name: Some(name),
    };
    let fraction = Node::Frac {
        num: Row::chars("a"),
        den: Row::chars("b"),
    };
    vec![
        entry(vec![fraction], "/", "/", 0, "Fraction"),
        entry(
            vec![Node::Char('x'), Node::Sup(Row::chars("n"))],
            "^",
            "^",
            0,
            "Power",
        ),
        entry(
            vec![Node::Char('x'), Node::Sub(Row::chars("1"))],
            "_",
            "_",
            0,
            "Subscript",
        ),
        entry(vec![Node::Sqrt(x())], "√", "sqrt()", 1, "Square Root"),
        entry(vec![Node::Paren(x())], "(", "()", 1, "Parentheses"),
        entry(
            Row::chars("{").nodes,
            "{",
            "{ if ; otherwise}",
            16,
            "Piecewise Definition",
        ),
        entry(
            vec![Node::Matrix(vec![vec![x()]])],
            "[",
            "[]",
            1,
            "Vector or Matrix (, across, ; down), or Index",
        ),
        entry(
            vec![Node::Char('A'), Node::Char(TRANSPOSE)],
            "⊤",
            "transpose()",
            1,
            "Transpose",
        ),
        entry(
            vec![Node::Char(EACH_TIMES)],
            "⊙",
            " .* ",
            0,
            "Multiply Each Element (.*)",
        ),
        entry(
            vec![Node::Char(RANGE)],
            "..",
            "..",
            0,
            "Range (1..n, 0..1 step 0.1), or All of a Row or Column (A[1, ..])",
        ),
        entry(
            Row::chars("for").nodes,
            " for ",
            " for ",
            0,
            "Element for Each Value ([t^2 for t in 0..10])",
        ),
        entry(
            Row::chars("∑").nodes,
            "∑",
            "sum( for k in 1..)",
            14,
            "Sum (sum(k^2 for k in 1..n))",
        ),
        entry(
            Row::chars("∏").nodes,
            "∏",
            "product( for k in 1..)",
            14,
            "Product (product(k for k in 1..n))",
        ),
        entry(
            vec![Node::Char(INTEGRAL)],
            "∫",
            "integral( for x in 0..1)",
            15,
            "Integral (integral(x^2 for x in 0..1))",
        ),
        entry(
            vec![Node::Frac {
                num: Row::chars("d"),
                den: Row::chars("dx"),
            }],
            "∂",
            "derivative(, x)",
            4,
            "Derivative (derivative(f(x), x))",
        ),
        entry(vec![Node::Char(DEFINE)], ":", " := ", 0, "Define"),
        entry(vec![Node::Char('=')], "=", " =", 0, "Evaluate"),
        entry(vec![Node::Char('*')], "*", "*", 0, "Multiply"),
        entry(vec![Node::Char(ANGLE)], "∠", "∠", 0, "Angle (Polar Form)"),
        entry(Row::chars("≠").nodes, "≠", " != ", 0, "Not Equal (!=)"),
        entry(Row::chars("≤").nodes, "≤", " <= ", 0, "At Most (<=)"),
        entry(Row::chars("≥").nodes, "≥", " >= ", 0, "At Least (>=)"),
    ]
}

const GREEK: &[&str] = &[
    "α", "β", "γ", "δ", "ε", "ζ", "η", "θ", "κ", "λ", "μ", "ν", "ξ", "π", "ρ", "σ", "τ", "φ", "χ",
    "ψ", "ω", "Γ", "Δ", "Θ", "Λ", "Ξ", "Π", "Σ", "Φ", "Ψ", "Ω",
];

fn greek() -> Vec<Entry> {
    GREEK
        .iter()
        .map(|&letter| Entry {
            label: Row::chars(letter),
            size: 17.0,
            insert: Insert {
                keys: letter,
                text: letter,
                back: 0,
                structure: false,
            },
            name: None,
        })
        .collect()
}

/// Units' symbols that keyboards lack, with their names.
const UNITS: &[(&str, &str)] = &[
    ("\u{B0}", "Degree"),
    ("\u{B0}C", "Degree Celsius"),
    ("\u{B0}F", "Degree Fahrenheit"),
    ("\u{3A9}", "Ohm"),
];

fn units() -> Vec<Entry> {
    UNITS
        .iter()
        .map(|&(symbol, name)| Entry {
            label: Row::chars(symbol),
            size: 17.0,
            insert: Insert {
                keys: symbol,
                text: symbol,
                back: 0,
                structure: false,
            },
            name: Some(name),
        })
        .collect()
}

/// The palette's width.
const WIDTH: f32 = 168.0;

/// A button's size.
const BUTTON: f32 = 32.0;

/// The palette as a panel at the window's right, its labels set in `font`, its buttons
/// enabled where they can put something into `target`: what the button clicked puts in.
pub fn panel(ui: &mut Ui, font: &MathFont, target: Target) -> Option<Insert> {
    egui::Panel::right("palette")
        .exact_size(WIDTH)
        .resizable(false)
        .show(ui, |ui| {
            let mut clicked = None;
            // A low window has no room for all.
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Structures").strong());
                    group(ui, font, &structures(), target, &mut clicked);
                    ui.add_space(8.0);
                    ui.label(RichText::new("Greek").strong());
                    group(ui, font, &greek(), target, &mut clicked);
                    ui.add_space(8.0);
                    ui.label(RichText::new("Units").strong());
                    group(ui, font, &units(), target, &mut clicked);
                    ui.add_space(8.0);
                });
            clicked
        })
        .inner
}

/// Buttons in rows as wide as the palette; sets `clicked` to what one clicked puts in.
fn group(
    ui: &mut Ui,
    font: &MathFont,
    entries: &[Entry],
    target: Target,
    clicked: &mut Option<Insert>,
) {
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
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (entry, label) in entries.iter().zip(&labels) {
            if button(ui, entry, label, -middle, target).clicked() {
                *clicked = Some(entry.insert);
            }
        }
    });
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
    let (rect, mut response) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), sense);
    let name = entry
        .name
        .map_or_else(|| entry.label.linear(), str::to_owned);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
    let why = match target {
        _ if enabled => None,
        Target::Text => Some("Structures go in formulas"),
        _ => Some("Click in a formula or on the page to use the palette"),
    };
    // A symbol's tip is the command that types it: `\alpha`.
    let command = entry.name.is_none().then(|| {
        let mut chars = name.chars();
        let letter = chars.next().filter(|_| chars.next().is_none())?;
        mathgui_core::commands::letter_name(letter).map(|n| format!("\\{n}"))
    });
    let tip = match (entry.name.map(str::to_owned).or(command.flatten()), why) {
        (Some(name), Some(why)) => Some(format!("{name}\n{why}")),
        (Some(name), None) => Some(name),
        (None, why) => why.map(str::to_owned),
    };
    if let Some(tip) = tip {
        response = response.on_hover_text(tip);
    }
    let (visuals, ink_color) = if enabled {
        let visuals = ui.style().interact(&response);
        (visuals, visuals.text_color())
    } else {
        let visuals = &ui.style().visuals.widgets.noninteractive;
        (visuals, ui.visuals().weak_text_color())
    };
    ui.painter().rect(
        rect.expand(visuals.expansion),
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        StrokeKind::Inside,
    );
    let origin = pos2(rect.center().x - ink.center().x, rect.center().y + baseline);
    paint_items(ui.painter(), &formula.items, origin, 1.0, |_| ink_color);
    response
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
